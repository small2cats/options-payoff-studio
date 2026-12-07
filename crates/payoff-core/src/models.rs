use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Option contract right. Serializes as `"Call"` / `"Put"` for `payoff-studio-interop.v1.json` parity.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum OptionRight {
    #[serde(alias = "call", alias = "CALL", alias = "C", alias = "c")]
    Call = 0,
    #[serde(alias = "put", alias = "PUT", alias = "P", alias = "p")]
    Put = 1,
}

impl OptionRight {
    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Call,
            _ => Self::Put,
        }
    }
}

/// Position leg side (Long = +1, Short = -1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum Side {
    #[serde(alias = "long", alias = "LONG", alias = "buy", alias = "Buy")]
    Long = 0,
    #[serde(alias = "short", alias = "SHORT", alias = "sell", alias = "Sell")]
    Short = 1,
}

impl Side {
    #[inline]
    pub const fn sign(self) -> f64 {
        match self {
            Self::Long => 1.0,
            Self::Short => -1.0,
        }
    }

    #[inline]
    pub const fn flipped(self) -> Self {
        match self {
            Self::Long => Self::Short,
            Self::Short => Self::Long,
        }
    }
}

/// Option exercise convention.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub enum ExerciseStyle {
    European = 0,
    #[default]
    American = 1,
}

/// Underlying non-option leg asset class.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub enum UnderlyingKind {
    /// Spot equity / ETF shares: contributes `-sign * entry_price * units * multiplier` to initial net cash flow.
    #[default]
    Equity = 0,
    /// Futures / forward contract: 0 initial option premium cash flow, linear variation margin P&L `sign * (S - entry_price) * units * multiplier`.
    Future = 1,
}

/// Execution fill assumption across Bid / Ask / Mid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "fraction", rename_all = "camelCase")]
#[derive(Default)]
pub enum FillPolicy {
    /// Buys execute at Ask, Sells execute at Bid (conservative institutional fill).
    #[default]
    NaturalBidAsk,
    /// Midpoint `(Bid + Ask) / 2`.
    Mid,
    /// Linear spread improvement from natural side (`0.0` = Natural, `0.5` = Mid, `1.0` = Opposite).
    SpreadFraction(f64),
    /// Uses each leg's explicit `entry_price` verbatim.
    CustomEntry,
}

/// Terminal underlying domain boundaries.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PriceDomainMode {
    /// Standard equity/ETF/index domain `S in [0, +inf)`.
    #[default]
    NonNegativeSpot = 0,
    /// Negative-price-capable futures / spread / rates domain `S in (-inf, +inf)`.
    UnboundedSigned = 1,
}

/// Annualization convention for Theta, Charm, and Color scaling.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DayCountConvention {
    #[default]
    Act365 = 0,
    Act252 = 1,
    IntradayMarketMinutes = 2,
}

impl DayCountConvention {
    #[inline]
    pub const fn days_per_year(self) -> f64 {
        match self {
            Self::Act365 => 365.0,
            Self::Act252 => 252.0,
            Self::IntradayMarketMinutes => 252.0 * 390.0,
        }
    }
}

/// Asset classification governing Strategy-Based Reg-T / CBOE Rule 10.3 & Portfolio Margin shocks.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum UnderlyingClass {
    /// Equity / narrow-based ETF (`20%/10%` Reg-T naked, `+/-15%` TIMS Portfolio Margin).
    #[default]
    EquityOrEtf = 0,
    /// Broad-based index such as SPX/NDX/RUT (`15%/10%` Reg-T naked, `-8%/+6%` TIMS Portfolio Margin).
    BroadIndex = 1,
    /// Exchange futures / options on futures (SPAN-style stress).
    Futures = 2,
}

/// Margin calculation engine mode.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MarginMode {
    #[default]
    StrategyBasedRegT = 0,
    PortfolioMarginTims = 1,
}

