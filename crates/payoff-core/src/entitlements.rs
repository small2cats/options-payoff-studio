use crate::models::{PayoffError, PriceDomainMode, StrategyPosition};
use serde::{Deserialize, Serialize};

/// Bitflag capability constants governing modular feature isolation & institutional OMS seat gating.
pub mod payoff_cap {
    pub const EXPIRATION_SWEEP: u32 = 1 << 0;
    pub const BREAKEVENS_EXTREMA: u32 = 1 << 1;
    pub const CHART_GEOMETRY: u32 = 1 << 2;
    pub const PRE_EXPIRY_TN: u32 = 1 << 3;
    pub const MULTI_EXPIRY: u32 = 1 << 4;
    pub const GREEKS_FIRST_ORDER: u32 = 1 << 5;
    pub const GREEKS_HIGHER_ORDER: u32 = 1 << 6;
    pub const PROBABILITY_VAR: u32 = 1 << 7;
    pub const MARGIN_REG_T: u32 = 1 << 8;
    pub const MARGIN_PORTFOLIO_TIMS: u32 = 1 << 9;
    pub const VENUE_ROUTING: u32 = 1 << 10;
    pub const FLOOR_PAR_QOO: u32 = 1 << 11;
    pub const BOX_FINANCING: u32 = 1 << 12;
    pub const WHAT_IF_OVERLAY: u32 = 1 << 13;
    pub const NEGATIVE_SPOT_DOMAIN: u32 = 1 << 14;
    pub const INTEROP_BRIDGE: u32 = 1 << 15;
    pub const ALL: u32 = 0xFFFF_FFFF;

    pub const ALL_NAMES: &[(&str, u32)] = &[
        ("expiration_sweep", EXPIRATION_SWEEP),
        ("breakevens_extrema", BREAKEVENS_EXTREMA),
        ("chart_geometry", CHART_GEOMETRY),
        ("pre_expiry_tn", PRE_EXPIRY_TN),
        ("multi_expiry", MULTI_EXPIRY),
        ("greeks_first_order", GREEKS_FIRST_ORDER),
        ("greeks_higher_order", GREEKS_HIGHER_ORDER),
        ("probability_var", PROBABILITY_VAR),
        ("margin_reg_t", MARGIN_REG_T),
        ("margin_portfolio_tims", MARGIN_PORTFOLIO_TIMS),
        ("venue_routing", VENUE_ROUTING),
        ("floor_par_qoo", FLOOR_PAR_QOO),
        ("box_financing", BOX_FINANCING),
        ("what_if_overlay", WHAT_IF_OVERLAY),
        ("negative_spot_domain", NEGATIVE_SPOT_DOMAIN),
        ("interop_bridge", INTEROP_BRIDGE),
    ];

    pub fn name_for(bit: u32) -> &'static str {
        ALL_NAMES
            .iter()
            .find(|&&(_, m)| m == bit)
            .map(|&(n, _)| n)
            .unwrap_or("unknown_capability")
    }

    pub fn bit_for_name(name: &str) -> Option<u32> {
        let norm = name.trim().to_ascii_lowercase();
        ALL_NAMES
            .iter()
            .find(|&&(n, _)| n == norm)
            .map(|&(_, m)| m)
    }

    pub fn names_from_mask(mask: u32) -> Vec<String> {
        ALL_NAMES
            .iter()
            .filter(|&&(_, b)| (mask & b) != 0)
            .map(|&(n, _)| n.to_string())
            .collect()
    }

    pub fn mask_from_names(names: &[String]) -> u32 {
        let mut mask = 0u32;
        for n in names {
            if let Some(b) = bit_for_name(n) {
                mask |= b;
            }
        }
        mask
    }
}

/// Institutional OMS/EMS seat profile presets matching `schemas/platform-entitlements.v1.json`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SeatTier {
    DmaBasic = 0,
    ElectronicCob = 1,
    #[default]
    FloorInstitutional = 2,
    Custom = 3,
}

