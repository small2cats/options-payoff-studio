#ifndef PAYOFF_STUDIO_H
#define PAYOFF_STUDIO_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Status codes returned by all FFI functions (zero-panic ABI). */
#define PAYOFF_OK 0
#define PAYOFF_ERR_NULL_PTR -1
#define PAYOFF_ERR_INVALID_INPUT -2
#define PAYOFF_ERR_BUFFER_TOO_SMALL -3
#define PAYOFF_ERR_ENTITLEMENT_DENIED -4
#define PAYOFF_ERR_PANIC -99

/* Seat entitlement tiers (matches schemas/platform-entitlements.v1.json). */
#define PAYOFF_TIER_DMA_BASIC 0
#define PAYOFF_TIER_ELECTRONIC_COB 1
#define PAYOFF_TIER_FLOOR_INSTITUTIONAL 2
#define PAYOFF_TIER_CUSTOM 3

/* Granular capability bitflags for modular isolation & RBAC permission gating. */
#define PAYOFF_CAP_EXPIRATION_SWEEP    (1u << 0)
#define PAYOFF_CAP_BREAKEVENS_EXTREMA  (1u << 1)
#define PAYOFF_CAP_CHART_GEOMETRY      (1u << 2)
#define PAYOFF_CAP_PRE_EXPIRY_TN       (1u << 3)
#define PAYOFF_CAP_MULTI_EXPIRY        (1u << 4)
#define PAYOFF_CAP_GREEKS_FIRST_ORDER  (1u << 5)
#define PAYOFF_CAP_GREEKS_HIGHER_ORDER (1u << 6)
#define PAYOFF_CAP_PROBABILITY_VAR     (1u << 7)
#define PAYOFF_CAP_MARGIN_REG_T        (1u << 8)
#define PAYOFF_CAP_MARGIN_PM_TIMS      (1u << 9)
#define PAYOFF_CAP_VENUE_ROUTING       (1u << 10)
#define PAYOFF_CAP_FLOOR_PAR_QOO       (1u << 11)
#define PAYOFF_CAP_BOX_FINANCING       (1u << 12)
#define PAYOFF_CAP_WHAT_IF_OVERLAY     (1u << 13)
#define PAYOFF_CAP_NEGATIVE_SPOT       (1u << 14)
#define PAYOFF_CAP_INTEROP_BRIDGE      (1u << 15)
#define PAYOFF_CAP_ALL                 0xFFFFFFFFu

/* Venue eligibility codes. */
#define PAYOFF_VENUE_ELIGIBLE 0
#define PAYOFF_VENUE_FLOOR_REQUIRED 1
#define PAYOFF_VENUE_INELIGIBLE 2
#define PAYOFF_VENUE_ASSET_MISMATCH 3

typedef struct PayoffEngineHandle PayoffEngineHandle;

typedef struct PayoffCompactLegC {
    uint8_t is_option;             /* 1 = Option, 0 = Equity/Future */
    uint8_t right;                 /* 0 = Call, 1 = Put */
    uint8_t side;                  /* 0 = Long (+1), 1 = Short (-1) */
    uint8_t is_future;             /* 1 = Future, 0 = Equity (when is_option == 0) */
    uint32_t _pad0;
    double strike;
    double effective_premium;      /* Option entry premium or underlying entry price */
    double scale;                  /* Positive total scale = ratio * pkg_qty * multiplier */
    double cash_in_lieu_per_unit;  /* Corporate-action cash adjustment per share */
} PayoffCompactLegC;

typedef struct PayoffEntitlementPolicyC {
    uint32_t capability_mask;
    uint16_t max_legs;
    uint8_t tier;
    uint8_t _pad0;
} PayoffEntitlementPolicyC;

typedef struct PayoffConfigC {
    double spot;
    double total_fees;
    double risk_free_rate;
    double dividend_yield;
    double historical_volatility;
    double time_to_expiry_years;
    uint8_t domain_mode;           /* 0 = NonNegativeSpot, 1 = UnboundedSigned */
    uint8_t underlying_class;      /* 0 = EquityOrEtf, 1 = BroadIndex, 2 = Futures */
    uint8_t margin_mode;           /* 0 = StrategyBasedRegT, 1 = PortfolioMarginTims */
    uint8_t _pad0[5];
} PayoffConfigC;

typedef struct PayoffSummaryC {
    double net_cash_flow;
    double left_slope;
    double right_slope;
    double pnl_at_zero;
    double max_profit;
    double max_loss;
    uint8_t max_profit_unlimited;
    uint8_t max_loss_unlimited;
    uint16_t breakeven_count;
    uint32_t unique_kinks;
    double reg_t_margin;
    double portfolio_margin;
    double probability_of_profit;
    double expected_value;
    double var_95;
    double cvar_95;
    double breakevens[16];
} PayoffSummaryC;