/// Execution & clearing fee charging basis.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FeeModel {
    /// Fees disabled (`total_fees() == 0.0`), preserving configured fee rates for toggling.
    None = 0,
    /// Per-contract option fee (plus per-unit underlying fee), scaled by `ratio * package_quantity`.
    PerContract = 1,
    /// Per-order / per-ticket fee scaled by `order_count` (`per_order_fee * order_count`).
    PerOrder = 2,
    /// Combined per-contract/per-unit and per-order fee schedule.
    #[default]
    #[serde(alias = "hybrid", alias = "both", alias = "combined")]
    PerContractAndOrder = 3,
}

const fn default_order_count() -> u32 {
    1
}

#[inline]
fn clean_non_neg(v: f64) -> f64 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

/// Per-order and per-unit execution fee & clearing/ORF schedule.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeSchedule {
    /// Fee charging mode (`None`, `PerContract`, `PerOrder`, or `PerContractAndOrder`).
    #[serde(default)]
    pub model: FeeModel,
    /// Commission + exchange/clearing/ORF fee per option contract (multiplied by `ratio * package_quantity`).
    #[serde(default)]
    pub per_option_contract: f64,
    /// Fee per equity share or futures contract (multiplied by `units * package_quantity`).
    #[serde(default)]
    pub per_share_or_future: f64,
    /// Flat execution/ticket surcharge applied per order (`per_order_fee * order_count`).
    #[serde(default, alias = "flatTicketFee", alias = "flat_ticket_fee")]
    pub per_order_fee: f64,
    /// Number of separate orders/tickets used to execute or close the position (default `1`).
    #[serde(default = "default_order_count")]
    pub order_count: u32,
}

impl Default for FeeSchedule {
    fn default() -> Self {
        Self {
            model: FeeModel::PerContractAndOrder,
            per_option_contract: 0.0,
            per_share_or_future: 0.0,
            per_order_fee: 0.0,
            order_count: 1,
        }
    }
}

/// Zero-curve vertex `(tenor_years, continuously_compounded_rate)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RatePoint {
    #[serde(alias = "tenor_years")]
    pub tenor_years: f64,
    pub rate: f64,
}

/// Scheduled discrete cash dividend `(time_years, cash_amount)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscreteDividend {
    #[serde(alias = "time_years")]
    pub time_years: f64,
    pub amount: f64,
}

/// Full specification for an option leg within a multi-leg strategy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionLegSpec {
    #[serde(default)]
    pub contract_id: String,
    pub right: OptionRight,
    pub side: Side,
    #[serde(default)]
    pub exercise_style: ExerciseStyle,
    pub strike: f64,
    #[serde(default)]
    pub expiration_iso: String,
    #[serde(default)]
    pub time_to_expiry_years: f64,
    #[serde(default = "default_ratio")]
    pub ratio: u32,
    #[serde(default = "default_multiplier")]
    pub multiplier: f64,
    /// Corporate-action cash-in-lieu per contract (e.g., M&A adjusted deliverable). Shifts effective strike down by `cash_in_lieu / multiplier`.
    #[serde(default)]
    pub cash_in_lieu: f64,
    #[serde(default)]
    pub bid: f64,
    #[serde(default)]
    pub ask: f64,
    #[serde(default)]
    pub entry_price: f64,
    #[serde(default)]
    pub implied_volatility: Option<f64>,
}

/// Specification for an underlying Equity or Future hedge leg.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnderlyingLegSpec {
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub kind: UnderlyingKind,
    pub side: Side,
    pub units: f64,
    #[serde(default = "default_underlying_multiplier")]
    pub multiplier: f64,
    pub entry_price: f64,
    #[serde(default)]
    pub bid: Option<f64>,
    #[serde(default)]
    pub ask: Option<f64>,
}

const fn default_ratio() -> u32 {
    1
}

const fn default_multiplier() -> f64 {
    100.0
}

