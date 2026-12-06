use crate::models::{BreakevenEvent, CurveVertex, PriceDomainMode};

const PNL_EPS: f64 = 1e-8;
const SLOPE_EPS: f64 = 1e-12;
const BE_EPS: f64 = 1e-7;

/// Solves all exact expiration breakeven points and flat zero-P&L ranges across bounded segments
/// and open semi-infinite rays `[K_max, +inf)` (plus `(-inf, K_min]` when `UnboundedSigned`).
pub fn solve_breakevens_into(
    vertices: &[CurveVertex],
    left_slope: f64,
    domain_mode: PriceDomainMode,
    out: &mut Vec<BreakevenEvent>,
) {
    out.clear();
    if vertices.is_empty() {
        return;
    }

    let v0 = vertices[0];

    // 1. Open left ray for UnboundedSigned domains (e.g. rates/energy futures).
    if domain_mode == PriceDomainMode::UnboundedSigned && left_slope.abs() > SLOPE_EPS {
        let s_star = v0.spot - v0.pnl / left_slope;
        if s_star < v0.spot - BE_EPS && s_star.is_finite() {
            push_point(out, s_star);
        }
    }

    // 2. Interior bounded segments.
    for w in vertices.windows(2) {
        let a = w[0];
        let b = w[1];
        if a.pnl.abs() <= PNL_EPS && b.pnl.abs() <= PNL_EPS {
            push_range(out, a.spot, b.spot);
            continue;
        }
        if a.pnl.abs() <= PNL_EPS {
            push_point(out, a.spot);
        } else if (a.pnl > PNL_EPS && b.pnl < -PNL_EPS) || (a.pnl < -PNL_EPS && b.pnl > PNL_EPS) {
            let denom = a.pnl - b.pnl;
            if denom.abs() > 1e-15 {
                let s_star = a.spot + (b.spot - a.spot) * a.pnl / denom;
                push_point(out, s_star);
            }
        }
    }

    // 3. Final vertex touch.
    let vlast = vertices[vertices.len() - 1];
    if vlast.pnl.abs() <= PNL_EPS {
        push_point(out, vlast.spot);
    }

    // 4. Exact analytical open right ray [vlast.spot, +inf).
    if vlast.slope_right.abs() > SLOPE_EPS {
        let s_star = vlast.spot - vlast.pnl / vlast.slope_right;
        if s_star > vlast.spot + BE_EPS && s_star.is_finite() {
            push_point(out, s_star);
        }
    }
}

#[inline]
fn push_point(out: &mut Vec<BreakevenEvent>, spot: f64) {
    let clean = if spot.abs() < 1e-11 { 0.0 } else { spot };
    if let Some(last) = out.last() {
        match *last {
            BreakevenEvent::Point { spot: prev } if (prev - clean).abs() <= BE_EPS => return,
            BreakevenEvent::Range { start, end }
                if clean >= start - BE_EPS && clean <= end + BE_EPS =>
            {
                return;
            }
            _ => {}
        }
    }
    out.push(BreakevenEvent::Point { spot: clean });
}

#[inline]
fn push_range(out: &mut Vec<BreakevenEvent>, start: f64, end: f64) {
    if (end - start).abs() <= BE_EPS {
        push_point(out, start);
        return;
    }
    if let Some(last) = out.last_mut() {
        match last {
            BreakevenEvent::Range { end: prev_end, .. }
                if (*prev_end - start).abs() <= BE_EPS =>
            {
                *prev_end = end;
                return;
            }
            BreakevenEvent::Point { spot } if (*spot - start).abs() <= BE_EPS => {
                *last = BreakevenEvent::Range { start, end };
                return;
            }
            _ => {}
        }
    }
    out.push(BreakevenEvent::Range { start, end });
}
