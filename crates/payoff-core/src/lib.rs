pub mod analytics;
pub mod breakeven;
pub mod entitlements;
pub mod extrema;
pub mod geometry;
pub mod interop;
pub mod margin;
pub mod models;
pub mod presets;
pub mod sweep;
pub mod theoretical;
pub mod venue;

pub use analytics::{AlertKind, AlertSeverity, RiskAlert, RiskAnalytics, compute_risk_analytics};
pub use entitlements::{EntitlementPolicy, SeatTier, payoff_cap};
pub use geometry::{
    AxisTick, ChartGeometry, PayoffAxes, Point2D, ViewportRect, build_chart_geometry,
    compute_x_domain, nice_step,
};
pub use interop::{InteropGreeksV1, InteropLegV1, InteropPayloadV1, export_interop_v1, import_interop_v1};
pub use margin::{MarginShockPoint, MarginSummary, compute_margin};
pub use models::{
    BreakevenEvent, CompactLeg, CurveVertex, DayCountConvention, DiscreteDividend, ExerciseStyle,
    Extremum, FeeModel, FeeSchedule, FillPolicy, KinkNode, MarginMode, OptionLegSpec, OptionRight,
    PayoffError, PayoffExtrema, PayoffScratch, PriceDomainMode, RatePoint, Side, StrategyPosition,
    SweepSummary, TailSlopes, UnderlyingClass, UnderlyingKind, UnderlyingLegSpec,
};
pub use presets::{
    ChainExpirySlice, ChainRow, MarketChainSnapshot, StrategyPreset, compose_preset,
    demo_market_chain,
};
pub use sweep::{
    evaluate_compact_with_scratch, evaluate_naive_expiration, evaluate_vertices_at,
    prepare_compact_legs,
};
pub use theoretical::{
    FrontExpiryAnalysis, GreeksSnapshot, MatrixAxisMode, ScenarioCell, ScenarioMatrix,
    TheoreticalPoint, analyze_front_expiration, bsm_greeks, compute_scenario_matrix,
    evaluate_portfolio_at, evaluate_theoretical_pnl_at, leg_greeks, option_theoretical_price,
    sample_theoretical_curve,
};
pub use venue::{
    BoxFinancingMetrics, VenueEligibility, VenueRoutingReport, VenueStatus,
    analyze_venue_routing, detect_box_financing, normalize_position_ratios,
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IsolatedSweepResult {
    pub vertices: Vec<CurveVertex>,
    pub left_slope: f64,
    pub right_slope: f64,
    pub net_cash_flow: f64,
    pub total_fees: f64,
    pub breakevens: Vec<BreakevenEvent>,
    pub extrema: PayoffExtrema,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonSummary {
    pub comparison_strategy_name: String,
    pub net_cash_flow: f64,
    pub extrema: PayoffExtrema,
    pub breakevens: Vec<BreakevenEvent>,
    pub active_margin: f64,
    pub probability_of_profit: Option<f64>,
    pub delta_net_cash_flow: f64,
    pub delta_margin: f64,
    pub delta_pop: Option<f64>,
    pub delta_portfolio_delta: f64,
    pub delta_portfolio_theta: f64,
    pub delta_portfolio_vega: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyAnalysisReport {
    pub symbol: String,
    pub spot: f64,
    pub entitlement_tier: SeatTier,
    pub omitted_by_policy: Vec<String>,
    pub net_cash_flow: f64,
    pub total_fees: f64,
    pub spot_pnl_expiration: f64,
    pub spot_pnl_now: Option<f64>,
    pub is_multi_expiry: bool,
    pub distinct_expirations: usize,
    pub left_slope: f64,
    pub right_slope: f64,
    pub vertices: Vec<CurveVertex>,
    pub breakevens: Vec<BreakevenEvent>,
    pub extrema: Option<PayoffExtrema>,
    pub front_expiry_analysis: Option<FrontExpiryAnalysis>,
    pub t0_curve: Option<Vec<TheoreticalPoint>>,
    pub horizon_curve: Option<Vec<TheoreticalPoint>>,
    pub portfolio_greeks: Option<GreeksSnapshot>,
    pub greeks_higher_order_included: bool,
    pub risk_analytics: Option<RiskAnalytics>,
    pub margin: Option<MarginSummary>,
    pub venue_report: Option<VenueRoutingReport>,
    pub comparison: Option<ComparisonSummary>,
    pub chart_geometry: Option<ChartGeometry>,
}

/// Isolated module: exact $O(K \log K)$ expiration sweep-line, breakevens, and extrema with zero other dependencies.
pub fn sweep_expiration_isolated(position: &StrategyPosition) -> IsolatedSweepResult {
    let mut legs = Vec::with_capacity(position.option_legs.len() + position.underlying_legs.len());
    prepare_compact_legs(position, &mut legs);
    let mut scratch = PayoffScratch::with_capacity(legs.len().max(16));
    let total_fees = position.total_fees();
    let sum = evaluate_compact_with_scratch(&legs, total_fees, position.domain_mode, &mut scratch);
    IsolatedSweepResult {
        vertices: scratch.vertices,
        left_slope: sum.left_slope,
        right_slope: sum.right_slope,
        net_cash_flow: sum.net_cash_flow,
        total_fees,
        breakevens: scratch.breakevens,
        extrema: sum.extrema,
    }
}

/// Isolated module: pre-tessellated 2D `ChartGeometry` ready for immediate native/WASM/GDI+/Direct2D rendering.
pub fn compute_geometry_isolated(
    position: &StrategyPosition,
    viewport: ViewportRect,
) -> ChartGeometry {
    let sw = sweep_expiration_isolated(position);
    build_chart_geometry(
        position,
        &sw.vertices,
        sw.left_slope,
        &sw.breakevens,
        &[],
        &[],
        &[],
        viewport,
    )
}

/// Isolated module: entitlement-checked Margin calculation (Reg-T and optionally TIMS Portfolio Margin).
pub fn compute_margin_isolated(
    position: &StrategyPosition,
    policy: &EntitlementPolicy,
) -> Result<MarginSummary, PayoffError> {
    policy.validate_position(position)?;
    policy.require(payoff_cap::MARGIN_REG_T)?;
    if position.margin_mode == MarginMode::PortfolioMarginTims {
        policy.require(payoff_cap::MARGIN_PORTFOLIO_TIMS)?;
    }
    let sw = sweep_expiration_isolated(position);
    let mut m = compute_margin(position, sw.extrema);
    if !policy.has(payoff_cap::MARGIN_PORTFOLIO_TIMS) {
        m.portfolio_margin = m.reg_t_margin;
        m.pm_savings_pct = 0.0;
        m.tims_shock_profile.clear();
    }
    Ok(m)
}

/// Isolated module: exchange venue compliance & ratio validator with policy enforcement.
pub fn analyze_venue_isolated(
    position: &StrategyPosition,
    policy: &EntitlementPolicy,
) -> Result<VenueRoutingReport, PayoffError> {
    policy.validate_position(position)?;
    policy.require(payoff_cap::VENUE_ROUTING)?;
    let mut report = analyze_venue_routing(position);
    if !policy.has(payoff_cap::BOX_FINANCING) {
        report.box_financing = None;
    }
    Ok(report)
}

/// Isolated module: analytical POP, EV, VaR/CVaR, and early-exercise alerts.
pub fn compute_risk_isolated(
    position: &StrategyPosition,
    policy: &EntitlementPolicy,
) -> Result<RiskAnalytics, PayoffError> {
    policy.validate_position(position)?;
    policy.require(payoff_cap::PROBABILITY_VAR)?;
    let sw = sweep_expiration_isolated(position);
    let is_multi = position.distinct_expirations_count() > 1;
    Ok(compute_risk_analytics(
        position,
        &sw.vertices,
        sw.left_slope,
        sw.extrema,
        is_multi,
    ))
}

/// Full policy-governed strategy evaluation combining sweep-line payoff, multi-expiry front curves,
/// T+0 / T+k overlays, 11 Greeks, probability/VaR, margin, venue routing, What-If comparison, and 2D geometry.
pub fn analyze_strategy(
    position: &StrategyPosition,
    comparison: Option<&StrategyPosition>,
    viewport: ViewportRect,
    policy: &EntitlementPolicy,
) -> Result<StrategyAnalysisReport, PayoffError> {
    policy.validate_position(position)?;
    policy.require(payoff_cap::EXPIRATION_SWEEP)?;

    let mut omitted = Vec::new();
    let sw = sweep_expiration_isolated(position);
    let distinct_expirations = position.distinct_expirations_count();
    let is_multi_expiry = distinct_expirations > 1;

    let spot_pnl_expiration = evaluate_vertices_at(&sw.vertices, sw.left_slope, position.spot);
    let (x_min, x_max) = compute_x_domain(position, &sw.vertices, &sw.breakevens);

    let extrema = if policy.has(payoff_cap::BREAKEVENS_EXTREMA) {
        Some(sw.extrema)
    } else {
        omitted.push("breakevens_extrema".to_string());
        None
    };

    let breakevens = if policy.has(payoff_cap::BREAKEVENS_EXTREMA) {
        sw.breakevens.clone()
    } else {
        Vec::new()
    };

    let front_expiry_analysis = if is_multi_expiry {
        if policy.has(payoff_cap::MULTI_EXPIRY) {
            Some(analyze_front_expiration(position, x_min, x_max))
        } else {
            omitted.push("multi_expiry".to_string());
            None
        }
    } else {
        None
    };

    let (t0_curve, horizon_curve, spot_pnl_now) = if policy.has(payoff_cap::PRE_EXPIRY_TN) {
        let t0 = sample_theoretical_curve(position, x_min, x_max, 0.0, 80);
        let dpy = position.day_count.days_per_year();
        let elapsed_h = (position.horizon_days / dpy).clamp(0.0, position.back_expiry_years());
        let hz = if position.horizon_days.abs() > 1e-6 || position.vol_shift.abs() > 1e-6 {
            Some(sample_theoretical_curve(position, x_min, x_max, elapsed_h, 80))
        } else {
            None
        };
        let now_pnl = evaluate_theoretical_pnl_at(position, position.spot, 0.0);
        (Some(t0), hz, Some(now_pnl))
    } else {
        omitted.push("pre_expiry_tn".to_string());
        (None, None, None)
    };

    let mut greeks_higher_order_included = false;
    let portfolio_greeks = if policy.has(payoff_cap::GREEKS_FIRST_ORDER) {
        let (_, mut g) = evaluate_portfolio_at(position, position.spot, 0.0);
        if policy.has(payoff_cap::GREEKS_HIGHER_ORDER) {
            greeks_higher_order_included = true;
        } else {
            omitted.push("greeks_higher_order".to_string());
            g.vanna = 0.0;
            g.volga = 0.0;
            g.charm = 0.0;
            g.speed = 0.0;
            g.zomma = 0.0;
            g.color = 0.0;
        }
        Some(g)
    } else {
        omitted.push("greeks_first_order".to_string());
        None
    };

    let risk_analytics = if policy.has(payoff_cap::PROBABILITY_VAR) {
        let eff_ext = front_expiry_analysis
            .as_ref()
            .map(|f| f.extrema)
            .unwrap_or(sw.extrema);
        Some(compute_risk_analytics(
            position,
            &sw.vertices,
            sw.left_slope,
            eff_ext,
            is_multi_expiry,
        ))
    } else {
        omitted.push("probability_var".to_string());
        None
    };

    let margin = if policy.has(payoff_cap::MARGIN_REG_T) {
        let mut m = compute_margin(position, sw.extrema);
        if !policy.has(payoff_cap::MARGIN_PORTFOLIO_TIMS) {
            omitted.push("margin_portfolio_tims".to_string());
            m.active_mode = MarginMode::StrategyBasedRegT;
            m.active_margin = m.reg_t_margin;
            m.portfolio_margin = m.reg_t_margin;
            m.pm_savings_pct = 0.0;
            m.tims_shock_profile.clear();
        }
        Some(m)
    } else {
        omitted.push("margin_reg_t".to_string());
        None
    };

    let venue_report = if policy.has(payoff_cap::VENUE_ROUTING) {
        let mut v = analyze_venue_routing(position);
        if !policy.has(payoff_cap::BOX_FINANCING) {
            omitted.push("box_financing".to_string());
            v.box_financing = None;
        }
        Some(v)
    } else {
        omitted.push("venue_routing".to_string());
        None
    };

    let (comparison_summary, comparison_domain_pts) = match comparison {
        Some(comp_pos) if policy.has(payoff_cap::WHAT_IF_OVERLAY) => {
            policy.validate_position(comp_pos)?;
            let comp_sw = sweep_expiration_isolated(comp_pos);
            let comp_margin = compute_margin(comp_pos, comp_sw.extrema);
            let comp_venue = analyze_venue_routing(comp_pos);
            let (_, comp_greeks) = evaluate_portfolio_at(comp_pos, comp_pos.spot, 0.0);
            let comp_pop = if policy.has(payoff_cap::PROBABILITY_VAR) {
                Some(
                    compute_risk_analytics(
                        comp_pos,
                        &comp_sw.vertices,
                        comp_sw.left_slope,
                        comp_sw.extrema,
                        comp_pos.distinct_expirations_count() > 1,
                    )
                    .probability_of_profit,
                )
            } else {
                None
            };

            let base_margin_val = margin.as_ref().map(|m| m.active_margin).unwrap_or(0.0);
            let base_pop = risk_analytics.as_ref().map(|r| r.probability_of_profit);
            let base_g = portfolio_greeks.unwrap_or_default();

            let mut pts = Vec::with_capacity(comp_sw.vertices.len() + 2);
            pts.push(Point2D {
                x: x_min,
                y: evaluate_vertices_at(&comp_sw.vertices, comp_sw.left_slope, x_min),
            });
            for &v in &comp_sw.vertices {
                if v.spot > x_min && v.spot < x_max {
                    pts.push(Point2D {
                        x: v.spot,
                        y: v.pnl,
                    });
                }
            }
            pts.push(Point2D {
                x: x_max,
                y: evaluate_vertices_at(&comp_sw.vertices, comp_sw.left_slope, x_max),
            });

            let summary = ComparisonSummary {
                comparison_strategy_name: comp_venue.recognized_strategy,
                net_cash_flow: comp_sw.net_cash_flow,
                extrema: comp_sw.extrema,
                breakevens: comp_sw.breakevens,
                active_margin: comp_margin.active_margin,
                probability_of_profit: comp_pop,
                delta_net_cash_flow: comp_sw.net_cash_flow - sw.net_cash_flow,
                delta_margin: comp_margin.active_margin - base_margin_val,
                delta_pop: match (comp_pop, base_pop) {
                    (Some(c), Some(b)) => Some(c - b),
                    _ => None,
                },
                delta_portfolio_delta: comp_greeks.delta - base_g.delta,
                delta_portfolio_theta: comp_greeks.theta - base_g.theta,
                delta_portfolio_vega: comp_greeks.vega - base_g.vega,
            };
            (Some(summary), pts)
        }
        Some(_) => {
            omitted.push("what_if_overlay".to_string());
            (None, Vec::new())
        }
        None => (None, Vec::new()),
    };

    let chart_geometry = if policy.has(payoff_cap::CHART_GEOMETRY) {
        let t0_slice = t0_curve.as_deref().unwrap_or(&[]);
        let hz_slice = horizon_curve.as_deref().unwrap_or(&[]);
        Some(build_chart_geometry(
            position,
            &sw.vertices,
            sw.left_slope,
            &breakevens,
            t0_slice,
            hz_slice,
            &comparison_domain_pts,
            viewport,
        ))
    } else {
        omitted.push("chart_geometry".to_string());
        None
    };

    Ok(StrategyAnalysisReport {
        symbol: position.symbol.clone(),
        spot: position.spot,
        entitlement_tier: policy.tier,
        omitted_by_policy: omitted,
        net_cash_flow: sw.net_cash_flow,
        total_fees: sw.total_fees,
        spot_pnl_expiration,
        spot_pnl_now,
        is_multi_expiry,
        distinct_expirations,
        left_slope: sw.left_slope,
        right_slope: sw.right_slope,
        vertices: sw.vertices,
        breakevens,
        extrema,
        front_expiry_analysis,
        t0_curve,
        horizon_curve,
        portfolio_greeks,
        greeks_higher_order_included,
        risk_analytics,
        margin,
        venue_report,
        comparison: comparison_summary,
        chart_geometry,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leg(
        right: OptionRight,
        side: Side,
        strike: f64,
        price: f64,
        ratio: u32,
        tau: f64,
    ) -> OptionLegSpec {
        OptionLegSpec {
            contract_id: format!("TEST-{strike}"),
            right,
            side,
            exercise_style: ExerciseStyle::European,
            strike,
            expiration_iso: if (tau - 0.1).abs() < 0.02 {
                "2027-01-05".to_string()
            } else {
                "2027-03-06".to_string()
            },
            time_to_expiry_years: tau,
            ratio,
            multiplier: 100.0,
            cash_in_lieu: 0.0,
            bid: price,
            ask: price,
            entry_price: price,
            implied_volatility: Some(0.20),
        }
    }

    fn base_pos(option_legs: Vec<OptionLegSpec>) -> StrategyPosition {
        StrategyPosition {
            symbol: "TEST".to_string(),
            spot: 100.0,
            package_quantity: 1,
            option_legs,
            underlying_legs: Vec::new(),
            fill_policy: FillPolicy::CustomEntry,
            ..Default::default()
        }
    }

    #[test]
    fn test_long_call_exact_sweep_breakeven_extrema() {
        let pos = base_pos(vec![leg(OptionRight::Call, Side::Long, 100.0, 4.5, 1, 0.1)]);
        let sw = sweep_expiration_isolated(&pos);
        assert!((sw.net_cash_flow - (-450.0)).abs() < 1e-9);
        assert_eq!(sw.breakevens, vec![BreakevenEvent::Point { spot: 104.5 }]);
        assert_eq!(sw.extrema.max_profit, Extremum::Unlimited);
        assert_eq!(
            sw.extrema.max_loss,
            Extremum::Bounded {
                pnl: -450.0,
                spot: 0.0,
                at_zero_boundary: true
            }
        );
        assert!((evaluate_vertices_at(&sw.vertices, sw.left_slope, 120.0) - 1550.0).abs() < 1e-9);
    }

    #[test]
    fn test_short_call_exact_sweep_and_unlimited_loss() {
        let pos = base_pos(vec![leg(OptionRight::Call, Side::Short, 100.0, 4.5, 1, 0.1)]);
        let sw = sweep_expiration_isolated(&pos);
        assert!((sw.net_cash_flow - 450.0).abs() < 1e-9);
        assert_eq!(sw.breakevens, vec![BreakevenEvent::Point { spot: 104.5 }]);
        assert_eq!(sw.extrema.max_loss, Extremum::Unlimited);
        assert_eq!(
            sw.extrema.max_profit,
            Extremum::Bounded {
                pnl: 450.0,
                spot: 0.0,
                at_zero_boundary: true
            }
        );
    }

    #[test]
    fn test_long_put_zero_boundary_profit() {
        let pos = base_pos(vec![leg(OptionRight::Put, Side::Long, 100.0, 3.25, 1, 0.1)]);
        let sw = sweep_expiration_isolated(&pos);
        assert_eq!(sw.breakevens, vec![BreakevenEvent::Point { spot: 96.75 }]);
        assert_eq!(
            sw.extrema.max_profit,
            Extremum::Bounded {
                pnl: 9675.0,
                spot: 0.0,
                at_zero_boundary: true
            }
        );
        assert_eq!(
            sw.extrema.max_loss,
            Extremum::Bounded {
                pnl: -325.0,
                spot: 100.0,
                at_zero_boundary: false
            }
        );
    }

    #[test]
    fn test_short_put_zero_boundary_loss() {
        let pos = base_pos(vec![leg(OptionRight::Put, Side::Short, 50.0, 2.0, 1, 0.1)]);
        let sw = sweep_expiration_isolated(&pos);
        assert_eq!(
            sw.extrema.max_loss,
            Extremum::Bounded {
                pnl: -4800.0,
                spot: 0.0,
                at_zero_boundary: true
            }
        );
        assert_eq!(sw.breakevens, vec![BreakevenEvent::Point { spot: 48.0 }]);
    }

    #[test]
    fn test_far_right_open_ray_breakeven_no_tail_probe_bug() {
        // POC TailProbe=1000m failed when breakeven occurred past maxStrike + 1000.
        // Construct a position whose right breakeven sits at S = 75,500!
        let mut pos = base_pos(vec![leg(OptionRight::Call, Side::Long, 100.0, 754.0, 1, 0.1)]);
        pos.spot = 750.0;
        let sw = sweep_expiration_isolated(&pos);
        // 100 + 754 = 854. Now use huge debit via equity short + deep ratio call to push BE > 50,000:
        let pos_huge = StrategyPosition {
            symbol: "BRK".to_string(),
            spot: 5000.0,
            option_legs: vec![leg(OptionRight::Call, Side::Long, 1000.0, 52000.0, 1, 0.1)],
            ..Default::default()
        };
        let sw2 = sweep_expiration_isolated(&pos_huge);
        assert_eq!(sw2.breakevens, vec![BreakevenEvent::Point { spot: 53000.0 }]);
        assert!(!sw.breakevens.is_empty());
    }

    #[test]
    fn test_flat_zero_pnl_breakeven_range_detected() {
        // Synthetic zero-cost collar / box priced exactly at intrinsic parity where flat segment equals 0.00!
        // Bull Call 90/110 bought for 0.00 with 90C entry 10.0 and 110C entry 10.0 -> below 90 P&L is 0.0 flat!
        let pos = base_pos(vec![
            leg(OptionRight::Call, Side::Long, 90.0, 10.0, 1, 0.1),
            leg(OptionRight::Call, Side::Short, 110.0, 10.0, 1, 0.1),
        ]);
        let sw = sweep_expiration_isolated(&pos);
        assert_eq!(
            sw.breakevens,
            vec![BreakevenEvent::Range {
                start: 0.0,
                end: 90.0
            }]
        );
    }

    #[test]
    fn test_adjacent_flat_ranges_coalesce_cleanly() {
        // Test breakeven solver coalescing contiguous Range segments cleanly
        let mut out = Vec::new();
        let verts = vec![
            CurveVertex { spot: 0.0, pnl: 0.0, slope_right: 0.0 },
            CurveVertex { spot: 90.0, pnl: 0.0, slope_right: 0.0 },
            CurveVertex { spot: 110.0, pnl: 0.0, slope_right: 1.0 },
            CurveVertex { spot: 120.0, pnl: 10.0, slope_right: 1.0 },
        ];
        breakeven::solve_breakevens_into(&verts, 0.0, PriceDomainMode::NonNegativeSpot, &mut out);
        assert_eq!(out, vec![BreakevenEvent::Range { start: 0.0, end: 110.0 }]);
    }

    #[test]
    fn test_iron_condor_exact_metrics_and_margin() {
        let pos = base_pos(vec![
            leg(OptionRight::Put, Side::Long, 90.0, 0.80, 1, 0.1),
            leg(OptionRight::Put, Side::Short, 95.0, 1.90, 1, 0.1),
            leg(OptionRight::Call, Side::Short, 105.0, 1.85, 1, 0.1),
            leg(OptionRight::Call, Side::Long, 110.0, 0.75, 1, 0.1),
        ]);
        let sw = sweep_expiration_isolated(&pos);
        // Credit = (1.90 - 0.80 + 1.85 - 0.75) * 100 = 2.20 * 100 = 220
        assert!((sw.net_cash_flow - 220.0).abs() < 1e-6);
        // Max wing = 5.00 * 100 = 500 -> max loss = -280
        assert!(matches!(sw.extrema.max_profit, Extremum::Bounded { pnl, .. } if (pnl - 220.0).abs() < 1e-6));
        assert!(matches!(sw.extrema.max_loss, Extremum::Bounded { pnl, .. } if (pnl + 280.0).abs() < 1e-6));
        assert_eq!(sw.breakevens.len(), 2);
        let policy = EntitlementPolicy::floor_institutional();
        let m = compute_margin_isolated(&pos, &policy).unwrap();
        assert!((m.reg_t_margin - 280.0).abs() < 1e-6);
    }

    #[test]
    fn test_unbounded_signed_negative_spot_futures() {
        // Short Put + Long Call straddle or Long Put on negative WTI crude spot (-37.63)
        let mut pos = StrategyPosition {
            symbol: "CL_FUT".to_string(),
            spot: -10.0,
            domain_mode: PriceDomainMode::UnboundedSigned,
            underlying_class: UnderlyingClass::Futures,
            option_legs: vec![OptionLegSpec {
                contract_id: "CL-10P".to_string(),
                right: OptionRight::Put,
                side: Side::Long,
                exercise_style: ExerciseStyle::European,
                strike: 10.0,
                expiration_iso: "2027-01-05".into(),
                time_to_expiry_years: 0.1,
                ratio: 1,
                multiplier: 1000.0,
                cash_in_lieu: 0.0,
                bid: 22.0,
                ask: 22.0,
                entry_price: 22.0,
                implied_volatility: Some(0.35),
            }],
            ..Default::default()
        };
        let sw = sweep_expiration_isolated(&pos);
        assert_eq!(sw.extrema.max_profit, Extremum::Unlimited);
        assert_eq!(sw.breakevens, vec![BreakevenEvent::Point { spot: -12.0 }]);
        assert!((evaluate_vertices_at(&sw.vertices, sw.left_slope, -30.0) - 18000.0).abs() < 1e-6);

        // Add Long Future at -10.0: 0 upfront option premium outlay
        pos.underlying_legs.push(UnderlyingLegSpec {
            symbol: "CL_FUT".to_string(),
            kind: UnderlyingKind::Future,
            side: Side::Long,
            units: 1.0,
            multiplier: 1000.0,
            entry_price: -10.0,
            bid: None,
            ask: None,
        });
        let sw2 = sweep_expiration_isolated(&pos);
        // Future doesn't deduct entry from net_cash_flow
        assert!((sw2.net_cash_flow - (-22000.0)).abs() < 1e-6);
        assert!((evaluate_vertices_at(&sw2.vertices, sw2.left_slope, -30.0) - evaluate_naive_expiration(&pos, -30.0)).abs() < 1e-6);
    }

    #[test]
    fn test_corporate_action_adjusted_deliverable_133_plus_cash_in_lieu() {
        let mut opt = leg(OptionRight::Call, Side::Long, 50.0, 3.0, 1, 0.1);
        opt.multiplier = 133.0;
        opt.cash_in_lieu = 665.0; // $5.00/sh cash-in-lieu -> effective strike = 45.0
        let pos = base_pos(vec![opt]);
        let sw = sweep_expiration_isolated(&pos);
        // At S=48, intrinsic = (48 - 45) = 3, minus prem 3 = 0 -> breakeven at 48.0!
        assert_eq!(sw.breakevens, vec![BreakevenEvent::Point { spot: 48.0 }]);
        assert!((evaluate_vertices_at(&sw.vertices, sw.left_slope, 60.0) - (15.0 - 3.0) * 133.0).abs() < 1e-6);
    }

    #[test]
    fn test_fees_and_fill_policy_spread_fraction() {
        let mut opt = leg(OptionRight::Call, Side::Long, 100.0, 0.0, 2, 0.1);
        opt.bid = 4.00;
        opt.ask = 4.40;
        let mut pos = base_pos(vec![opt]);
        pos.package_quantity = 3; // 6 contracts total
        pos.fill_policy = FillPolicy::SpreadFraction(0.25); // 4.40 - 0.25*(0.40) = 4.30
        pos.fees = FeeSchedule {
            per_option_contract: 0.65,
            per_share_or_future: 0.0,
            per_order_fee: 1.50,
            order_count: 1,
            ..Default::default()
        };
        let sw = sweep_expiration_isolated(&pos);
        let expected_fees = 6.0 * 0.65 + 1.50;
        assert!((sw.total_fees - expected_fees).abs() < 1e-9);
        assert!((sw.net_cash_flow - (-600.0 * 4.30 - expected_fees)).abs() < 1e-6);
    }

    #[test]
    fn test_fee_models_per_contract_per_order_and_breakeven_shift() {
        let mut pos = StrategyPosition {
            symbol: "SPY".to_string(),
            spot: 100.0,
            fill_policy: FillPolicy::CustomEntry,
            option_legs: vec![
                leg(OptionRight::Put, Side::Long, 90.0, 0.30, 1, 0.1),
                leg(OptionRight::Put, Side::Short, 95.0, 0.80, 1, 0.1),
                leg(OptionRight::Call, Side::Short, 105.0, 0.90, 1, 0.1),
                leg(OptionRight::Call, Side::Long, 110.0, 0.35, 1, 0.1),
            ],
            ..Default::default()
        };

        // 1. None disables fees without losing configured rates
        pos.fees = FeeSchedule {
            model: FeeModel::None,
            per_option_contract: 0.42,
            per_share_or_future: 0.005,
            per_order_fee: 4.95,
            order_count: 4,
        };
        let sw_none = sweep_expiration_isolated(&pos);
        assert_eq!(sw_none.total_fees, 0.0);
        assert!((sw_none.net_cash_flow - 105.0).abs() < 1e-9);
        assert_eq!(
            sw_none.breakevens,
            vec![
                BreakevenEvent::Point { spot: 93.95 },
                BreakevenEvent::Point { spot: 106.05 },
            ]
        );

        // 2. PerContract ignores per_order_fee & order_count; tests uneven ratios + package qty
        pos.fees.model = FeeModel::PerContract;
        pos.option_legs[1].ratio = 2; // 5 contracts total * pkg 2 = 10 contracts
        pos.package_quantity = 2;
        let sw_pc = sweep_expiration_isolated(&pos);
        assert!((sw_pc.total_fees - 10.0 * 0.42).abs() < 1e-9);
        pos.option_legs[1].ratio = 1;
        pos.package_quantity = 1;

        // 3. PerOrder scales strictly by order_count (1 COB vs 4 legged vs 8 round-trip)
        pos.fees.model = FeeModel::PerOrder;
        pos.fees.order_count = 1;
        let sw_1_ord = sweep_expiration_isolated(&pos);
        assert!((sw_1_ord.total_fees - 4.95).abs() < 1e-9);

        pos.fees.order_count = 4;
        let sw_4_ord = sweep_expiration_isolated(&pos);
        assert!((sw_4_ord.total_fees - 19.80).abs() < 1e-9);
        assert!((sw_4_ord.net_cash_flow - (105.0 - 19.80)).abs() < 1e-9);
        // Net credit drops from $105.00 to $85.20 ($0.852/share), shifting BEs inward from 93.95/106.05 -> 94.148/105.852
        match (&sw_4_ord.breakevens[0], &sw_4_ord.breakevens[1]) {
            (BreakevenEvent::Point { spot: lo }, BreakevenEvent::Point { spot: hi }) => {
                assert!((*lo - 94.148).abs() < 1e-6);
                assert!((*hi - 105.852).abs() < 1e-6);
            }
            other => panic!("Unexpected breakevens: {other:?}"),
        }

        pos.fees.order_count = 8;
        let sw_8_ord = sweep_expiration_isolated(&pos);
        assert!((sw_8_ord.total_fees - 39.60).abs() < 1e-9);

        // 4. PerContractAndOrder combines both components cleanly
        pos.fees.model = FeeModel::PerContractAndOrder;
        pos.fees.order_count = 2;
        let sw_both = sweep_expiration_isolated(&pos);
        let expected_both = 4.0 * 0.42 + 2.0 * 4.95;
        assert!((sw_both.total_fees - expected_both).abs() < 1e-9);
    }

    #[test]
    fn test_fee_schedule_legacy_flat_ticket_json_compat() {
        let json_legacy = r#"{"perOptionContract": 0.65, "flatTicketFee": 1.50}"#;
        let sched: FeeSchedule = serde_json::from_str(json_legacy).expect("legacy FeeSchedule JSON parses");
        assert_eq!(sched.model, FeeModel::PerContractAndOrder);
        assert_eq!(sched.order_count, 1);
        assert!((sched.per_option_contract - 0.65).abs() < 1e-9);
        assert!((sched.per_order_fee - 1.50).abs() < 1e-9);

        let mut pos = base_pos(vec![leg(OptionRight::Call, Side::Long, 100.0, 2.0, 2, 0.1)]);
        pos.fees = sched;
        assert!((pos.total_fees() - (2.0 * 0.65 + 1.50)).abs() < 1e-9);
    }

    #[test]
    fn test_box_spread_constant_payoff_and_implied_financing() {
        // Long Box 580/600 on 90D tenor (tau = 0.25): par = 2000, debit = 1975 -> r_cont = ln(2000/1975)/0.25
        let pos = StrategyPosition {
            symbol: "SPX".to_string(),
            spot: 590.0,
            fill_policy: FillPolicy::CustomEntry,
            rate_curve: vec![RatePoint {
                tenor_years: 0.25,
                rate: 0.045,
            }],
            option_legs: vec![
                leg(OptionRight::Call, Side::Long, 580.0, 22.00, 1, 0.25),
                leg(OptionRight::Put, Side::Short, 580.0, 10.00, 1, 0.25),
                leg(OptionRight::Call, Side::Short, 600.0, 10.25, 1, 0.25),
                leg(OptionRight::Put, Side::Long, 600.0, 18.00, 1, 0.25),
            ],
            ..Default::default()
        };
        let sw = sweep_expiration_isolated(&pos);
        // Net debit = (22 - 10 - 10.25 + 18) * 100 = 19.75 * 100 = 1975 -> Payoff at ALL spots = 2000 - 1975 = +25
        for s in [100.0, 580.0, 590.0, 600.0, 900.0] {
            assert!((evaluate_vertices_at(&sw.vertices, sw.left_slope, s) - 25.0).abs() < 1e-6);
        }
        let report = analyze_venue_routing(&pos);
        let box_m = report.box_financing.expect("box financing detected");
        assert!(!box_m.is_borrowing_short_box);
        let expected_r = (2000.0_f64 / 1975.0_f64).ln() / 0.25;
        assert!((box_m.implied_rate_cont - expected_r).abs() < 1e-9);
    }

    #[test]
    fn test_multi_expiry_calendar_and_diagonal_do_not_refuse() {
        let mut pos = base_pos(vec![
            leg(OptionRight::Call, Side::Short, 100.0, 2.20, 1, 30.0 / 365.0),
            leg(OptionRight::Call, Side::Long, 100.0, 3.90, 1, 60.0 / 365.0),
        ]);
        pos.spot = 100.0;
        let policy = EntitlementPolicy::floor_institutional();
        let report = analyze_strategy(&pos, None, ViewportRect::default(), &policy).unwrap();
        assert!(report.is_multi_expiry);
        let front = report.front_expiry_analysis.expect("front expiry slice present");
        assert!(!front.curve.is_empty());
        assert!(!front.breakevens.is_empty());
        // Peak P&L of ATM long calendar occurs very close to strike 100 at front expiry
        if let Extremum::Bounded { pnl, spot, .. } = front.extrema.max_profit {
            assert!(pnl > 0.0);
            assert!((spot - 100.0).abs() < 4.0);
        } else {
            panic!("Expected bounded calendar peak");
        }
    }

    #[test]
    fn test_sweep_line_1000_legs_parity_with_naive_oracle() {
        let mut legs = Vec::with_capacity(1000);
        for i in 0..1000usize {
            let right = if i % 2 == 0 {
                OptionRight::Call
            } else {
                OptionRight::Put
            };
            let side = if i % 3 == 0 { Side::Short } else { Side::Long };
            let strike = 50.0 + (i % 120) as f64 * 1.5;
            let price = 1.25 + (i % 9) as f64 * 0.4;
            legs.push(leg(right, side, strike, price, ((i % 3) + 1) as u32, 0.1));
        }
        let mut pos = base_pos(legs);
        pos.underlying_legs.push(UnderlyingLegSpec {
            symbol: "TEST".into(),
            kind: UnderlyingKind::Equity,
            side: Side::Long,
            units: 120.0,
            multiplier: 1.0,
            entry_price: 98.5,
            bid: None,
            ask: None,
        });
        let sw = sweep_expiration_isolated(&pos);
        for probe in [0.0, 40.0, 50.0, 77.7, 100.0, 150.0, 229.5, 400.0, 2500.0] {
            let fast = evaluate_vertices_at(&sw.vertices, sw.left_slope, probe);
            let oracle = evaluate_naive_expiration(&pos, probe);
            assert!(
                (fast - oracle).abs() < 1e-6,
                "Mismatch at {probe}: fast={fast} vs oracle={oracle}"
            );
        }
    }

    #[test]
    fn test_all_35_presets_compose_cleanly_including_16_and_100_legs() {
        let chain = demo_market_chain("SPY");
        let presets = [
            StrategyPreset::LongCall,
            StrategyPreset::ShortCall,
            StrategyPreset::LongPut,
            StrategyPreset::ShortPut,
            StrategyPreset::BullCallSpread,
            StrategyPreset::BearPutSpread,
            StrategyPreset::BullPutCreditSpread,
            StrategyPreset::BearCallCreditSpread,
            StrategyPreset::Straddle,
            StrategyPreset::Strangle,
            StrategyPreset::Guts,
            StrategyPreset::Strip,
            StrategyPreset::Strap,
            StrategyPreset::CallButterfly,
            StrategyPreset::BrokenWingButterfly,
            StrategyPreset::Condor,
            StrategyPreset::IronButterfly,
            StrategyPreset::IronCondor,
            StrategyPreset::JadeLizard,
            StrategyPreset::Seagull,
            StrategyPreset::CallRatioBackspread,
            StrategyPreset::PutRatioBackspread,
            StrategyPreset::ChristmasTree,
            StrategyPreset::CoveredCall,
            StrategyPreset::MarriedPut,
            StrategyPreset::Collar,
            StrategyPreset::SyntheticLong,
            StrategyPreset::Conversion,
            StrategyPreset::BoxSpread,
            StrategyPreset::CalendarSpread,
            StrategyPreset::DiagonalSpread,
            StrategyPreset::DoubleDiagonal,
            StrategyPreset::JellyRoll,
            StrategyPreset::Cboe16LegCobStrip,
            StrategyPreset::Floor99LegVolStrip,
        ];
        for p in presets {
            let pos = compose_preset(&chain, p, None, 0).expect("preset compose succeeds");
            let sw = sweep_expiration_isolated(&pos);
            assert!(!sw.vertices.is_empty());
            if p == StrategyPreset::Cboe16LegCobStrip {
                assert_eq!(pos.option_legs.len() + pos.underlying_legs.len(), 16);
                let vr = analyze_venue_routing(&pos);
                let cboe = vr.venues.iter().find(|v| v.venue_code == "CBOE_COB").unwrap();
                assert_eq!(cboe.status, VenueStatus::EligibleElectronic);
            }
            if p == StrategyPreset::Floor99LegVolStrip {
                assert_eq!(pos.option_legs.len() + pos.underlying_legs.len(), 100);
                let vr = analyze_venue_routing(&pos);
                let cboe_cob = vr.venues.iter().find(|v| v.venue_code == "CBOE_COB").unwrap();
                let cboe_flr = vr.venues.iter().find(|v| v.venue_code == "CBOE_FLOOR").unwrap();
                assert_eq!(cboe_cob.status, VenueStatus::IneligibleExceedsLimit);
                assert_eq!(cboe_flr.status, VenueStatus::FloorExecutionRequired);
            }
        }
    }

    #[test]
    fn test_gcd_ratio_normalization_and_venue_limits() {
        let mut pos = base_pos(vec![
            leg(OptionRight::Call, Side::Long, 95.0, 6.0, 2, 0.1),
            leg(OptionRight::Call, Side::Short, 100.0, 3.0, 4, 0.1),
            leg(OptionRight::Call, Side::Long, 105.0, 1.2, 2, 0.1),
        ]);
        let vr = analyze_venue_routing(&pos);
        assert_eq!(vr.gcd_factor, 2);
        assert_eq!(vr.canonical_ratio_signature, "1:2:1");
        let reduced = normalize_position_ratios(&mut pos);
        assert_eq!(reduced, 2);
        assert_eq!(pos.package_quantity, 2);
        assert_eq!(pos.option_legs.iter().map(|l| l.ratio).collect::<Vec<_>>(), vec![1, 2, 1]);
    }

    #[test]
    fn test_entitlement_isolation_and_rbac_gating() {
        let chain = demo_market_chain("SPY");
        let dma = EntitlementPolicy::dma_basic();
        let cob = EntitlementPolicy::electronic_cob();
        let floor = EntitlementPolicy::floor_institutional();

        // 16-leg COB denied on DMA Basic, allowed on COB
        let pos16 = compose_preset(&chain, StrategyPreset::Cboe16LegCobStrip, None, 0).unwrap();
        assert!(matches!(
            analyze_strategy(&pos16, None, ViewportRect::default(), &dma),
            Err(PayoffError::EntitlementDenied { .. })
        ));
        assert!(analyze_strategy(&pos16, None, ViewportRect::default(), &cob).is_ok());

        // 100-leg Floor denied on COB (max 16 + no FLOOR_PAR_QOO), allowed on Floor Institutional
        let pos100 = compose_preset(&chain, StrategyPreset::Floor99LegVolStrip, None, 0).unwrap();
        assert!(matches!(
            analyze_strategy(&pos100, None, ViewportRect::default(), &cob),
            Err(PayoffError::EntitlementDenied { .. })
        ));
        assert!(analyze_strategy(&pos100, None, ViewportRect::default(), &floor).is_ok());

        // Multi-expiry Calendar denied on DMA Basic
        let cal = compose_preset(&chain, StrategyPreset::CalendarSpread, None, 0).unwrap();
        assert!(matches!(
            analyze_strategy(&cal, None, ViewportRect::default(), &dma),
            Err(PayoffError::EntitlementDenied { .. })
        ));

        // 4-leg Iron Condor on DMA Basic masks higher-order Greeks, Portfolio Margin, POP/VaR, What-If
        let ic = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
        let rep = analyze_strategy(&ic, Some(&ic), ViewportRect::default(), &dma).unwrap();
        assert!(!rep.greeks_higher_order_included);
        assert!(rep.risk_analytics.is_none());
        assert!(rep.comparison.is_none());
        assert!(rep.venue_report.is_none());
        assert!(rep.omitted_by_policy.contains(&"what_if_overlay".to_string()));
        assert!(rep.omitted_by_policy.contains(&"margin_portfolio_tims".to_string()));
        let g = rep.portfolio_greeks.unwrap();
        assert_eq!(g.vanna, 0.0);
        assert_eq!(g.color, 0.0);
    }

    #[test]
    fn test_chart_geometry_polygons_and_ticks() {
        let chain = demo_market_chain("SPY");
        let ic = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
        let geom = compute_geometry_isolated(&ic, ViewportRect::default());
        assert!(!geom.expiration_polyline.is_empty());
        assert!(!geom.profit_polygons.is_empty());
        assert!(!geom.loss_polygons.is_empty());
        assert_eq!(geom.breakeven_markers.len(), 2);
        assert!(!geom.axes.x_ticks.is_empty());
        assert!(!geom.axes.y_ticks.is_empty());
    }

    #[test]
    fn test_interop_v1_round_trip_and_validation() {
        let chain = demo_market_chain("SPY");
        let ic = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
        let exported = export_interop_v1(&ic, "2026-12-06T12:00:00Z").unwrap();
        assert_eq!(exported.schema_version, "1.0");
        assert_eq!(exported.legs.len(), 4);
        let imported = import_interop_v1(&exported).unwrap();
        assert_eq!(imported.option_legs.len(), 4);
        let sw1 = sweep_expiration_isolated(&ic);
        let sw2 = sweep_expiration_isolated(&imported);
        assert!((sw1.net_cash_flow - sw2.net_cash_flow).abs() < 1e-6);
    }

    #[test]
    fn test_risk_alerts_pin_and_ex_dividend_early_call() {
        let pos = StrategyPosition {
            symbol: "DIVTEST".to_string(),
            spot: 150.0,
            discrete_dividends: vec![DiscreteDividend {
                time_years: 2.0 / 365.0,
                amount: 4.50,
            }],
            option_legs: vec![OptionLegSpec {
                contract_id: "DIV-110C".to_string(),
                right: OptionRight::Call,
                side: Side::Short,
                exercise_style: ExerciseStyle::American,
                strike: 110.0,
                expiration_iso: "2026-12-20".into(),
                time_to_expiry_years: 10.0 / 365.0,
                ratio: 1,
                multiplier: 100.0,
                cash_in_lieu: 0.0,
                bid: 40.1,
                ask: 40.3,
                entry_price: 40.1,
                implied_volatility: Some(0.22),
            }],
            ..Default::default()
        };
        let sw = sweep_expiration_isolated(&pos);
        let risk = compute_risk_analytics(&pos, &sw.vertices, sw.left_slope, sw.extrema, false);
        assert!(risk
            .alerts
            .iter()
            .any(|a| a.kind == AlertKind::ExDividendCallAssignment));
    }

    #[test]
    fn test_preset_from_str_loose_casing() {
        assert_eq!(StrategyPreset::from_str_loose("IronCondor"), Some(StrategyPreset::IronCondor));
        assert_eq!(StrategyPreset::from_str_loose("ironCondor"), Some(StrategyPreset::IronCondor));
        assert_eq!(StrategyPreset::from_str_loose("iron_condor"), Some(StrategyPreset::IronCondor));
        assert_eq!(StrategyPreset::from_str_loose("Floor99LegVolStrip"), Some(StrategyPreset::Floor99LegVolStrip));
        assert_eq!(StrategyPreset::from_str_loose("Cboe16LegCobStrip"), Some(StrategyPreset::Cboe16LegCobStrip));
    }

    #[test]
    fn test_analytical_pop_and_ev_bounds() {
        let chain = demo_market_chain("SPY");
        let mut ic = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
        ic.fill_policy = FillPolicy::Mid;
        let policy = EntitlementPolicy::floor_institutional();
        let risk = compute_risk_isolated(&ic, &policy).unwrap();
        assert!(
            risk.probability_of_profit > 0.10 && risk.probability_of_profit < 0.90,
            "Unexpected POP: {}",
            risk.probability_of_profit
        );
        assert!(risk.var_95 >= 0.0 && risk.cvar_95 >= risk.var_95);
        assert!(risk.var_99 >= risk.var_95 && risk.cvar_99 >= risk.var_99);
    }
}
