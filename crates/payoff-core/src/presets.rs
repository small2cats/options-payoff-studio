use crate::models::{
    DiscreteDividend, ExerciseStyle, FillPolicy, MarginMode, OptionLegSpec, OptionRight, PayoffError,
    PriceDomainMode, RatePoint, Side, StrategyPosition, UnderlyingClass, UnderlyingKind,
    UnderlyingLegSpec,
};
use crate::theoretical::option_theoretical_price;
use serde::{Deserialize, Serialize};

/// All 35+ strategy presets supported by the chain-ladder atomic `PresetComposer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StrategyPreset {
    LongCall,
    ShortCall,
    LongPut,
    ShortPut,
    BullCallSpread,
    BearPutSpread,
    BullPutCreditSpread,
    BearCallCreditSpread,
    Straddle,
    Strangle,
    Guts,
    Strip,
    Strap,
    CallButterfly,
    BrokenWingButterfly,
    Condor,
    IronButterfly,
    IronCondor,
    JadeLizard,
    Seagull,
    CallRatioBackspread,
    PutRatioBackspread,
    ChristmasTree,
    CoveredCall,
    MarriedPut,
    Collar,
    SyntheticLong,
    Conversion,
    BoxSpread,
    CalendarSpread,
    DiagonalSpread,
    DoubleDiagonal,
    JellyRoll,
    Cboe16LegCobStrip,
    Floor99LegVolStrip,
}

