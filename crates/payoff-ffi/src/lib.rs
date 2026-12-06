use payoff_core::entitlements::payoff_cap;
use payoff_core::geometry::{ViewportRect, build_chart_geometry};
use payoff_core::margin::compute_margin;
use payoff_core::models::{
    BreakevenEvent, CompactLeg, ExerciseStyle, Extremum, FillPolicy, MarginMode, OptionLegSpec,
    OptionRight, PayoffError, PayoffScratch, PriceDomainMode, RatePoint, Side, StrategyPosition,
    UnderlyingClass, UnderlyingKind, UnderlyingLegSpec,
};
use payoff_core::sweep::evaluate_compact_with_scratch;
use payoff_core::venue::{VenueStatus, analyze_venue_routing};
use payoff_core::{EntitlementPolicy, SeatTier, compute_risk_analytics};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

pub const PAYOFF_OK: i32 = 0;
pub const PAYOFF_ERR_NULL_PTR: i32 = -1;
pub const PAYOFF_ERR_INVALID_INPUT: i32 = -2;
pub const PAYOFF_ERR_BUFFER_TOO_SMALL: i32 = -3;
pub const PAYOFF_ERR_ENTITLEMENT_DENIED: i32 = -4;
pub const PAYOFF_ERR_PANIC: i32 = -99;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffCompactLegC {
    pub is_option: u8,
    pub right: u8,
    pub side: u8,
    pub is_future: u8,
    pub _pad0: u32,
    pub strike: f64,
    pub effective_premium: f64,
    pub scale: f64,
    pub cash_in_lieu_per_unit: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffEntitlementPolicyC {
    pub capability_mask: u32,
    pub max_legs: u16,
    pub tier: u8,
    pub _pad0: u8,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffConfigC {
    pub spot: f64,
    pub total_fees: f64,
    pub risk_free_rate: f64,
    pub dividend_yield: f64,
    pub historical_volatility: f64,
    pub time_to_expiry_years: f64,
    pub domain_mode: u8,
    pub underlying_class: u8,
    pub margin_mode: u8,
    pub _pad0: [u8; 5],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffSummaryC {
    pub net_cash_flow: f64,
    pub left_slope: f64,
    pub right_slope: f64,
    pub pnl_at_zero: f64,
    pub max_profit: f64,
    pub max_loss: f64,
    pub max_profit_unlimited: u8,
    pub max_loss_unlimited: u8,
    pub breakeven_count: u16,
    pub unique_kinks: u32,
    pub reg_t_margin: f64,
    pub portfolio_margin: f64,
    pub probability_of_profit: f64,
    pub expected_value: f64,
    pub var_95: f64,
    pub cvar_95: f64,
    pub breakevens: [f64; 16],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffPoint2DC {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffViewportC {
    pub width: f64,
    pub height: f64,
    pub pad_left: f64,
    pub pad_right: f64,
    pub pad_top: f64,
    pub pad_bottom: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffGeometryStatsC {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub zero_line_y: f64,
    pub spot_line_x: f64,
    pub has_spot_line: u8,
    pub _pad0: [u8; 3],
    pub polyline_len: u32,
    pub profit_vertex_count: u32,
    pub loss_vertex_count: u32,
    pub breakeven_marker_count: u32,
    pub profit_polygon_count: u32,
    pub loss_polygon_count: u32,
    pub _pad1: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct PayoffVenueSummaryC {
    pub total_legs: u32,
    pub gcd_factor: u32,
    pub cboe_cob_status: u8,
    pub cboe_floor_status: u8,
    pub box_cob_status: u8,
    pub box_qoo_status: u8,
    pub nyse_pillar_status: u8,
    pub nasdaq_ise_status: u8,
    pub nasdaq_phlx_status: u8,
    pub cme_uds_status: u8,
    pub is_box_spread: u8,
    pub _pad0: [u8; 7],
    pub box_implied_rate: f64,
    pub box_spread_bps: f64,
}

pub struct PayoffEngineHandle {
    compact_buf: Vec<CompactLeg>,
    scratch: PayoffScratch,
}

impl PayoffEngineHandle {
    fn new() -> Self {
        Self {
            compact_buf: Vec::with_capacity(128),
            scratch: PayoffScratch::with_capacity(128),
        }
    }
}

fn to_core_policy(p: *const PayoffEntitlementPolicyC) -> EntitlementPolicy {
    if p.is_null() {
        return EntitlementPolicy::floor_institutional();
    }
    let raw = unsafe { *p };
    let tier = match raw.tier {
        0 => SeatTier::DmaBasic,
        1 => SeatTier::ElectronicCob,
        2 => SeatTier::FloorInstitutional,
        _ => SeatTier::Custom,
    };
    EntitlementPolicy {
        schema_version: "1.0".to_string(),
        seat_id: None,
        tier,
        max_legs: raw.max_legs.max(1),
        payoff_mask: raw.capability_mask,
        greeks_mask: raw.capability_mask,
        payoff_capabilities: Vec::new(),
        greeks_capabilities: Vec::new(),
    }
}

fn fill_compact_slice(legs: &[PayoffCompactLegC], dst: &mut Vec<CompactLeg>) {
    dst.clear();
    for l in legs {
        dst.push(CompactLeg {
            is_option: l.is_option,
            right: l.right,
            side: l.side,
            is_future: l.is_future,
            strike: l.strike,
            effective_premium: l.effective_premium,
            scale: l.scale,
            cash_in_lieu_per_unit: l.cash_in_lieu_per_unit,
        });
    }
}

fn position_from_compact(legs: &[PayoffCompactLegC], cfg: &PayoffConfigC, is_futures_hint: bool) -> StrategyPosition {
    let mut opt_legs = Vec::new();
    let mut und_legs = Vec::new();
    let base_tau = cfg.time_to_expiry_years.max(1.0 / 365.0);
    let uclass = match cfg.underlying_class {
        1 => UnderlyingClass::BroadIndex,
        2 => UnderlyingClass::Futures,
        _ if is_futures_hint => UnderlyingClass::Futures,
        _ => UnderlyingClass::EquityOrEtf,
    };
    let domain = if cfg.domain_mode == 1 {
        PriceDomainMode::UnboundedSigned
    } else {
        PriceDomainMode::NonNegativeSpot
    };
    let margin_mode = if cfg.margin_mode == 1 {
        MarginMode::PortfolioMarginTims
    } else {
        MarginMode::StrategyBasedRegT
    };

    for (idx, l) in legs.iter().enumerate() {
        let side = if l.side == 0 { Side::Long } else { Side::Short };
        if l.is_option != 0 {
            let (ratio, mult) = if l.scale >= 100.0 && (l.scale % 100.0).abs() < 1e-6 {
                (((l.scale / 100.0).round() as u32).max(1), 100.0)
            } else {
                (1u32, l.scale.abs().max(1.0))
            };
            opt_legs.push(OptionLegSpec {
                contract_id: format!("FFI-{idx}"),
                right: OptionRight::from_u8(l.right),
                side,
                exercise_style: ExerciseStyle::American,
                strike: l.strike,
                expiration_iso: "2027-01-05".to_string(),
                time_to_expiry_years: base_tau,
                ratio,
                multiplier: mult,
                cash_in_lieu: l.cash_in_lieu_per_unit * mult,
                bid: l.effective_premium,
                ask: l.effective_premium,
                entry_price: l.effective_premium,
                implied_volatility: Some(cfg.historical_volatility.max(0.05)),
            });
        } else {
            und_legs.push(UnderlyingLegSpec {
                symbol: "FFI".to_string(),
                kind: if l.is_future != 0 {
                    UnderlyingKind::Future
                } else {
                    UnderlyingKind::Equity
                },
                side,
                units: l.scale.abs(),
                multiplier: 1.0,
                entry_price: l.effective_premium,
                bid: None,
                ask: None,
            });
        }
    }

    StrategyPosition {
        symbol: "FFI".to_string(),
        spot: cfg.spot,
        package_quantity: 1,
        option_legs: opt_legs,
        underlying_legs: und_legs,
        fill_policy: FillPolicy::CustomEntry,
        fees: payoff_core::FeeSchedule {
            model: payoff_core::FeeModel::PerOrder,
            per_option_contract: 0.0,
            per_share_or_future: 0.0,
            per_order_fee: cfg.total_fees,
            order_count: 1,
        },
        domain_mode: domain,
        underlying_class: uclass,
        margin_mode,
        day_count: Default::default(),
        rate_curve: vec![RatePoint {
            tenor_years: base_tau,
            rate: cfg.risk_free_rate,
        }],
        dividend_yield: cfg.dividend_yield,
        discrete_dividends: Vec::new(),
        historical_volatility: cfg.historical_volatility.max(0.05),
        horizon_days: 0.0,
        vol_shift: 0.0,
        rate_shift: 0.0,
        x_min_override: None,
        x_max_override: None,
    }
}

fn check_legs_policy(
    leg_count: usize,
    domain_mode: u8,
    policy: &EntitlementPolicy,
    required_cap: u32,
) -> Result<(), i32> {
    if policy.require(required_cap).is_err() {
        return Err(PAYOFF_ERR_ENTITLEMENT_DENIED);
    }
    if leg_count > policy.max_legs as usize {
        return Err(PAYOFF_ERR_ENTITLEMENT_DENIED);
    }
    if leg_count > 16 && !policy.has(payoff_cap::FLOOR_PAR_QOO) {
        return Err(PAYOFF_ERR_ENTITLEMENT_DENIED);
    }
    if domain_mode == 1 && !policy.has(payoff_cap::NEGATIVE_SPOT_DOMAIN) {
        return Err(PAYOFF_ERR_ENTITLEMENT_DENIED);
    }
    Ok(())
}

fn write_sweep_into_summary(scratch: &PayoffScratch, sum: &payoff_core::SweepSummary, out: &mut PayoffSummaryC) {
    out.net_cash_flow = sum.net_cash_flow;
    out.left_slope = sum.left_slope;
    out.right_slope = sum.right_slope;
    out.pnl_at_zero = sum.pnl_at_zero;
    match sum.extrema.max_profit {
        Extremum::Unlimited => {
            out.max_profit = f64::INFINITY;
            out.max_profit_unlimited = 1;
        }
        Extremum::Bounded { pnl, .. } => {
            out.max_profit = pnl;
            out.max_profit_unlimited = 0;
        }
    }
    match sum.extrema.max_loss {
        Extremum::Unlimited => {
            out.max_loss = f64::NEG_INFINITY;
            out.max_loss_unlimited = 1;
        }
        Extremum::Bounded { pnl, .. } => {
            out.max_loss = pnl;
            out.max_loss_unlimited = 0;
        }
    }
    out.unique_kinks = sum.unique_kinks as u32;
    out.breakevens = [f64::NAN; 16];
    let mut cnt = 0usize;
    for b in &scratch.breakevens {
        if cnt >= 16 {
            break;
        }
        match *b {
            BreakevenEvent::Point { spot } => {
                out.breakevens[cnt] = spot;
                cnt += 1;
            }
            BreakevenEvent::Range { start, .. } => {
                out.breakevens[cnt] = start;
                cnt += 1;
            }
        }
    }
    out.breakeven_count = cnt as u16;
}

#[unsafe(no_mangle)]
pub extern "C" fn payoff_engine_new() -> *mut PayoffEngineHandle {
    match catch_unwind(|| Box::into_raw(Box::new(PayoffEngineHandle::new()))) {
        Ok(ptr) => ptr,
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn payoff_engine_free(handle: *mut PayoffEngineHandle) {
    if handle.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        drop(Box::from_raw(handle));
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn payoff_policy_preset(tier: u8) -> PayoffEntitlementPolicyC {
    let pol = match tier {
        0 => EntitlementPolicy::dma_basic(),
        1 => EntitlementPolicy::electronic_cob(),
        _ => EntitlementPolicy::floor_institutional(),
    };
    PayoffEntitlementPolicyC {
        capability_mask: pol.payoff_mask,
        max_legs: pol.max_legs,
        tier: pol.tier as u8,
        _pad0: 0,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn payoff_sweep_expiration(
    handle: *mut PayoffEngineHandle,
    legs: *const PayoffCompactLegC,
    leg_count: usize,
    total_fees: f64,
    domain_mode: u8,
    policy: *const PayoffEntitlementPolicyC,
    out_summary: *mut PayoffSummaryC,
) -> i32 {
    if handle.is_null() || out_summary.is_null() || (leg_count > 0 && legs.is_null()) {
        return PAYOFF_ERR_NULL_PTR;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let pol = to_core_policy(policy);
        if let Err(code) = check_legs_policy(leg_count, domain_mode, &pol, payoff_cap::EXPIRATION_SWEEP) {
            return code;
        }
        let h = unsafe { &mut *handle };
        let leg_slice = if leg_count == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(legs, leg_count) }
        };
        fill_compact_slice(leg_slice, &mut h.compact_buf);
        let dm = if domain_mode == 1 {
            PriceDomainMode::UnboundedSigned
        } else {
            PriceDomainMode::NonNegativeSpot
        };
        let sum = evaluate_compact_with_scratch(&h.compact_buf, total_fees, dm, &mut h.scratch);
        let out = unsafe { &mut *out_summary };
        *out = PayoffSummaryC {
            net_cash_flow: 0.0,
            left_slope: 0.0,
            right_slope: 0.0,
            pnl_at_zero: 0.0,
            max_profit: 0.0,
            max_loss: 0.0,
            max_profit_unlimited: 0,
            max_loss_unlimited: 0,
            breakeven_count: 0,
            unique_kinks: 0,
            reg_t_margin: f64::NAN,
            portfolio_margin: f64::NAN,
            probability_of_profit: f64::NAN,
            expected_value: f64::NAN,
            var_95: f64::NAN,
            cvar_95: f64::NAN,
            breakevens: [f64::NAN; 16],
        };
        write_sweep_into_summary(&h.scratch, &sum, out);
        PAYOFF_OK
    }));
    res.unwrap_or(PAYOFF_ERR_PANIC)
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn payoff_compute_chart_geometry(
    legs: *const PayoffCompactLegC,
    leg_count: usize,
    cfg: *const PayoffConfigC,
    viewport: *const PayoffViewportC,
    policy: *const PayoffEntitlementPolicyC,
    out_polyline: *mut PayoffPoint2DC,
    polyline_cap: usize,
    out_profit_verts: *mut PayoffPoint2DC,
    profit_verts_cap: usize,
    out_profit_poly_lens: *mut u32,
    profit_poly_cap: usize,
    out_loss_verts: *mut PayoffPoint2DC,
    loss_verts_cap: usize,
    out_loss_poly_lens: *mut u32,
    loss_poly_cap: usize,
    out_be_markers: *mut PayoffPoint2DC,
    be_cap: usize,
    out_stats: *mut PayoffGeometryStatsC,
) -> i32 {
    if cfg.is_null() || viewport.is_null() || out_stats.is_null() || (leg_count > 0 && legs.is_null()) {
        return PAYOFF_ERR_NULL_PTR;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let c = unsafe { *cfg };
        let vp = unsafe { *viewport };
        let pol = to_core_policy(policy);
        if let Err(code) = check_legs_policy(leg_count, c.domain_mode, &pol, payoff_cap::CHART_GEOMETRY) {
            return code;
        }
        let leg_slice = if leg_count == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(legs, leg_count) }
        };
        let pos = position_from_compact(leg_slice, &c, false);
        let mut scratch = PayoffScratch::with_capacity(leg_count + 4);
        let mut compact = Vec::with_capacity(leg_count);
        fill_compact_slice(leg_slice, &mut compact);
        let sum = evaluate_compact_with_scratch(&compact, c.total_fees, pos.domain_mode, &mut scratch);

        let geom = build_chart_geometry(
            &pos,
            &scratch.vertices,
            sum.left_slope,
            &scratch.breakevens,
            &[],
            &[],
            &[],
            ViewportRect {
                width: vp.width,
                height: vp.height,
                pad_left: vp.pad_left,
                pad_right: vp.pad_right,
                pad_top: vp.pad_top,
                pad_bottom: vp.pad_bottom,
            },
        );

        let total_p_verts: usize = geom.profit_polygons.iter().map(|p| p.len()).sum();
        let total_l_verts: usize = geom.loss_polygons.iter().map(|p| p.len()).sum();

        let stats = unsafe { &mut *out_stats };
        *stats = PayoffGeometryStatsC {
            x_min: geom.axes.x_min,
            x_max: geom.axes.x_max,
            y_min: geom.axes.y_min,
            y_max: geom.axes.y_max,
            zero_line_y: geom.zero_line_y,
            spot_line_x: geom.spot_line_x.unwrap_or(f64::NAN),
            has_spot_line: if geom.spot_line_x.is_some() { 1 } else { 0 },
            _pad0: [0; 3],
            polyline_len: geom.expiration_polyline.len() as u32,
            profit_vertex_count: total_p_verts as u32,
            loss_vertex_count: total_l_verts as u32,
            breakeven_marker_count: geom.breakeven_markers.len() as u32,
            profit_polygon_count: geom.profit_polygons.len() as u32,
            loss_polygon_count: geom.loss_polygons.len() as u32,
            _pad1: 0,
        };

        if (!out_polyline.is_null() && geom.expiration_polyline.len() > polyline_cap)
            || (!out_profit_verts.is_null() && total_p_verts > profit_verts_cap)
            || (!out_profit_poly_lens.is_null() && geom.profit_polygons.len() > profit_poly_cap)
            || (!out_loss_verts.is_null() && total_l_verts > loss_verts_cap)
            || (!out_loss_poly_lens.is_null() && geom.loss_polygons.len() > loss_poly_cap)
            || (!out_be_markers.is_null() && geom.breakeven_markers.len() > be_cap)
        {
            return PAYOFF_ERR_BUFFER_TOO_SMALL;
        }

        if !out_polyline.is_null() {
            let dst = unsafe { slice::from_raw_parts_mut(out_polyline, geom.expiration_polyline.len()) };
            for (i, p) in geom.expiration_polyline.iter().enumerate() {
                dst[i] = PayoffPoint2DC { x: p.x, y: p.y };
            }
        }
        if !out_profit_verts.is_null() && !out_profit_poly_lens.is_null() {
            let dst_v = unsafe { slice::from_raw_parts_mut(out_profit_verts, total_p_verts) };
            let dst_l = unsafe { slice::from_raw_parts_mut(out_profit_poly_lens, geom.profit_polygons.len()) };
            let mut cursor = 0usize;
            for (pi, poly) in geom.profit_polygons.iter().enumerate() {
                dst_l[pi] = poly.len() as u32;
                for p in poly {
                    dst_v[cursor] = PayoffPoint2DC { x: p.x, y: p.y };
                    cursor += 1;
                }
            }
        }
        if !out_loss_verts.is_null() && !out_loss_poly_lens.is_null() {
            let dst_v = unsafe { slice::from_raw_parts_mut(out_loss_verts, total_l_verts) };
            let dst_l = unsafe { slice::from_raw_parts_mut(out_loss_poly_lens, geom.loss_polygons.len()) };
            let mut cursor = 0usize;
            for (pi, poly) in geom.loss_polygons.iter().enumerate() {
                dst_l[pi] = poly.len() as u32;
                for p in poly {
                    dst_v[cursor] = PayoffPoint2DC { x: p.x, y: p.y };
                    cursor += 1;
                }
            }
        }
        if !out_be_markers.is_null() {
            let dst = unsafe { slice::from_raw_parts_mut(out_be_markers, geom.breakeven_markers.len()) };
            for (i, p) in geom.breakeven_markers.iter().enumerate() {
                dst[i] = PayoffPoint2DC { x: p.x, y: p.y };
            }
        }

        PAYOFF_OK
    }));
    res.unwrap_or(PAYOFF_ERR_PANIC)
}

#[unsafe(no_mangle)]
pub extern "C" fn payoff_compute_margin_isolated(
    legs: *const PayoffCompactLegC,
    leg_count: usize,
    cfg: *const PayoffConfigC,
    policy: *const PayoffEntitlementPolicyC,
    out_reg_t_margin: *mut f64,
    out_portfolio_margin: *mut f64,
    out_buying_power_effect: *mut f64,
) -> i32 {
    if cfg.is_null() || out_reg_t_margin.is_null() || (leg_count > 0 && legs.is_null()) {
        return PAYOFF_ERR_NULL_PTR;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let c = unsafe { *cfg };
        let pol = to_core_policy(policy);
        if let Err(code) = check_legs_policy(leg_count, c.domain_mode, &pol, payoff_cap::MARGIN_REG_T) {
            return code;
        }
        if c.margin_mode == 1 && pol.require(payoff_cap::MARGIN_PORTFOLIO_TIMS).is_err() {
            return PAYOFF_ERR_ENTITLEMENT_DENIED;
        }
        let leg_slice = if leg_count == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(legs, leg_count) }
        };
        let pos = position_from_compact(leg_slice, &c, false);
        let sw = payoff_core::sweep_expiration_isolated(&pos);
        let m = compute_margin(&pos, sw.extrema);
        unsafe {
            *out_reg_t_margin = m.reg_t_margin;
            if !out_portfolio_margin.is_null() {
                *out_portfolio_margin = if pol.has(payoff_cap::MARGIN_PORTFOLIO_TIMS) {
                    m.portfolio_margin
                } else {
                    m.reg_t_margin
                };
            }
            if !out_buying_power_effect.is_null() {
                *out_buying_power_effect = m.buying_power_effect;
            }
        }
        PAYOFF_OK
    }));
    res.unwrap_or(PAYOFF_ERR_PANIC)
}

fn venue_code_status(report: &payoff_core::VenueRoutingReport, code: &str) -> u8 {
    match report.venues.iter().find(|v| v.venue_code == code).map(|v| v.status) {
        Some(VenueStatus::EligibleElectronic) => 0,
        Some(VenueStatus::FloorExecutionRequired) => 1,
        Some(VenueStatus::IneligibleExceedsLimit) => 2,
        _ => 3,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn payoff_check_venue_routing(
    legs: *const PayoffCompactLegC,
    leg_count: usize,
    is_futures: u8,
    policy: *const PayoffEntitlementPolicyC,
    out_venue: *mut PayoffVenueSummaryC,
) -> i32 {
    if out_venue.is_null() || (leg_count > 0 && legs.is_null()) {
        return PAYOFF_ERR_NULL_PTR;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let pol = to_core_policy(policy);
        if let Err(code) = check_legs_policy(leg_count, 0, &pol, payoff_cap::VENUE_ROUTING) {
            return code;
        }
        let leg_slice = if leg_count == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(legs, leg_count) }
        };
        let cfg = PayoffConfigC {
            spot: 100.0,
            total_fees: 0.0,
            risk_free_rate: 0.045,
            dividend_yield: 0.0,
            historical_volatility: 0.20,
            time_to_expiry_years: 0.25,
            domain_mode: 0,
            underlying_class: if is_futures != 0 { 2 } else { 0 },
            margin_mode: 0,
            _pad0: [0; 5],
        };
        let pos = position_from_compact(leg_slice, &cfg, is_futures != 0);
        let vr = analyze_venue_routing(&pos);
        let (is_box, rate, bps) = match vr.box_financing {
            Some(ref b) if pol.has(payoff_cap::BOX_FINANCING) => (1, b.implied_rate_cont, b.spread_bps),
            _ => (0, f64::NAN, f64::NAN),
        };
        unsafe {
            *out_venue = PayoffVenueSummaryC {
                total_legs: vr.total_leg_count as u32,
                gcd_factor: vr.gcd_factor,
                cboe_cob_status: venue_code_status(&vr, "CBOE_COB"),
                cboe_floor_status: venue_code_status(&vr, "CBOE_FLOOR"),
                box_cob_status: venue_code_status(&vr, "BOX_COB"),
                box_qoo_status: venue_code_status(&vr, "BOX_QOO"),
                nyse_pillar_status: venue_code_status(&vr, "NYSE_PILLAR"),
                nasdaq_ise_status: venue_code_status(&vr, "NASDAQ_ISE"),
                nasdaq_phlx_status: venue_code_status(&vr, "NASDAQ_PHLX"),
                cme_uds_status: venue_code_status(&vr, "CME_UDS"),
                is_box_spread: is_box,
                _pad0: [0; 7],
                box_implied_rate: rate,
                box_spread_bps: bps,
            };
        }
        PAYOFF_OK
    }));
    res.unwrap_or(PAYOFF_ERR_PANIC)
}

