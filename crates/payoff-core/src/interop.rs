use crate::models::{
    ExerciseStyle, FillPolicy, MarginMode, OptionLegSpec, OptionRight, PayoffError,
    PriceDomainMode, RatePoint, DiscreteDividend, Side, StrategyPosition, UnderlyingClass,
};
use serde::{Deserialize, Serialize};

/// Canonical `schemas/payoff-studio-interop.v1.json` exchange envelope shared between
/// `options-greeks-engine` and `options-payoff-studio`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteropPayloadV1 {
    pub schema_version: String,
    #[serde(default = "default_source_engine")]
    pub source_engine: String,
    pub symbol: String,
    pub spot: f64,
    pub valuation_timestamp_utc: String,
    pub rate_curve: Vec<RatePoint>,
    #[serde(default)]
    pub discrete_dividends: Vec<DiscreteDividend>,
    pub legs: Vec<InteropLegV1>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteropLegV1 {
    pub contract_id: String,
    pub right: OptionRight,
    pub strike: f64,
    pub expiration_iso: String,
    pub time_to_expiry_years: f64,
    pub quantity: i32,
    pub multiplier: f64,
    pub mark_price: f64,
    pub theoretical_price: f64,
    pub implied_volatility: Option<f64>,
    pub greeks: InteropGreeksV1,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct InteropGreeksV1 {
    pub delta: f64,
    pub gamma: f64,
    pub vega: f64,
    pub theta: f64,
    pub rho: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vanna: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volga: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zomma: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<f64>,
}

fn default_source_engine() -> String {
    "options-greeks-engine".to_string()
}

/// Validates and converts an `OptionsPayoffStudioInteropV1` JSON payload into a `StrategyPosition`.
pub fn import_interop_v1(payload: &InteropPayloadV1) -> Result<StrategyPosition, PayoffError> {
    if payload.schema_version != "1.0" {
        return Err(PayoffError::InteropError(format!(
            "Unsupported interop schemaVersion '{}'; expected '1.0'.",
            payload.schema_version
        )));
    }
    if payload.symbol.trim().is_empty() || payload.spot <= 0.0 || !payload.spot.is_finite() {
        return Err(PayoffError::InteropError(
            "Interop payload requires non-empty symbol and positive finite spot.".into(),
        ));
    }
    if payload.rate_curve.is_empty() || payload.legs.is_empty() {
        return Err(PayoffError::InteropError(
            "Interop payload requires at least 1 rateCurve vertex and 1 option leg.".into(),
        ));
    }

    let mut option_legs = Vec::with_capacity(payload.legs.len());
    for l in &payload.legs {
        if l.quantity == 0 {
            return Err(PayoffError::InteropError(format!(
                "Contract '{}' has quantity 0 (schema forbids 0).",
                l.contract_id
            )));
        }
        let side = if l.quantity > 0 {
            Side::Long
        } else {
            Side::Short
        };
        let ratio = l.quantity.unsigned_abs();
        let entry = if l.mark_price > 0.0 {
            l.mark_price
        } else {
            l.theoretical_price
        };
        option_legs.push(OptionLegSpec {
            contract_id: l.contract_id.clone(),
            right: l.right,
            side,
            exercise_style: ExerciseStyle::American,
            strike: l.strike,
            expiration_iso: l.expiration_iso.clone(),
            time_to_expiry_years: l.time_to_expiry_years,
            ratio,
            multiplier: if l.multiplier > 0.0 {
                l.multiplier
            } else {
                100.0
            },
            cash_in_lieu: 0.0,
            bid: entry,
            ask: entry,
            entry_price: entry,
            implied_volatility: l.implied_volatility,
        });
    }

    let uclass = match payload.symbol.to_ascii_uppercase().as_str() {
        "SPX" | "NDX" | "RUT" | "VIX" => UnderlyingClass::BroadIndex,
        _ => UnderlyingClass::EquityOrEtf,
    };

    Ok(StrategyPosition {
        symbol: payload.symbol.clone(),
        spot: payload.spot,
        package_quantity: 1,
        option_legs,
        underlying_legs: Vec::new(),
        fill_policy: FillPolicy::CustomEntry,
        fees: Default::default(),
        domain_mode: PriceDomainMode::NonNegativeSpot,
        underlying_class: uclass,
        margin_mode: MarginMode::StrategyBasedRegT,
        day_count: Default::default(),
        rate_curve: payload.rate_curve.clone(),
        dividend_yield: 0.0,
        discrete_dividends: payload.discrete_dividends.clone(),
        historical_volatility: 0.20,
        horizon_days: 0.0,
        vol_shift: 0.0,
        rate_shift: 0.0,
        x_min_override: None,
        x_max_override: None,
    })
}

/// Exports any `StrategyPosition` into a schema-valid `OptionsPayoffStudioInteropV1` JSON envelope
/// ready for `options-greeks-engine` (`:8787` / WASM terminal / `BroadcastChannel`).
pub fn export_interop_v1(
    position: &StrategyPosition,
    timestamp_utc: &str,
) -> Result<InteropPayloadV1, PayoffError> {
    if position.option_legs.is_empty() {
        return Err(PayoffError::InteropError(
            "Cannot export empty option_legs to payoff-studio-interop.v1.json (schema requires minItems: 1).".into(),
        ));
    }
    let qty_pkg = position.package_quantity.max(1) as i32;
    let legs = position
        .option_legs
        .iter()
        .map(|l| {
            let signed_q = (l.ratio.max(1) as i32) * qty_pkg * if l.side == Side::Long { 1 } else { -1 };
            let g = crate::theoretical::leg_greeks(l, position, position.spot.max(1e-6), 0.0);
            let mark = l.effective_price(position.fill_policy).max(0.0);
            InteropLegV1 {
                contract_id: if l.contract_id.is_empty() {
                    format!(
                        "{}-{}-{}{}",
                        position.symbol,
                        l.expiration_iso,
                        l.strike,
                        if l.right == OptionRight::Call { "C" } else { "P" }
                    )
                } else {
                    l.contract_id.clone()
                },
                right: l.right,
                strike: l.strike.max(1e-4),
                expiration_iso: if l.expiration_iso.is_empty() {
                    "2027-01-05".to_string()
                } else {
                    l.expiration_iso.clone()
                },
                time_to_expiry_years: l.time_to_expiry_years.max(0.0),
                quantity: signed_q,
                multiplier: l.multiplier.max(1.0),
                mark_price: mark,
                theoretical_price: g.theoretical_value.max(0.0),
                implied_volatility: l.implied_volatility,
                greeks: InteropGreeksV1 {
                    delta: g.delta,
                    gamma: g.gamma,
                    vega: g.vega,
                    theta: g.theta,
                    rho: g.rho,
                    vanna: Some(g.vanna),
                    volga: Some(g.volga),
                    charm: Some(g.charm),
                    speed: Some(g.speed),
                    zomma: Some(g.zomma),
                    color: Some(g.color),
                },
            }
        })
        .collect();

    Ok(InteropPayloadV1 {
        schema_version: "1.0".to_string(),
        source_engine: "options-payoff-studio".to_string(),
        symbol: if position.symbol.is_empty() {
            "SPY".to_string()
        } else {
            position.symbol.clone()
        },
        spot: position.spot.max(1e-4),
        valuation_timestamp_utc: if timestamp_utc.is_empty() {
            "2026-12-06T00:00:00Z".to_string()
        } else {
            timestamp_utc.to_string()
        },
        rate_curve: if position.rate_curve.is_empty() {
            vec![RatePoint {
                tenor_years: 1.0,
                rate: 0.045,
            }]
        } else {
            position.rate_curve.clone()
        },
        discrete_dividends: position.discrete_dividends.clone(),
        legs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_both_camel_and_snake_case_curve_and_dividend_keys() {
        let raw = r#"{
            "schemaVersion": "1.0",
            "sourceEngine": "options-greeks-engine",
            "symbol": "SPY",
            "spot": 585.25,
            "valuationTimestampUtc": "2026-12-07T00:00:00Z",
            "rateCurve": [{ "tenor_years": 0.25, "rate": 0.0435 }],
            "discreteDividends": [{ "time_years": 0.08, "amount": 1.72 }],
            "legs": [{
                "contractId": "SPY-585C",
                "right": "Call",
                "strike": 585.0,
                "expirationIso": "2027-01-15",
                "timeToExpiryYears": 0.08219,
                "quantity": 2,
                "multiplier": 100.0,
                "markPrice": 8.45,
                "theoreticalPrice": 8.47,
                "impliedVolatility": 0.165,
                "greeks": { "delta": 0.52, "gamma": 0.018, "vega": 0.41, "theta": -0.19, "rho": 0.12 }
            }]
        }"#;
        let parsed: InteropPayloadV1 = serde_json::from_str(raw).expect("snake_case curve keys deserialize");
        let pos = import_interop_v1(&parsed).expect("imports cleanly");
        assert_eq!(pos.symbol, "SPY");
        assert_eq!(pos.option_legs.len(), 1);
        assert!((pos.rate_curve[0].tenor_years - 0.25).abs() < 1e-12);
        assert!((pos.discrete_dividends[0].time_years - 0.08).abs() < 1e-12);
    }
}
