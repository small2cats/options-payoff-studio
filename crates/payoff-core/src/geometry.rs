use crate::models::{BreakevenEvent, CurveVertex, PriceDomainMode, StrategyPosition};
use crate::sweep::evaluate_vertices_at;
use crate::theoretical::TheoreticalPoint;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisTick {
    pub value: f64,
    pub screen_coord: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayoffAxes {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub x_ticks: Vec<AxisTick>,
    pub y_ticks: Vec<AxisTick>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewportRect {
    pub width: f64,
    pub height: f64,
    pub pad_left: f64,
    pub pad_right: f64,
    pub pad_top: f64,
    pub pad_bottom: f64,
}

impl Default for ViewportRect {
    fn default() -> Self {
        Self {
            width: 800.0,
            height: 360.0,
            pad_left: 64.0,
            pad_right: 20.0,
            pad_top: 24.0,
            pad_bottom: 34.0,
        }
    }
}

/// Pre-tessellated 2D canvas/GDI+/Direct2D/WPF rendering geometry enabling any OMS host to draw
/// exact dynamic payoff curves, shaded profit/loss polygons, and breakeven pins in ~15 lines of UI code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartGeometry {
    pub viewport: ViewportRect,
    pub axes: PayoffAxes,
    pub zero_line_y: f64,
    pub spot_line_x: Option<f64>,
    pub expiration_polyline: Vec<Point2D>,
    pub profit_polygons: Vec<Vec<Point2D>>,
    pub loss_polygons: Vec<Vec<Point2D>>,
    pub t0_polyline: Vec<Point2D>,
    pub horizon_polyline: Vec<Point2D>,
    pub comparison_polyline: Vec<Point2D>,
    pub breakeven_markers: Vec<Point2D>,
}

/// Computes `1-2-5` decade tick spacing targeting `<= max_ticks` clean grid intervals.
pub fn nice_step(span: f64, max_ticks: usize) -> f64 {
    let clean_span = span.abs().max(1e-6);
    let raw = clean_span / (max_ticks.max(2) as f64);
    let exp = raw.log10().floor();
    let mag = 10.0_f64.powf(exp);
    let norm = raw / mag;
    let step_mult = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    step_mult * mag
}

fn generate_ticks(min_v: f64, max_v: f64, max_ticks: usize) -> Vec<f64> {
    let step = nice_step(max_v - min_v, max_ticks);
    let start = (min_v / step).ceil() * step;
    let mut ticks = Vec::with_capacity(max_ticks + 2);
    let mut cur = start;
    while cur <= max_v + step * 1e-6 && ticks.len() < 32 {
        ticks.push(if cur.abs() < step * 1e-9 { 0.0 } else { cur });
        cur += step;
    }
    ticks
}

/// Builds clipped pre-tessellated `ChartGeometry` directly from sweep-line vertices and optional theoretical overlays.
pub fn build_chart_geometry(
    position: &StrategyPosition,
    vertices: &[CurveVertex],
    left_slope: f64,
    breakevens: &[BreakevenEvent],
    t0_curve: &[TheoreticalPoint],
    horizon_curve: &[TheoreticalPoint],
    comparison_curve: &[Point2D], // domain (spot, pnl) pairs if pre-evaluated
    viewport: ViewportRect,
) -> ChartGeometry {
    let (mut x_min, mut x_max) = compute_x_domain(position, vertices, breakevens);
    if let Some(lo) = position.x_min_override {
        if lo.is_finite() {
            x_min = if position.domain_mode == PriceDomainMode::NonNegativeSpot {
                lo.max(0.0)
            } else {
                lo
            };
        }
    }
    if let Some(hi) = position.x_max_override {
        if hi.is_finite() && hi > x_min + 1e-4 {
            x_max = hi;
        }
    }

    // Build exact domain-clipped polyline points `(spot, pnl)` across `[x_min, x_max]`
    let mut exp_domain: Vec<Point2D> = Vec::with_capacity(vertices.len() + 4);
    exp_domain.push(Point2D {
        x: x_min,
        y: evaluate_vertices_at(vertices, left_slope, x_min),
    });
    for &v in vertices {
        if v.spot > x_min + 1e-7 && v.spot < x_max - 1e-7 {
            exp_domain.push(Point2D {
                x: v.spot,
                y: v.pnl,
            });
        }
    }
    exp_domain.push(Point2D {
        x: x_max,
        y: evaluate_vertices_at(vertices, left_slope, x_max),
    });

    // Inject breakevens inside `[x_min, x_max]` so polygon splitting hits y=0 exactly
    for &be in breakevens {
        if let BreakevenEvent::Point { spot } = be {
            if spot > x_min + 1e-7 && spot < x_max - 1e-7 {
                exp_domain.push(Point2D { x: spot, y: 0.0 });
            }
        }
    }
    exp_domain.sort_by(|a, b| a.x.total_cmp(&b.x));
    exp_domain.dedup_by(|a, b| (a.x - b.x).abs() <= 1e-7);

    // Compute Y domain covering expiration, T+0, horizon, comparison, and zero line
    let mut y_lo = 0.0_f64;
    let mut y_hi = 0.0_f64;
    for p in &exp_domain {
        y_lo = y_lo.min(p.y);
        y_hi = y_hi.max(p.y);
    }
    for p in t0_curve {
        y_lo = y_lo.min(p.pnl);
        y_hi = y_hi.max(p.pnl);
    }
    for p in horizon_curve {
        y_lo = y_lo.min(p.pnl);
        y_hi = y_hi.max(p.pnl);
    }
    for p in comparison_curve {
        y_lo = y_lo.min(p.y);
        y_hi = y_hi.max(p.y);
    }

    if (y_hi - y_lo).abs() < 1e-4 {
        let pad = position.spot.abs().max(100.0);
        y_lo -= pad;
        y_hi += pad;
    } else {
        let y_pad = (y_hi - y_lo) * 0.12;
        y_lo -= y_pad;
        y_hi += y_pad;
    }
    y_lo = y_lo.min(0.0);
    y_hi = y_hi.max(0.0);

    let pw = (viewport.width - viewport.pad_left - viewport.pad_right).max(20.0);
    let ph = (viewport.height - viewport.pad_top - viewport.pad_bottom).max(20.0);

    let map_x = |s: f64| -> f64 {
        viewport.pad_left + ((s - x_min) / (x_max - x_min).max(1e-9)) * pw
    };
    let map_y = |pnl: f64| -> f64 {
        viewport.pad_top + (1.0 - (pnl - y_lo) / (y_hi - y_lo).max(1e-9)) * ph
    };

    let zero_line_y = map_y(0.0);
    let spot_line_x = if position.spot >= x_min && position.spot <= x_max {
        Some(map_x(position.spot))
    } else {
        None
    };

    let expiration_polyline: Vec<Point2D> = exp_domain
        .iter()
        .map(|p| Point2D {
            x: map_x(p.x),
            y: map_y(p.y),
        })
        .collect();

    // Split exact piecewise-linear expiration curve against y=0 into closed profit & loss polygons
    let (profit_polygons, loss_polygons) = tessellate_signed_polygons(&exp_domain, &map_x, &map_y, zero_line_y);

    let t0_polyline: Vec<Point2D> = t0_curve
        .iter()
        .filter(|p| p.spot >= x_min - 1e-6 && p.spot <= x_max + 1e-6)
        .map(|p| Point2D {
            x: map_x(p.spot),
            y: map_y(p.pnl),
        })
        .collect();

    let horizon_polyline: Vec<Point2D> = horizon_curve
        .iter()
        .filter(|p| p.spot >= x_min - 1e-6 && p.spot <= x_max + 1e-6)
        .map(|p| Point2D {
            x: map_x(p.spot),
            y: map_y(p.pnl),
        })
        .collect();

    let comparison_polyline: Vec<Point2D> = comparison_curve
        .iter()
        .filter(|p| p.x >= x_min - 1e-6 && p.x <= x_max + 1e-6)
        .map(|p| Point2D {
            x: map_x(p.x),
            y: map_y(p.y),
        })
        .collect();

    let breakeven_markers: Vec<Point2D> = breakevens
        .iter()
        .filter_map(|b| match *b {
            BreakevenEvent::Point { spot } if spot >= x_min && spot <= x_max => Some(Point2D {
                x: map_x(spot),
                y: zero_line_y,
            }),
            _ => None,
        })
        .collect();

    let x_ticks = generate_ticks(x_min, x_max, 8)
        .into_iter()
        .map(|v| AxisTick {
            value: v,
            screen_coord: map_x(v),
        })
        .collect();
    let y_ticks = generate_ticks(y_lo, y_hi, 7)
        .into_iter()
        .map(|v| AxisTick {
            value: v,
            screen_coord: map_y(v),
        })
        .collect();

    ChartGeometry {
        viewport,
        axes: PayoffAxes {
            x_min,
            x_max,
            y_min: y_lo,
            y_max: y_hi,
            x_ticks,
            y_ticks,
        },
        zero_line_y,
        spot_line_x,
        expiration_polyline,
        profit_polygons,
        loss_polygons,
        t0_polyline,
        horizon_polyline,
        comparison_polyline,
        breakeven_markers,
    }
}

pub fn compute_x_domain(
    position: &StrategyPosition,
    vertices: &[CurveVertex],
    breakevens: &[BreakevenEvent],
) -> (f64, f64) {
    let mut lo = position.spot;
    let mut hi = position.spot;

    for leg in &position.option_legs {
        let k = leg.effective_strike();
        lo = lo.min(k);
        hi = hi.max(k);
    }
    for und in &position.underlying_legs {
        lo = lo.min(und.entry_price);
        hi = hi.max(und.entry_price);
    }
    for &be in breakevens {
        match be {
            BreakevenEvent::Point { spot } => {
                // Keep finite extreme outliers within reasonable display padding unless close
                if (spot - position.spot).abs() < position.spot.abs().max(50.0) * 3.0 {
                    lo = lo.min(spot);
                    hi = hi.max(spot);
                }
            }
            BreakevenEvent::Range { start, end } => {
                lo = lo.min(start);
                hi = hi.max(end);
            }
        }
    }
    if position.option_legs.is_empty() && !vertices.is_empty() {
        for v in vertices {
            if v.spot > 0.0 || position.domain_mode == PriceDomainMode::UnboundedSigned {
                lo = lo.min(v.spot);
                hi = hi.max(v.spot);
            }
        }
    }

    let span = hi - lo;
    let (mut x_min, mut x_max) = if span < 1e-4 {
        let delta = position.spot.abs().max(25.0) * 0.18;
        (lo - delta, hi + delta)
    } else {
        let pad = span * 0.18;
        (lo - pad, hi + pad)
    };

    if position.domain_mode == PriceDomainMode::NonNegativeSpot {
        x_min = x_min.max(0.0);
        if x_max <= x_min + 1e-4 {
            x_max = x_min + 25.0;
        }
    }
    (x_min, x_max)
}

fn tessellate_signed_polygons(
    pts: &[Point2D],
    map_x: &dyn Fn(f64) -> f64,
    map_y: &dyn Fn(f64) -> f64,
    zero_y: f64,
) -> (Vec<Vec<Point2D>>, Vec<Vec<Point2D>>) {
    let mut profits: Vec<Vec<Point2D>> = Vec::new();
    let mut losses: Vec<Vec<Point2D>> = Vec::new();
    let mut cur_poly: Vec<Point2D> = Vec::new();
    let mut cur_sign: i8 = 0; // +1 profit, -1 loss

    let flush = |poly: &mut Vec<Point2D>, sign: i8, profits: &mut Vec<Vec<Point2D>>, losses: &mut Vec<Vec<Point2D>>| {
        if poly.len() >= 2 && sign != 0 {
            let last_x = poly.last().unwrap().x;
            let first_x = poly[0].x;
            poly.push(Point2D { x: last_x, y: zero_y });
            poly.push(Point2D { x: first_x, y: zero_y });
            if sign > 0 {
                profits.push(core::mem::take(poly));
            } else {
                losses.push(core::mem::take(poly));
            }
        } else {
            poly.clear();
        }
    };

    for w in pts.windows(2) {
        let a = w[0];
        let b = w[1];
        let sa = if a.y > 1e-8 { 1 } else if a.y < -1e-8 { -1 } else { 0 };
        let sb = if b.y > 1e-8 { 1 } else if b.y < -1e-8 { -1 } else { 0 };

        if sa == 0 && sb == 0 {
            flush(&mut cur_poly, cur_sign, &mut profits, &mut losses);
            cur_sign = 0;
            continue;
        }

        if sa != 0 && sb != 0 && sa != sb {
            // Segment crosses zero internally
            let t = a.y / (a.y - b.y);
            let xz = a.x + t * (b.x - a.x);
            let p_a = Point2D { x: map_x(a.x), y: map_y(a.y) };
            let p_z = Point2D { x: map_x(xz), y: zero_y };
            let p_b = Point2D { x: map_x(b.x), y: map_y(b.y) };

            if cur_sign != sa {
                flush(&mut cur_poly, cur_sign, &mut profits, &mut losses);
                cur_sign = sa;
                cur_poly.push(p_a);
            }
            cur_poly.push(p_z);
            flush(&mut cur_poly, cur_sign, &mut profits, &mut losses);

            cur_sign = sb;
            cur_poly.push(p_z);
            cur_poly.push(p_b);
        } else {
            let seg_sign = if sa != 0 { sa } else { sb };
            if cur_sign != seg_sign {
                flush(&mut cur_poly, cur_sign, &mut profits, &mut losses);
                cur_sign = seg_sign;
                cur_poly.push(Point2D { x: map_x(a.x), y: map_y(a.y) });
            } else if cur_poly.is_empty() {
                cur_poly.push(Point2D { x: map_x(a.x), y: map_y(a.y) });
            }
            cur_poly.push(Point2D { x: map_x(b.x), y: map_y(b.y) });
        }
    }
    flush(&mut cur_poly, cur_sign, &mut profits, &mut losses);
    (profits, losses)
}
