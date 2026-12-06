use crate::models::{CurveVertex, Extremum, PayoffExtrema, PriceDomainMode};

const SLOPE_EPS: f64 = 1e-12;

/// Computes exact global Max Profit and Max Loss from sweep-line vertices and dual-tail slopes.
pub fn compute_extrema(
    vertices: &[CurveVertex],
    left_slope: f64,
    domain_mode: PriceDomainMode,
) -> PayoffExtrema {
    if vertices.is_empty() {
        return PayoffExtrema {
            max_profit: Extremum::Bounded {
                pnl: 0.0,
                spot: 0.0,
                at_zero_boundary: true,
            },
            max_loss: Extremum::Bounded {
                pnl: 0.0,
                spot: 0.0,
                at_zero_boundary: true,
            },
        };
    }

    let right_slope = vertices[vertices.len() - 1].slope_right;
    let unlimited_profit =
        right_slope > SLOPE_EPS || (domain_mode == PriceDomainMode::UnboundedSigned && left_slope < -SLOPE_EPS);
    let unlimited_loss =
        right_slope < -SLOPE_EPS || (domain_mode == PriceDomainMode::UnboundedSigned && left_slope > SLOPE_EPS);

    let mut best = vertices[0];
    let mut worst = vertices[0];
    for &v in &vertices[1..] {
        if v.pnl > best.pnl {
            best = v;
        }
        if v.pnl < worst.pnl {
            worst = v;
        }
    }

    let max_profit = if unlimited_profit {
        Extremum::Unlimited
    } else {
        Extremum::Bounded {
            pnl: clean_zero(best.pnl),
            spot: clean_zero(best.spot),
            at_zero_boundary: domain_mode == PriceDomainMode::NonNegativeSpot && best.spot <= 1e-9,
        }
    };

    let max_loss = if unlimited_loss {
        Extremum::Unlimited
    } else {
        Extremum::Bounded {
            pnl: clean_zero(worst.pnl),
            spot: clean_zero(worst.spot),
            at_zero_boundary: domain_mode == PriceDomainMode::NonNegativeSpot && worst.spot <= 1e-9,
        }
    };

    PayoffExtrema {
        max_profit,
        max_loss,
    }
}

#[inline]
fn clean_zero(x: f64) -> f64 {
    if x.abs() < 1e-11 { 0.0 } else { x }
}