impl StrategyPreset {
    /// Parses preset names flexibly (`PascalCase`, `camelCase`, `snake_case`, or `kebab-case`).
    pub fn from_str_loose(s: &str) -> Option<Self> {
        let norm: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match norm.as_str() {
            "longcall" => Some(Self::LongCall),
            "shortcall" => Some(Self::ShortCall),
            "longput" => Some(Self::LongPut),
            "shortput" => Some(Self::ShortPut),
            "bullcallspread" => Some(Self::BullCallSpread),
            "bearputspread" => Some(Self::BearPutSpread),
            "bullputcreditspread" => Some(Self::BullPutCreditSpread),
            "bearcallcreditspread" => Some(Self::BearCallCreditSpread),
            "straddle" => Some(Self::Straddle),
            "strangle" => Some(Self::Strangle),
            "guts" => Some(Self::Guts),
            "strip" => Some(Self::Strip),
            "strap" => Some(Self::Strap),
            "callbutterfly" | "butterfly" => Some(Self::CallButterfly),
            "brokenwingbutterfly" => Some(Self::BrokenWingButterfly),
            "condor" => Some(Self::Condor),
            "ironbutterfly" => Some(Self::IronButterfly),
            "ironcondor" => Some(Self::IronCondor),
            "jadelizard" => Some(Self::JadeLizard),
            "seagull" => Some(Self::Seagull),
            "callratiobackspread" => Some(Self::CallRatioBackspread),
            "putratiobackspread" => Some(Self::PutRatioBackspread),
            "christmastree" => Some(Self::ChristmasTree),
            "coveredcall" => Some(Self::CoveredCall),
            "marriedput" | "protectiveput" => Some(Self::MarriedPut),
            "collar" => Some(Self::Collar),
            "syntheticlong" => Some(Self::SyntheticLong),
            "conversion" => Some(Self::Conversion),
            "boxspread" => Some(Self::BoxSpread),
            "calendarspread" | "calendar" => Some(Self::CalendarSpread),
            "diagonalspread" | "diagonal" => Some(Self::DiagonalSpread),
            "doublediagonal" => Some(Self::DoubleDiagonal),
            "jellyroll" => Some(Self::JellyRoll),
            "cboe16legcobstrip" => Some(Self::Cboe16LegCobStrip),
            "floor99legvolstrip" => Some(Self::Floor99LegVolStrip),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainRow {
    pub strike: f64,
    pub call_bid: f64,
    pub call_ask: f64,
    pub call_iv: f64,
    pub put_bid: f64,
    pub put_ask: f64,
    pub put_iv: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainExpirySlice {
    pub label: String,
    pub expiration_iso: String,
    pub time_to_expiry_years: f64,
    pub rows: Vec<ChainRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketChainSnapshot {
    pub symbol: String,
    pub spot: f64,
    pub multiplier: f64,
    pub exercise_style: ExerciseStyle,
    pub underlying_class: UnderlyingClass,
    pub domain_mode: PriceDomainMode,
    pub is_future_underlying: bool,
    pub dividend_yield: f64,
    pub rate_curve: Vec<RatePoint>,
    pub discrete_dividends: Vec<DiscreteDividend>,
    pub historical_volatility: f64,
    pub expiries: Vec<ChainExpirySlice>,
}

/// Generates realistic, arbitrage-consistent option chains (`SPY`, `SPX`, `NVDA`, `QQQ`, `ES_FUT`, `CL_FUT`)
/// using BSM/BS2002 pricing and volatility smile skew so preset compositions stay arbitrage-free.
pub fn demo_market_chain(symbol: &str) -> MarketChainSnapshot {
    let key = symbol.to_ascii_uppercase();
    let (
        sym,
        spot,
        mult,
        style,
        uclass,
        domain,
        is_fut,
        q,
        r,
        hv,
        step,
        half_count,
        divs,
    ): (
        &str,
        f64,
        f64,
        ExerciseStyle,
        UnderlyingClass,
        PriceDomainMode,
        bool,
        f64,
        f64,
        f64,
        f64,
        usize,
        Vec<DiscreteDividend>,
    ) = match key.as_str() {
        "SPX" => (
            "SPX",
            5920.0,
            100.0,
            ExerciseStyle::European,
            UnderlyingClass::BroadIndex,
            PriceDomainMode::NonNegativeSpot,
            false,
            0.013,
            0.0445,
            0.148,
            25.0,
            32,
            vec![],
        ),
        "NVDA" => (
            "NVDA",
            142.0,
            100.0,
            ExerciseStyle::American,
            UnderlyingClass::EquityOrEtf,
            PriceDomainMode::NonNegativeSpot,
            false,
            0.003,
            0.045,
            0.46,
            2.5,
            32,
            vec![DiscreteDividend {
                time_years: 21.0 / 365.0,
                amount: 0.10,
            }],
        ),
        "QQQ" => (
            "QQQ",
            512.0,
            100.0,
            ExerciseStyle::American,
            UnderlyingClass::EquityOrEtf,
            PriceDomainMode::NonNegativeSpot,
            false,
            0.006,
            0.045,
            0.21,
            2.5,
            32,
            vec![DiscreteDividend {
                time_years: 18.0 / 365.0,
                amount: 0.68,
            }],
        ),
        "ES_FUT" | "ES" => (
            "ES_FUT",
            5955.0,
            50.0,
            ExerciseStyle::American,
            UnderlyingClass::Futures,
            PriceDomainMode::NonNegativeSpot,
            true,
            0.0,
            0.045,
            0.152,
            25.0,
            32,
            vec![],
        ),
        "CL_FUT" | "CL" => (
            "CL_FUT",
            69.5,
            1000.0,
            ExerciseStyle::American,
            UnderlyingClass::Futures,
            PriceDomainMode::UnboundedSigned,
            true,
            0.0,
            0.045,
            0.34,
            1.0,
            52,
            vec![],
        ),
        _ => (
            "SPY",
            585.0,
            100.0,
            ExerciseStyle::American,
            UnderlyingClass::EquityOrEtf,
            PriceDomainMode::NonNegativeSpot,
            false,
            0.0125,
            0.045,
            0.155,
            2.5,
            45,
            vec![DiscreteDividend {
                time_years: 14.0 / 365.0,
                amount: 1.75,
            }],
        ),
    };

    let rate_curve = vec![
        RatePoint {
            tenor_years: 30.0 / 365.0,
            rate: r - 0.001,
        },
        RatePoint {
            tenor_years: 90.0 / 365.0,
            rate: r,
        },
        RatePoint {
            tenor_years: 1.0,
            rate: r + 0.002,
        },
    ];

    let interp_rate = |tau: f64| -> f64 {
        if tau <= rate_curve[0].tenor_years {
            return rate_curve[0].rate;
        }
        for w in rate_curve.windows(2) {
            if tau <= w[1].tenor_years {
                let span = (w[1].tenor_years - w[0].tenor_years).max(1e-9);
                let frac = (tau - w[0].tenor_years) / span;
                return w[0].rate + frac * (w[1].rate - w[0].rate);
            }
        }
        rate_curve[rate_curve.len() - 1].rate
    };

    let polish_iv = |target_mid: f64, k: f64, tau: f64, r_tau: f64, right: OptionRight, init_iv: f64| -> f64 {
        let intrinsic = match right {
            OptionRight::Call => (spot - k).max(0.0),
            OptionRight::Put => (k - spot).max(0.0),
        };
        if target_mid <= intrinsic + 1e-4 {
            return init_iv;
        }
        let mut sig = init_iv;
        for _ in 0..8 {
            let p = option_theoretical_price(spot, k, tau, r_tau, q, sig, right, style, &divs, 0.0);
            let err = p - target_mid;
            if err.abs() < 1e-8 {
                break;
            }
            let dv = 1e-4;
            let p_hi = option_theoretical_price(spot, k, tau, r_tau, q, (sig + dv).min(1.80), right, style, &divs, 0.0);
            let p_lo = option_theoretical_price(spot, k, tau, r_tau, q, (sig - dv).max(0.06), right, style, &divs, 0.0);
            let vega = (p_hi - p_lo) / (((sig + dv).min(1.80) - (sig - dv).max(0.06)).max(1e-9));
            if vega < 1e-4 || !vega.is_finite() {
                break;
            }
            let step = (err / vega).clamp(-0.08, 0.08);
            sig = (sig - step).clamp(0.06, 1.80);
        }
        sig
    };

    let dtes: [(&str, &str, f64); 3] = [
        ("Front (30D)", "2027-01-05", 30.0 / 365.0),
        ("Mid (60D)", "2027-02-04", 60.0 / 365.0),
        ("Back (90D)", "2027-03-06", 90.0 / 365.0),
    ];

    let atm_rounded = (spot / step).round() * step;
    let expiries = dtes
        .iter()
        .map(|&(label, iso, tau)| {
            let r_tau = interp_rate(tau);
            let mut rows = Vec::new();
            for offset in -(half_count as isize)..=(half_count as isize) {
                let k = atm_rounded + (offset as f64) * step;
                if domain == PriceDomainMode::NonNegativeSpot && k <= step * 0.5 {
                    continue;
                }
                let moneyness = ((k - spot) / spot.abs().max(25.0)).clamp(-0.6, 0.6);
                // Realistic asymmetric equity skew + convexity smile
                let iv = (hv * (1.0 - 0.55 * moneyness + 0.65 * moneyness * moneyness)
                    * (1.0 + 0.03 * (tau * 12.0 - 1.0).max(0.0)))
                    .clamp(0.06, 1.80);

                let call_raw = option_theoretical_price(
                    spot,
                    k,
                    tau,
                    r_tau,
                    q,
                    iv,
                    OptionRight::Call,
                    style,
                    &divs,
                    0.0,
                );
                let put_raw = option_theoretical_price(
                    spot,
                    k,
                    tau,
                    r_tau,
                    q,
                    iv,
                    OptionRight::Put,
                    style,
                    &divs,
                    0.0,
                );

                let tick: f64 = if spot > 1000.0 {
                    0.20
                } else if spot > 200.0 {
                    0.05
                } else {
                    0.02
                };
                let call_mid = round_cent(call_raw).max(0.02);
                let put_mid = round_cent(put_raw).max(0.02);
                let c_half = round_cent(((tick * 2.0).max(call_mid * 0.015).min(tick * 8.0)) * 0.5).max(0.01);
                let p_half = round_cent(((tick * 2.0).max(put_mid * 0.015).min(tick * 8.0)) * 0.5).max(0.01);

                let call_bid = round_cent((call_mid - c_half).max(0.01));
                let call_ask = round_cent(2.0 * call_mid - call_bid);
                let put_bid = round_cent((put_mid - p_half).max(0.01));
                let put_ask = round_cent(2.0 * put_mid - put_bid);

                let call_iv = polish_iv(0.5 * (call_bid + call_ask), k, tau, r_tau, OptionRight::Call, iv);
                let put_iv = polish_iv(0.5 * (put_bid + put_ask), k, tau, r_tau, OptionRight::Put, iv);

                rows.push(ChainRow {
                    strike: (k * 100.0).round() / 100.0,
                    call_bid,
                    call_ask,
                    call_iv,
                    put_bid,
                    put_ask,
                    put_iv,
                });
            }
            ChainExpirySlice {
                label: label.to_string(),
                expiration_iso: iso.to_string(),
                time_to_expiry_years: tau,
                rows,
            }
        })
        .collect();

    MarketChainSnapshot {
        symbol: sym.to_string(),
        spot,
        multiplier: mult,
        exercise_style: style,
        underlying_class: uclass,
        domain_mode: domain,
        is_future_underlying: is_fut,
        dividend_yield: q,
        rate_curve,
        discrete_dividends: divs,
        historical_volatility: hv,
        expiries,
    }
}

#[inline]
fn round_cent(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn find_anchor_index(rows: &[ChainRow], target_strike: f64) -> usize {
    rows.iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            (a.strike - target_strike)
                .abs()
                .total_cmp(&(b.strike - target_strike).abs())
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn make_leg(
    chain: &MarketChainSnapshot,
    slice: &ChainExpirySlice,
    idx: isize,
    right: OptionRight,
    side: Side,
    ratio: u32,
) -> Result<OptionLegSpec, PayoffError> {
    if idx < 0 || (idx as usize) >= slice.rows.len() {
        return Err(PayoffError::CompositionFailed(format!(
            "Chain ladder exhausted at index {idx} (available 0..{})",
            slice.rows.len()
        )));
    }
    let row = &slice.rows[idx as usize];
    let (bid, ask, iv) = match right {
        OptionRight::Call => (row.call_bid, row.call_ask, row.call_iv),
        OptionRight::Put => (row.put_bid, row.put_ask, row.put_iv),
    };
    let entry_price = 0.5 * (bid + ask);
    let r_code = match right {
        OptionRight::Call => "C",
        OptionRight::Put => "P",
    };
    Ok(OptionLegSpec {
        contract_id: format!(
            "{}-{}-{}{}",
            chain.symbol,
            slice.expiration_iso,
            row.strike,
            r_code
        ),
        right,
        side,
        exercise_style: chain.exercise_style,
        strike: row.strike,
        expiration_iso: slice.expiration_iso.clone(),
        time_to_expiry_years: slice.time_to_expiry_years,
        ratio,
        multiplier: chain.multiplier,
        cash_in_lieu: 0.0,
        bid,
        ask,
        entry_price,
        implied_volatility: Some(iv),
    })
}

/// Atomic chain-ladder strategy composer: steps strictly by ladder row indices (`anchor_idx +- offset`),
/// rolling back cleanly if any strike/expiry offset falls off the chain.
pub fn compose_preset(
    chain: &MarketChainSnapshot,
    preset: StrategyPreset,
    anchor_strike: Option<f64>,
    front_expiry_idx: usize,
) -> Result<StrategyPosition, PayoffError> {
    let front = chain
        .expiries
        .get(front_expiry_idx)
        .ok_or_else(|| PayoffError::CompositionFailed("Requested front expiry missing".into()))?;
    if front.rows.is_empty() {
        return Err(PayoffError::CompositionFailed("Chain slice has zero rows".into()));
    }
    let target = anchor_strike.unwrap_or(chain.spot);
    let a = find_anchor_index(&front.rows, target) as isize;
    let width = if front.rows.len() > 40 { 2isize } else { 1isize };

    let mut opt_legs: Vec<OptionLegSpec> = Vec::new();
    let mut und_legs: Vec<UnderlyingLegSpec> = Vec::new();

    let push_und = |side: Side, units: f64, unds: &mut Vec<UnderlyingLegSpec>| {
        unds.push(UnderlyingLegSpec {
            symbol: chain.symbol.clone(),
            kind: if chain.is_future_underlying {
                UnderlyingKind::Future
            } else {
                UnderlyingKind::Equity
            },
            side,
            units,
            multiplier: if chain.is_future_underlying {
                chain.multiplier
            } else {
                1.0
            },
            entry_price: chain.spot,
            bid: Some(chain.spot),
            ask: Some(chain.spot),
        });
    };

    let back_slice = || {
        chain
            .expiries
            .get(front_expiry_idx + 1)
            .ok_or_else(|| PayoffError::CompositionFailed("No later back expiration available".into()))
    };

    match preset {
        StrategyPreset::LongCall => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::ShortCall => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 1)?);
        }
        StrategyPreset::LongPut => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Long, 1)?);
        }
        StrategyPreset::ShortPut => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Short, 1)?);
        }
        StrategyPreset::BullCallSpread => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
        }
        StrategyPreset::BearPutSpread => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Short, 1)?);
        }
        StrategyPreset::BullPutCreditSpread => {
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Short, 1)?);
        }
        StrategyPreset::BearCallCreditSpread => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::Straddle => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::Strangle => {
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::Guts => {
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Put, Side::Long, 1)?);
        }
        StrategyPreset::Strip => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Long, 2)?);
        }
        StrategyPreset::Strap => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 2)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Long, 1)?);
        }
        StrategyPreset::CallButterfly => {
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 2)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::BrokenWingButterfly => {
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Short, 2)?);
            opt_legs.push(make_leg(chain, front, a + 2 * width, OptionRight::Put, Side::Long, 1)?);
        }
        StrategyPreset::Condor => {
            opt_legs.push(make_leg(chain, front, a - 2 * width, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + 2 * width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::IronButterfly => {
            opt_legs.push(make_leg(chain, front, a - 2 * width, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + 2 * width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::IronCondor => {
            opt_legs.push(make_leg(chain, front, a - 3 * width, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + 3 * width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::JadeLizard => {
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + 2 * width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::Seagull => {
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a + 2 * width, OptionRight::Call, Side::Short, 1)?);
        }
        StrategyPreset::CallRatioBackspread => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Long, 2)?);
        }
        StrategyPreset::PutRatioBackspread => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Long, 2)?);
        }
        StrategyPreset::ChristmasTree => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + 2 * width, OptionRight::Call, Side::Short, 1)?);
        }
        StrategyPreset::CoveredCall => {
            push_und(Side::Long, if chain.is_future_underlying { 1.0 } else { chain.multiplier }, &mut und_legs);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
        }
        StrategyPreset::MarriedPut => {
            push_und(Side::Long, if chain.is_future_underlying { 1.0 } else { chain.multiplier }, &mut und_legs);
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Long, 1)?);
        }
        StrategyPreset::Collar => {
            push_und(Side::Long, if chain.is_future_underlying { 1.0 } else { chain.multiplier }, &mut und_legs);
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
        }
        StrategyPreset::SyntheticLong => {
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Short, 1)?);
        }
        StrategyPreset::Conversion => {
            push_und(Side::Long, if chain.is_future_underlying { 1.0 } else { chain.multiplier }, &mut und_legs);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 1)?);
        }
        StrategyPreset::BoxSpread => {
            let box_w = width * 5;
            let k_lo = a - box_w;
            let k_hi = a + box_w;
            opt_legs.push(make_leg(chain, front, k_lo, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, front, k_lo, OptionRight::Put, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, k_hi, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, k_hi, OptionRight::Put, Side::Long, 1)?);
        }
        StrategyPreset::CalendarSpread => {
            let back = back_slice()?;
            let a_back = find_anchor_index(&back.rows, front.rows[a as usize].strike) as isize;
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, back, a_back, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::DiagonalSpread => {
            let back = back_slice()?;
            let a_back = find_anchor_index(&back.rows, front.rows[a as usize].strike) as isize;
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, back, a_back - width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::DoubleDiagonal => {
            let back = back_slice()?;
            let a_back = find_anchor_index(&back.rows, front.rows[a as usize].strike) as isize;
            opt_legs.push(make_leg(chain, front, a - width, OptionRight::Put, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a + width, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, back, a_back - 2 * width, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, back, a_back + 2 * width, OptionRight::Call, Side::Long, 1)?);
        }
        StrategyPreset::JellyRoll => {
            let back = back_slice()?;
            let a_back = find_anchor_index(&back.rows, front.rows[a as usize].strike) as isize;
            opt_legs.push(make_leg(chain, front, a, OptionRight::Call, Side::Short, 1)?);
            opt_legs.push(make_leg(chain, front, a, OptionRight::Put, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, back, a_back, OptionRight::Call, Side::Long, 1)?);
            opt_legs.push(make_leg(chain, back, a_back, OptionRight::Put, Side::Short, 1)?);
        }
        StrategyPreset::Cboe16LegCobStrip => {
            // 15 option legs across wing condors/butterflies + 1 underlying delta tie = 16 legs (max Cboe COB)
            for off in -7..=7isize {
                let idx = (a + off).clamp(0, (front.rows.len() as isize) - 1);
                let right = if off < 0 { OptionRight::Put } else { OptionRight::Call };
                let side = if off.abs() % 2 == 1 { Side::Short } else { Side::Long };
                let ratio = if off == 0 { 2 } else { 1 };
                opt_legs.push(make_leg(chain, front, idx, right, side, ratio)?);
            }
            push_und(Side::Long, if chain.is_future_underlying { 1.0 } else { 100.0 }, &mut und_legs);
        }
        StrategyPreset::Floor99LegVolStrip => {
            // 99 option legs across all 3 expiries (33 strikes x 3 slices) + 1 stock tie = 100 legs (Cboe Floor PAR max)
            let mut count = 0usize;
            'outer: for slice in &chain.expiries {
                let mid = (slice.rows.len() / 2) as isize;
                for offset in -16..=16isize {
                    let idx = (mid + offset).clamp(0, (slice.rows.len() as isize) - 1);
                    let right = if offset < 0 { OptionRight::Put } else { OptionRight::Call };
                    let side = if (offset + count as isize).rem_euclid(3) == 0 {
                        Side::Short
                    } else {
                        Side::Long
                    };
                    opt_legs.push(make_leg(chain, slice, idx, right, side, 1)?);
                    count += 1;
                    if count == 99 {
                        break 'outer;
                    }
                }
            }
            // Top up to 99 option legs if chain slice had fewer rows
            let mut extra_idx = 0isize;
            while opt_legs.len() < 99 {
                let idx = extra_idx.rem_euclid(front.rows.len() as isize);
                let right = if extra_idx % 2 == 0 { OptionRight::Call } else { OptionRight::Put };
                let side = if extra_idx % 3 == 0 { Side::Short } else { Side::Long };
                opt_legs.push(make_leg(chain, front, idx, right, side, 1)?);
                extra_idx += 1;
            }
            push_und(Side::Long, if chain.is_future_underlying { 1.0 } else { 100.0 }, &mut und_legs);
        }
    }

    Ok(StrategyPosition {
        symbol: chain.symbol.clone(),
        spot: chain.spot,
        package_quantity: 1,
        option_legs: opt_legs,
        underlying_legs: und_legs,
        fill_policy: FillPolicy::Mid,
        fees: Default::default(),
        domain_mode: chain.domain_mode,
        underlying_class: chain.underlying_class,
        margin_mode: MarginMode::StrategyBasedRegT,
        day_count: Default::default(),
        rate_curve: chain.rate_curve.clone(),
        dividend_yield: chain.dividend_yield,
        discrete_dividends: chain.discrete_dividends.clone(),
        historical_volatility: chain.historical_volatility,
        horizon_days: 0.0,
        vol_shift: 0.0,
        rate_shift: 0.0,
        x_min_override: None,
        x_max_override: None,
    })
}