#[unsafe(no_mangle)]
pub extern "C" fn payoff_engine_analyze(
    handle: *mut PayoffEngineHandle,
    legs: *const PayoffCompactLegC,
    leg_count: usize,
    cfg: *const PayoffConfigC,
    policy: *const PayoffEntitlementPolicyC,
    out_summary: *mut PayoffSummaryC,
) -> i32 {
    if handle.is_null() || cfg.is_null() || out_summary.is_null() || (leg_count > 0 && legs.is_null()) {
        return PAYOFF_ERR_NULL_PTR;
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let c = unsafe { *cfg };
        let pol = to_core_policy(policy);
        if let Err(code) = check_legs_policy(leg_count, c.domain_mode, &pol, payoff_cap::EXPIRATION_SWEEP) {
            return code;
        }
        let h = unsafe { &mut *handle };
        let leg_slice = if leg_count == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(legs, leg_count) }
        };
        fill_compact_slice(leg_slice, &mut h.compact_buf);
        let dm = if c.domain_mode == 1 {
            PriceDomainMode::UnboundedSigned
        } else {
            PriceDomainMode::NonNegativeSpot
        };
        let sum = evaluate_compact_with_scratch(&h.compact_buf, c.total_fees, dm, &mut h.scratch);
        let pos = position_from_compact(leg_slice, &c, false);

        let (reg_t, pm) = if pol.has(payoff_cap::MARGIN_REG_T) {
            let m = compute_margin(&pos, sum.extrema);
            (
                m.reg_t_margin,
                if pol.has(payoff_cap::MARGIN_PORTFOLIO_TIMS) {
                    m.portfolio_margin
                } else {
                    m.reg_t_margin
                },
            )
        } else {
            (f64::NAN, f64::NAN)
        };

        let (pop, ev, var_95, cvar_95) = if pol.has(payoff_cap::PROBABILITY_VAR) {
            let r = compute_risk_analytics(&pos, &h.scratch.vertices, sum.left_slope, sum.extrema, false);
            (r.probability_of_profit, r.expected_value, r.var_95, r.cvar_95)
        } else {
            (f64::NAN, f64::NAN, f64::NAN, f64::NAN)
        };

        let out = unsafe { &mut *out_summary };
        *out = PayoffSummaryC {
            net_cash_flow: 0.0,
            left_slope: 0.0,
            right_slope: 0.0,
            pnl_at_zero: 0.0,
            max_profit: 0.0,
            max_loss: 0.0,
            max_profit_unlimited: 0,
            max_loss_unlimited: 0,
            breakeven_count: 0,
            unique_kinks: 0,
            reg_t_margin: reg_t,
            portfolio_margin: pm,
            probability_of_profit: pop,
            expected_value: ev,
            var_95,
            cvar_95,
            breakevens: [f64::NAN; 16],
        };
        write_sweep_into_summary(&h.scratch, &sum, out);
        PAYOFF_OK
    }));
    res.unwrap_or(PAYOFF_ERR_PANIC)
}

#[allow(dead_code)]
fn _touch_payoff_err() -> PayoffError {
    PayoffError::InvalidInput(String::new())
}
