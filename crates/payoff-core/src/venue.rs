use crate::models::{OptionRight, Side, StrategyPosition, UnderlyingKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VenueStatus {
    EligibleElectronic,
    FloorExecutionRequired,
    IneligibleExceedsLimit,
    AssetClassMismatch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueEligibility {
    pub venue_code: String,
    pub venue_name: String,
    pub channel: String,
    pub max_legs: usize,
    pub max_equity_legs: usize,
    pub status: VenueStatus,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxFinancingMetrics {
    pub is_borrowing_short_box: bool,
    pub lower_strike: f64,
    pub upper_strike: f64,
    pub par_notional: f64,
    pub net_upfront_cash: f64,
    pub tenor_years: f64,
    pub implied_rate_cont: f64,
    pub benchmark_rate: f64,
    pub spread_bps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VenueRoutingReport {
    pub option_leg_count: usize,
    pub underlying_leg_count: usize,
    pub total_leg_count: usize,
    pub gcd_factor: u32,
    pub canonical_ratio_signature: String,
    pub non_conforming_legacy_ratio: bool,
    pub legacy_ratio_note: String,
    pub recommended_route: String,
    pub recognized_strategy: String,
    pub box_financing: Option<BoxFinancingMetrics>,
    pub venues: Vec<VenueEligibility>,
}

#[inline]
fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

/// Evaluates multi-leg exchange eligibility (Cboe, BOX, NYSE Pillar, Nasdaq ISE/PHLX, CME UDS),
/// GCD ratio reduction, strategy pattern classification, and Box Spread implied financing bps.
pub fn analyze_venue_routing(position: &StrategyPosition) -> VenueRoutingReport {
    let opt_count = position.option_legs.len();
    let und_count = position.underlying_legs.len();
    let total_legs = opt_count + und_count;

    // GCD across option ratios (+ integer equity lots if present)
    let mut g: u32 = 0;
    let mut min_r = u32::MAX;
    let mut max_r = 0u32;
    for leg in &position.option_legs {
        let r = leg.ratio.max(1);
        g = if g == 0 { r } else { gcd_u32(g, r) };
        min_r = min_r.min(r);
        max_r = max_r.max(r);
    }
    if g == 0 {
        g = 1;
    }

    let equity_legs_count = position
        .underlying_legs
        .iter()
        .filter(|u| u.kind == UnderlyingKind::Equity)
        .count();
    let futures_legs_count = position
        .underlying_legs
        .iter()
        .filter(|u| u.kind == UnderlyingKind::Future)
        .count();

    let canonical_ratio_signature = if position.option_legs.is_empty() {
        if und_count > 0 { "1x Underlying".to_string() } else { "Empty".to_string() }
    } else if opt_count <= 8 {
        position
            .option_legs
            .iter()
            .map(|l| (l.ratio.max(1) / g).to_string())
            .collect::<Vec<_>>()
            .join(":")
    } else {
        format!("{opt_count}-Leg (GCD={g})")
    };

    // Legacy 3:1 option ratio and 8:1 stock-to-option ratio checks
    let opt_ratio_exceeds_3_1 = opt_count > 1 && min_r > 0 && (max_r as f64 / min_r as f64) > 3.0;
    let total_eq_shares: f64 = position
        .underlying_legs
        .iter()
        .filter(|u| u.kind == UnderlyingKind::Equity)
        .map(|u| u.units.abs())
        .sum();
    let stock_ratio_exceeds_8_1 = opt_count > 0
        && total_eq_shares > 0.0
        && (total_eq_shares / (min_r.max(1) as f64 * 100.0)) > 8.0;
    let non_conforming_legacy_ratio = opt_ratio_exceeds_3_1 || stock_ratio_exceeds_8_1;

    let legacy_ratio_note = if non_conforming_legacy_ratio {
        "Exceeds legacy 3:1 option / 8:1 stock-option ratio — eligible electronically on Cboe post SR-CBOE-2021-046, check BOX/PHLX/ISE ratio caps.".to_string()
    } else {
        "Conforms to standard <= 3:1 option and <= 8:1 stock-option complex order ratios.".to_string()
    };

    let has_futures = futures_legs_count > 0
        || position.underlying_class == crate::models::UnderlyingClass::Futures;

    let mut venues = Vec::with_capacity(7);

    // 1. Cboe Electronic COB / COA (16 legs, max 1 stock leg)
    venues.push(eval_equity_venue(
        "CBOE_COB",
        "Cboe Options Electronic COB / COA",
        "Electronic COB",
        16,
        1,
        total_legs,
        equity_legs_count,
        has_futures,
        if total_legs > 16 {
            "Exceeds 16-leg Cboe electronic COB cap; must route to Cboe Floor PAR or FLEX."
        } else {
            "Eligible for Cboe Complex Order Book & $0.01 COA (SR-CBOE-2021-046)."
        },
    ));

    // 2. Cboe Floor Open Outcry (PAR) & FLEX (up to 100 legs, max 1 stock leg)
    venues.push(if has_futures {
        VenueEligibility {
            venue_code: "CBOE_FLOOR".into(),
            venue_name: "Cboe Floor Open Outcry (PAR) / FLEX".into(),
            channel: "Trading Floor / FLEX".into(),
            max_legs: 100,
            max_equity_legs: 1,
            status: VenueStatus::AssetClassMismatch,
            note: "Securities options venue; route futures spreads to CME Globex UDS.".into(),
        }
    } else if total_legs > 100 || equity_legs_count > 1 {
        VenueEligibility {
            venue_code: "CBOE_FLOOR".into(),
            venue_name: "Cboe Floor Open Outcry (PAR) / FLEX".into(),
            channel: "Trading Floor / FLEX".into(),
            max_legs: 100,
            max_equity_legs: 1,
            status: VenueStatus::IneligibleExceedsLimit,
            note: "Exceeds 100-leg (or 1 stock leg) Cboe PAR/FLEX ceiling; split into multiple tickets.".into(),
        }
    } else if total_legs > 16 {
        VenueEligibility {
            venue_code: "CBOE_FLOOR".into(),
            venue_name: "Cboe Floor Open Outcry (PAR) / FLEX".into(),
            channel: "Trading Floor / FLEX".into(),
            max_legs: 100,
            max_equity_legs: 1,
            status: VenueStatus::FloorExecutionRequired,
            note: "17-100 legs: requires direct PAR Floor Broker routing or FLEX Complex order.".into(),
        }
    } else {
        VenueEligibility {
            venue_code: "CBOE_FLOOR".into(),
            venue_name: "Cboe Floor Open Outcry (PAR) / FLEX".into(),
            channel: "Trading Floor / FLEX".into(),
            max_legs: 100,
            max_equity_legs: 1,
            status: VenueStatus::EligibleElectronic,
            note: "Eligible for PAR Floor cross or FLEX up to 100 legs (99 opt + 1 stock).".into(),
        }
    });

    // 3. BOX Electronic COB (12 legs, HSVF C7)
    venues.push(eval_equity_venue(
        "BOX_COB",
        "BOX Options Electronic COB / COPIP",
        "Electronic (HSVF C7)",
        12,
        1,
        total_legs,
        equity_legs_count,
        has_futures,
        if total_legs > 12 {
            "Exceeds 12-leg BOX electronic complex limit; use BOX Rule 7600 QOO Floor."
        } else {
            "Eligible for BOX COB/COPIP (supports leg ratios > 99)."
        },
    ));

    // 4. BOX Floor QOO (Rule 7600)
    venues.push(if has_futures {
        VenueEligibility {
            venue_code: "BOX_QOO".into(),
            venue_name: "BOX Floor Qualified Open Outcry (Rule 7600)".into(),
            channel: "Trading Floor QOO".into(),
            max_legs: 100,
            max_equity_legs: 1,
            status: VenueStatus::AssetClassMismatch,
            note: "Equity/Index options trading floor only.".into(),
        }
    } else if total_legs > 12 {
        VenueEligibility {
            venue_code: "BOX_QOO".into(),
            venue_name: "BOX Floor Qualified Open Outcry (Rule 7600)".into(),
            channel: "Trading Floor QOO".into(),
            max_legs: 100,
            max_equity_legs: 1,
            status: VenueStatus::FloorExecutionRequired,
            note: "Multi-leg QOO via BOX Floor Broker (zero complex min size; split-price priority at 100+ contracts).".into(),
        }
    } else {
        VenueEligibility {
            venue_code: "BOX_QOO".into(),
            venue_name: "BOX Floor Qualified Open Outcry (Rule 7600)".into(),
            channel: "Trading Floor QOO".into(),
            max_legs: 100,
            max_equity_legs: 1,
            status: VenueStatus::EligibleElectronic,
            note: "Eligible for BOX Floor Broker QOO cross (Rule 7600).".into(),
        }
    });

    // 5. NYSE Arca / Amex Pillar (16 legs)
    venues.push(eval_equity_venue(
        "NYSE_PILLAR",
        "NYSE Arca / Amex Pillar COB",
        "Electronic COB",
        16,
        1,
        total_legs,
        equity_legs_count,
        has_futures,
        if total_legs > 16 {
            "Exceeds 16-leg NYSE Pillar complex order limit."
        } else {
            "Eligible on NYSE Pillar electronic complex book."
        },
    ));

    // 6. Nasdaq ISE (10 legs) & Nasdaq PHLX (6 legs)
    venues.push(eval_equity_venue(
        "NASDAQ_ISE",
        "Nasdaq ISE Complex Book",
        "Electronic COB",
        10,
        1,
        total_legs,
        equity_legs_count,
        has_futures,
        if total_legs > 10 {
            "Exceeds 10-leg Nasdaq ISE COB cap."
        } else {
            "Eligible on Nasdaq ISE complex book."
        },
    ));
    venues.push(eval_equity_venue(
        "NASDAQ_PHLX",
        "Nasdaq PHLX COB / FBMS",
        "Electronic / Floor",
        6,
        1,
        total_legs,
        equity_legs_count,
        has_futures,
        if total_legs > 6 {
            "Exceeds 6-leg PHLX electronic COB cap; requires PHLX FBMS Floor routing."
        } else {
            "Eligible on Nasdaq PHLX electronic complex book."
        },
    ));

    // 7. CME Globex UDS (40 legs)
    venues.push(if !has_futures {
        VenueEligibility {
            venue_code: "CME_UDS".into(),
            venue_name: "CME Globex User Defined Spread (UDS)".into(),
            channel: "Futures Electronic".into(),
            max_legs: 40,
            max_equity_legs: 0,
            status: VenueStatus::AssetClassMismatch,
            note: "Reserved for Futures & Options-on-Futures contracts (up to 40 legs).".into(),
        }
    } else if total_legs > 40 {
        VenueEligibility {
            venue_code: "CME_UDS".into(),
            venue_name: "CME Globex User Defined Spread (UDS)".into(),
            channel: "Futures Electronic".into(),
            max_legs: 40,
            max_equity_legs: 0,
            status: VenueStatus::IneligibleExceedsLimit,
            note: "Exceeds 40-instrument CME Globex Recursive/Covered UDS limit.".into(),
        }
    } else {
        VenueEligibility {
            venue_code: "CME_UDS".into(),
            venue_name: "CME Globex User Defined Spread (UDS)".into(),
            channel: "Futures Electronic".into(),
            max_legs: 40,
            max_equity_legs: 0,
            status: VenueStatus::EligibleElectronic,
            note: "Eligible for CME Globex UDS / Covered UDS (up to 40 total outright instruments).".into(),
        }
    });

    let recommended_route = if total_legs == 0 {
        "No Active Legs".to_string()
    } else if has_futures {
        if total_legs <= 40 {
            "CME Globex UDS (Electronic <= 40 legs)".to_string()
        } else {
            "Split / Block OTC (> 40 Futures UDS legs)".to_string()
        }
    } else if total_legs <= 6 && equity_legs_count <= 1 {
        "All Equity Option COBs (Cboe / BOX / NYSE / ISE / PHLX)".to_string()
    } else if total_legs <= 12 && equity_legs_count <= 1 {
        "Electronic COB (Cboe / BOX / NYSE Pillar <= 12-16 legs)".to_string()
    } else if total_legs <= 16 && equity_legs_count <= 1 {
        "Cboe COB / NYSE Pillar Electronic (<= 16 legs)".to_string()
    } else if total_legs <= 100 && equity_legs_count <= 1 {
        "Floor Open Outcry Required (Cboe PAR / FLEX or BOX QOO <= 100 legs)".to_string()
    } else {
        "Split Ticket Required (> 100 legs or > 1 stock leg)".to_string()
    };

    let box_financing = detect_box_financing(position);
    let recognized_strategy = recognize_strategy_name(position, box_financing.is_some());

    VenueRoutingReport {
        option_leg_count: opt_count,
        underlying_leg_count: und_count,
        total_leg_count: total_legs,
        gcd_factor: g,
        canonical_ratio_signature,
        non_conforming_legacy_ratio,
        legacy_ratio_note,
        recommended_route,
        recognized_strategy,
        box_financing,
        venues,
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_equity_venue(
    code: &str,
    name: &str,
    channel: &str,
    max_legs: usize,
    max_eq: usize,
    total_legs: usize,
    eq_legs: usize,
    has_futures: bool,
    note: &str,
) -> VenueEligibility {
    let status = if has_futures {
        VenueStatus::AssetClassMismatch
    } else if total_legs > max_legs || eq_legs > max_eq {
        VenueStatus::IneligibleExceedsLimit
    } else {
        VenueStatus::EligibleElectronic
    };
    VenueEligibility {
        venue_code: code.to_string(),
        venue_name: name.to_string(),
        channel: channel.to_string(),
        max_legs,
        max_equity_legs: max_eq,
        status,
        note: if has_futures {
            "Options-on-equities/index venue; futures route to CME UDS.".to_string()
        } else {
            note.to_string()
        },
    }
}

/// Normalizes reducible integer ratios (e.g. `2:4:2 * Qty 1` -> `1:2:1 * Qty 2`).
pub fn normalize_position_ratios(position: &mut StrategyPosition) -> u32 {
    if position.option_legs.is_empty() {
        return 1;
    }
    let mut g = 0u32;
    for l in &position.option_legs {
        let r = l.ratio.max(1);
        g = if g == 0 { r } else { gcd_u32(g, r) };
    }
    if g > 1 {
        for l in &mut position.option_legs {
            l.ratio = (l.ratio.max(1)) / g;
        }
        position.package_quantity = position.package_quantity.saturating_mul(g);
    }
    g.max(1)
}

/// Detects 4-leg single-expiry Box Spread and extracts annualized implied financing rate & bps spread.
pub fn detect_box_financing(position: &StrategyPosition) -> Option<BoxFinancingMetrics> {
    if position.option_legs.len() != 4
        || !position.underlying_legs.is_empty()
        || position.distinct_expirations_count() > 1
    {
        return None;
    }
    let t = position.front_expiry_years();
    if t <= 1e-6 {
        return None;
    }

    let mut strikes: Vec<f64> = position
        .option_legs
        .iter()
        .map(|l| l.effective_strike())
        .collect();
    strikes.sort_by(|a, b| a.total_cmp(b));
    strikes.dedup_by(|a, b| (*a - *b).abs() <= 1e-6);
    if strikes.len() != 2 {
        return None;
    }
    let k1 = strikes[0];
    let k2 = strikes[1];
    let base_ratio = position.option_legs[0].ratio.max(1);
    let base_mult = position.option_legs[0].multiplier.max(1.0);
    if !position
        .option_legs
        .iter()
        .all(|l| l.ratio.max(1) == base_ratio && (l.multiplier - base_mult).abs() <= 1e-6)
    {
        return None;
    }

    let has = |k: f64, right: OptionRight, side: Side| {
        position.option_legs.iter().any(|l| {
            (l.effective_strike() - k).abs() <= 1e-6 && l.right == right && l.side == side
        })
    };

    let is_long_box = has(k1, OptionRight::Call, Side::Long)
        && has(k1, OptionRight::Put, Side::Short)
        && has(k2, OptionRight::Call, Side::Short)
        && has(k2, OptionRight::Put, Side::Long);
    let is_short_box = has(k1, OptionRight::Call, Side::Short)
        && has(k1, OptionRight::Put, Side::Long)
        && has(k2, OptionRight::Call, Side::Long)
        && has(k2, OptionRight::Put, Side::Short);

    if !is_long_box && !is_short_box {
        return None;
    }

    let scale = (base_ratio as f64) * (position.package_quantity.max(1) as f64) * base_mult;
    let par_notional = (k2 - k1) * scale;
    let net_cf = position.net_cash_flow();
    let upfront_abs = net_cf.abs();
    if upfront_abs <= 1e-6 || par_notional <= 1e-6 {
        return None;
    }

    let implied_rate_cont = (par_notional / upfront_abs).ln() / t;
    let benchmark_rate = position.rate_at(t);
    let spread_bps = (implied_rate_cont - benchmark_rate) * 10_000.0;

    Some(BoxFinancingMetrics {
        is_borrowing_short_box: is_short_box,
        lower_strike: k1,
        upper_strike: k2,
        par_notional,
        net_upfront_cash: net_cf,
        tenor_years: t,
        implied_rate_cont,
        benchmark_rate,
        spread_bps,
    })
}

fn recognize_strategy_name(position: &StrategyPosition, is_box: bool) -> String {
    if is_box {
        let is_short = detect_box_financing(position).is_some_and(|b| b.is_borrowing_short_box);
        return if is_short {
            "Short Box Spread (Synthetic Borrowing)".to_string()
        } else {
            "Long Box Spread (Synthetic Treasury Lending)".to_string()
        };
    }

    let n_opt = position.option_legs.len();
    let n_und = position.underlying_legs.len();
    let n_exp = position.distinct_expirations_count();

    if n_opt == 0 && n_und == 0 {
        return "Empty Strategy".to_string();
    }
    if n_opt == 0 && n_und == 1 {
        let u = &position.underlying_legs[0];
        return format!("{:?} {:?}", u.side, u.kind);
    }
    if n_opt + n_und > 16 {
        return format!("Institutional Floor Package ({n_opt} Opt + {n_und} Und)");
    }
    if n_opt + n_und > 6 {
        return format!("Complex Multi-Leg Structure ({n_opt} Opt + {n_und} Und)");
    }

    if n_opt == 1 && n_und == 0 {
        let l = &position.option_legs[0];
        return format!("{:?} {:?}", l.side, l.right);
    }
    if n_opt == 1 && n_und == 1 {
        let l = &position.option_legs[0];
        let u = &position.underlying_legs[0];
        return match (u.side, l.side, l.right) {
            (Side::Long, Side::Short, OptionRight::Call) => "Covered Call".to_string(),
            (Side::Long, Side::Long, OptionRight::Put) => "Protective / Married Put".to_string(),
            (Side::Short, Side::Short, OptionRight::Put) => "Covered Put".to_string(),
            _ => "Stock-Option Combo".to_string(),
        };
    }
    if n_opt == 2 && n_und == 1 {
        let has_long_eq = position.underlying_legs[0].side == Side::Long;
        let has_sc = position
            .option_legs
            .iter()
            .any(|l| l.right == OptionRight::Call && l.side == Side::Short);
        let has_lp = position
            .option_legs
            .iter()
            .any(|l| l.right == OptionRight::Put && l.side == Side::Long);
        if has_long_eq && has_sc && has_lp {
            return "Equity Collar".to_string();
        }
        return "Conversion / Reversal".to_string();
    }
    if n_opt == 2 && n_und == 0 {
        let a = &position.option_legs[0];
        let b = &position.option_legs[1];
        if n_exp > 1 {
            return if (a.strike - b.strike).abs() <= 1e-6 {
                "Calendar Spread".to_string()
            } else {
                "Diagonal Spread".to_string()
            };
        }
        if a.right == b.right && a.side != b.side && a.ratio == b.ratio {
            return match a.right {
                OptionRight::Call => {
                    if (a.side == Side::Long && a.strike < b.strike)
                        || (b.side == Side::Long && b.strike < a.strike)
                    {
                        "Bull Call Debit Vertical".to_string()
                    } else {
                        "Bear Call Credit Vertical".to_string()
                    }
                }
                OptionRight::Put => {
                    if (a.side == Side::Long && a.strike > b.strike)
                        || (b.side == Side::Long && b.strike > a.strike)
                    {
                        "Bear Put Debit Vertical".to_string()
                    } else {
                        "Bull Put Credit Vertical".to_string()
                    }
                }
            };
        }
        if a.right != b.right && a.side == b.side {
            return if (a.strike - b.strike).abs() <= 1e-6 {
                format!("{:?} Straddle", a.side)
            } else {
                format!("{:?} Strangle / Guts", a.side)
            };
        }
        if a.right == b.right && a.side != b.side && a.ratio != b.ratio {
            return "Ratio / Backspread".to_string();
        }
        if a.right != b.right && a.side != b.side && (a.strike - b.strike).abs() <= 1e-6 {
            return "Synthetic Forward / Risk Reversal".to_string();
        }
    }
    if n_opt == 3 && n_und == 0 {
        let ratios: Vec<u32> = position.option_legs.iter().map(|l| l.ratio).collect();
        if ratios.contains(&2) {
            return "Butterfly / Broken-Wing Butterfly".to_string();
        }
        return "Jade Lizard / Seagull / 3-Leg".to_string();
    }
    if n_opt == 4 && n_und == 0 {
        if n_exp > 1 {
            return "Double Diagonal / Jelly Roll".to_string();
        }
        let calls = position
            .option_legs
            .iter()
            .filter(|l| l.right == OptionRight::Call)
            .count();
        let puts = position
            .option_legs
            .iter()
            .filter(|l| l.right == OptionRight::Put)
            .count();
        if calls == 2 && puts == 2 {
            let mut ks: Vec<f64> = position.option_legs.iter().map(|l| l.strike).collect();
            ks.sort_by(|a, b| a.total_cmp(b));
            ks.dedup_by(|a, b| (*a - *b).abs() <= 1e-6);
            return if ks.len() == 3 {
                "Iron Butterfly".to_string()
            } else {
                "Iron Condor".to_string()
            };
        }
        return "Long/Short Condor".to_string();
    }

    format!("Custom {n_opt}-Leg Strategy")
}
