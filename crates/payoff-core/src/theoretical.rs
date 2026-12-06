use crate::models::{
    DiscreteDividend, ExerciseStyle, Extremum, OptionLegSpec, OptionRight, PayoffExtrema,
    PriceDomainMode, StrategyPosition,
};
use core::f64::consts::{FRAC_1_SQRT_2, PI};
use serde::{Deserialize, Serialize};

const INV_SQRT_2PI: f64 = 0.3989422804014327;
const EPSILON: f64 = 1e-12;

/// Full 1st-, 2nd-, and 3rd-order Greeks bundle (`option` or `portfolio`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GreeksSnapshot {
    pub theoretical_value: f64,
    pub delta: f64,
    pub gamma: f64,
    pub vega: f64,
    pub theta: f64,
    pub rho: f64,
    pub vanna: f64,
    pub volga: f64,
    pub charm: f64,
    pub speed: f64,
    pub zomma: f64,
    pub color: f64,
}

impl GreeksSnapshot {
    #[inline]
    pub fn add_scaled(&mut self, other: &Self, scale: f64) {
        self.theoretical_value += other.theoretical_value * scale;
        self.delta += other.delta * scale;
        self.gamma += other.gamma * scale;
        self.vega += other.vega * scale;
        self.theta += other.theta * scale;
        self.rho += other.rho * scale;
        self.vanna += other.vanna * scale;
        self.volga += other.volga * scale;
        self.charm += other.charm * scale;
        self.speed += other.speed * scale;
        self.zomma += other.zomma * scale;
        self.color += other.color * scale;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheoreticalPoint {
    pub spot: f64,
    pub pnl: f64,
    pub delta: f64,
    pub gamma: f64,
    pub theta: f64,
    pub vega: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontExpiryAnalysis {
    pub front_expiry_years: f64,
    pub curve: Vec<TheoreticalPoint>,
    pub breakevens: Vec<f64>,
    pub extrema: PayoffExtrema,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioCell {
    pub row_idx: usize,
    pub col_idx: usize,
    pub spot: f64,
    pub shock_value: f64,
    pub pnl: f64,
    pub return_on_margin_pct: f64,
    pub delta: f64,
    pub gamma: f64,
    pub vega: f64,
    pub theta: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatrixAxisMode {
    HorizonDays,
    VolShift,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioMatrix {
    pub axis_mode: MatrixAxisMode,
    pub spot_levels: Vec<f64>,
    pub column_values: Vec<f64>,
    pub cells: Vec<ScenarioCell>,
}

/// Standard normal probability density function.
#[inline]
pub fn norm_pdf(x: f64) -> f64 {
    INV_SQRT_2PI * (-0.5 * x * x).exp()
}

/// Standard normal CDF accurate deep into +-38 sigma via `libm::erfc`.
#[inline]
pub fn norm_cdf(x: f64) -> f64 {
    if !x.is_finite() {
        if x.is_nan() {
            return f64::NAN;
        }
        return if x.is_sign_positive() { 1.0 } else { 0.0 };
    }
    0.5 * libm::erfc(-x * FRAC_1_SQRT_2)
}

/// Inverse standard normal CDF (Acklam rational approximation + 1 Halley refinement).
pub fn norm_inv_cdf(p: f64) -> f64 {
    if p <= 0.0 {
        return f64::NEG_INFINITY;
    }
    if p >= 1.0 {
        return f64::INFINITY;
    }
    if !p.is_finite() {
        return f64::NAN;
    }

    const A: [f64; 6] = [
        -3.969683028665376e+01,
        2.209460984245205e+02,
        -2.759285104469687e+02,
        1.383577518672690e+02,
        -3.066479806614716e+01,
        2.506628277459239e+00,
    ];
    const B: [f64; 5] = [
        -5.447609879822406e+01,
        1.615858368580409e+02,
        -1.556989798598866e+02,
        6.680131188771972e+01,
        -1.328068155288572e+01,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-03,
        -3.223964580411365e-01,
        -2.400758277161838e+00,
        -2.549732539343734e+00,
        4.374664141464968e+00,
        2.938163982698783e+00,
    ];
    const D: [f64; 4] = [
        7.784695709041462e-03,
        3.224671290700398e-01,
        2.445134137142996e+00,
        3.754408661907416e+00,
    ];

    const P_LOW: f64 = 0.02425;
    const P_HIGH: f64 = 1.0 - P_LOW;

    let mut x = if p < P_LOW {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= P_HIGH {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    };

    // Single Halley refinement to machine precision
    let e = norm_cdf(x) - p;
    let u = e / norm_pdf(x).max(1e-300);
    x -= u / (1.0 + 0.5 * x * u);
    x
}

/// Genz (2004) 10-point Gauss-Legendre bivariate standard normal CDF `M(a, b, rho)`.
pub fn bivariate_norm_cdf(a: f64, b: f64, rho: f64) -> f64 {
    if a.is_nan() || b.is_nan() || rho.is_nan() {
        return f64::NAN;
    }
    let r = rho.clamp(-1.0, 1.0);
    if a == f64::NEG_INFINITY || b == f64::NEG_INFINITY {
        return 0.0;
    }
    if a == f64::INFINITY {
        return norm_cdf(b);
    }
    if b == f64::INFINITY {
        return norm_cdf(a);
    }
    if r == 0.0 {
        return norm_cdf(a) * norm_cdf(b);
    }
    if r >= 1.0 - 1e-15 {
        return norm_cdf(a.min(b));
    }
    if r <= -1.0 + 1e-15 {
        return (norm_cdf(a) - norm_cdf(-b)).max(0.0);
    }

    const X10: [f64; 10] = [
        0.01304673574141414,
        0.06746831665550774,
        0.16029521585048778,
        0.2833023029353764,
        0.42556283050918436,
        0.5744371694908156,
        0.7166976970646236,
        0.8397047841495122,
        0.9325316833444923,
        0.9869532642585859,
    ];
    const W10: [f64; 10] = [
        0.03333567215434407,
        0.0747256745752903,
        0.10954318125799102,
        0.13463335965499817,
        0.14776211235737644,
        0.14776211235737644,
        0.13463335965499817,
        0.10954318125799102,
        0.0747256745752903,
        0.03333567215434407,
    ];

    let h = -a;
    let k = -b;
    let hk = h * k;
    let mut bvn = 0.0;

    if r.abs() < 0.925 {
        let hs = 0.5 * (h * h + k * k);
        let asr = r.asin();
        for i in 0..10 {
            let sn = (asr * X10[i]).sin();
            bvn += W10[i] * ((sn * hk - hs) / (1.0 - sn * sn)).exp();
        }
        bvn = bvn * asr / (2.0 * PI) + norm_cdf(-h) * norm_cdf(-k);
    } else if r < 0.0 {
        let k_neg = -k;
        let hk_neg = -hk;
        if r.abs() < 1.0 {
            let as2 = (1.0 - r) * (1.0 + r);
            let mut a_sqrt = as2.sqrt();
            let bs = (h - k_neg).powi(2);
            let c = (4.0 - hk_neg) / 8.0;
            let d = (12.0 - hk_neg) / 16.0;
            let asr = -(bs / as2 + hk_neg) / 2.0;
            if asr > -100.0 {
                bvn = a_sqrt
                    * asr.exp()
                    * (1.0 - c * (bs - as2) * (1.0 - d * bs / 5.0) / 3.0
                        + c * d * as2 * as2 / 5.0);
            }
            if -hk_neg < 100.0 {
                let b_sqrt = bs.sqrt();
                bvn -= (-hk_neg / 2.0).exp()
                    * (2.0 * PI).sqrt()
                    * norm_cdf(-b_sqrt / a_sqrt)
                    * b_sqrt
                    * (1.0 - c * bs * (1.0 - d * bs / 5.0) / 3.0);
            }
            a_sqrt *= 0.5;
            for i in 0..10 {
                let xs = (a_sqrt * X10[i]).powi(2);
                let rs = (1.0 - xs).sqrt();
                let asr = -(bs / xs + hk_neg) / 2.0;
                if asr > -100.0 {
                    bvn += a_sqrt
                        * W10[i]
                        * asr.exp()
                        * ((-hk_neg * (1.0 - rs) / (2.0 * (1.0 + rs))).exp() / rs
                            - (1.0 + c * xs * (1.0 + d * xs)));
                }
            }
            bvn = -bvn / (2.0 * PI);
        }
        bvn = -bvn;
        if k_neg > h {
            bvn += norm_cdf(k_neg) - norm_cdf(h);
        }
        return (norm_cdf(a) - bvn).clamp(0.0, 1.0);
    } else {
        if r.abs() < 1.0 {
            let as2 = (1.0 - r) * (1.0 + r);
            let mut a_sqrt = as2.sqrt();
            let bs = (h - k).powi(2);
            let c = (4.0 - hk) / 8.0;
            let d = (12.0 - hk) / 16.0;
            let asr = -(bs / as2 + hk) / 2.0;
            if asr > -100.0 {
                bvn = a_sqrt
                    * asr.exp()
                    * (1.0 - c * (bs - as2) * (1.0 - d * bs / 5.0) / 3.0
                        + c * d * as2 * as2 / 5.0);
            }
            if -hk < 100.0 {
                let b_sqrt = bs.sqrt();
                bvn -= (-hk / 2.0).exp()
                    * (2.0 * PI).sqrt()
                    * norm_cdf(-b_sqrt / a_sqrt)
                    * b_sqrt
                    * (1.0 - c * bs * (1.0 - d * bs / 5.0) / 3.0);
            }
            a_sqrt *= 0.5;
            for i in 0..10 {
                let xs = (a_sqrt * X10[i]).powi(2);
                let rs = (1.0 - xs).sqrt();
                let asr = -(bs / xs + hk) / 2.0;
                if asr > -100.0 {
                    bvn += a_sqrt
                        * W10[i]
                        * asr.exp()
                        * ((-hk * (1.0 - rs) / (2.0 * (1.0 + rs))).exp() / rs
                            - (1.0 + c * xs * (1.0 + d * xs)));
                }
            }
            bvn = -bvn / (2.0 * PI);
        }
        bvn += norm_cdf(-h.max(k));
    }
    bvn.clamp(0.0, 1.0)
}

/// Brent root finder for bracketed scalar continuous functions.
pub fn brent_with_endpoints<F>(
    mut f: F,
    mut a: f64,
    mut b: f64,
    fa_opt: Option<f64>,
    fb_opt: Option<f64>,
    tol: f64,
    max_iter: usize,
) -> Option<f64>
where
    F: FnMut(f64) -> f64,
{
    let mut fa = fa_opt.unwrap_or_else(|| f(a));
    let mut fb = fb_opt.unwrap_or_else(|| f(b));
    if !fa.is_finite() || !fb.is_finite() || fa * fb > 0.0 {
        return None;
    }
    if fa == 0.0 {
        return Some(a);
    }
    if fb == 0.0 {
        return Some(b);
    }
    if fa.abs() < fb.abs() {
        core::mem::swap(&mut a, &mut b);
        core::mem::swap(&mut fa, &mut fb);
    }

    let mut c = a;
    let mut fc = fa;
    let mut d = 0.0;
    let mut mflag = true;

    for _ in 0..max_iter {
        if (b - a).abs() <= tol || fb == 0.0 {
            return Some(b);
        }
        let mut s = if (fa - fc).abs() > f64::EPSILON && (fb - fc).abs() > f64::EPSILON {
            a * fb * fc / ((fa - fb) * (fa - fc))
                + b * fa * fc / ((fb - fa) * (fb - fc))
                + c * fa * fb / ((fc - fa) * (fc - fb))
        } else {
            b - fb * (b - a) / (fb - fa)
        };

        let mid = 0.5 * (a + b);
        let lo = (3.0 * a + b) * 0.25;
        let cond1 = !(s > lo.min(b) && s < lo.max(b));
        let cond2 = mflag && (s - b).abs() >= 0.5 * (b - c).abs();
        let cond3 = !mflag && (s - b).abs() >= 0.5 * (c - d).abs();
        let cond4 = mflag && (b - c).abs() < tol;
        let cond5 = !mflag && (c - d).abs() < tol;

        if cond1 || cond2 || cond3 || cond4 || cond5 || !s.is_finite() {
            s = mid;
            mflag = true;
        } else {
            mflag = false;
        }

        let fs = f(s);
        if !fs.is_finite() {
            return None;
        }
        d = c;
        c = b;
        fc = fb;

        if fa * fs < 0.0 {
            b = s;
            fb = fs;
        } else {
            a = s;
            fa = fs;
        }

        if fa.abs() < fb.abs() {
            core::mem::swap(&mut a, &mut b);
            core::mem::swap(&mut fa, &mut fb);
        }
    }
    Some(b)
}

/// Present value of discrete cash dividends occurring in `(elapsed, elapsed + tau]`.
#[inline]
pub fn pv_discrete_dividends_shifted(
    dividends: &[DiscreteDividend],
    elapsed: f64,
    tau: f64,
    r: f64,
) -> f64 {
    let end = elapsed + tau;
    let mut pv = 0.0;
    for d in dividends {
        if d.time_years > elapsed + 1e-9 && d.time_years <= end + 1e-9 && d.amount > 0.0 {
            let dt = d.time_years - elapsed;
            pv += d.amount * (-r * dt).exp();
        }
    }
    pv
}

/// Generalized Black-Scholes-Merton price + 11 analytical Greeks (`options-greeks-engine` parity).
#[allow(clippy::too_many_arguments)]
pub fn bsm_greeks(
    s_raw: f64,
    k: f64,
    t: f64,
    r: f64,
    q: f64,
    sigma: f64,
    right: OptionRight,
    dividends: &[DiscreteDividend],
    elapsed_offset: f64,
) -> GreeksSnapshot {
    let eta = match right {
        OptionRight::Call => 1.0,
        OptionRight::Put => -1.0,
    };

    if t <= EPSILON {
        let intrinsic = (eta * (s_raw - k)).max(0.0);
        let delta = if (s_raw - k).abs() <= EPSILON * k.abs().max(1.0) {
            0.5 * eta
        } else if eta * (s_raw - k) > 0.0 {
            eta
        } else {
            0.0
        };
        return GreeksSnapshot {
            theoretical_value: intrinsic,
            delta,
            ..Default::default()
        };
    }

    // Bachelier Normal fallback when spot or strike <= 0 in UnboundedSigned futures mode.
    if s_raw <= EPSILON || k <= EPSILON {
        let disc_r = (-r * t).exp();
        let norm_vol = (sigma * s_raw.abs().max(k.abs()).max(10.0)).max(1e-4);
        let std_t = norm_vol * t.sqrt();
        let d = (s_raw - k) / std_t;
        let cdf_d = norm_cdf(eta * d);
        let pdf_d = norm_pdf(d);
        let price = disc_r * (eta * (s_raw - k) * cdf_d + std_t * pdf_d);
        let delta = disc_r * eta * cdf_d;
        let gamma = disc_r * pdf_d / std_t;
        let vega = disc_r * t.sqrt() * pdf_d * s_raw.abs().max(k.abs()).max(10.0);
        let theta = -disc_r * norm_vol * pdf_d / (2.0 * t.sqrt()) + r * price;
        return GreeksSnapshot {
            theoretical_value: price,
            delta,
            gamma,
            vega,
            theta,
            rho: -t * price,
            ..Default::default()
        };
    }

    let pv_divs = pv_discrete_dividends_shifted(dividends, elapsed_offset, t, r);
    let s = (s_raw - pv_divs).max(EPSILON);
    let disc_q = (-q * t).exp();
    let disc_r = (-r * t).exp();

    if sigma <= EPSILON {
        let fwd_signed = eta * (s * disc_q - k * disc_r);
        if fwd_signed > 0.0 {
            return GreeksSnapshot {
                theoretical_value: fwd_signed,
                delta: eta * disc_q,
                theta: q * eta * s * disc_q - r * eta * k * disc_r,
                rho: eta * k * t * disc_r,
                charm: -q * eta * disc_q,
                ..Default::default()
            };
        }
        return GreeksSnapshot::default();
    }

    let sqrt_t = t.sqrt();
    let sig_sqrt_t = sigma * sqrt_t;
    let b = r - q;
    let d1 = ((s / k).ln() + (b + 0.5 * sigma * sigma) * t) / sig_sqrt_t;
    let d2 = d1 - sig_sqrt_t;
    let pdf_d1 = norm_pdf(d1);

    let gamma = disc_q * pdf_d1 / (s * sig_sqrt_t);
    let vega = s * disc_q * pdf_d1 * sqrt_t;
    let common_theta = -(s * disc_q * pdf_d1 * sigma) / (2.0 * sqrt_t);
    let common_charm = disc_q * pdf_d1 * (2.0 * b * t - d2 * sig_sqrt_t) / (2.0 * t * sig_sqrt_t);

    let (theo, delta, theta, rho, charm) = if right == OptionRight::Call {
        let n1 = norm_cdf(d1);
        let n2 = norm_cdf(d2);
        (
            s * disc_q * n1 - k * disc_r * n2,
            disc_q * n1,
            common_theta - r * k * disc_r * n2 + q * s * disc_q * n1,
            k * t * disc_r * n2,
            q * disc_q * n1 - common_charm,
        )
    } else {
        let nm1 = norm_cdf(-d1);
        let nm2 = norm_cdf(-d2);
        (
            k * disc_r * nm2 - s * disc_q * nm1,
            -disc_q * nm1,
            common_theta + r * k * disc_r * nm2 - q * s * disc_q * nm1,
            -k * t * disc_r * nm2,
            -q * disc_q * nm1 - common_charm,
        )
    };

    let vanna = -disc_q * pdf_d1 * d2 / sigma;
    let volga = vega * d1 * d2 / sigma;
    let speed = -(gamma / s) * (d1 / sig_sqrt_t + 1.0);
    let zomma = gamma * (d1 * d2 - 1.0) / sigma;
    let color = (gamma / (2.0 * t))
        * (2.0 * q * t + 1.0 + d1 * (2.0 * b * t - d2 * sig_sqrt_t) / sig_sqrt_t);

    GreeksSnapshot {
        theoretical_value: theo,
        delta,
        gamma,
        vega,
        theta,
        rho,
        vanna,
        volga,
        charm,
        speed,
        zomma,
        color,
    }
}

#[inline]
fn bs_phi(s: f64, t: f64, gamma: f64, h: f64, i: f64, r: f64, b: f64, sigma: f64) -> f64 {
    let v2 = sigma * sigma;
    let sig_sqrt_t = sigma * t.sqrt();
    let lambda = (-r + gamma * b + 0.5 * gamma * (gamma - 1.0) * v2) * t;
    let d1 = -((s / h).ln() + (b + (gamma - 0.5) * v2) * t) / sig_sqrt_t;
    let d2 = d1 - 2.0 * (i / s).ln() / sig_sqrt_t;
    let kappa = (2.0 * b) / v2 + (2.0 * gamma - 1.0);
    lambda.exp() * s.powf(gamma) * (norm_cdf(d1) - (i / s).powf(kappa) * norm_cdf(d2))
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn bs_psi(
    s: f64,
    t: f64,
    gamma: f64,
    h: f64,
    i2: f64,
    i1: f64,
    t1: f64,
    r: f64,
    b: f64,
    sigma: f64,
) -> f64 {
    let v2 = sigma * sigma;
    let sig_sqrt_t1 = sigma * t1.sqrt();
    let sig_sqrt_t = sigma * t.sqrt();
    let drift_t1 = (b + (gamma - 0.5) * v2) * t1;
    let drift_t = (b + (gamma - 0.5) * v2) * t;

    let e1 = ((s / i1).ln() + drift_t1) / sig_sqrt_t1;
    let e2 = ((i2 * i2 / (s * i1)).ln() + drift_t1) / sig_sqrt_t1;
    let e3 = ((s / i1).ln() - drift_t1) / sig_sqrt_t1;
    let e4 = ((i2 * i2 / (s * i1)).ln() - drift_t1) / sig_sqrt_t1;

    let f1 = ((s / h).ln() + drift_t) / sig_sqrt_t;
    let f2 = ((i2 * i2 / (s * h)).ln() + drift_t) / sig_sqrt_t;
    let f3 = ((i1 * i1 / (s * h)).ln() + drift_t) / sig_sqrt_t;
    let f4 = (((s * i1 * i1) / (h * i2 * i2)).ln() + drift_t) / sig_sqrt_t;

    let rho = (t1 / t).sqrt();
    let lambda = (-r + gamma * b + 0.5 * gamma * (gamma - 1.0) * v2) * t;
    let kappa = (2.0 * b) / v2 + (2.0 * gamma - 1.0);

    let term = bivariate_norm_cdf(-e1, -f1, rho)
        - (i2 / s).powf(kappa) * bivariate_norm_cdf(-e2, -f2, rho)
        - (i1 / s).powf(kappa) * bivariate_norm_cdf(-e3, -f3, -rho)
        + (i1 / i2).powf(kappa) * bivariate_norm_cdf(-e4, -f4, -rho);

    lambda.exp() * s.powf(gamma) * term
}

fn american_call_2002(s: f64, x: f64, t: f64, r: f64, b: f64, sigma: f64) -> f64 {
    if b >= r {
        return bsm_greeks(s, x, t, r, r - b, sigma, OptionRight::Call, &[], 0.0).theoretical_value;
    }
    let v2 = sigma * sigma;
    let disc_term = ((b / v2 - 0.5).powi(2) + 2.0 * r / v2).max(0.0).sqrt();
    let beta = (0.5 - b / v2) + disc_term;
    if beta <= 1.0 + 1e-12 {
        let eur =
            bsm_greeks(s, x, t, r, r - b, sigma, OptionRight::Call, &[], 0.0).theoretical_value;
        return eur.max(s - x);
    }

    let b_inf = (beta / (beta - 1.0)) * x;
    let b_0 = x.max((r / (r - b)) * x);
    if (b_inf - b_0).abs() <= 1e-12 * x {
        let eur =
            bsm_greeks(s, x, t, r, r - b, sigma, OptionRight::Call, &[], 0.0).theoretical_value;
        return eur.max(s - x);
    }

    let t1 = 0.5 * (5.0_f64.sqrt() - 1.0) * t;
    let tau_rem = t - t1;
    let h1 = -(b * tau_rem + 2.0 * sigma * tau_rem.sqrt()) * ((x * x) / ((b_inf - b_0) * b_0));
    let h2 = -(b * t + 2.0 * sigma * t.sqrt()) * ((x * x) / ((b_inf - b_0) * b_0));
    let i1 = b_0 + (b_inf - b_0) * (1.0 - h1.exp());
    let i2 = b_0 + (b_inf - b_0) * (1.0 - h2.exp());

    if s >= i2 {
        return s - x;
    }

    let alpha1 = (i1 - x) * i1.powf(-beta);
    let alpha2 = (i2 - x) * i2.powf(-beta);

    let val = alpha2 * s.powf(beta) - alpha2 * bs_phi(s, t1, beta, i2, i2, r, b, sigma)
        + bs_phi(s, t1, 1.0, i2, i2, r, b, sigma)
        - bs_phi(s, t1, 1.0, i1, i2, r, b, sigma)
        - x * bs_phi(s, t1, 0.0, i2, i2, r, b, sigma)
        + x * bs_phi(s, t1, 0.0, i1, i2, r, b, sigma)
        + alpha1 * bs_phi(s, t1, beta, i1, i2, r, b, sigma)
        - alpha1 * bs_psi(s, t, beta, i1, i2, i1, t1, r, b, sigma)
        + bs_psi(s, t, 1.0, i1, i2, i1, t1, r, b, sigma)
        - bs_psi(s, t, 1.0, x, i2, i1, t1, r, b, sigma)
        - x * bs_psi(s, t, 0.0, i1, i2, i1, t1, r, b, sigma)
        + x * bs_psi(s, t, 0.0, x, i2, i1, t1, r, b, sigma);

    let eur =
        bsm_greeks(s, x, t, r, r - b, sigma, OptionRight::Call, &[], 0.0).theoretical_value;
    val.max(eur).max((s - x).max(0.0))
}

/// Fast theoretical option price (BSM European or Bjerksund-Stensland 2002 American).
#[allow(clippy::too_many_arguments)]
pub fn option_theoretical_price(
    s_raw: f64,
    k: f64,
    t: f64,
    r: f64,
    q: f64,
    sigma: f64,
    right: OptionRight,
    style: ExerciseStyle,
    dividends: &[DiscreteDividend],
    elapsed_offset: f64,
) -> f64 {
    if style == ExerciseStyle::European || t <= EPSILON || sigma <= EPSILON || s_raw <= EPSILON || k <= EPSILON {
        return bsm_greeks(s_raw, k, t, r, q, sigma, right, dividends, elapsed_offset)
            .theoretical_value;
    }
    let eta = match right {
        OptionRight::Call => 1.0,
        OptionRight::Put => -1.0,
    };
    let pv_divs = pv_discrete_dividends_shifted(dividends, elapsed_offset, t, r);
    let s = (s_raw - pv_divs).max(EPSILON);
    let b = r - q;
    let p = match right {
        OptionRight::Call => american_call_2002(s, k, t, r, b, sigma),
        OptionRight::Put => american_call_2002(k, s, t, r - b, -b, sigma),
    };
    p.max((eta * (s_raw - k)).max(0.0))
}

/// Full 11 Greeks for an individual leg at given remaining `tau`, shifted rate/vol.
pub fn leg_greeks(
    leg: &OptionLegSpec,
    position: &StrategyPosition,
    spot: f64,
    elapsed_years: f64,
) -> GreeksSnapshot {
    let eff_k = if position.domain_mode == PriceDomainMode::NonNegativeSpot {
        leg.effective_strike()
    } else {
        leg.strike - leg.cash_in_lieu / leg.multiplier.max(1.0)
    };
    let tau = (leg.time_to_expiry_years - elapsed_years).max(0.0);
    let r = position.rate_at(tau);
    let q = position.dividend_yield;
    let sigma = (leg
        .implied_volatility
        .unwrap_or(position.historical_volatility)
        + position.vol_shift)
        .max(0.0001);

    let base = if leg.exercise_style == ExerciseStyle::European
        || tau <= EPSILON
        || spot <= EPSILON
        || eff_k <= EPSILON
    {
        bsm_greeks(
            spot,
            eff_k,
            tau,
            r,
            q,
            sigma,
            leg.right,
            &position.discrete_dividends,
            elapsed_years,
        )
    } else {
        // Use BS2002 price + central finite-difference Greeks consistent with options-greeks-engine
        let eval = |sx: f64, tx: f64, rx: f64, sigx: f64| {
            option_theoretical_price(
                sx,
                eff_k,
                tx,
                rx,
                q,
                sigx,
                leg.right,
                ExerciseStyle::American,
                &position.discrete_dividends,
                elapsed_years,
            )
        };
        let theo = eval(spot, tau, r, sigma);
        let hs = (spot * 1e-3).max(1e-4);
        let hsig = (1e-3_f64).min(0.25 * sigma).max(1e-6);
        let hr = 1e-4;
        let ht = (tau * 1e-3).min(1e-4).max(1e-7);

        let p_sp = eval(spot + hs, tau, r, sigma);
        let p_sm = eval((spot - hs).max(EPSILON), tau, r, sigma);
        let p_s2p = eval(spot + 2.0 * hs, tau, r, sigma);
        let p_s2m = eval((spot - 2.0 * hs).max(EPSILON), tau, r, sigma);

        let delta = (p_sp - p_sm) / (2.0 * hs);
        let gamma = (p_sp - 2.0 * theo + p_sm) / (hs * hs);
        let speed = (p_s2p - 2.0 * p_sp + 2.0 * p_sm - p_s2m) / (2.0 * hs * hs * hs);

        let p_vp = eval(spot, tau, r, sigma + hsig);
        let p_vm = eval(spot, tau, r, sigma - hsig);
        let vega = (p_vp - p_vm) / (2.0 * hsig);
        let volga = (p_vp - 2.0 * theo + p_vm) / (hsig * hsig);

        let p_sp_vp = eval(spot + hs, tau, r, sigma + hsig);
        let p_sp_vm = eval(spot + hs, tau, r, sigma - hsig);
        let p_sm_vp = eval((spot - hs).max(EPSILON), tau, r, sigma + hsig);
        let p_sm_vm = eval((spot - hs).max(EPSILON), tau, r, sigma - hsig);
        let vanna = (p_sp_vp - p_sp_vm - p_sm_vp + p_sm_vm) / (4.0 * hs * hsig);
        let g_vp = (p_sp_vp - 2.0 * p_vp + p_sm_vp) / (hs * hs);
        let g_vm = (p_sp_vm - 2.0 * p_vm + p_sm_vm) / (hs * hs);
        let zomma = (g_vp - g_vm) / (2.0 * hsig);

        let (theta, charm, color) = if tau > 2.0 * ht {
            let p_tp = eval(spot, tau + ht, r, sigma);
            let p_tm = eval(spot, tau - ht, r, sigma);
            let theta = -(p_tp - p_tm) / (2.0 * ht);
            let d_tp = (eval(spot + hs, tau + ht, r, sigma)
                - eval((spot - hs).max(EPSILON), tau + ht, r, sigma))
                / (2.0 * hs);
            let d_tm = (eval(spot + hs, tau - ht, r, sigma)
                - eval((spot - hs).max(EPSILON), tau - ht, r, sigma))
                / (2.0 * hs);
            let charm = -(d_tp - d_tm) / (2.0 * ht);
            let g_tp = (eval(spot + hs, tau + ht, r, sigma) - 2.0 * p_tp
                + eval((spot - hs).max(EPSILON), tau + ht, r, sigma))
                / (hs * hs);
            let g_tm = (eval(spot + hs, tau - ht, r, sigma) - 2.0 * p_tm
                + eval((spot - hs).max(EPSILON), tau - ht, r, sigma))
                / (hs * hs);
            let color = -(g_tp - g_tm) / (2.0 * ht);
            (theta, charm, color)
        } else {
            let p_tp = eval(spot, tau + ht, r, sigma);
            (-(p_tp - theo) / ht, 0.0, 0.0)
        };

        let rho = (eval(spot, tau, r + hr, sigma) - eval(spot, tau, r - hr, sigma)) / (2.0 * hr);

        GreeksSnapshot {
            theoretical_value: theo,
            delta,
            gamma,
            vega,
            theta,
            rho,
            vanna,
            volga,
            charm,
            speed,
            zomma,
            color,
        }
    };

    // Scale theta/charm/color to per-calendar-day/trading-day/minute via DayCountConvention, and vega/rho per 1%
    let dpy = position.day_count.days_per_year();
    GreeksSnapshot {
        theoretical_value: base.theoretical_value,
        delta: base.delta,
        gamma: base.gamma,
        vega: base.vega * 0.01,
        theta: base.theta / dpy,
        rho: base.rho * 0.01,
        vanna: base.vanna * 0.01,
        volga: base.volga * 0.0001,
        charm: base.charm / dpy,
        speed: base.speed,
        zomma: base.zomma * 0.01,
        color: base.color / dpy,
    }
}

/// Computes full position theoretical P&L and scaled dollar Greeks at `(spot, elapsed_years)`.
pub fn evaluate_portfolio_at(
    position: &StrategyPosition,
    spot: f64,
    elapsed_years: f64,
) -> (f64, GreeksSnapshot) {
    let mut agg = GreeksSnapshot::default();
    let mut pnl = -position.total_fees();
    let qty = position.package_quantity.max(1) as f64;

    for leg in &position.option_legs {
        let sign = leg.side.sign();
        let mult = if leg.multiplier > 0.0 {
            leg.multiplier
        } else {
            100.0
        };
        let scale = (leg.ratio.max(1) as f64) * qty * mult;
        let g = leg_greeks(leg, position, spot, elapsed_years);
        let entry = leg.effective_price(position.fill_policy);
        pnl += sign * (g.theoretical_value - entry) * scale;
        agg.add_scaled(&g, sign * scale);
    }

    for und in &position.underlying_legs {
        let sign = und.side.sign();
        let mult = if und.multiplier > 0.0 {
            und.multiplier
        } else {
            1.0
        };
        let scale = und.units.abs() * qty * mult;
        let entry = und.effective_price(position.fill_policy);
        pnl += sign * (spot - entry) * scale;
        agg.theoretical_value += sign * spot * scale;
        agg.delta += sign * scale;
    }

    (pnl, agg)
}

/// Fast scalar P&L at `(spot, elapsed_years)` without full 11-Greek finite differences.
pub fn evaluate_theoretical_pnl_at(
    position: &StrategyPosition,
    spot: f64,
    elapsed_years: f64,
) -> f64 {
    let mut pnl = -position.total_fees();
    let qty = position.package_quantity.max(1) as f64;
    // Use closed-form BSM (with escrowed dividends) for dense curve/matrix sweeps on large >24-leg floor baskets
    // to keep 100-leg WASM updates sub-40ms while preserving BS2002 on <=24-leg books.
    let large_basket = position.option_legs.len() > 24;

    for leg in &position.option_legs {
        let sign = leg.side.sign();
        let mult = if leg.multiplier > 0.0 {
            leg.multiplier
        } else {
            100.0
        };
        let eff_k = if position.domain_mode == PriceDomainMode::NonNegativeSpot {
            leg.effective_strike()
        } else {
            leg.strike - leg.cash_in_lieu / mult
        };
        let scale = (leg.ratio.max(1) as f64) * qty * mult;
        let tau = (leg.time_to_expiry_years - elapsed_years).max(0.0);
        let r = position.rate_at(tau);
        let sigma = (leg
            .implied_volatility
            .unwrap_or(position.historical_volatility)
            + position.vol_shift)
            .max(0.0001);
        let style = if large_basket {
            ExerciseStyle::European
        } else {
            leg.exercise_style
        };
        let val = option_theoretical_price(
            spot,
            eff_k,
            tau,
            r,
            position.dividend_yield,
            sigma,
            leg.right,
            style,
            &position.discrete_dividends,
            elapsed_years,
        );
        pnl += sign * (val - leg.effective_price(position.fill_policy)) * scale;
    }

    for und in &position.underlying_legs {
        let sign = und.side.sign();
        let mult = if und.multiplier > 0.0 {
            und.multiplier
        } else {
            1.0
        };
        let scale = und.units.abs() * qty * mult;
        pnl += sign * (spot - und.effective_price(position.fill_policy)) * scale;
    }

    pnl
}

/// Samples a smooth theoretical curve over `[x_min, x_max]` (used for `T+0`, `T+k`, and multi-expiry front slice).
pub fn sample_theoretical_curve(
    position: &StrategyPosition,
    x_min: f64,
    x_max: f64,
    elapsed_years: f64,
    num_points: usize,
) -> Vec<TheoreticalPoint> {
    let n = num_points.max(16);
    let mut spots = Vec::with_capacity(n + position.option_legs.len() + 2);
    let span = (x_max - x_min).max(1e-6);
    for i in 0..n {
        let frac = i as f64 / (n - 1) as f64;
        spots.push(x_min + frac * span);
    }
    // Inject exact strikes & spot so multi-expiry front kinks never get rounded off
    if position.spot >= x_min && position.spot <= x_max {
        spots.push(position.spot);
    }
    for leg in &position.option_legs {
        let k = if position.domain_mode == PriceDomainMode::NonNegativeSpot {
            leg.effective_strike()
        } else {
            leg.strike - leg.cash_in_lieu / leg.multiplier.max(1.0)
        };
        if k >= x_min && k <= x_max {
            spots.push(k);
        }
    }
    spots.sort_by(|a, b| a.total_cmp(b));
    spots.dedup_by(|a, b| (*a - *b).abs() <= 1e-7);

    spots
        .into_iter()
        .map(|s| TheoreticalPoint {
            spot: s,
            pnl: evaluate_theoretical_pnl_at(position, s, elapsed_years),
            delta: 0.0,
            gamma: 0.0,
            theta: 0.0,
            vega: 0.0,
        })
        .collect()
}

/// Analyzes multi-expiration spreads (Calendar, Diagonal, Double Diagonal, PMCC, Jelly Roll) at `T_front`,
/// refining exact breakevens via Brent root-finding and extrema via golden-section search.
pub fn analyze_front_expiration(
    position: &StrategyPosition,
    x_min: f64,
    x_max: f64,
) -> FrontExpiryAnalysis {
    let front_t = position.front_expiry_years();
    let curve = sample_theoretical_curve(position, x_min, x_max, front_t, 96);

    // Solve sign changes on sampled curve via Brent polishing
    let mut breakevens = Vec::new();
    for w in curve.windows(2) {
        if w[0].pnl.abs() <= 1e-6 {
            push_unique_be(&mut breakevens, w[0].spot);
        } else if w[0].pnl * w[1].pnl < 0.0 {
            if let Some(root) = brent_with_endpoints(
                |s| evaluate_theoretical_pnl_at(position, s, front_t),
                w[0].spot,
                w[1].spot,
                Some(w[0].pnl),
                Some(w[1].pnl),
                1e-7,
                40,
            ) {
                push_unique_be(&mut breakevens, root);
            }
        }
    }
    if let Some(last) = curve.last() {
        if last.pnl.abs() <= 1e-6 {
            push_unique_be(&mut breakevens, last.spot);
        }
    }

    // Refine local maximum/minimum around sampled peak/trough via golden-section search
    let mut best = (curve[0].spot, curve[0].pnl);
    let mut worst = (curve[0].spot, curve[0].pnl);
    for (idx, pt) in curve.iter().enumerate() {
        if pt.pnl > best.1 {
            let a = if idx > 0 { curve[idx - 1].spot } else { pt.spot };
            let b = if idx + 1 < curve.len() {
                curve[idx + 1].spot
            } else {
                pt.spot
            };
            best = golden_extremum(
                |s| evaluate_theoretical_pnl_at(position, s, front_t),
                a,
                b,
                true,
            );
        }
        if pt.pnl < worst.1 {
            let a = if idx > 0 { curve[idx - 1].spot } else { pt.spot };
            let b = if idx + 1 < curve.len() {
                curve[idx + 1].spot
            } else {
                pt.spot
            };
            worst = golden_extremum(
                |s| evaluate_theoretical_pnl_at(position, s, front_t),
                a,
                b,
                false,
            );
        }
    }

    // Check far-tail slope at 4 * max_strike for unboundedness estimate
    let probe_hi = x_max.max(position.spot * 2.0) * 2.5;
    let probe_lo = if position.domain_mode == PriceDomainMode::NonNegativeSpot {
        0.0
    } else {
        -probe_hi
    };
    let y_hi_1 = evaluate_theoretical_pnl_at(position, probe_hi, front_t);
    let y_hi_2 = evaluate_theoretical_pnl_at(position, probe_hi + 20.0, front_t);
    let slope_hi = (y_hi_2 - y_hi_1) / 20.0;

    let max_profit = if slope_hi > 1e-3 {
        Extremum::Unlimited
    } else {
        let p0 = evaluate_theoretical_pnl_at(position, probe_lo, front_t);
        if p0 > best.1 && position.domain_mode == PriceDomainMode::NonNegativeSpot {
            Extremum::Bounded {
                pnl: p0,
                spot: 0.0,
                at_zero_boundary: true,
            }
        } else {
            Extremum::Bounded {
                pnl: best.1,
                spot: best.0,
                at_zero_boundary: best.0 <= 1e-7,
            }
        }
    };

    let max_loss = if slope_hi < -1e-3 {
        Extremum::Unlimited
    } else {
        let p0 = evaluate_theoretical_pnl_at(position, probe_lo, front_t);
        if p0 < worst.1 && position.domain_mode == PriceDomainMode::NonNegativeSpot {
            Extremum::Bounded {
                pnl: p0,
                spot: 0.0,
                at_zero_boundary: true,
            }
        } else {
            Extremum::Bounded {
                pnl: worst.1,
                spot: worst.0,
                at_zero_boundary: worst.0 <= 1e-7,
            }
        }
    };

    FrontExpiryAnalysis {
        front_expiry_years: front_t,
        curve,
        breakevens,
        extrema: PayoffExtrema {
            max_profit,
            max_loss,
        },
    }
}

fn push_unique_be(list: &mut Vec<f64>, val: f64) {
    if list.last().is_some_and(|p| (*p - val).abs() <= 1e-4) {
        return;
    }
    list.push(val);
}

fn golden_extremum<F: Fn(f64) -> f64>(f: F, mut a: f64, mut b: f64, maximize: bool) -> (f64, f64) {
    if (b - a).abs() <= 1e-7 {
        let mid = 0.5 * (a + b);
        return (mid, f(mid));
    }
    const PHI: f64 = 0.6180339887498949;
    let mut c = b - PHI * (b - a);
    let mut d = a + PHI * (b - a);
    let mut fc = f(c);
    let mut fd = f(d);
    for _ in 0..24 {
        let pick_left = if maximize { fc > fd } else { fc < fd };
        if pick_left {
            b = d;
            d = c;
            fd = fc;
            c = b - PHI * (b - a);
            fc = f(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + PHI * (b - a);
            fd = f(d);
        }
    }
    let mid = 0.5 * (a + b);
    (mid, f(mid))
}

/// Evaluates a Spot x (Horizon Days OR Vol Shift) scenario matrix for institutional heatmap displays.
pub fn compute_scenario_matrix(
    position: &StrategyPosition,
    axis_mode: MatrixAxisMode,
    spot_levels: &[f64],
    column_values: &[f64],
    margin_ref: f64,
) -> ScenarioMatrix {
    let mut cells = Vec::with_capacity(spot_levels.len() * column_values.len());
    let margin_denom = margin_ref.abs().max(1.0);
    let dpy = position.day_count.days_per_year();

    for (r_idx, &spot) in spot_levels.iter().enumerate() {
        for (c_idx, &col_val) in column_values.iter().enumerate() {
            let (pnl, g) = match axis_mode {
                MatrixAxisMode::HorizonDays => {
                    let elapsed = (col_val / dpy).max(0.0);
                    evaluate_portfolio_at(position, spot, elapsed)
                }
                MatrixAxisMode::VolShift => {
                    let mut shifted = position.clone();
                    shifted.vol_shift = position.vol_shift + col_val;
                    let elapsed = (position.horizon_days / dpy).max(0.0);
                    evaluate_portfolio_at(&shifted, spot, elapsed)
                }
            };
            cells.push(ScenarioCell {
                row_idx: r_idx,
                col_idx: c_idx,
                spot,
                shock_value: col_val,
                pnl,
                return_on_margin_pct: (pnl / margin_denom) * 100.0,
                delta: g.delta,
                gamma: g.gamma,
                vega: g.vega,
                theta: g.theta,
            });
        }
    }

    ScenarioMatrix {
        axis_mode,
        spot_levels: spot_levels.to_vec(),
        column_values: column_values.to_vec(),
        cells,
    }
}