impl SeatTier {
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dma_basic" | "dma-basic" | "dma" | "basic" => Some(Self::DmaBasic),
            "electronic_cob" | "electronic-cob" | "cob" | "pro" => Some(Self::ElectronicCob),
            "floor_institutional" | "floor-institutional" | "floor" | "institutional" => {
                Some(Self::FloorInstitutional)
            }
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

/// Runtime seat entitlement policy enforced inside `payoff-core`, FFI, WASM, CLI, and server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitlementPolicy {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    #[serde(default)]
    pub seat_id: Option<String>,
    #[serde(default)]
    pub tier: SeatTier,
    #[serde(default = "default_max_legs")]
    pub max_legs: u16,
    #[serde(default = "default_all_mask")]
    pub payoff_mask: u32,
    #[serde(default = "default_all_mask")]
    pub greeks_mask: u32,
    #[serde(default)]
    pub payoff_capabilities: Vec<String>,
    #[serde(default)]
    pub greeks_capabilities: Vec<String>,
}

const fn default_max_legs() -> u16 {
    1000
}
const fn default_all_mask() -> u32 {
    payoff_cap::ALL
}
fn default_schema_version() -> String {
    "1.0".to_string()
}

impl Default for EntitlementPolicy {
    fn default() -> Self {
        Self::floor_institutional()
    }
}

impl EntitlementPolicy {
    /// Retail / Basic DMA seat: max 4 legs, single expiry only, Reg-T margin, 1st-order Greeks.
    pub fn dma_basic() -> Self {
        let mask = payoff_cap::EXPIRATION_SWEEP
            | payoff_cap::BREAKEVENS_EXTREMA
            | payoff_cap::CHART_GEOMETRY
            | payoff_cap::MARGIN_REG_T
            | payoff_cap::GREEKS_FIRST_ORDER;
        Self {
            schema_version: "1.0".to_string(),
            seat_id: Some("SEAT-DMA-BASIC".to_string()),
            tier: SeatTier::DmaBasic,
            max_legs: 4,
            payoff_mask: mask,
            greeks_mask: (1 << 0) | (1 << 2) | (1 << 4), // BSM + 1st-order + IV
            payoff_capabilities: payoff_cap::names_from_mask(mask),
            greeks_capabilities: vec![
                "bsm_european".into(),
                "first_order_greeks".into(),
                "iv_solver".into(),
            ],
        }
    }

    /// Electronic COB / Professional Desk seat: max 16 legs, T+n, Multi-expiry, Reg-T + PM, POP/VaR, 1st+2nd Greeks, Interop.
    pub fn electronic_cob() -> Self {
        let mask = payoff_cap::EXPIRATION_SWEEP
            | payoff_cap::BREAKEVENS_EXTREMA
            | payoff_cap::CHART_GEOMETRY
            | payoff_cap::PRE_EXPIRY_TN
            | payoff_cap::MULTI_EXPIRY
            | payoff_cap::GREEKS_FIRST_ORDER
            | payoff_cap::GREEKS_HIGHER_ORDER
            | payoff_cap::PROBABILITY_VAR
            | payoff_cap::MARGIN_REG_T
            | payoff_cap::MARGIN_PORTFOLIO_TIMS
            | payoff_cap::VENUE_ROUTING
            | payoff_cap::BOX_FINANCING
            | payoff_cap::WHAT_IF_OVERLAY
            | payoff_cap::INTEROP_BRIDGE;
        Self {
            schema_version: "1.0".to_string(),
            seat_id: Some("SEAT-ELEC-COB-16".to_string()),
            tier: SeatTier::ElectronicCob,
            max_legs: 16,
            payoff_mask: mask,
            greeks_mask: 0x07FF,
            payoff_capabilities: payoff_cap::names_from_mask(mask),
            greeks_capabilities: vec![
                "bsm_european".into(),
                "american_trees".into(),
                "first_order_greeks".into(),
                "higher_order_greeks".into(),
                "iv_solver".into(),
                "svi_surface".into(),
                "historical_vol".into(),
                "scenario_matrix".into(),
                "streaming_chain_book".into(),
                "curves_dividends".into(),
                "payoff_interop".into(),
            ],
        }
    }

