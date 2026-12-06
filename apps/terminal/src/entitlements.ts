import type { EntitlementPolicy, SeatTier } from './types';

export const PAYOFF_CAP = {
  EXPIRATION_SWEEP: 1 << 0,
  BREAKEVENS_EXTREMA: 1 << 1,
  CHART_GEOMETRY: 1 << 2,
  PRE_EXPIRY_TN: 1 << 3,
  MULTI_EXPIRY: 1 << 4,
  GREEKS_FIRST_ORDER: 1 << 5,
  GREEKS_HIGHER_ORDER: 1 << 6,
  PROBABILITY_VAR: 1 << 7,
  MARGIN_REG_T: 1 << 8,
  MARGIN_PM_TIMS: 1 << 9,
  VENUE_ROUTING: 1 << 10,
  FLOOR_PAR_QOO: 1 << 11,
  BOX_FINANCING: 1 << 12,
  WHAT_IF_OVERLAY: 1 << 13,
  NEGATIVE_SPOT_DOMAIN: 1 << 14,
  INTEROP_BRIDGE: 1 << 15,
  ALL: 0xffff_ffff,
} as const;

export const CAPABILITY_LABELS: { bit: number; key: string; label: string; group: 'Core' | 'Analytics' | 'Institutional' }[] = [
  { bit: PAYOFF_CAP.EXPIRATION_SWEEP, key: 'expiration_sweep', label: 'Exact Expiration Sweep', group: 'Core' },
  { bit: PAYOFF_CAP.BREAKEVENS_EXTREMA, key: 'breakevens_extrema', label: 'Breakevens & Extrema', group: 'Core' },
  { bit: PAYOFF_CAP.CHART_GEOMETRY, key: 'chart_geometry', label: '2D Chart Geometry', group: 'Core' },
  { bit: PAYOFF_CAP.MARGIN_REG_T, key: 'margin_reg_t', label: 'Reg-T Margin', group: 'Core' },
  { bit: PAYOFF_CAP.GREEKS_FIRST_ORDER, key: 'greeks_first_order', label: '1st-Order Greeks', group: 'Core' },
  { bit: PAYOFF_CAP.PRE_EXPIRY_TN, key: 'pre_expiry_tn', label: 'T+0 / T+k Scenario Curves', group: 'Analytics' },
  { bit: PAYOFF_CAP.MULTI_EXPIRY, key: 'multi_expiry', label: 'Multi-Expiry (Calendar/Diag)', group: 'Analytics' },
  { bit: PAYOFF_CAP.GREEKS_HIGHER_ORDER, key: 'greeks_higher_order', label: '2nd/3rd-Order Greeks', group: 'Analytics' },
  { bit: PAYOFF_CAP.PROBABILITY_VAR, key: 'probability_var', label: 'POP / EV / VaR / CVaR', group: 'Analytics' },
  { bit: PAYOFF_CAP.MARGIN_PM_TIMS, key: 'margin_portfolio_tims', label: 'Portfolio Margin (TIMS)', group: 'Institutional' },
  { bit: PAYOFF_CAP.VENUE_ROUTING, key: 'venue_routing', label: 'Venue Routing Matrix', group: 'Institutional' },
  { bit: PAYOFF_CAP.FLOOR_PAR_QOO, key: 'floor_par_qoo', label: 'Floor PAR / QOO (>16 Legs)', group: 'Institutional' },
  { bit: PAYOFF_CAP.BOX_FINANCING, key: 'box_financing', label: 'Box Implied Financing', group: 'Institutional' },
  { bit: PAYOFF_CAP.WHAT_IF_OVERLAY, key: 'what_if_overlay', label: 'What-If Roll Overlay', group: 'Institutional' },
  { bit: PAYOFF_CAP.NEGATIVE_SPOT_DOMAIN, key: 'negative_spot_domain', label: 'Negative Futures Domain', group: 'Institutional' },
  { bit: PAYOFF_CAP.INTEROP_BRIDGE, key: 'interop_bridge', label: 'Greeks Engine Tandem Bridge', group: 'Institutional' },
];

export const GREEKS_ALL_CAPS = [
  'bsm_european',
  'american_trees',
  'first_order_greeks',
  'higher_order_greeks',
  'iv_solver',
  'svi_surface',
  'historical_vol',
  'scenario_matrix',
  'streaming_chain_book',
  'curves_dividends',
  'payoff_interop',
];

export function presetPolicy(tier: SeatTier): EntitlementPolicy {
  if (tier === 'dma_basic') {
    const mask =
      PAYOFF_CAP.EXPIRATION_SWEEP |
      PAYOFF_CAP.BREAKEVENS_EXTREMA |
      PAYOFF_CAP.CHART_GEOMETRY |
      PAYOFF_CAP.MARGIN_REG_T |
      PAYOFF_CAP.GREEKS_FIRST_ORDER;
    return {
      schemaVersion: '1.0',
      seatId: 'SEAT-DMA-BASIC',
      tier: 'dma_basic',
      maxLegs: 4,
      payoffMask: mask,
      greeksMask: (1 << 0) | (1 << 2) | (1 << 4),
      payoffCapabilities: CAPABILITY_LABELS.filter((c) => (mask & c.bit) !== 0).map((c) => c.key),
      greeksCapabilities: ['bsm_european', 'first_order_greeks', 'iv_solver'],
    };
  }
  if (tier === 'electronic_cob') {
    const mask =
      PAYOFF_CAP.EXPIRATION_SWEEP |
      PAYOFF_CAP.BREAKEVENS_EXTREMA |
      PAYOFF_CAP.CHART_GEOMETRY |
      PAYOFF_CAP.PRE_EXPIRY_TN |
      PAYOFF_CAP.MULTI_EXPIRY |
      PAYOFF_CAP.GREEKS_FIRST_ORDER |
      PAYOFF_CAP.GREEKS_HIGHER_ORDER |
      PAYOFF_CAP.PROBABILITY_VAR |
      PAYOFF_CAP.MARGIN_REG_T |
      PAYOFF_CAP.MARGIN_PM_TIMS |
      PAYOFF_CAP.VENUE_ROUTING |
      PAYOFF_CAP.BOX_FINANCING |
      PAYOFF_CAP.WHAT_IF_OVERLAY |
      PAYOFF_CAP.INTEROP_BRIDGE;
    return {
      schemaVersion: '1.0',
      seatId: 'SEAT-ELEC-COB-16',
      tier: 'electronic_cob',
      maxLegs: 16,
      payoffMask: mask,
      greeksMask: 0x07ff,
      payoffCapabilities: CAPABILITY_LABELS.filter((c) => (mask & c.bit) !== 0).map((c) => c.key),
      greeksCapabilities: [...GREEKS_ALL_CAPS],
    };
  }
  return {
    schemaVersion: '1.0',
    seatId: 'SEAT-INST-FLOOR-UNL',
    tier: 'floor_institutional',
    maxLegs: 1000,
    payoffMask: 0xffff,
    greeksMask: 0xffff_ffff,
    payoffCapabilities: CAPABILITY_LABELS.map((c) => c.key),
    greeksCapabilities: [...GREEKS_ALL_CAPS],
  };
}

export function hasCap(policy: EntitlementPolicy, bit: number): boolean {
  return (policy.payoffMask & bit) === bit;
}