const fn default_underlying_multiplier() -> f64 {
    1.0
}

const fn default_package_quantity() -> u32 {
    1
}

const fn default_spot() -> f64 {
    100.0
}

const fn default_hv() -> f64 {
    0.20
}

impl OptionLegSpec {
    /// Effective deal price given the active fill policy.
    #[inline]
    pub fn effective_price(&self, policy: FillPolicy) -> f64 {
        let has_book = self.ask > 0.0 || self.bid > 0.0;
        match policy {
            FillPolicy::CustomEntry => self.entry_price,
            FillPolicy::NaturalBidAsk => {
                if has_book {
                    match self.side {
                        Side::Long => {
                            if self.ask > 0.0 {
                                self.ask
                            } else {
                                self.entry_price
                            }
                        }
                        Side::Short => self.bid,
                    }
                } else {
                    self.entry_price
                }
            }
            FillPolicy::Mid => {
                if has_book {
                    let b = self.bid.max(0.0);
                    let a = if self.ask >= b { self.ask } else { b };
                    0.5 * (b + a)
                } else {
                    self.entry_price
                }
            }
            FillPolicy::SpreadFraction(f) => {
                if has_book {
                    let frac = f.clamp(0.0, 1.0);
                    let b = self.bid.max(0.0);
                    let a = if self.ask >= b { self.ask } else { b };
                    match self.side {
                        Side::Long => a - frac * (a - b),
                        Side::Short => b + frac * (a - b),
                    }
                } else {
                    self.entry_price
                }
            }
        }
    }

    /// Adjusted effective strike after deducting per-share cash-in-lieu from M&A / special dividends.
    #[inline]
    pub fn effective_strike(&self) -> f64 {
        let mult = if self.multiplier > 0.0 {
            self.multiplier
        } else {
            100.0
        };
        let adj = self.cash_in_lieu / mult;
        (self.strike - adj).max(0.0)
    }

    /// Converts to zero-alloc hot-path `CompactLeg`.
    #[inline]
    pub fn to_compact(&self, policy: FillPolicy, package_quantity: u32) -> CompactLeg {
        let mult = if self.multiplier > 0.0 {
            self.multiplier
        } else {
            100.0
        };
        let scale = (self.ratio.max(1) as f64) * (package_quantity.max(1) as f64) * mult;
        CompactLeg {
            is_option: 1,
            right: self.right as u8,
            side: self.side as u8,
            is_future: 0,
            strike: self.strike,
            effective_premium: self.effective_price(policy),
            scale,
            cash_in_lieu_per_unit: self.cash_in_lieu / mult,
        }
    }
}

impl UnderlyingLegSpec {
    #[inline]
    pub fn effective_price(&self, policy: FillPolicy) -> f64 {
        match (policy, self.bid, self.ask) {
            (FillPolicy::CustomEntry, _, _) => self.entry_price,
            (FillPolicy::NaturalBidAsk, Some(b), Some(a)) => match self.side {
                Side::Long => a,
                Side::Short => b,
            },
            (FillPolicy::Mid, Some(b), Some(a)) => 0.5 * (b + a),
            (FillPolicy::SpreadFraction(f), Some(b), Some(a)) => {
                let frac = f.clamp(0.0, 1.0);
                match self.side {
                    Side::Long => a - frac * (a - b),
                    Side::Short => b + frac * (a - b),
                }
            }
            _ => self.entry_price,
        }
    }

    #[inline]
    pub fn to_compact(&self, policy: FillPolicy, package_quantity: u32) -> CompactLeg {
        let mult = if self.multiplier > 0.0 {
            self.multiplier
        } else {
            1.0
        };
        let scale = self.units.abs() * (package_quantity.max(1) as f64) * mult;
        CompactLeg {
            is_option: 0,
            right: 0,
            side: self.side as u8,
            is_future: if self.kind == UnderlyingKind::Future {
                1
            } else {
                0
            },
            strike: 0.0,
            effective_premium: self.effective_price(policy),
            scale,
            cash_in_lieu_per_unit: 0.0,
        }
    }
}

