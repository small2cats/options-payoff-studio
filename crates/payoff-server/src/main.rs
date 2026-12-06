use axum::{
    Json, Router,
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use clap::Parser;
use futures_util::StreamExt;
use payoff_core::entitlements::{SeatTier, payoff_cap};
use payoff_core::geometry::ViewportRect;
use payoff_core::{
    EntitlementPolicy, InteropPayloadV1, PayoffError, StrategyPosition, analyze_strategy,
    analyze_venue_isolated, compute_geometry_isolated, compute_margin_isolated,
    compute_risk_isolated, export_interop_v1, import_interop_v1, sweep_expiration_isolated,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::time::Instant;
use tower_http::cors::CorsLayer;

#[derive(Parser)]
#[command(
    name = "payoff-server",
    version,
    about = "Axum OpenAPI 3.1 REST & live WebSocket server for isolated & entitlement-gated payoff analytics"
)]
struct Args {
    /// Listen address (overrides PAYOFF_BIND; default 127.0.0.1:8788)
    #[arg(long)]
    bind: Option<String>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    engine: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    required_capability: Option<String>,
}

fn error_response(status: StatusCode, msg: impl Into<String>, cap: Option<String>) -> Response {
    (
        status,
        Json(ErrorBody {
            error: msg.into(),
            required_capability: cap,
        }),
    )
        .into_response()
}

fn map_payoff_error(err: PayoffError) -> Response {
    match err {
        PayoffError::EntitlementDenied { capability, detail } => {
            error_response(StatusCode::FORBIDDEN, detail, Some(capability))
        }
        other => error_response(StatusCode::BAD_REQUEST, other.to_string(), None),
    }
}

/// Extracts OMS seat entitlements from `X-Entitlement-Tier`, `X-Entitlement-Mask`, `X-Max-Legs`, and `X-Entitlement-Caps` headers.
fn policy_from_headers(headers: &HeaderMap) -> EntitlementPolicy {
    let tier = headers
        .get("x-entitlement-tier")
        .and_then(|v| v.to_str().ok())
        .and_then(SeatTier::from_str_loose)
        .unwrap_or(SeatTier::FloorInstitutional);
    let mut pol = EntitlementPolicy::from_tier(tier);

    if let Some(mask_str) = headers.get("x-entitlement-mask").and_then(|v| v.to_str().ok()) {
        let parsed = if let Some(hex) = mask_str.strip_prefix("0x") {
            u32::from_str_radix(hex, 16).ok()
        } else {
            mask_str.parse::<u32>().ok()
        };
        if let Some(m) = parsed {
            pol.tier = SeatTier::Custom;
            pol.payoff_mask = m;
            pol.payoff_capabilities = payoff_cap::names_from_mask(m);
        }
    }

    if let Some(caps_str) = headers.get("x-entitlement-caps").and_then(|v| v.to_str().ok()) {
        let list: Vec<String> = caps_str
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !list.is_empty() {
            pol.tier = SeatTier::Custom;
            pol.payoff_mask = payoff_cap::mask_from_names(&list);
            pol.payoff_capabilities = list;
        }
    }

    if let Some(max_legs) = headers
        .get("x-max-legs")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u16>().ok())
    {
        pol.max_legs = max_legs.max(1);
    }

    pol
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        engine: "options-payoff-studio",
    })
}

