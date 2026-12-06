use crate::breakeven::solve_breakevens_into;
use crate::extrema::compute_extrema;
use crate::models::{
    CompactLeg, CurveVertex, KinkNode, PayoffScratch, PriceDomainMode, StrategyPosition,
    SweepSummary,
};

const KINK_EPS: f64 = 1e-9;
const SLOPE_EPS: f64 = 1e-12;

/// Converts a full `StrategyPosition` into compact leg entries inside `legs_buf` and evaluates with `scratch`.
pub fn prepare_compact_legs(position: &StrategyPosition, legs_buf: &mut Vec<CompactLeg>) {
    legs_buf.clear();
    for opt in &position.option_legs {
        legs_buf.push(opt.to_compact(position.fill_policy, position.package_quantity));
    }
    for und in &position.underlying_legs {
        legs_buf.push(und.to_compact(position.fill_policy, position.package_quantity));
    }
}

/// Zero-allocation exact $O(K \log K)$ piecewise-linear sweep-line evaluation.
///
/// Once `scratch` capacity covers the incoming `legs.len()`, repeated invocations perform **0 bytes**
/// of heap allocation.
pub fn evaluate_compact_with_scratch(
    legs: &[CompactLeg],
    total_fees: f64,
    domain_mode: PriceDomainMode,
    scratch: &mut PayoffScratch,
) -> SweepSummary {
    scratch.clear();

    if legs.is_empty() {
        scratch.vertices.push(CurveVertex {
            spot: 0.0,
            pnl: -total_fees,
            slope_right: 0.0,
        });
        let extrema = compute_extrema(&scratch.vertices, 0.0, domain_mode);
        return SweepSummary {
            left_slope: 0.0,
            right_slope: 0.0,
            pnl_at_zero: -total_fees,
            net_cash_flow: -total_fees,
            extrema,
            unique_kinks: 0,
            breakeven_count: 0,
        };
    }

    // Leftmost affine baseline at S = 0: P&L(S) = y0 + m0 * S on (-inf, K_1].
    let mut y0: f64 = -total_fees;
    let mut m0: f64 = 0.0;
    let mut net_cash_flow: f64 = -total_fees;

    for leg in legs {
        if leg.scale == 0.0 || !leg.scale.is_finite() {
            continue;
        }
        let sign = if leg.side == 0 { 1.0 } else { -1.0 };
        let w = sign * leg.scale;

        if leg.is_option != 0 {
            let eff_k = if domain_mode == PriceDomainMode::NonNegativeSpot {
                (leg.strike - leg.cash_in_lieu_per_unit).max(0.0)
            } else {
                leg.strike - leg.cash_in_lieu_per_unit
            };
            let prem = leg.effective_premium;
            net_cash_flow += -w * prem;

            if leg.right == 0 {
                // Call: max(0, S - K_eff) - prem
                y0 += -w * prem;
                scratch.kinks.push(KinkNode {
                    strike: eff_k,
                    delta_slope: w,
                });
            } else {
                // Put: max(0, K_eff - S) - prem = (K_eff - S) - prem + max(0, S - K_eff)
                y0 += w * (eff_k - prem);
                m0 += -w;
                scratch.kinks.push(KinkNode {
                    strike: eff_k,
                    delta_slope: w,
                });
            }
        } else {
            // Equity or Future linear leg: w * (S - entry_price)
            y0 += -w * leg.effective_premium;
            m0 += w;
            if leg.is_future == 0 {
                net_cash_flow += -w * leg.effective_premium;
            }
        }
    }

    // Sort kinks ascending in place (unstable sort allocates 0 heap memory for small/medium slices,
    // and Rust's driftsort uses at most caller stack/scratch for primitives).
    // Use standard sort_unstable_by which for Copy structs is zero-alloc!
    scratch.kinks.sort_unstable_by(|a, b| a.strike.total_cmp(&b.strike));

    // Coalesce duplicate/coincident strikes in-place without extra allocation.
    let mut write_idx = 0usize;
    let total_kinks = scratch.kinks.len();
    let mut read_idx = 0usize;
    while read_idx < total_kinks {
        let strike = scratch.kinks[read_idx].strike;
        let mut delta_sum = scratch.kinks[read_idx].delta_slope;
        read_idx += 1;
        while read_idx < total_kinks && (scratch.kinks[read_idx].strike - strike).abs() <= KINK_EPS
        {
            delta_sum += scratch.kinks[read_idx].delta_slope;
            read_idx += 1;
        }
        if delta_sum.abs() > SLOPE_EPS {
            scratch.kinks[write_idx] = KinkNode {
                strike,
                delta_slope: delta_sum,
            };
            write_idx += 1;
        }
    }
    scratch.kinks.truncate(write_idx);

    // If NonNegativeSpot, fold any kinks at S <= 0 directly into the S = 0 baseline so vertices start >= 0.
    let mut cur_slope = m0;
    let mut start_kink = 0usize;
    if domain_mode == PriceDomainMode::NonNegativeSpot {
        while start_kink < scratch.kinks.len() && scratch.kinks[start_kink].strike <= KINK_EPS {
            let k = scratch.kinks[start_kink];
            // Wait: if k.strike == 0.0, value at 0 is unchanged (0 - k.strike = 0), slope updates for S > 0.
            // If k.strike < 0 (cannot happen for NonNegativeSpot due to max(0.0) above unless caller passed negative strike),
            // y(0) shifts by delta_slope * (0 - k.strike).
            y0 += k.delta_slope * (-k.strike);
            cur_slope += k.delta_slope;
            start_kink += 1;
        }
        scratch.vertices.push(CurveVertex {
            spot: 0.0,
            pnl: y0,
            slope_right: cur_slope,
        });
    } else if start_kink < scratch.kinks.len() {
        // UnboundedSigned: start at leftmost kink minus a synthetic reference point so vertices are clean,
        // or store exact kinks plus left_slope. Let's prepend the leftmost kink directly!
    }

    // Walk remaining strictly increasing kinks in O(K) single sweep.
    let mut prev_x = 0.0;
    let mut prev_y = y0;
    let mut initialized = domain_mode == PriceDomainMode::NonNegativeSpot;

    for i in start_kink..scratch.kinks.len() {
        let k = scratch.kinks[i];
        let y_at_k = if initialized {
            prev_y + cur_slope * (k.strike - prev_x)
        } else {
            // Left of first kink in UnboundedSigned: evaluate affine baseline y0 + m0 * k.strike
            y0 + m0 * k.strike
        };
        cur_slope += k.delta_slope;
        scratch.vertices.push(CurveVertex {
            spot: k.strike,
            pnl: y_at_k,
            slope_right: cur_slope,
        });
        prev_x = k.strike;
        prev_y = y_at_k;
        initialized = true;
    }

    // Handle pure-equity/future or all-folded position in UnboundedSigned with 0 kinks.
    if scratch.vertices.is_empty() {
        scratch.vertices.push(CurveVertex {
            spot: 0.0,
            pnl: y0,
            slope_right: cur_slope,
        });
    }

    let left_slope = m0;
    let right_slope = cur_slope;
    let pnl_at_zero = evaluate_vertices_at(&scratch.vertices, left_slope, 0.0);

    solve_breakevens_into(
        &scratch.vertices,
        left_slope,
        domain_mode,
        &mut scratch.breakevens,
    );
    let extrema = compute_extrema(&scratch.vertices, left_slope, domain_mode);

    SweepSummary {
        left_slope,
        right_slope,
        pnl_at_zero,
        net_cash_flow,
        extrema,
        unique_kinks: scratch.kinks.len(),
        breakeven_count: scratch.breakevens.len(),
    }
}