/// Complete multi-leg position input for evaluation, margin, venue routing, and rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyPosition {
    #[serde(default)]
    pub symbol: String,
    #[serde(default = "default_spot")]
    pub spot: f64,
    #[serde(default = "default_package_quantity")]
    pub package_quantity: u32,
    #[serde(default)]
    pub option_legs: Vec<OptionLegSpec>,
    #[serde(default)]
    pub underlying_legs: Vec<UnderlyingLegSpec>,
    #[serde(default)]
    pub fill_policy: FillPolicy,
    #[serde(default)]
    pub fees: FeeSchedule,
    #[serde(default)]
    pub domain_mode: PriceDomainMode,
    #[serde(default)]
    pub underlying_class: UnderlyingClass,
    #[serde(default)]
    pub margin_mode: MarginMode,
    #[serde(default)]
    pub day_count: DayCountConvention,
    #[serde(default)]
    pub rate_curve: Vec<RatePoint>,
    #[serde(default)]
    pub dividend_yield: f64,
    #[serde(default)]
    pub discrete_dividends: Vec<DiscreteDividend>,
    #[serde(default = "default_hv")]
    pub historical_volatility: f64,
    /// Calendar days elapsed forward from T+0 for theoretical scenario curve (`0.0` = Today / T+0).
    #[serde(default)]
    pub horizon_days: f64,
    /// Parallel implied volatility shift added to every leg (e.g., `+0.05` = +5 vol points).
    #[serde(default)]
    pub vol_shift: f64,
    /// Parallel risk-free rate shift added to the curve (e.g., `+0.005` = +50 bps).
    #[serde(default)]
    pub rate_shift: f64,
    #[serde(default)]
    pub x_min_override: Option<f64>,
    #[serde(default)]
    pub x_max_override: Option<f64>,
}

impl Default for StrategyPosition {
    fn default() -> Self {
        Self {
            symbol: "SPY".to_string(),
            spot: 100.0,
            package_quantity: 1,
            option_legs: Vec::new(),
            underlying_legs: Vec::new(),
            fill_policy: FillPolicy::NaturalBidAsk,
            fees: FeeSchedule::default(),
            domain_mode: PriceDomainMode::NonNegativeSpot,
            underlying_class: UnderlyingClass::EquityOrEtf,
            margin_mode: MarginMode::StrategyBasedRegT,
            day_count: DayCountConvention::Act365,
            rate_curve: vec![RatePoint {
                tenor_years: 1.0,
                rate: 0.045,
            }],
            dividend_yield: 0.012,
            discrete_dividends: Vec::new(),
            historical_volatility: 0.20,
            horizon_days: 0.0,
            vol_shift: 0.0,
            rate_shift: 0.0,
            x_min_override: None,
            x_max_override: None,
        }
    }
}

impl StrategyPosition {
    /// Total option contract count across all legs scaled by `package_quantity`.
    #[inline]
    pub fn total_option_contracts(&self) -> u32 {
        let pkg = self.package_quantity.max(1);
        self.option_legs
            .iter()
            .fold(0u32, |acc, l| acc.saturating_add(l.ratio.max(1).saturating_mul(pkg)))
    }

    /// Total brokerage/clearing/ORF fee in dollars across all contracts, underlyings, and orders.
    #[inline]
    pub fn total_fees(&self) -> f64 {
        if self.option_legs.is_empty() && self.underlying_legs.is_empty() {
            return 0.0;
        }
        let qty = self.package_quantity.max(1) as f64;
        let opt_contracts = self.total_option_contracts() as f64;
        let und_units: f64 = self
            .underlying_legs
            .iter()
            .map(|u| u.units.abs() * qty)
            .sum();
        let contract_component = opt_contracts * clean_non_neg(self.fees.per_option_contract)
            + und_units * clean_non_neg(self.fees.per_share_or_future);
        let order_component =
            (self.fees.order_count as f64) * clean_non_neg(self.fees.per_order_fee);
        match self.fees.model {
            FeeModel::None => 0.0,
            FeeModel::PerContract => contract_component,
            FeeModel::PerOrder => order_component,
            FeeModel::PerContractAndOrder => contract_component + order_component,
        }
    }

