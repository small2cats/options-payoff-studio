use payoff_core::geometry::ViewportRect;
use payoff_core::presets::StrategyPreset;
use payoff_core::sweep::{evaluate_compact_with_scratch, prepare_compact_legs};
use payoff_core::theoretical::{MatrixAxisMode, compute_scenario_matrix};
use payoff_core::{
    EntitlementPolicy, InteropPayloadV1, PayoffScratch, StrategyPosition, analyze_strategy,
    analyze_venue_isolated, compose_preset, compute_geometry_isolated, compute_margin_isolated,
    compute_risk_isolated, demo_market_chain, export_interop_v1, import_interop_v1,
    normalize_position_ratios, sweep_expiration_isolated,
};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

fn js_err(msg: impl ToString) -> JsValue {
    JsValue::from_str(&msg.to_string())
}

fn parse_policy(policy_json: Option<String>) -> Result<EntitlementPolicy, JsValue> {
    match policy_json {
        Some(s) if !s.trim().is_empty() && s.trim() != "null" => {
            serde_json::from_str(&s).map_err(js_err)
        }
        _ => Ok(EntitlementPolicy::floor_institutional()),
    }
}

/// Returns built-in demo market option chain JSON (`SPY`, `SPX`, `NVDA`, `QQQ`, `ES_FUT`, `CL_FUT`).
#[wasm_bindgen]
pub fn get_demo_chain_json(symbol: &str) -> Result<String, JsValue> {
    let chain = demo_market_chain(symbol);
    serde_json::to_string(&chain).map_err(js_err)
}

/// Atomic chain-ladder preset composition (`IronCondor`, `Cboe16LegCobStrip`, `Floor99LegVolStrip`, etc.).
#[wasm_bindgen]
pub fn compose_preset_json(
    symbol: &str,
    preset_name: &str,
    anchor_strike: Option<f64>,
    front_expiry_idx: usize,
) -> Result<String, JsValue> {
    let chain = demo_market_chain(symbol);
    let preset = StrategyPreset::from_str_loose(preset_name)
        .ok_or_else(|| js_err(format!("Unknown preset '{preset_name}'")))?;
    let pos = compose_preset(&chain, preset, anchor_strike, front_expiry_idx).map_err(js_err)?;
    serde_json::to_string(&pos).map_err(js_err)
}

/// Isolated Feature: exact $O(K \log K)$ expiration sweep-line, breakevens, and extrema.
#[wasm_bindgen]
pub fn sweep_expiration_json(position_json: &str) -> Result<String, JsValue> {
    let pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    let out = sweep_expiration_isolated(&pos);
    serde_json::to_string(&out).map_err(js_err)
}

/// Isolated Feature: pre-tessellated 2D `ChartGeometry` polygons, polylines & ticks for OMS UI hosts.
#[wasm_bindgen]
pub fn compute_geometry_json(position_json: &str, viewport_json: Option<String>) -> Result<String, JsValue> {
    let pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    let vp: ViewportRect = match viewport_json {
        Some(s) if !s.trim().is_empty() && s.trim() != "null" => {
            serde_json::from_str(&s).map_err(js_err)?
        }
        _ => ViewportRect::default(),
    };
    let geom = compute_geometry_isolated(&pos, vp);
    serde_json::to_string(&geom).map_err(js_err)
}

/// Isolated Feature: entitlement-checked Margin calculation (Reg-T & TIMS Portfolio Margin).
#[wasm_bindgen]
pub fn compute_margin_json(position_json: &str, policy_json: Option<String>) -> Result<String, JsValue> {
    let pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    let policy = parse_policy(policy_json)?;
    let out = compute_margin_isolated(&pos, &policy).map_err(js_err)?;
    serde_json::to_string(&out).map_err(js_err)
}

/// Isolated Feature: exchange venue eligibility (Cboe 16/100, BOX 12/QOO, NYSE 16, ISE 10, PHLX 6, CME 40) + Box bps.
#[wasm_bindgen]
pub fn check_venue_json(position_json: &str, policy_json: Option<String>) -> Result<String, JsValue> {
    let pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    let policy = parse_policy(policy_json)?;
    let out = analyze_venue_isolated(&pos, &policy).map_err(js_err)?;
    serde_json::to_string(&out).map_err(js_err)
}

/// Isolated Feature: analytical POP, EV, VaR/CVaR, and early-exercise alerts.
#[wasm_bindgen]
pub fn compute_probability_json(position_json: &str, policy_json: Option<String>) -> Result<String, JsValue> {
    let pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    let policy = parse_policy(policy_json)?;
    let out = compute_risk_isolated(&pos, &policy).map_err(js_err)?;
    serde_json::to_string(&out).map_err(js_err)
}

/// Normalizes GCD-reducible ratios (e.g., `2:4:2 x 1` -> `1:2:1 x 2`) and returns updated `StrategyPosition` JSON.
#[wasm_bindgen]
pub fn normalize_ratios_json(position_json: &str) -> Result<String, JsValue> {
    let mut pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    normalize_position_ratios(&mut pos);
    serde_json::to_string(&pos).map_err(js_err)
}

