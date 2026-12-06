# Business & Product Specification — Options Payoff Studio

**Author**: Umer Farooq Baig ([GitHub](https://github.com/small2cats) · [LinkedIn](https://www.linkedin.com/in/ufb))

---

## 1. Origin & Problem Statement

**Options Payoff Studio** started from a practical frustration: many desktop options trading platforms still display static, hardcoded PNG thumbnails in their options chain windows instead of plotting the actual trade. Static icons stop being useful the moment a trader changes strike widths, trades an uneven leg ratio, crosses the bid/ask spread, holds a corporate-action-adjusted deliverable, builds a multi-expiration calendar/diagonal, or stages a 20+ leg floor package.

Options Payoff Studio replaces static strategy icons with a **deterministic, sub-microsecond, zero-allocation Rust multi-leg payoff, risk, margin, and exchange-routing engine** running natively at the edge (in-process C/C#/Python FFI, browser WebAssembly, CLI, or an Axum REST/WebSocket microservice). Every OMS header, execution blotter, and institutional workstation renders exact piecewise-linear expiration geometry, pre-expiry $T+0$ / $T+n$ theoretical curves, Reg-T and TIMS Portfolio Margin requirements, analytical risk metrics, and exchange eligibility in real time from a single verified kernel (`payoff-core`).

---

## 2. Institutional Personas & Desk Workflows

### 2.1 Electronic COB Traders & OMS Headers

Electronic complex order book (COB) traders and OMS execution workstations require instantaneous, quote-accurate payoff feedback directly inside options chains and order tickets:

- **Dynamic OMS Chain Header Rendering**: Replaces hardcoded strategy icons with pre-tessellated 2D `ChartGeometry` (axes, `1-2-5` decade ticks, profit/loss fill polygons, expiration polyline, $T+0$ / horizon overlays, and breakeven markers) or a chromeless single-widget webview (`?widget=payoff-chart&embed=1`).
- **Institutional Execution Fill Policies (`FillPolicy`)**:
  - `NaturalBidAsk`: Conservative institutional fill — buys execute at `ask`, sells execute at `bid`.
  - `Mid`: Midpoint `(bid + ask) / 2`.
  - `SpreadFraction(f64)`: Linear spread improvement from the natural side (e.g., `0.25` captures 25% of the bid/ask spread; `0.0` = Natural, `0.5` = Mid, `1.0` = Opposite).
  - `CustomEntry`: Uses each leg's explicit `entry_price` verbatim, paired with a configurable `FeeSchedule`:
    - `model` (`none`, `perContract`, `perOrder`, `perContractAndOrder`): Supports per-contract commissions/clearing (`per_option_contract`, `per_share_or_future`), flat per-order/ticket surcharges (`per_order_fee` × `order_count`), or both combined.
    - `order_count`: Distinguishes single-ticket Complex Order Book (COB) spreads (`1` order, or `2` round-trip) from separately legged execution (`N` orders) so net cash flow, max profit/loss, and breakevens reflect real-world ticket overhead.
- **Corporate-Action Adjusted Deliverables**: Supports non-standard contract multipliers (such as `133x` post-split/M&A deliverables) alongside per-contract `cash_in_lieu`. Effective strike shifts down automatically by `cash_in_lieu / multiplier` (e.g., `$665` cash-in-lieu on a `133x` contract reduces effective strike by `$5.00`/share), and flags `AlertKind::CorporateActionAdjusted`.
- **What-If Roll & Hedge Overlay**: Evaluates a candidate comparison strategy alongside the active book (`analyze_strategy` returning `ComparisonSummary` and `comparison_polyline`), surfacing `delta_net_cash_flow`, `delta_margin`, `delta_pop`, `delta_portfolio_delta`, `delta_portfolio_theta`, and `delta_portfolio_vega`.

### 2.2 Trading Floor Brokers (Cboe PAR / FLEX & BOX Rule 7600 QOO)

Institutional floor brokers, dispersion desks, and cross-venue smart routers must validate complex leg caps, equity-leg limits, and ratio rules before staging a package. `payoff-core::venue::analyze_venue_routing` enforces exchange-specific structural ceilings across seven listed venues:

| Venue Code | Venue & Book | Channel | Max Total Legs | Max Equity Legs | Operational & Rule Notes |
| :--- | :--- | :--- | :---: | :---: | :--- |
| `CBOE_COB` | Cboe Options Electronic COB / COA | Electronic COB | 16 | 1 | Eligible for Cboe COB & `$0.01` COA (`SR-CBOE-2021-046`); `>16` legs must route to Cboe Floor PAR or FLEX. |
| `CBOE_FLOOR` | Cboe Floor Open Outcry (PAR) / FLEX | Trading Floor / FLEX | 100 | 1 | Up to 100 legs (`99` option + `1` stock); `17–100` legs flagged `FloorExecutionRequired`; `>100` legs or `>1` stock leg requires ticket split. |
| `BOX_COB` | BOX Options Electronic COB / COPIP | Electronic (`HSVF C7`) | 12 | 1 | Supports leg ratios `> 99`; `>12` legs routes to BOX Rule 7600 QOO Floor. |
| `BOX_QOO` | BOX Floor Qualified Open Outcry (Rule 7600) | Trading Floor QOO | 100 | 1 | Zero complex minimum size; split-price priority at `100+` contracts; `>12` legs flagged `FloorExecutionRequired`. |
| `NYSE_PILLAR` | NYSE Arca / Amex Pillar COB | Electronic COB | 16 | 1 | Electronic complex order book ceiling of 16 legs. |
| `NASDAQ_ISE` | Nasdaq ISE Complex Book | Electronic COB | 10 | 1 | Electronic complex order book ceiling of 10 legs. |
| `NASDAQ_PHLX` | Nasdaq PHLX COB / FBMS | Electronic / Floor | 6 | 1 | `>6` legs requires PHLX FBMS Floor routing. |
| `CME_UDS` | CME Globex User Defined Spread (UDS) | Futures Electronic | 40 | 0 | Reserved for Futures & Options-on-Futures up to 40 outright instruments (`AssetClassMismatch` for equity/index options). |

Additional floor-desk utilities include automatic GCD ratio reduction (`normalize_position_ratios`, e.g., `2:4:2 * Qty 1` $\to$ `1:2:1 * Qty 2`), canonical ratio signatures, and legacy `>3:1` option ratio / `>8:1` stock-to-option ratio detection (`non_conforming_legacy_ratio`).

### 2.3 Volatility, Multi-Expiry & Treasury Financing Desks

- **Unrestricted Multi-Expiration Modeling**: Calendars, Diagonals, Double Diagonals, PMCCs, and Jelly Rolls are evaluated natively at the front expiration (`analyze_front_expiration`) using Black-Scholes-Merton (European) and Bjerksund-Stensland 2002 (American) pricing, Brent root-finding (`brent_with_endpoints`) for front-slice breakevens, and golden-section search for extrema — without artificial multi-expiry refusal when the seat holds `multi_expiry`.
- **Box Spread Synthetic Treasury Financing (`detect_box_financing`)**: Identifies 4-leg single-expiry Long Box (Synthetic Treasury Lending) and Short Box (Synthetic Borrowing) structures, computing `par_notional`, `net_upfront_cash`, continuously compounded `implied_rate_cont = ln(par_notional / |net_upfront_cash|) / tenor_years`, interpolated `benchmark_rate` from `rate_curve`, and `spread_bps` relative to the curve.
- **Desk Risk & Early-Exercise Alerts (`detect_risk_alerts`)**:
  - `StrikePinRisk`: Short strike within `<= 1.5%` of spot and `<= 14` DTE (`Warning`), escalating to `Critical` at `<= 0.5%` and `<= 3` DTE.
  - `ExDividendCallAssignment`: American short ITM call where an upcoming discrete cash dividend exceeds remaining put-parity extrinsic plus interest carry (`div.amount > put_proxy + carry`).
  - `DeepItmPutAssignment`: American short put with `spot < eff_k * 0.90`, `> 5` DTE, and `eff_k * r * tau > extrinsic * 1.25`.
  - `UnboundedTailExposure` & `CorporateActionAdjusted`.
- **Dual Margin Engines (`compute_margin`)**: Strategy-Based Reg-T / CBOE Rule 10.3 (`20%/10%` equity/ETF, `15%/10%` broad index, `50%` equity leg, `10%` futures leg) alongside TIMS Portfolio Margin stress profiles (`+/-15%` equity/ETF, `-8%/+6%` broad index, `+/-10%` futures, `$0.375 * multiplier` short-contract minimum floor) and `pm_savings_pct`.

### 2.4 Futures & Energy Desks

- **Zero Upfront Premium Outlay (`UnderlyingKind::Future`)**: Futures legs contribute `0` upfront cash outflow to `net_cash_flow_before_fees`, reflecting variation-margin settlement with linear expiration P&L `sign * (S - entry_price) * units * multiplier`.
- **Negative-Spot & Spread Domain (`PriceDomainMode::UnboundedSigned`)**: Evaluates `S in (-inf, +inf)` without clamping strikes or underlying domains at zero, automatically engaging a Bachelier Normal pricing and Greeks fallback inside `bsm_greeks` whenever `s_raw <= 1e-12 || k <= 1e-12` (e.g., negative WTI crude oil futures or calendar spread quotes).

---

## 3. À La Carte Feature-in-Isolation Integration

Institutions do not need to adopt the full terminal UI to embed Options Payoff Studio. Every analytical capability is exposed in isolation across Rust (`payoff-core`), C/C#/Python FFI (`payoff-ffi`), WebAssembly (`payoff-wasm`), CLI (`payoff-cli`), HTTP/WebSocket (`payoff-server`), and embeddable UI widgets:

| Isolated Capability | `payoff-core` Function | `payoff-server` Endpoint | Embeddable Widget (`?widget=...&embed=1`) |
| :--- | :--- | :--- | :--- |
| Expiration Sweep & Breakevens | `sweep_expiration_isolated` | `POST /api/v1/sweep` | — |
| Pre-Tessellated 2D Chart Polygons | `compute_geometry_isolated` | `POST /api/v1/geometry` | `?widget=payoff-chart&embed=1` |
| Reg-T & TIMS Portfolio Margin | `compute_margin_isolated` | `POST /api/v1/margin` | `?widget=margin&embed=1` |
| Exchange Venue & Ratio Validator | `analyze_venue_isolated` | `POST /api/v1/venue-check` | `?widget=venue&embed=1` |
| Analytical POP / EV / VaR / Alerts | `compute_risk_isolated` | `POST /api/v1/probability` | — |
| Execution Blotter / Scenario Matrix | `analyze_strategy` / `compute_scenario_matrix` | `POST /api/v1/analyze` & `WS /ws/v1/stream` | `?widget=blotter&embed=1` / `?widget=matrix&embed=1` |

---

## 4. Institutional OMS RBAC & Seat Entitlements

Seat governance is defined canonically in `schemas/platform-entitlements.v1.json` (`PlatformEntitlementsV1`) and enforced inside `payoff-core::entitlements::EntitlementPolicy` (and HTTP request headers `X-Entitlement-Tier`, `X-Entitlement-Mask`, `X-Max-Legs`, `X-Entitlement-Caps`). Unauthorized requests fail closed with `PayoffError::EntitlementDenied` (`403 Forbidden` over REST).

| Seat Tier (`tier`) | `maxLegs` | Payoff Capabilities (`payoffCapabilities`) | Greeks Engine Capabilities (`greeksCapabilities`) |
| :--- | :---: | :--- | :--- |
| `dma_basic` | `4` | `expiration_sweep`, `breakevens_extrema`, `chart_geometry`, `margin_reg_t`, `greeks_first_order` (5 flags; single-expiry only) | `bsm_european`, `first_order_greeks`, `iv_solver` (3 flags) |
| `electronic_cob` | `16` | 14 flags: `dma_basic` + `pre_expiry_tn`, `multi_expiry`, `greeks_higher_order`, `probability_var`, `margin_portfolio_tims`, `venue_routing`, `box_financing`, `what_if_overlay`, `interop_bridge` (excludes `floor_par_qoo`, `negative_spot_domain`) | All 11 flags (`bsm_european`, `american_trees`, `first_order_greeks`, `higher_order_greeks`, `iv_solver`, `svi_surface`, `historical_vol`, `scenario_matrix`, `streaming_chain_book`, `curves_dividends`, `payoff_interop`) |
| `floor_institutional` | `1000` (schema max `10000`) | All 16 flags (`0xFFFF_FFFF` mask), unlocking `floor_par_qoo` (`>16` legs) and `negative_spot_domain` (`UnboundedSigned`) | All 11 flags (`0xFFFF_FFFF` mask) |
| `custom` | `1..=10000` | Explicit `payoffMask` bitmask or `payoffCapabilities` list | Explicit `greeksMask` bitmask or `greeksCapabilities` list |

---

## 5. Tandem Ecosystem Synergy (`options-greeks-engine`)

Options Payoff Studio pairs natively with **`options-greeks-engine`** through the shared `schemas/payoff-studio-interop.v1.json` (`OptionsPayoffStudioInteropV1`, `schemaVersion: "1.0"`) envelope:

- **Dual-Service Topology**: `options-greeks-engine` (`:8787`) serves BSM/American tree valuations, implied volatility solves, SVI volatility surfaces, rate curves, discrete dividends, and 11 first-/second-/third-order Greeks; `options-payoff-studio` (`:8788`) consumes or exports those positions via `import_interop_v1` / `export_interop_v1` (`/api/v1/interop/import`, `/api/v1/interop/export`) to compute multi-leg sweep geometry, Reg-T/TIMS margin, floor venue compliance, and tail risk.
- **Zero-Broker Browser Desk Sync**: Both web terminals communicate directly across tabs/windows via `BroadcastChannel('small2cats.trading.v1')`, keeping strategy legs, spot shocks, and risk views synchronized in real time alongside shared `platform-entitlements.v1.json` RBAC policies.