    /// Initial net cash flow: positive = net credit received, negative = net debit paid.
    /// Futures legs have 0 upfront option premium outlay (variation margin settles dynamically).
    #[inline]
    pub fn net_cash_flow_before_fees(&self) -> f64 {
        let qty = self.package_quantity.max(1) as f64;
        let opt_cf: f64 = self
            .option_legs
            .iter()
            .map(|l| {
                let sign = l.side.sign();
                let mult = if l.multiplier > 0.0 {
                    l.multiplier
                } else {
                    100.0
                };
                let scale = (l.ratio.max(1) as f64) * qty * mult;
                -sign * l.effective_price(self.fill_policy) * scale
            })
            .sum();
        let und_cf: f64 = self
            .underlying_legs
            .iter()
            .map(|u| {
                if u.kind == UnderlyingKind::Future {
                    0.0
                } else {
                    let sign = u.side.sign();
                    let mult = if u.multiplier > 0.0 {
                        u.multiplier
                    } else {
                        1.0
                    };
                    let scale = u.units.abs() * qty * mult;
                    -sign * u.effective_price(self.fill_policy) * scale
                }
            })
            .sum();
        opt_cf + und_cf
    }

    /// Initial net cash flow net of commission/clearing fees.
    #[inline]
    pub fn net_cash_flow(&self) -> f64 {
        self.net_cash_flow_before_fees() - self.total_fees()
    }

    /// Number of distinct positive expirations across option legs.
    pub fn distinct_expirations_count(&self) -> usize {
        let mut exps: Vec<f64> = self
            .option_legs
            .iter()
            .map(|l| l.time_to_expiry_years.max(0.0))
            .collect();
        exps.sort_by(|a, b| a.total_cmp(b));
        let mut count = 0usize;
        let mut prev = f64::NAN;
        for t in exps {
            if prev.is_nan() || (t - prev).abs() > 1e-6 {
                count += 1;
                prev = t;
            }
        }
        count
    }

    /// Shortest positive time-to-expiry in years (front expiry). Returns `0.0` if empty or all expired.
    pub fn front_expiry_years(&self) -> f64 {
        self.option_legs
            .iter()
            .map(|l| l.time_to_expiry_years.max(0.0))
            .filter(|&t| t > 1e-9)
            .fold(f64::INFINITY, f64::min)
            .min(100.0)
            .max(0.0)
            .pipe_inf_to_zero()
    }

    /// Longest time-to-expiry across option legs in years.
    pub fn back_expiry_years(&self) -> f64 {
        self.option_legs
            .iter()
            .map(|l| l.time_to_expiry_years.max(0.0))
            .fold(0.0, f64::max)
    }

    /// Linearly interpolated continuously compounded risk-free rate at tenor `t` plus `rate_shift`.
    pub fn rate_at(&self, t: f64) -> f64 {
        if self.rate_curve.is_empty() {
            return 0.045 + self.rate_shift;
        }
        let mut sorted = self.rate_curve.clone();
        sorted.sort_by(|a, b| a.tenor_years.total_cmp(&b.tenor_years));
        let base = if t <= sorted[0].tenor_years {
            sorted[0].rate
        } else if t >= sorted[sorted.len() - 1].tenor_years {
            sorted[sorted.len() - 1].rate
        } else {
            let mut r = sorted[0].rate;
            for w in sorted.windows(2) {
                if t >= w[0].tenor_years && t <= w[1].tenor_years {
                    let span = (w[1].tenor_years - w[0].tenor_years).max(1e-12);
                    let alpha = (t - w[0].tenor_years) / span;
                    r = w[0].rate + alpha * (w[1].rate - w[0].rate);
                    break;
                }
            }
            r
        };
        base + self.rate_shift
    }
}