/// Full policy-gated workstation analysis (sweep + multi-expiry + T+n + 11 Greeks + POP/VaR + margin + venue + What-If + geometry).
#[wasm_bindgen]
pub fn analyze_strategy_json(
    position_json: &str,
    comparison_json: Option<String>,
    viewport_json: Option<String>,
    policy_json: Option<String>,
) -> Result<String, JsValue> {
    let pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    let comp: Option<StrategyPosition> = match comparison_json {
        Some(s) if !s.trim().is_empty() && s.trim() != "null" => {
            Some(serde_json::from_str(&s).map_err(js_err)?)
        }
        _ => None,
    };
    let vp: ViewportRect = match viewport_json {
        Some(s) if !s.trim().is_empty() && s.trim() != "null" => {
            serde_json::from_str(&s).map_err(js_err)?
        }
        _ => ViewportRect::default(),
    };
    let policy = parse_policy(policy_json)?;
    let report = analyze_strategy(&pos, comp.as_ref(), vp, &policy).map_err(js_err)?;
    serde_json::to_string(&report).map_err(js_err)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScenarioReq {
    position: StrategyPosition,
    axis_mode: MatrixAxisMode,
    spot_levels: Vec<f64>,
    column_values: Vec<f64>,
    margin_ref: f64,
}

/// Spot x Horizon/Vol scenario matrix JSON.
#[wasm_bindgen]
pub fn evaluate_scenario_matrix_json(request_json: &str) -> Result<String, JsValue> {
    let req: ScenarioReq = serde_json::from_str(request_json).map_err(js_err)?;
    let mat = compute_scenario_matrix(
        &req.position,
        req.axis_mode,
        &req.spot_levels,
        &req.column_values,
        req.margin_ref,
    );
    serde_json::to_string(&mat).map_err(js_err)
}

/// Imports `schemas/payoff-studio-interop.v1.json` from `options-greeks-engine` into `StrategyPosition` JSON.
#[wasm_bindgen]
pub fn import_greeks_interop_json(interop_json: &str) -> Result<String, JsValue> {
    let payload: InteropPayloadV1 = serde_json::from_str(interop_json).map_err(js_err)?;
    let pos = import_interop_v1(&payload).map_err(js_err)?;
    serde_json::to_string(&pos).map_err(js_err)
}

/// Exports `StrategyPosition` JSON into `schemas/payoff-studio-interop.v1.json` for `options-greeks-engine`.
#[wasm_bindgen]
pub fn export_greeks_interop_json(position_json: &str, timestamp_utc: &str) -> Result<String, JsValue> {
    let pos: StrategyPosition = serde_json::from_str(position_json).map_err(js_err)?;
    let payload = export_interop_v1(&pos, timestamp_utc).map_err(js_err)?;
    serde_json::to_string(&payload).map_err(js_err)
}

fn perf_now_ms() -> f64 {
    if let Ok(perf) = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("performance")) {
        if perf.is_object() {
            if let Ok(now_fn) = js_sys::Reflect::get(&perf, &JsValue::from_str("now")) {
                if let Some(f) = now_fn.dyn_ref::<js_sys::Function>() {
                    if let Ok(val) = f.call0(&perf) {
                        if let Some(ms) = val.as_f64() {
                            return ms;
                        }
                    }
                }
            }
        }
    }
    js_sys::Date::now()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WasmBenchRow {
    legs: usize,
    iterations: usize,
    total_ms: f64,
    ns_per_sweep: f64,
    p50_ns: f64,
    mean_ns: f64,
}

/// Runs live in-browser WASM microbenchmark across 2, 4, 16, 100, and 1,000 legs.
#[wasm_bindgen]
pub fn run_wasm_microbenchmark(iterations_per_tier: usize) -> Result<String, JsValue> {
    let chain = demo_market_chain("SPY");
    let base_iters = iterations_per_tier.clamp(20, 10_000);
    let chunks = 15usize;
    let mut rows = Vec::with_capacity(5);
    let mut scratch = PayoffScratch::with_capacity(1024);

    for leg_target in [2usize, 4, 16, 100, 1000] {
        let mut pos = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).map_err(js_err)?;
        while pos.option_legs.len() < leg_target {
            let extra = pos.option_legs[pos.option_legs.len() % 4].clone();
            pos.option_legs.push(extra);
        }
        pos.option_legs.truncate(leg_target);
        let mut compact = Vec::with_capacity(leg_target);
        prepare_compact_legs(&pos, &mut compact);

        let per_chunk = match leg_target {
            2 | 4 => base_iters.max(2_000),
            16 => base_iters.max(1_000),
            100 => base_iters.max(200),
            _ => base_iters.min(200).max(50),
        };

        // Warmup
        let mut sink = 0.0_f64;
        for _ in 0..per_chunk.min(200) {
            let sum = evaluate_compact_with_scratch(&compact, 0.0, pos.domain_mode, &mut scratch);
            sink += sum.right_slope;
        }

        let mut samples = Vec::with_capacity(chunks);
        let mut total_ms = 0.0_f64;
        for _ in 0..chunks {
            let t0 = perf_now_ms();
            for _ in 0..per_chunk {
                let sum = evaluate_compact_with_scratch(&compact, 0.0, pos.domain_mode, &mut scratch);
                sink += sum.right_slope;
            }
            let elapsed_ms = (perf_now_ms() - t0).max(0.0001);
            total_ms += elapsed_ms;
            samples.push((elapsed_ms * 1_000_000.0) / (per_chunk as f64));
        }
        let _ = std::hint::black_box(sink);
        samples.sort_by(|a, b| a.total_cmp(b));
        let p50_ns = samples[samples.len() / 2];
        let mean_ns = (total_ms * 1_000_000.0) / ((per_chunk * chunks) as f64);

        rows.push(WasmBenchRow {
            legs: leg_target,
            iterations: per_chunk * chunks,
            total_ms,
            ns_per_sweep: mean_ns,
            p50_ns,
            mean_ns,
        });
    }

    serde_json::to_string(&rows).map_err(js_err)
}
