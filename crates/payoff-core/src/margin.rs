use crate::models::{
    Extremum, MarginMode, OptionRight, PayoffExtrema, Side, StrategyPosition, UnderlyingClass,
    UnderlyingKind,
};
use crate::theoretical::evaluate_theoretical_pnl_at;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarginShockPoint {
    pub shock_pct: f64,
    pub spot: f64,
    pub stress_pnl: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarginSummary {
    pub active_mode: MarginMode,
    pub reg_t_margin: f64,
    pub portfolio_margin: f64,
    pub active_margin: f64,
    /// Net debit paid plus incremental collateral (total buying power reduction).
    pub buying_power_effect: f64,
    /// Finite capital at risk (`-max_loss` if bounded, else active margin).
    pub capital_at_risk: f64,
    /// Bounded Max Profit divided by `active_margin` (`None` if Unlimited profit or zero margin).
    pub return_on_margin_pct: Option<f64>,
    pub pm_savings_pct: f64,
    pub reg_t_classification: String,
    pub tims_shock_profile: Vec<MarginShockPoint>,
}

/// Evaluates both CBOE Rule 10.3 / Reg-T Strategy-Based Margin and TIMS Portfolio Margin.
pub fn compute_margin(position: &StrategyPosition, extrema: PayoffExtrema) -> MarginSummary {
    let (reg_t_margin, reg_t_classification) = compute_reg_t_margin(position, extrema);
    let (portfolio_margin, tims_shock_profile) = compute_portfolio_margin(position);

    let active_margin = match position.margin_mode {
        MarginMode::StrategyBasedRegT => reg_t_margin,
        MarginMode::PortfolioMarginTims => portfolio_margin,
    };

    let net_cf = position.net_cash_flow();
    let buying_power_effect = if net_cf < 0.0 {
        active_margin.max(-net_cf)
    } else {
        (active_margin - net_cf).max(0.0)
    };

    let capital_at_risk = match extrema.max_loss {
        Extremum::Bounded { pnl, .. } => (-pnl).max(0.0),
        Extremum::Unlimited => active_margin,
    };

    let return_on_margin_pct = match extrema.max_profit {
        Extremum::Bounded { pnl, .. } if pnl > 0.0 && active_margin > 1e-6 => {
            Some((pnl / active_margin) * 100.0)
        }
        _ => None,
    };

    let pm_savings_pct = if reg_t_margin > 1e-6 {
        ((reg_t_margin - portfolio_margin) / reg_t_margin * 100.0).clamp(-100.0, 99.9)
    } else {
        0.0
    };

    MarginSummary {
        active_mode: position.margin_mode,
        reg_t_margin,
        portfolio_margin,
        active_margin,
        buying_power_effect,
        capital_at_risk,
        return_on_margin_pct,
        pm_savings_pct,
        reg_t_classification,
        tims_shock_profile,
    }
}

fn compute_reg_t_margin(position: &StrategyPosition, extrema: PayoffExtrema) -> (f64, String) {
    if position.option_legs.is_empty() && position.underlying_legs.is_empty() {
        return (0.0, "Flat / No Position".to_string());
    }

    let qty = position.package_quantity.max(1) as f64;
    let spot = position.spot.max(0.0);
    let net_debit = (-position.net_cash_flow()).max(0.0);

    // Compute signed share equivalents for equity & futures legs
    let mut net_equity_shares = 0.0;
    let mut equity_margin = 0.0;
    let mut futures_margin = 0.0;
    for und in &position.underlying_legs {
        let mult = if und.multiplier > 0.0 {
            und.multiplier
        } else {
            1.0
        };
        let total_units = und.units.abs() * qty;
        let notional = spot.max(und.entry_price) * total_units * mult;
        match und.kind {
            UnderlyingKind::Equity => {
                net_equity_shares += und.side.sign() * total_units * mult;
                equity_margin += 0.50 * notional;
            }
            UnderlyingKind::Future => {
                futures_margin += 0.10 * notional;
            }
        }
    }

    // Track covered vs uncovered short option share-equivalents
    let mut long_call_shares = 0.0_f64;
    let mut short_call_shares = 0.0_f64;
    let mut long_put_shares = 0.0_f64;
    let mut short_put_shares = 0.0_f64;

    let mut naked_call_req = 0.0_f64;
    let mut naked_call_prem = 0.0_f64;
    let mut naked_put_req = 0.0_f64;
    let mut naked_put_prem = 0.0_f64;

    let pct = match position.underlying_class {
        UnderlyingClass::BroadIndex => 0.15,
        UnderlyingClass::EquityOrEtf => 0.20,
        UnderlyingClass::Futures => 0.15,
    };

    // Sort long legs by strike + expiry so every short leg can pair with an offsetting same-right long leg
    let mut avail_long_calls: Vec<(f64, f64, f64)> = Vec::new(); // (strike, tau, share_scale)
    let mut avail_long_puts: Vec<(f64, f64, f64)> = Vec::new();
    for leg in &position.option_legs {
        let mult = if leg.multiplier > 0.0 {
            leg.multiplier
        } else {
            100.0
        };
        let scale = (leg.ratio.max(1) as f64) * qty * mult;
        let eff_k = leg.effective_strike();
        match (leg.right, leg.side) {
            (OptionRight::Call, Side::Long) => {
                long_call_shares += scale;
                avail_long_calls.push((eff_k, leg.time_to_expiry_years, scale));
            }
            (OptionRight::Call, Side::Short) => short_call_shares += scale,
            (OptionRight::Put, Side::Long) => {
                long_put_shares += scale;
                avail_long_puts.push((eff_k, leg.time_to_expiry_years, scale));
            }
            (OptionRight::Put, Side::Short) => short_put_shares += scale,
        }
    }

    let mut avail_eq_cover_calls = net_equity_shares.max(0.0);
    let mut avail_eq_cover_puts = (-net_equity_shares).max(0.0);
    let mut uncovered_short_present = false;

    for leg in &position.option_legs {
        if leg.side != Side::Short {
            continue;
        }
        let mult = if leg.multiplier > 0.0 {
            leg.multiplier
        } else {
            100.0
        };
        let mut remaining = (leg.ratio.max(1) as f64) * qty * mult;
        let eff_k = leg.effective_strike();
        let prem = leg.effective_price(position.fill_policy);
        let short_tau = leg.time_to_expiry_years;

        match leg.right {
            OptionRight::Call => {
                // Cover by long shares first
                let eq_cov = remaining.min(avail_eq_cover_calls);
                remaining -= eq_cov;
                avail_eq_cover_calls -= eq_cov;

                // Pair with any same-or-later-expiry long Call (covers both Debit Bull Call & Credit Bear Call)
                for (_, ltau, lrem) in &mut avail_long_calls {
                    if remaining <= 1e-6 {
                        break;
                    }
                    if *lrem > 1e-6 && *ltau + 1e-6 >= short_tau {
                        let used = remaining.min(*lrem);
                        remaining -= used;
                        *lrem -= used;
                    }
                }
                if remaining > 1e-6 {
                    uncovered_short_present = true;
                    let otm = (eff_k - spot).max(0.0);
                    let unit_req = prem + (pct * spot - otm).max(0.10 * spot);
                    naked_call_req += unit_req * remaining;
                    naked_call_prem += prem * remaining;
                }
            }
            OptionRight::Put => {
                let eq_cov = remaining.min(avail_eq_cover_puts);
                remaining -= eq_cov;
                avail_eq_cover_puts -= eq_cov;

                // Pair with any same-or-later-expiry long Put (covers both Debit Bear Put & Credit Bull Put)
                for (_, ltau, lrem) in &mut avail_long_puts {
                    if remaining <= 1e-6 {
                        break;
                    }
                    if *lrem > 1e-6 && *ltau + 1e-6 >= short_tau {
                        let used = remaining.min(*lrem);
                        remaining -= used;
                        *lrem -= used;
                    }
                }
                if remaining > 1e-6 {
                    uncovered_short_present = true;
                    let otm = (spot - eff_k).max(0.0);
                    let unit_req = prem + (pct * spot - otm).max(0.10 * eff_k);
                    naked_put_req += unit_req * remaining;
                    naked_put_prem += prem * remaining;
                }
            }
        }
    }

    if !uncovered_short_present {
        // Defined-risk spread / butterfly / iron condor / covered call / collar / long debit
        let defined_opt_risk = match extrema.max_loss {
            Extremum::Bounded { pnl, .. } if position.underlying_legs.is_empty() => {
                (-pnl).max(net_debit)
            }
            _ => {
                // Covered equity + option structures (e.g., Covered Call / Collar): Reg-T 50% equity minus option credits + debit
                (equity_margin + futures_margin + net_debit).max(0.0)
            }
        };
        let label = if short_call_shares == 0.0 && short_put_shares == 0.0 && position.underlying_legs.is_empty() {
            "Defined Debit (100% Paid)"
        } else if !position.underlying_legs.is_empty() {
            "Covered / Equity-Tied Reg-T (50% Eq)"
        } else if long_call_shares > 0.0 && long_put_shares > 0.0 {
            "CBOE Defined Multi-Wing (Max Wing Risk)"
        } else {
            "Defined Credit/Debit Vertical Spread"
        };
        return (defined_opt_risk, label.to_string());
    }

    // Straddle / Strangle CBOE Rule 10.3: greater of call or put side + premium of other side
    let naked_total = if naked_call_req > 0.0 && naked_put_req > 0.0 {
        if naked_call_req >= naked_put_req {
            naked_call_req + naked_put_prem
        } else {
            naked_put_req + naked_call_prem
        }
    } else {
        naked_call_req + naked_put_req
    };

    let bounded_spread_portion = if long_call_shares > 0.0 || long_put_shares > 0.0 {
        net_debit
    } else {
        0.0
    };

    (
        naked_total + equity_margin + futures_margin + bounded_spread_portion,
        format!(
            "CBOE Rule 10.3 Uncovered ({:.0}%/{:.0}%)",
            pct * 100.0,
            10.0
        ),
    )
}

fn compute_portfolio_margin(position: &StrategyPosition) -> (f64, Vec<MarginShockPoint>) {
    if position.option_legs.is_empty() && position.underlying_legs.is_empty() {
        return (0.0, Vec::new());
    }

    let shocks: &[f64] = match position.underlying_class {
        UnderlyingClass::EquityOrEtf => &[
            -0.15, -0.12, -0.09, -0.06, -0.03, 0.0, 0.03, 0.06, 0.09, 0.12, 0.15,
        ],
        UnderlyingClass::BroadIndex => &[
            -0.08, -0.064, -0.048, -0.032, -0.016, 0.0, 0.015, 0.03, 0.045, 0.06,
        ],
        UnderlyingClass::Futures => &[
            -0.10, -0.08, -0.06, -0.04, -0.02, 0.0, 0.02, 0.04, 0.06, 0.08, 0.10,
        ],
    };

    let base_spot = position.spot;
    let base_pnl = evaluate_theoretical_pnl_at(position, base_spot, 0.0);
    let mut worst_loss = 0.0_f64;
    let mut profile = Vec::with_capacity(shocks.len());

    for &sh in shocks {
        let shocked_spot = if base_spot > 1e-6 {
            base_spot * (1.0 + sh)
        } else {
            base_spot + sh * 50.0
        };
        let stress_pnl = evaluate_theoretical_pnl_at(position, shocked_spot, 0.0) - base_pnl;
        worst_loss = worst_loss.max((-stress_pnl).max(0.0));
        profile.push(MarginShockPoint {
            shock_pct: sh * 100.0,
            spot: shocked_spot,
            stress_pnl,
        });
    }

    // Standard TIMS house minimum ($0.375 * mult per short option contract)
    let qty = position.package_quantity.max(1) as f64;
    let min_floor: f64 = position
        .option_legs
        .iter()
        .filter(|l| l.side == Side::Short)
        .map(|l| 0.375 * l.multiplier.max(1.0) * (l.ratio.max(1) as f64) * qty)
        .sum();

    let net_debit = (-position.net_cash_flow()).max(0.0);
    let pm_req = worst_loss.max(min_floor).max(net_debit * 0.85);
    (pm_req, profile)
}