trait PipeInfZero {
    fn pipe_inf_to_zero(self) -> f64;
}
impl PipeInfZero for f64 {
    #[inline]
    fn pipe_inf_to_zero(self) -> f64 {
        if self.is_finite() { self } else { 0.0 }
    }
}

/// Zero-allocation compact leg descriptor for C ABI and `0 B` heap hot-path sweeps.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompactLeg {
    /// `1` = Option, `0` = Underlying (Equity or Future).
    pub is_option: u8,
    /// `0` = Call, `1` = Put (ignored when `is_option == 0`).
    pub right: u8,
    /// `0` = Long (`+1`), `1` = Short (`-1`).
    pub side: u8,
    /// `1` = Future, `0` = Equity (when `is_option == 0`).
    pub is_future: u8,
    /// Option strike (ignored for underlying legs).
    pub strike: f64,
    /// Effective premium (for options) or entry price (for equity/futures).
    pub effective_premium: f64,
    /// Unsigned positive scale (`ratio * package_qty * multiplier`, or `units * package_qty * multiplier`).
    pub scale: f64,
    /// Corporate-action cash-in-lieu adjustment per contract share (`cash_in_lieu / multiplier`).
    pub cash_in_lieu_per_unit: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KinkNode {
    pub strike: f64,
    pub delta_slope: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurveVertex {
    pub spot: f64,
    pub pnl: f64,
    pub slope_right: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BreakevenEvent {
    Point { spot: f64 },
    Range { start: f64, end: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Extremum {
    Unlimited,
    Bounded {
        pnl: f64,
        spot: f64,
        at_zero_boundary: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PayoffExtrema {
    pub max_profit: Extremum,
    pub max_loss: Extremum,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TailSlopes {
    pub left: f64,
    pub right: f64,
}

/// Reusable scratch buffer eliminating per-evaluation heap allocations across arbitrarily many legs.
#[derive(Debug, Clone)]
pub struct PayoffScratch {
    pub kinks: Vec<KinkNode>,
    pub vertices: Vec<CurveVertex>,
    pub breakevens: Vec<BreakevenEvent>,
}

impl Default for PayoffScratch {
    fn default() -> Self {
        Self::with_capacity(128)
    }
}

impl PayoffScratch {
    pub fn with_capacity(leg_capacity: usize) -> Self {
        Self {
            kinks: Vec::with_capacity(leg_capacity),
            vertices: Vec::with_capacity(leg_capacity + 2),
            breakevens: Vec::with_capacity(leg_capacity + 2),
        }
    }

    pub fn clear(&mut self) {
        self.kinks.clear();
        self.vertices.clear();
        self.breakevens.clear();
    }
}

/// Zero-allocation summary returned when operating purely on `PayoffScratch`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SweepSummary {
    pub left_slope: f64,
    pub right_slope: f64,
    pub pnl_at_zero: f64,
    pub net_cash_flow: f64,
    pub extrema: PayoffExtrema,
    pub unique_kinks: usize,
    pub breakeven_count: usize,
}

/// Errors surfaced cleanly across core, FFI, WASM, CLI, and server layers.
#[derive(Debug, Error)]
pub enum PayoffError {
    #[error("strategy position contains invalid numeric parameter: {0}")]
    InvalidInput(String),
    #[error("preset composition failed: {0}")]
    CompositionFailed(String),
    #[error("interop payload error: {0}")]
    InteropError(String),
    #[error("entitlement denied ({capability}): {detail}")]
    EntitlementDenied {
        capability: String,
        detail: String,
    },
}