async fn openapi_spec() -> Json<Value> {
    Json(json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Options Payoff Studio API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Modular isolated derivatives payoff, chart geometry, Reg-T/Portfolio Margin, venue compliance (Cboe 16/100, BOX 12/QOO, CME 40), and interop microservice with RBAC seat header enforcement."
        },
        "paths": {
            "/health": { "get": { "summary": "Service health & version" } },
            "/api/v1/sweep": { "post": { "summary": "Isolated exact O(K log K) expiration sweep, breakevens, and extrema" } },
            "/api/v1/geometry": { "post": { "summary": "Isolated pre-tessellated 2D polygon/polyline ChartGeometry for OMS headers" } },
            "/api/v1/margin": { "post": { "summary": "Isolated CBOE Reg-T & TIMS Portfolio Margin check" } },
            "/api/v1/venue-check": { "post": { "summary": "Isolated exchange routing eligibility, GCD ratio check & Box bps" } },
            "/api/v1/probability": { "post": { "summary": "Isolated analytical POP, EV, VaR/CVaR, and pin/assignment alerts" } },
            "/api/v1/analyze": { "post": { "summary": "Full policy-governed strategy analysis with What-If comparison overlay" } },
            "/api/v1/interop/import": { "post": { "summary": "Convert options-greeks-engine payoff-studio-interop.v1.json -> StrategyPosition" } },
            "/api/v1/interop/export": { "post": { "summary": "Convert StrategyPosition -> payoff-studio-interop.v1.json" } },
            "/ws/v1/stream": { "get": { "summary": "Stateful live WebSocket streaming position payoff & spot/IV tick re-evaluation" } }
        }
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeometryReq {
    position: StrategyPosition,
    #[serde(default)]
    viewport: ViewportRect,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnalyzeReq {
    position: StrategyPosition,
    comparison: Option<StrategyPosition>,
    #[serde(default)]
    viewport: ViewportRect,
}

async fn post_sweep(headers: HeaderMap, Json(pos): Json<StrategyPosition>) -> Response {
    let pol = policy_from_headers(&headers);
    if let Err(e) = pol
        .validate_position(&pos)
        .and_then(|_| pol.require(payoff_cap::EXPIRATION_SWEEP))
    {
        return map_payoff_error(e);
    }
    Json(sweep_expiration_isolated(&pos)).into_response()
}

async fn post_geometry(headers: HeaderMap, Json(req): Json<GeometryReq>) -> Response {
    let pol = policy_from_headers(&headers);
    if let Err(e) = pol
        .validate_position(&req.position)
        .and_then(|_| pol.require(payoff_cap::CHART_GEOMETRY))
    {
        return map_payoff_error(e);
    }
    Json(compute_geometry_isolated(&req.position, req.viewport)).into_response()
}

async fn post_margin(headers: HeaderMap, Json(pos): Json<StrategyPosition>) -> Response {
    let pol = policy_from_headers(&headers);
    match compute_margin_isolated(&pos, &pol) {
        Ok(res) => Json(res).into_response(),
        Err(e) => map_payoff_error(e),
    }
}

async fn post_venue_check(headers: HeaderMap, Json(pos): Json<StrategyPosition>) -> Response {
    let pol = policy_from_headers(&headers);
    match analyze_venue_isolated(&pos, &pol) {
        Ok(res) => Json(res).into_response(),
        Err(e) => map_payoff_error(e),
    }
}

async fn post_probability(headers: HeaderMap, Json(pos): Json<StrategyPosition>) -> Response {
    let pol = policy_from_headers(&headers);
    match compute_risk_isolated(&pos, &pol) {
        Ok(res) => Json(res).into_response(),
        Err(e) => map_payoff_error(e),
    }
}

async fn post_analyze(headers: HeaderMap, Json(req): Json<AnalyzeReq>) -> Response {
    let pol = policy_from_headers(&headers);
    match analyze_strategy(&req.position, req.comparison.as_ref(), req.viewport, &pol) {
        Ok(res) => Json(res).into_response(),
        Err(e) => map_payoff_error(e),
    }
}

async fn post_interop_import(headers: HeaderMap, Json(payload): Json<InteropPayloadV1>) -> Response {
    let pol = policy_from_headers(&headers);
    if let Err(e) = pol.require(payoff_cap::INTEROP_BRIDGE) {
        return map_payoff_error(e);
    }
    match import_interop_v1(&payload) {
        Ok(pos) => Json(pos).into_response(),
        Err(e) => map_payoff_error(e),
    }
}

async fn post_interop_export(headers: HeaderMap, Json(pos): Json<StrategyPosition>) -> Response {
    let pol = policy_from_headers(&headers);
    if let Err(e) = pol.require(payoff_cap::INTEROP_BRIDGE) {
        return map_payoff_error(e);
    }
    match export_interop_v1(&pos, "2026-12-06T00:00:00Z") {
        Ok(payload) => Json(payload).into_response(),
        Err(e) => map_payoff_error(e),
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum WsInbound {
    SetPolicy {
        policy: EntitlementPolicy,
    },
    SetPosition {
        position: StrategyPosition,
        #[serde(default)]
        viewport: ViewportRect,
    },
    SpotTick {
        spot: f64,
        #[serde(default)]
        vol_shift: Option<f64>,
    },
}

async fn ws_stream(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(handle_ws_socket)
}

async fn handle_ws_socket(mut socket: WebSocket) {
    let mut policy = EntitlementPolicy::floor_institutional();
    let mut position = StrategyPosition::default();
    let mut viewport = ViewportRect::default();

    while let Some(Ok(msg)) = socket.next().await {
        let Message::Text(txt) = msg else {
            continue;
        };
        let t0 = Instant::now();
        let parsed: Result<WsInbound, _> = serde_json::from_str(&txt);
        let reply = match parsed {
            Ok(WsInbound::SetPolicy { policy: p }) => {
                policy = p;
                json!({ "ok": true, "op": "set_policy", "tier": policy.tier })
            }
            Ok(WsInbound::SetPosition { position: pos, viewport: vp }) => {
                position = pos;
                viewport = vp;
                match analyze_strategy(&position, None, viewport, &policy) {
                    Ok(rep) => json!({
                        "ok": true,
                        "op": "analyze",
                        "elapsedUs": t0.elapsed().as_nanos() as f64 / 1000.0,
                        "report": rep
                    }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            Ok(WsInbound::SpotTick { spot, vol_shift }) => {
                position.spot = spot;
                if let Some(vs) = vol_shift {
                    position.vol_shift = vs;
                }
                match analyze_strategy(&position, None, viewport, &policy) {
                    Ok(rep) => json!({
                        "ok": true,
                        "op": "spot_tick",
                        "elapsedUs": t0.elapsed().as_nanos() as f64 / 1000.0,
                        "report": rep
                    }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            Err(e) => json!({ "ok": false, "error": format!("Invalid WS message: {e}") }),
        };
        if socket
            .send(Message::Text(reply.to_string().into()))
            .await
            .is_err()
        {
            break;
        }
    }
}

pub fn build_router() -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/openapi.json", get(openapi_spec))
        .route("/api/v1/sweep", post(post_sweep))
        .route("/api/v1/geometry", post(post_geometry))
        .route("/api/v1/margin", post(post_margin))
        .route("/api/v1/venue-check", post(post_venue_check))
        .route("/api/v1/probability", post(post_probability))
        .route("/api/v1/analyze", post(post_analyze))
        .route("/api/v1/interop/import", post(post_interop_import))
        .route("/api/v1/interop/export", post(post_interop_export))
        .route("/ws/v1/stream", get(ws_stream))
        .layer(CorsLayer::permissive())
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let bind = args
        .bind
        .or_else(|| std::env::var("PAYOFF_BIND").ok())
        .unwrap_or_else(|| "127.0.0.1:8788".to_string());
    let addr: SocketAddr = bind.parse().expect("Invalid PAYOFF_BIND socket address");
    println!("Options Payoff Studio server listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, build_router()).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use payoff_core::{StrategyPreset, compose_preset, demo_market_chain};

    async fn call_post(app: &Router, uri: &str, body: Value, tier: Option<&str>) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(t) = tier {
            builder = builder.header("x-entitlement-tier", t);
        }
        let req = builder.body(Body::from(body.to_string())).unwrap();
        let resp = tower_util_oneshot(app.clone(), req).await;
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 1_048_576).await.unwrap();
        let val: Value = serde_json::from_slice(&bytes).unwrap_or(json!({}));
        (status, val)
    }

    async fn tower_util_oneshot(app: Router, req: Request<Body>) -> Response {
        use tower::ServiceExt;
        app.oneshot(req).await.unwrap()
    }

    #[tokio::test]
    async fn test_isolated_endpoints_and_rbac_403_gate() {
        let app = build_router();
        let chain = demo_market_chain("SPY");
        let pos16 = compose_preset(&chain, StrategyPreset::Cboe16LegCobStrip, None, 0).unwrap();
        let pos4 = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();

        // Isolated sweep works on floor tier
        let (st, v) = call_post(&app, "/api/v1/sweep", serde_json::to_value(&pos16).unwrap(), Some("floor_institutional")).await;
        assert_eq!(st, StatusCode::OK);
        assert!(v["vertices"].as_array().unwrap().len() > 2);

        // 16-leg position rejected with HTTP 403 on dma_basic
        let (st_403, err_v) = call_post(&app, "/api/v1/sweep", serde_json::to_value(&pos16).unwrap(), Some("dma_basic")).await;
        assert_eq!(st_403, StatusCode::FORBIDDEN);
        assert_eq!(err_v["requiredCapability"], "max_legs");

        // Isolated /api/v1/probability rejected on dma_basic even for 4 legs
        let (st_prob, _) = call_post(&app, "/api/v1/probability", serde_json::to_value(&pos4).unwrap(), Some("dma_basic")).await;
        assert_eq!(st_prob, StatusCode::FORBIDDEN);

        // Isolated /api/v1/geometry allowed on dma_basic for 4 legs
        let (st_geo, geo) = call_post(
            &app,
            "/api/v1/geometry",
            json!({ "position": pos4 }),
            Some("dma_basic"),
        ).await;
        assert_eq!(st_geo, StatusCode::OK);
        assert!(!geo["profitPolygons"].as_array().unwrap().is_empty());
    }
}
