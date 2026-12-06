use crate::models::{
    Extremum, OptionRight, PayoffExtrema, PriceDomainMode, Side, StrategyPosition,
};
use crate::sweep::evaluate_vertices_at;
use crate::theoretical::{
    evaluate_theoretical_pnl_at, norm_cdf, norm_inv_cdf, norm_pdf, option_theoretical_price,
};
use crate::models::CurveVertex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlertKind {
    StrikePinRisk,
    ExDividendCallAssignment,
    DeepItmPutAssignment,
    UnboundedTailExposure,
    CorporateActionAdjusted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiskAlert {
    pub kind: AlertKind,
    pub severity: AlertSeverity,
    pub contract_id: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RiskAnalytics {
    /// Analytical probability of strictly positive P&L (`0.0..=1.0`).
    pub probability_of_profit: f64,
    /// Analytical probability of achieving within `1%` of bounded Max Profit (`0.0` if unlimited).
    pub probability_of_max_profit: f64,
    /// Analytical probability of hitting bounded Max Loss (`0.0` if unlimited).
    pub probability_of_max_loss: f64,
    /// Analytical risk-neutral expected expiration/front-slice P&L ($).
    pub expected_value: f64,
    /// 95% Value-at-Risk ($ positive loss magnitude).
    pub var_95: f64,
    /// 99% Value-at-Risk ($ positive loss magnitude).
    pub var_99: f64,
    /// 95% Conditional Tail Expectation / Expected Shortfall ($ positive loss magnitude).
    pub cvar_95: f64,
    /// 99% Conditional Tail Expectation / Expected Shortfall ($ positive loss magnitude).
    pub cvar_99: f64,
    /// Effective blended annualized volatility used in terminal distribution (`0.01..=5.0`).
    pub effective_volatility: f64,
    /// Horizon in years over which risk distribution was evaluated.
    pub horizon_years: f64,
    /// Structural, pin, early assignment, and corporate-action alerts.
    pub alerts: Vec<RiskAlert>,
}

/// Computes weighted average implied volatility across option legs (falling back to historical vol).
pub fn blended_volatility(position: &StrategyPosition) -> f64 {
    let mut num = 0.0;
    let mut den = 0.0;
    for leg in &position.option_legs {
        if let Some(iv) = leg.implied_volatility.filter(|v| v.is_finite() && *v > 0.0) {
            let w = (leg.ratio.max(1) as f64) * leg.multiplier.max(1.0);
            num += iv * w;
            den += w;
        }
    }
    let base = if den > 0.0 {
        num / den
    } else {
        position.historical_volatility.max(0.05)
    };
    (base + position.vol_shift).clamp(0.005, 5.0)
}

/// Evaluates analytical POP, EV, VaR/CVaR (95%/99%), and desk risk alerts.
pub fn compute_risk_analytics(
    position: &StrategyPosition,
    vertices: &[CurveVertex],
    left_slope: f64,
    extrema: PayoffExtrema,
    is_multi_expiry: bool,
) -> RiskAnalytics {
    let alerts = detect_risk_alerts(position, extrema);
    let t = position.front_expiry_years().max(1.0 / 365.0);
    let sigma = blended_volatility(position);
    let r = position.rate_at(t);
    let q = position.dividend_yield;
    let s0 = position.spot;

    if (position.option_legs.is_empty() && position.underlying_legs.is_empty())
        || vertices.is_empty()
    {
        return RiskAnalytics {
            probability_of_profit: 0.0,
            probability_of_max_profit: 0.0,
            probability_of_max_loss: 0.0,
            expected_value: 0.0,
            var_95: 0.0,
            var_99: 0.0,
            cvar_95: 0.0,
            cvar_99: 0.0,
            effective_volatility: sigma,
            horizon_years: t,
            alerts,
        };
    }

    let use_lognormal =
        position.domain_mode == PriceDomainMode::NonNegativeSpot && s0 > 1e-6 && !is_multi_expiry;

    let (pop, p_max_p, p_max_l, ev) = if use_lognormal {
        analytical_lognormal_metrics(vertices, extrema, s0, t, r, q, sigma)
    } else {
        numeric_distribution_metrics(position, vertices, left_slope, extrema, t, r, q, sigma, is_multi_expiry)
    };

    // High-resolution quantile inversion across 512 stratified probability buckets for VaR / CVaR
    const SAMPLES: usize = 512;
    let mut pnls = Vec::with_capacity(SAMPLES);
    let sqrt_t = t.sqrt();
    let s = (sigma * sqrt_t).max(1e-6);
    let forward = if s0 > 1e-6 {
        s0 * ((r - q) * t).exp()
    } else {
        s0
    };
    let mu_ln = s0.max(1e-6).ln() + (r - q - 0.5 * sigma * sigma) * t;
    let norm_std = (sigma * s0.abs().max(25.0) * sqrt_t).max(1e-4);

    for i in 0..SAMPLES {
        let u = (i as f64 + 0.5) / SAMPLES as f64;
        let z = norm_inv_cdf(u);
        let st = if position.domain_mode == PriceDomainMode::NonNegativeSpot && s0 > 1e-6 {
            (mu_ln + s * z).exp()
        } else {
            forward + norm_std * z
        };
        let pnl = if is_multi_expiry {
            evaluate_theoretical_pnl_at(position, st, position.front_expiry_years())
        } else {
            evaluate_vertices_at(vertices, left_slope, st)
        };
        pnls.push(pnl);
    }
    pnls.sort_by(|a, b| a.total_cmp(b)); // ascending: worst losses first

    let (var_95, cvar_95) = tail_risk(&pnls, 0.05);
    let (var_99, cvar_99) = tail_risk(&pnls, 0.01);

    RiskAnalytics {
        probability_of_profit: pop.clamp(0.0, 1.0),
        probability_of_max_profit: p_max_p.clamp(0.0, 1.0),
        probability_of_max_loss: p_max_l.clamp(0.0, 1.0),
        expected_value: ev,
        var_95,
        var_99,
        cvar_95,
        cvar_99,
        effective_volatility: sigma,
        horizon_years: t,
        alerts,
    }
}

fn tail_risk(sorted_asc_pnls: &[f64], alpha: f64) -> (f64, f64) {
    let n = sorted_asc_pnls.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    let idx = ((n as f64 * alpha).floor() as usize).clamp(0, n - 1);
    let var = (-sorted_asc_pnls[idx]).max(0.0);
    let count = (idx + 1).max(1);
    let mean_tail: f64 = sorted_asc_pnls[..count].iter().sum::<f64>() / count as f64;
    let cvar = (-mean_tail).max(var);
    (var, cvar)
}

fn analytical_lognormal_metrics(
    vertices: &[CurveVertex],
    extrema: PayoffExtrema,
    s0: f64,
    t: f64,
    r: f64,
    q: f64,
    sigma: f64,
) -> (f64, f64, f64, f64) {
    let sd = (sigma * t.sqrt()).max(1e-6);
    let mu = s0.ln() + (r - q - 0.5 * sigma * sigma) * t;
    let f0 = s0 * ((r - q) * t).exp();

    let z_of = |x: f64| -> f64 {
        if x <= 0.0 {
            f64::NEG_INFINITY
        } else if !x.is_finite() {
            f64::INFINITY
        } else {
            (x.ln() - mu) / sd
        }
    };

    let mut ev = 0.0;
    let mut pop = 0.0;
    let mut p_max_profit = 0.0;
    let mut p_max_loss = 0.0;

    let max_p_val = match extrema.max_profit {
        Extremum::Bounded { pnl, .. } => Some(pnl),
        Extremum::Unlimited => None,
    };
    let max_l_val = match extrema.max_loss {
        Extremum::Bounded { pnl, .. } => Some(pnl),
        Extremum::Unlimited => None,
    };

    let process_segment = |a: f64,
                           b: f64,
                           ya: f64,
                           m: f64,
                           ev: &mut f64,
                           pop: &mut f64,
                           pmp: &mut f64,
                           pml: &mut f64| {
        let za = z_of(a);
        let zb = z_of(b);
        let prob_seg = (norm_cdf(zb) - norm_cdf(za)).max(0.0);
        let first_moment = f0 * (norm_cdf(zb - sd) - norm_cdf(za - sd));
        let intercept = ya - m * a;
        *ev += intercept * prob_seg + m * first_moment;

        // Profitable sub-interval on [a, b]
        let (p_lo, p_hi) = positive_subinterval(a, b, ya, m);
        if p_hi > p_lo {
            *pop += (norm_cdf(z_of(p_hi)) - norm_cdf(z_of(p_lo))).max(0.0);
        }

        // Near-max profit / max loss region on flat or endpoint segments
        if let Some(mp) = max_p_val {
            let tol = (mp.abs() * 0.01).max(0.50);
            let (lo, hi) = threshold_subinterval(a, b, ya, m, mp - tol, true);
            if hi > lo {
                *pmp += (norm_cdf(z_of(hi)) - norm_cdf(z_of(lo))).max(0.0);
            }
        }
        if let Some(ml) = max_l_val {
            let tol = (ml.abs() * 0.01).max(0.50);
            let (lo, hi) = threshold_subinterval(a, b, ya, m, ml + tol, false);
            if hi > lo {
                *pml += (norm_cdf(z_of(hi)) - norm_cdf(z_of(lo))).max(0.0);
            }
        }
    };

    for w in vertices.windows(2) {
        let a = w[0].spot;
        let b = w[1].spot;
        let m = (w[1].pnl - w[0].pnl) / (b - a).max(1e-12);
        process_segment(
            a,
            b,
            w[0].pnl,
            m,
            &mut ev,
            &mut pop,
            &mut p_max_profit,
            &mut p_max_loss,
        );
    }

    let last = vertices[vertices.len() - 1];
    process_segment(
        last.spot,
        f64::INFINITY,
        last.pnl,
        last.slope_right,
        &mut ev,
        &mut pop,
        &mut p_max_profit,
        &mut p_max_loss,
    );

    let _ = norm_pdf(0.0); // keep import clean if needed
    (pop, p_max_profit, p_max_loss, ev)
}

fn positive_subinterval(a: f64, b: f64, ya: f64, m: f64) -> (f64, f64) {
    if m.abs() <= 1e-12 {
        return if ya > 1e-8 { (a, b) } else { (0.0, 0.0) };
    }
    let root = a - ya / m;
    if m > 0.0 {
        let lo = root.max(a);
        if lo < b { (lo, b) } else { (0.0, 0.0) }
    } else {
        let hi = root.min(b);
        if a < hi { (a, hi) } else { (0.0, 0.0) }
    }
}

fn threshold_subinterval(
    a: f64,
    b: f64,
    ya: f64,
    m: f64,
    threshold: f64,
    above: bool,
) -> (f64, f64) {
    let shifted_ya = ya - threshold;
    if above {
        positive_subinterval(a, b, shifted_ya, m)
    } else {
        positive_subinterval(a, b, -shifted_ya, -m)
    }
}

#[allow(clippy::too_many_arguments)]
fn numeric_distribution_metrics(
    position: &StrategyPosition,
    vertices: &[CurveVertex],
    left_slope: f64,
    extrema: PayoffExtrema,
    t: f64,
    r: f64,
    q: f64,
    sigma: f64,
    is_multi_expiry: bool,
) -> (f64, f64, f64, f64) {
    const N: usize = 256;
    let sqrt_t = t.sqrt();
    let sd = (sigma * sqrt_t).max(1e-6);
    let f0 = if position.spot > 1e-6 {
        position.spot * ((r - q) * t).exp()
    } else {
        position.spot
    };
    let mu_ln = position.spot.max(1e-6).ln() + (r - q - 0.5 * sigma * sigma) * t;
    let norm_std = (sigma * position.spot.abs().max(25.0) * sqrt_t).max(1e-4);

    let max_p_thresh = match extrema.max_profit {
        Extremum::Bounded { pnl, .. } => Some(pnl - (pnl.abs() * 0.01).max(0.5)),
        Extremum::Unlimited => None,
    };
    let max_l_thresh = match extrema.max_loss {
        Extremum::Bounded { pnl, .. } => Some(pnl + (pnl.abs() * 0.01).max(0.5)),
        Extremum::Unlimited => None,
    };

    let mut ev_sum = 0.0;
    let mut pop_cnt = 0usize;
    let mut pmp_cnt = 0usize;
    let mut pml_cnt = 0usize;

    for i in 0..N {
        let u = (i as f64 + 0.5) / N as f64;
        let z = norm_inv_cdf(u);
        let st = if position.domain_mode == PriceDomainMode::NonNegativeSpot && position.spot > 1e-6
        {
            (mu_ln + sd * z).exp()
        } else {
            f0 + norm_std * z
        };
        let pnl = if is_multi_expiry {
            evaluate_theoretical_pnl_at(position, st, position.front_expiry_years())
        } else {
            evaluate_vertices_at(vertices, left_slope, st)
        };
        ev_sum += pnl;
        if pnl > 1e-8 {
            pop_cnt += 1;
        }
        if max_p_thresh.is_some_and(|th| pnl >= th) {
            pmp_cnt += 1;
        }
        if max_l_thresh.is_some_and(|th| pnl <= th) {
            pml_cnt += 1;
        }
    }

    let nf = N as f64;
    (
        pop_cnt as f64 / nf,
        pmp_cnt as f64 / nf,
        pml_cnt as f64 / nf,
        ev_sum / nf,
    )
}

/// Scans option/underlying legs for pin risk, ex-dividend early call assignment, deep ITM put exercise,
/// unbounded loss exposure, and corporate-action cash-in-lieu adjustments.
pub fn detect_risk_alerts(position: &StrategyPosition, extrema: PayoffExtrema) -> Vec<RiskAlert> {
    let mut alerts = Vec::new();

    if matches!(extrema.max_loss, Extremum::Unlimited) {
        alerts.push(RiskAlert {
            kind: AlertKind::UnboundedTailExposure,
            severity: AlertSeverity::Warning,
            contract_id: position.symbol.clone(),
            title: "Uncapped Downside / Upside Exposure".to_string(),
            detail: "Net uncovered short gamma/delta tail leaves terminal loss unbounded."
                .to_string(),
        });
    }

    for leg in &position.option_legs {
        if leg.cash_in_lieu.abs() > 1e-6 || (leg.multiplier - 100.0).abs() > 1e-6 && (leg.multiplier - 10.0).abs() > 1e-6 && (leg.multiplier - 50.0).abs() > 1e-6 {
            alerts.push(RiskAlert {
                kind: AlertKind::CorporateActionAdjusted,
                severity: AlertSeverity::Info,
                contract_id: leg.contract_id.clone(),
                title: "Non-Standard / Adjusted Deliverable".to_string(),
                detail: format!(
                    "Mult {:.1}, cash-in-lieu ${:.2}; effective strike ${:.2}.",
                    leg.multiplier,
                    leg.cash_in_lieu,
                    leg.effective_strike()
                ),
            });
        }

        if leg.side != Side::Short {
            continue;
        }

        let eff_k = leg.effective_strike();
        let spot_dist_pct = if position.spot.abs() > 1e-6 {
            ((eff_k - position.spot) / position.spot).abs()
        } else {
            1.0
        };

        // Pin risk near expiration
        if leg.time_to_expiry_years <= 14.0 / 365.0 && spot_dist_pct <= 0.015 {
            let sev = if leg.time_to_expiry_years <= 3.0 / 365.0 && spot_dist_pct <= 0.005 {
                AlertSeverity::Critical
            } else {
                AlertSeverity::Warning
            };
            alerts.push(RiskAlert {
                kind: AlertKind::StrikePinRisk,
                severity: sev,
                contract_id: leg.contract_id.clone(),
                title: format!(
                    "Strike Pin Risk @ {:.2} ({:?})",
                    eff_k, leg.right
                ),
                detail: format!(
                    "Short strike within {:.2}% of spot with {:.1} DTE — elevated expiration pin & weekend assignment uncertainty.",
                    spot_dist_pct * 100.0,
                    leg.time_to_expiry_years * 365.0
                ),
            });
        }

        // Ex-dividend early call assignment check
        if leg.right == OptionRight::Call
            && leg.exercise_style == crate::models::ExerciseStyle::American
            && !position.discrete_dividends.is_empty()
        {
            let r = position.rate_at(leg.time_to_expiry_years);
            let sigma = leg
                .implied_volatility
                .unwrap_or(position.historical_volatility)
                .max(0.01);
            for div in &position.discrete_dividends {
                if div.time_years > 0.0 && div.time_years <= leg.time_to_expiry_years && div.amount > 0.0 {
                    let rem_t = (leg.time_to_expiry_years - div.time_years).max(1e-6);
                    let post_spot = (position.spot - div.amount).max(1e-4);
                    // Corresponding put value proxy at ex-div date vs dividend capture threshold
                    let put_proxy = option_theoretical_price(
                        post_spot,
                        eff_k,
                        rem_t,
                        r,
                        position.dividend_yield,
                        sigma,
                        OptionRight::Put,
                        crate::models::ExerciseStyle::European,
                        &[],
                        0.0,
                    );
                    let carry = eff_k * (1.0 - (-r * rem_t).exp());
                    if div.amount > put_proxy + carry && position.spot > eff_k {
                        alerts.push(RiskAlert {
                            kind: AlertKind::ExDividendCallAssignment,
                            severity: AlertSeverity::Critical,
                            contract_id: leg.contract_id.clone(),
                            title: format!("Ex-Div Early Call Assignment @ {:.2}", eff_k),
                            detail: format!(
                                "Upcoming ${:.2} dividend at t={:.1}d exceeds remaining Put+Interest extrinsic (${:.2}); expect short call exercise on ex-date.",
                                div.amount,
                                div.time_years * 365.0,
                                put_proxy + carry
                            ),
                        });
                        break;
                    }
                }
            }
        }

        // Deep-ITM short American put early exercise check
        if leg.right == OptionRight::Put
            && leg.exercise_style == crate::models::ExerciseStyle::American
            && position.spot < eff_k * 0.90
            && leg.time_to_expiry_years > 5.0 / 365.0
        {
            let r = position.rate_at(leg.time_to_expiry_years);
            let sigma = leg
                .implied_volatility
                .unwrap_or(position.historical_volatility)
                .max(0.01);
            let intrinsic = (eff_k - position.spot).max(0.0);
            let eur_val = option_theoretical_price(
                position.spot,
                eff_k,
                leg.time_to_expiry_years,
                r,
                position.dividend_yield,
                sigma,
                OptionRight::Put,
                crate::models::ExerciseStyle::European,
                &position.discrete_dividends,
                0.0,
            );
            let extrinsic = (eur_val - intrinsic).max(0.0);
            let interest_benefit = eff_k * r * leg.time_to_expiry_years;
            if interest_benefit > extrinsic * 1.25 {
                alerts.push(RiskAlert {
                    kind: AlertKind::DeepItmPutAssignment,
                    severity: AlertSeverity::Warning,
                    contract_id: leg.contract_id.clone(),
                    title: format!("Deep-ITM Put Early Exercise Risk @ {:.2}", eff_k),
                    detail: format!(
                        "Short put interest carry (${:.2}) dominates European extrinsic (${:.2}); vulnerable to early assignment.",
                        interest_benefit, extrinsic
                    ),
                });
            }
        }
    }

    alerts
}