/// Evaluates exact expiration P&L at arbitrary spot `s` using the already-built `vertices` in $O(\log K)$ binary search.
#[inline]
pub fn evaluate_vertices_at(vertices: &[CurveVertex], left_slope: f64, s: f64) -> f64 {
    if vertices.is_empty() {
        return 0.0;
    }
    let first = vertices[0];
    if s <= first.spot {
        return first.pnl + left_slope * (s - first.spot);
    }
    let idx = match vertices.binary_search_by(|v| v.spot.total_cmp(&s)) {
        Ok(exact) => return vertices[exact].pnl,
        Err(ins) => ins - 1,
    };
    let v = vertices[idx];
    v.pnl + v.slope_right * (s - v.spot)
}

/// Direct $O(N)$ naive reference formula across option & underlying legs — used in property tests to cross-check sweep-line parity.
#[inline]
pub fn evaluate_naive_expiration(position: &StrategyPosition, s: f64) -> f64 {
    let mut sum = -position.total_fees();
    let qty = position.package_quantity.max(1) as f64;
    for opt in &position.option_legs {
        let sign = opt.side.sign();
        let mult = if opt.multiplier > 0.0 {
            opt.multiplier
        } else {
            100.0
        };
        let eff_k = if position.domain_mode == PriceDomainMode::NonNegativeSpot {
            opt.effective_strike()
        } else {
            opt.strike - opt.cash_in_lieu / mult
        };
        let intrinsic = match opt.right {
            crate::models::OptionRight::Call => (s - eff_k).max(0.0),
            crate::models::OptionRight::Put => (eff_k - s).max(0.0),
        };
        let prem = opt.effective_price(position.fill_policy);
        let scale = (opt.ratio.max(1) as f64) * qty * mult;
        sum += sign * (intrinsic - prem) * scale;
    }
    for und in &position.underlying_legs {
        let sign = und.side.sign();
        let mult = if und.multiplier > 0.0 {
            und.multiplier
        } else {
            1.0
        };
        let entry = und.effective_price(position.fill_policy);
        let scale = und.units.abs() * qty * mult;
        sum += sign * (s - entry) * scale;
    }
    sum
}