    /// Full Institutional Floor / Volatility Desk seat: up to 1,000 legs (100+ PAR/FLEX), all capabilities unlocked.
    pub fn floor_institutional() -> Self {
        let mask = payoff_cap::ALL & 0xFFFF;
        Self {
            schema_version: "1.0".to_string(),
            seat_id: Some("SEAT-INST-FLOOR-UNL".to_string()),
            tier: SeatTier::FloorInstitutional,
            max_legs: 1000,
            payoff_mask: payoff_cap::ALL,
            greeks_mask: 0xFFFF_FFFF,
            payoff_capabilities: payoff_cap::names_from_mask(mask),
            greeks_capabilities: vec![
                "bsm_european".into(),
                "american_trees".into(),
                "first_order_greeks".into(),
                "higher_order_greeks".into(),
                "iv_solver".into(),
                "svi_surface".into(),
                "historical_vol".into(),
                "scenario_matrix".into(),
                "streaming_chain_book".into(),
                "curves_dividends".into(),
                "payoff_interop".into(),
            ],
        }
    }

    pub fn from_tier(tier: SeatTier) -> Self {
        match tier {
            SeatTier::DmaBasic => Self::dma_basic(),
            SeatTier::ElectronicCob => Self::electronic_cob(),
            SeatTier::FloorInstitutional | SeatTier::Custom => Self::floor_institutional(),
        }
    }

    /// Resolves effective bitmask from either `payoff_mask` or `payoff_capabilities` array.
    #[inline]
    pub fn effective_mask(&self) -> u32 {
        if !self.payoff_capabilities.is_empty() && self.tier == SeatTier::Custom {
            payoff_cap::mask_from_names(&self.payoff_capabilities)
        } else {
            self.payoff_mask
        }
    }

    #[inline]
    pub fn has(&self, cap: u32) -> bool {
        (self.effective_mask() & cap) == cap
    }

    /// Enforces a hard capability gate, returning `Err(PayoffError::EntitlementDenied)` when missing.
    #[inline]
    pub fn require(&self, cap: u32) -> Result<(), PayoffError> {
        if self.has(cap) {
            Ok(())
        } else {
            let name = payoff_cap::name_for(cap);
            Err(PayoffError::EntitlementDenied {
                capability: name.to_string(),
                detail: format!(
                    "Seat tier {:?} is not entitled to capability '{name}'.",
                    self.tier
                ),
            })
        }
    }

    /// Validates hard position structural constraints (total leg cap, multi-expiry gate, floor leg limit, negative spot).
    pub fn validate_position(&self, position: &StrategyPosition) -> Result<(), PayoffError> {
        let total_legs = position.option_legs.len() + position.underlying_legs.len();
        if total_legs > self.max_legs as usize {
            return Err(PayoffError::EntitlementDenied {
                capability: "max_legs".to_string(),
                detail: format!(
                    "Position contains {total_legs} legs, exceeding seat tier {:?} limit of {} legs.",
                    self.tier, self.max_legs
                ),
            });
        }
        if total_legs > 16 && !self.has(payoff_cap::FLOOR_PAR_QOO) {
            return Err(PayoffError::EntitlementDenied {
                capability: "floor_par_qoo".to_string(),
                detail: format!(
                    "Position has {total_legs} legs (>16 electronic COB ceiling) and requires 'floor_par_qoo' entitlement."
                ),
            });
        }
        if position.distinct_expirations_count() > 1 && !self.has(payoff_cap::MULTI_EXPIRY) {
            return Err(PayoffError::EntitlementDenied {
                capability: "multi_expiry".to_string(),
                detail: "Multi-expiration calendar/diagonal positions require 'multi_expiry' entitlement.".to_string(),
            });
        }
        if position.domain_mode == PriceDomainMode::UnboundedSigned
            && !self.has(payoff_cap::NEGATIVE_SPOT_DOMAIN)
        {
            return Err(PayoffError::EntitlementDenied {
                capability: "negative_spot_domain".to_string(),
                detail: "Unbounded signed/negative futures domain requires 'negative_spot_domain' entitlement.".to_string(),
            });
        }
        Ok(())
    }
}