typedef struct PayoffPoint2DC {
    double x;
    double y;
} PayoffPoint2DC;

typedef struct PayoffViewportC {
    double width;
    double height;
    double pad_left;
    double pad_right;
    double pad_top;
    double pad_bottom;
} PayoffViewportC;

typedef struct PayoffGeometryStatsC {
    double x_min;
    double x_max;
    double y_min;
    double y_max;
    double zero_line_y;
    double spot_line_x;
    uint8_t has_spot_line;
    uint8_t _pad0[3];
    uint32_t polyline_len;
    uint32_t profit_vertex_count;
    uint32_t loss_vertex_count;
    uint32_t breakeven_marker_count;
    uint32_t profit_polygon_count;
    uint32_t loss_polygon_count;
    uint32_t _pad1;
} PayoffGeometryStatsC;

typedef struct PayoffVenueSummaryC {
    uint32_t total_legs;
    uint32_t gcd_factor;
    uint8_t cboe_cob_status;
    uint8_t cboe_floor_status;
    uint8_t box_cob_status;
    uint8_t box_qoo_status;
    uint8_t nyse_pillar_status;
    uint8_t nasdaq_ise_status;
    uint8_t nasdaq_phlx_status;
    uint8_t cme_uds_status;
    uint8_t is_box_spread;
    uint8_t _pad0[7];
    double box_implied_rate;
    double box_spread_bps;
} PayoffVenueSummaryC;

/* Reusable zero-allocation scratch handle lifecycle. */
PayoffEngineHandle* payoff_engine_new(void);
void payoff_engine_free(PayoffEngineHandle* handle);

/* Policy helper constructors. */
PayoffEntitlementPolicyC payoff_policy_preset(uint8_t tier);

/* Isolated Feature 1: Exact O(K log K) expiration sweep-line, breakevens & extrema (0 B alloc when handle reused). */
int32_t payoff_sweep_expiration(
    PayoffEngineHandle* handle,
    const PayoffCompactLegC* legs,
    size_t leg_count,
    double total_fees,
    uint8_t domain_mode,
    const PayoffEntitlementPolicyC* policy,
    PayoffSummaryC* out_summary
);

/* Isolated Feature 2: Pre-tessellated 2D chart polygons, polyline & markers for Sterling/Win32/WPF OMS headers. */
int32_t payoff_compute_chart_geometry(
    const PayoffCompactLegC* legs,
    size_t leg_count,
    const PayoffConfigC* cfg,
    const PayoffViewportC* viewport,
    const PayoffEntitlementPolicyC* policy,
    PayoffPoint2DC* out_polyline,
    size_t polyline_cap,
    PayoffPoint2DC* out_profit_verts,
    size_t profit_verts_cap,
    uint32_t* out_profit_poly_lens,
    size_t profit_poly_cap,
    PayoffPoint2DC* out_loss_verts,
    size_t loss_verts_cap,
    uint32_t* out_loss_poly_lens,
    size_t loss_poly_cap,
    PayoffPoint2DC* out_be_markers,
    size_t be_cap,
    PayoffGeometryStatsC* out_stats
);

/* Isolated Feature 3: CBOE Reg-T & TIMS Portfolio Margin check. */
int32_t payoff_compute_margin_isolated(
    const PayoffCompactLegC* legs,
    size_t leg_count,
    const PayoffConfigC* cfg,
    const PayoffEntitlementPolicyC* policy,
    double* out_reg_t_margin,
    double* out_portfolio_margin,
    double* out_buying_power_effect
);

/* Isolated Feature 4: Venue eligibility & ratio validator (Cboe 16/100, BOX 12/QOO, ISE 10, PHLX 6, CME 40). */
int32_t payoff_check_venue_routing(
    const PayoffCompactLegC* legs,
    size_t leg_count,
    uint8_t is_futures,
    const PayoffEntitlementPolicyC* policy,
    PayoffVenueSummaryC* out_venue
);

/* Full policy-governed analysis combining sweep, margin, and analytical POP/EV/VaR/CVaR. */
int32_t payoff_engine_analyze(
    PayoffEngineHandle* handle,
    const PayoffCompactLegC* legs,
    size_t leg_count,
    const PayoffConfigC* cfg,
    const PayoffEntitlementPolicyC* policy,
    PayoffSummaryC* out_summary
);

#ifdef __cplusplus
}
#endif

#endif /* PAYOFF_STUDIO_H */
