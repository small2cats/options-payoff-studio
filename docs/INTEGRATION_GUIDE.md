# Options Payoff Studio — Institutional Integration Guide

**Author**: Umer Farooq Baig ([GitHub](https://github.com/small2cats) · [LinkedIn](https://www.linkedin.com/in/ufb))

---

## 1. "À La Carte" Feature-in-Isolation vs. Full Workstation Matrix

`options-payoff-studio` separates atomic capabilities so an OMS, EMS, risk engine, or web blotter can embed **only one module** (e.g., expiration sweep or pre-tessellated chart geometry) or deploy the full policy-gated workstation. Capability enforcement is governed uniformly by `EntitlementPolicy` (`schemas/platform-entitlements.v1.json`) across `payoff-core`, C ABI, `.NET 8`, Python, WASM, CLI, and Axum REST/WS.

| Capability / Module | Rust (`payoff-core`) | C11 / C++20 (`payoff_studio.h`) | C# `.NET 8` (`PayoffStudioClient`) | Python `ctypes` (`payoff_studio.py`) | WebAssembly (`payoff-wasm`) | CLI (`payoff-cli`) | Axum REST / WS (`:8788`) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Expiration Sweep ($O(K\log K)$)** | `sweep_expiration_isolated`, `evaluate_compact_with_scratch` | `payoff_sweep_expiration` | `SweepExpiration` | `sweep_expiration` / `PayoffEngine.sweep_expiration` | `sweep_expiration_json` | `sweep` | `POST /api/v1/sweep` |
| **Pre-Tessellated 2D Geometry** | `compute_geometry_isolated`, `build_chart_geometry` | `payoff_compute_chart_geometry` | `TryComputeChartGeometry`, `ComputeChartGeometry` | `compute_chart_geometry` | `compute_geometry_json` | `svg` | `POST /api/v1/geometry` |
| **Reg-T & TIMS Portfolio Margin** | `compute_margin_isolated`, `compute_margin` | `payoff_compute_margin_isolated` | `ComputeMarginIsolated` | `compute_margin` | `compute_margin_json` | `margin` | `POST /api/v1/margin` |
| **Venue Routing & Box Financing** | `analyze_venue_isolated`, `analyze_venue_routing` | `payoff_check_venue_routing` | `CheckVenueRouting` | `check_venue_routing` | `check_venue_json` | `venue-check` | `POST /api/v1/venue-check` |
| **POP / EV / VaR / Alerts** | `compute_risk_isolated`, `compute_risk_analytics` | Included in `payoff_engine_analyze` | Included in `Analyze` | Included in `analyze` | `compute_probability_json` | `probability` | `POST /api/v1/probability` |
| **Full Workstation + What-If** | `analyze_strategy` | `payoff_engine_analyze` | `Analyze` | `analyze` / `PayoffEngine.analyze` | `analyze_strategy_json` | `analyze` | `POST /api/v1/analyze`, `GET /ws/v1/stream` |
| **Scenario Matrix & Interop** | `compute_scenario_matrix`, `import_interop_v1`, `export_interop_v1` | Schema-via-service | Schema-via-service | Schema-via-service | `evaluate_scenario_matrix_json`, `import_greeks_interop_json`, `export_greeks_interop_json` | `compose`, `interop-import` | `POST /api/v1/interop/{import,export}` |

### Seat Entitlement Tiers & Bitflags (`PAYOFF_CAP_*`)

| Seat Tier | `tier` Value | `max_legs` | Default Unlocked Capabilities |
| :--- | :---: | :---: | :--- |
| **DMA Basic** | `0` (`dma_basic`) | `4` | `EXPIRATION_SWEEP`, `BREAKEVENS_EXTREMA`, `CHART_GEOMETRY`, `MARGIN_REG_T`, `GREEKS_FIRST_ORDER` |
| **Electronic COB** | `1` (`electronic_cob`) | `16` | Above + `PRE_EXPIRY_TN`, `MULTI_EXPIRY`, `GREEKS_HIGHER_ORDER`, `PROBABILITY_VAR`, `MARGIN_PM_TIMS`, `VENUE_ROUTING`, `BOX_FINANCING`, `WHAT_IF_OVERLAY`, `INTEROP_BRIDGE` |
| **Floor Institutional** | `2` (`floor_institutional`) | `1000` | All `0xFFFF_FFFF` including `FLOOR_PAR_QOO` (>16 legs up to 100+ PAR/QOO) & `NEGATIVE_SPOT` (`UnboundedSigned`) |
| **Custom** | `3` (`custom`) | Caller-set | Explicit `capability_mask` / `payoffCapabilities` list |

---

## 2. C11 / C++20 Native ABI (`bindings/c/payoff_studio.h`)

All FFI functions use `extern "C"`, catch Rust panics (`PAYOFF_ERR_PANIC = -99`), and return `PAYOFF_OK (0)`, `PAYOFF_ERR_NULL_PTR (-1)`, `PAYOFF_ERR_INVALID_INPUT (-2)`, `PAYOFF_ERR_BUFFER_TOO_SMALL (-3)`, or `PAYOFF_ERR_ENTITLEMENT_DENIED (-4)`.

### 2.1 Exact Struct Layout & Byte Table (64-bit C ABI)

| C Struct | Size (Bytes) | Alignment | Key Fields & Offsets |
| :--- | :---: | :---: | :--- |
| `PayoffCompactLegC` | **40 B** | 8 B | `is_option` (`u8`, 0), `right` (`u8`, 1), `side` (`u8`, 2), `is_future` (`u8`, 3), `_pad0` (`u32`, 4), `strike` (`f64`, 8), `effective_premium` (`f64`, 16), `scale` (`f64`, 24), `cash_in_lieu_per_unit` (`f64`, 32) |
| `PayoffEntitlementPolicyC` | **8 B** | 4 B | `capability_mask` (`u32`, 0), `max_legs` (`u16`, 4), `tier` (`u8`, 6), `_pad0` (`u8`, 7) |
| `PayoffConfigC` | **56 B** | 8 B | `spot` (0), `total_fees` (8), `risk_free_rate` (16), `dividend_yield` (24), `historical_volatility` (32), `time_to_expiry_years` (40), `domain_mode` (`u8`, 48), `underlying_class` (`u8`, 49), `margin_mode` (`u8`, 50), `_pad0[5]` (51) |
| `PayoffSummaryC` | **232 B** | 8 B | `net_cash_flow` (0)..`max_loss` (40), `max_profit_unlimited` (`u8`, 48), `max_loss_unlimited` (`u8`, 49), `breakeven_count` (`u16`, 50), `unique_kinks` (`u32`, 52), `reg_t_margin` (56)..`cvar_95` (96), `breakevens[16]` (`f64[16]`, 104) |
| `PayoffPoint2DC` | **16 B** | 8 B | `x` (`f64`, 0), `y` (`f64`, 8) |
| `PayoffViewportC` | **48 B** | 8 B | `width` (0), `height` (8), `pad_left` (16), `pad_right` (24), `pad_top` (32), `pad_bottom` (40) |
| `PayoffGeometryStatsC` | **80 B** | 8 B | `x_min` (0)..`spot_line_x` (40), `has_spot_line` (`u8`, 48), `_pad0[3]` (49), `polyline_len` (`u32`, 52)..`loss_polygon_count` (`u32`, 72), `_pad1` (`u32`, 76) |
| `PayoffVenueSummaryC` | **40 B** | 8 B | `total_legs` (`u32`, 0), `gcd_factor` (`u32`, 4), 8× venue status bytes (`u8`, 8..15), `is_box_spread` (`u8`, 16), `_pad0[7]` (17), `box_implied_rate` (`f64`, 24), `box_spread_bps` (`f64`, 32) |

### 2.2 Zero-Allocation Expiration Sweep (`payoff_sweep_expiration`)

Create one `PayoffEngineHandle*` per worker thread with `payoff_engine_new()` and free with `payoff_engine_free()`. Subsequent `payoff_sweep_expiration` calls perform **0 bytes** of heap allocation once internal scratch capacity covers `leg_count`:

```c
#include "payoff_studio.h"

PayoffEngineHandle* engine = payoff_engine_new();
PayoffEntitlementPolicyC pol = payoff_policy_preset(PAYOFF_TIER_ELECTRONIC_COB);
PayoffCompactLegC legs[2] = {
    { 1, 0, 0, 0, 0, 500.0, 6.20, 100.0, 0.0 }, /* Long 500C @ 6.20 */
    { 1, 0, 1, 0, 0, 510.0, 2.40, 100.0, 0.0 }  /* Short 510C @ 2.40 */
};
PayoffSummaryC out;
int32_t rc = payoff_sweep_expiration(engine, legs, 2, 1.30, 0, &pol, &out);
/* out.net_cash_flow = -381.30, out.max_profit = 618.70, out.breakevens[0] = 503.813 */
payoff_engine_free(engine);
```

### 2.3 Pre-Tessellated OMS Chart Geometry (~15-Line Win32 / Direct2D / WPF Pattern)

`payoff_compute_chart_geometry` clips the expiration curve against $y = 0$ and returns screen-space polylines, closed profit/loss polygon vertex arrays + per-polygon vertex counts, and breakeven pins. Pass `NULL` output arrays to query required capacities in `PayoffGeometryStatsC`, or pass pre-sized scratch buffers:

```cpp
// Inside a Win32 / Direct2D OMS chain header (pre-sized buffers or two-pass query):
PayoffGeometryStatsC stats{};
payoff_compute_chart_geometry(legs, legCount, &cfg, &vp, &pol,
    polyBuf, MAX_PTS, pVerts, MAX_PTS, pLens, MAX_POLY,
    lVerts, MAX_PTS, lLens, MAX_POLY, beBuf, 16, &stats);

for (uint32_t i = 0, off = 0; i < stats.profit_polygon_count; off += pLens[i++])
    d2dFillPolygon(rt, profitBrush, &pVerts[off], pLens[i]);   // Shaded profit areas
for (uint32_t i = 0, off = 0; i < stats.loss_polygon_count; off += lLens[i++])
    d2dFillPolygon(rt, lossBrush, &lVerts[off], lLens[i]);       // Shaded loss areas
d2dDrawPolyline(rt, lineBrush, polyBuf, stats.polyline_len);     // Expiration curve
d2dDrawDashedY(rt, zeroBrush, stats.zero_line_y);                // y = 0 breakeven line
```

---

## 3. C# `.NET 8` & Python `ctypes` Bindings

### 3.1 C# `.NET 8` (`bindings/csharp/PayoffStudio.Native/`)

`PayoffStudio.Native` uses `[LibraryImport("payoff_ffi")]` source-generated P/Invoke over blittable `[StructLayout(LayoutKind.Sequential)]` structs (`NativeTypes.cs`) and `SafeHandle` (`PayoffEngineHandle` in `PayoffStudioClient.cs`):

```csharp
using PayoffStudio.Native;

using var engine = new PayoffEngineHandle();
var policy = PayoffStudioClient.PolicyPreset(PayoffSeatTier.ElectronicCob);
var fees = new PayoffFeeSchedule(
    Model: PayoffFeeModel.PerContractAndOrder,
    PerOptionContract: 0.65,
    PerOrderFee: 1.00,
    OrderCount: 1);
var cfg = PayoffConfigC.Default(
    spot: 505.0,
    totalFees: fees.ComputeTotalFees(optionContracts: 2),
    historicalVolatility: 0.18);
ReadOnlySpan<PayoffCompactLegC> legs = stackalloc PayoffCompactLegC[] {
    PayoffCompactLegC.Option(PayoffOptionRight.Put, PayoffSide.Short, 495.0, 3.10),
    PayoffCompactLegC.Option(PayoffOptionRight.Put, PayoffSide.Long,  485.0, 1.35),
};
PayoffSummaryC summary = engine.Analyze(legs, in cfg, in policy);
PayoffVenueSummaryC venue = PayoffStudioClient.CheckVenueRouting(legs, isFutures: false, in policy);
```

For WPF OMS UI integration, `PayoffStudioClient.TryComputeChartGeometry` accepts `Span<PayoffPoint2DC>` / `Span<uint>` directly into `StreamGeometryContext`.

### 3.2 Python `ctypes` (`bindings/python/payoff_studio.py`)

Zero external dependencies beyond Python's standard library; locates `libpayoff_ffi.{so,dylib,dll}` via `PAYOFF_FFI_LIB`, package directory, or `target/{release,debug}`:

```python
import payoff_studio as ps

policy = ps.policy_preset(ps.PayoffSeatTier.FLOOR_INSTITUTIONAL)
fees = ps.FeeSchedule(
    model=ps.FeeModel.PER_CONTRACT_AND_ORDER,
    per_option_contract=0.65,
    per_order_fee=1.00,
    order_count=1,
)
legs = [
    ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.LONG, 580.0, 22.0),
    ps.PayoffCompactLegC.option(ps.OptionRight.PUT,  ps.PositionSide.SHORT, 580.0, 10.0),
    ps.PayoffCompactLegC.option(ps.OptionRight.CALL, ps.PositionSide.SHORT, 600.0, 10.25),
    ps.PayoffCompactLegC.option(ps.OptionRight.PUT,  ps.PositionSide.LONG, 600.0, 18.0),
]
cfg = ps.PayoffConfigC.default(
    spot=590.0,
    total_fees=fees.total_fees_for_legs(legs),
    historical_volatility=0.16,
)
with ps.PayoffEngine() as eng:
    summary = eng.analyze(legs, cfg=cfg, policy=policy)
margin = ps.compute_margin(legs, cfg=cfg, policy=policy)
venue = ps.check_venue_routing(legs, policy=policy)
geom = ps.compute_chart_geometry(legs, cfg=cfg, policy=policy)
```

---

## 4. Chromeless Single-Widget Web Embed & `postMessage` API

Any widget in `apps/terminal` can be mounted chromelessly inside an OMS `<iframe>` or Electron/WebView2 pane without shell navigation:

```text
?widget=payoff-chart|blotter|margin|venue|matrix&embed=1&tier=dma_basic|electronic_cob|floor_institutional
```

- **Supported `widget` IDs**: `payoff-chart`, `blotter`, `margin`, `venue`, `matrix`. Passing `?widget=...` or `?embed=1` (or `?mode=embed`) automatically switches into chromeless full-viewport embed mode.
- **Host-to-Widget `window.postMessage` Commands**:
  - `{ type: 'oms:set-position', position: StrategyPosition }` — pushes live blotter legs, spot, configurable `FeeSchedule` (`model`, `perOptionContract`, `perShareOrFuture`, `perOrderFee`, `orderCount`; legacy `flatTicketFee` alias also accepted), and curve parameters into the embedded widget.
  - `{ type: 'oms:set-entitlements', policy: EntitlementPolicy }` — hot-updates RBAC seat tier, `maxLegs`, and capability bitmask at runtime without reloading the iframe.

```html
<iframe id="payoffFrame" src="https://oms-host/payoff/?widget=payoff-chart&embed=1&tier=electronic_cob"
        style="width:100%;height:220px;border:0"></iframe>
<script>
  const win = document.getElementById('payoffFrame').contentWindow;
  win.postMessage({ type: 'oms:set-entitlements', policy }, '*');
  win.postMessage({ type: 'oms:set-position', position }, '*');
</script>
```

---

## 5. Axum OpenAPI 3.1 REST & WebSocket Microservice (`127.0.0.1:8788`)

`payoff-server` defaults to `127.0.0.1:8788` (configurable via `--bind` or `PAYOFF_BIND`).

### 5.1 Endpoints

| Method & Path | Purpose | Required Capability |
| :--- | :--- | :--- |
| `GET /health` | Service status, version, engine identifier (`options-payoff-studio`) | None |
| `GET /api/v1/openapi.json` | OpenAPI `3.1.0` schema descriptor | None |
| `POST /api/v1/sweep` | Isolated $O(K\log K)$ expiration sweep, vertices, breakevens, extrema | `expiration_sweep` + `validate_position` |
| `POST /api/v1/geometry` | Isolated `ChartGeometry` (`{ position, viewport? }`) | `chart_geometry` + `validate_position` |
| `POST /api/v1/margin` | Isolated Reg-T & TIMS Portfolio Margin | `margin_reg_t` (+ `margin_portfolio_tims` if TIMS requested) |
| `POST /api/v1/venue-check` | Isolated exchange routing & Box financing (`box_financing` optional) | `venue_routing` |
| `POST /api/v1/probability` | Isolated POP, EV, VaR/CVaR (95%/99%), and risk alerts | `probability_var` |
| `POST /api/v1/analyze` | Full policy-governed `StrategyAnalysisReport` (`{ position, comparison?, viewport? }`) | `expiration_sweep` (omits unentitled optional blocks in `omittedByPolicy`) |
| `POST /api/v1/interop/import` | Convert `InteropPayloadV1` $\to$ `StrategyPosition` | `interop_bridge` |
| `POST /api/v1/interop/export` | Convert `StrategyPosition` $\to$ `InteropPayloadV1` | `interop_bridge` |
| `GET /ws/v1/stream` | Stateful WebSocket (`set_policy`, `set_position`, `spot_tick` with `elapsedUs` timing) | Enforced per-frame via active `policy` |

### 5.2 RBAC HTTP Headers & `403 Forbidden` Enforcement

Every REST endpoint reads seat entitlements from request headers (defaulting to `floor_institutional` if omitted):

- `X-Entitlement-Tier`: `dma_basic`, `electronic_cob`, `floor_institutional`, or `custom`
- `X-Entitlement-Mask`: decimal or `0x`-prefixed hex bitmask (switches tier to `custom`)
- `X-Entitlement-Caps`: comma-separated capability names (switches tier to `custom`)
- `X-Max-Legs`: integer leg ceiling override ($\ge 1$)

Violations of `max_legs`, `floor_par_qoo` ($>16$ legs), `multi_expiry`, `negative_spot_domain`, or an isolated endpoint's required capability return **HTTP `403 Forbidden`**:

```json
{
  "error": "Position contains 16 legs, exceeding seat tier DmaBasic limit of 4 legs.",
  "requiredCapability": "max_legs"
}
```

### 5.3 Configurable JSON `FeeSchedule` (REST / WS / WASM / CLI)

`StrategyPosition.fees` supports per-contract rates, per-order ticket charges, or both combined while remaining backward compatible with legacy `flatTicketFee` JSON:

```json
"fees": {
  "model": "perContractAndOrder",
  "perOptionContract": 0.65,
  "perShareOrFuture": 0.005,
  "perOrderFee": 1.00,
  "orderCount": 1
}
```

- `model`: `"none"` | `"perContract"` | `"perOrder"` | `"perContractAndOrder"` (aliases: `"hybrid"`, `"both"`, `"combined"`).
- `perOrderFee` (alias `flatTicketFee`): Flat charge per ticket, multiplied by `orderCount` (e.g., `1` for an atomic Complex Order Book package, `N` when legged separately, or `2 * N` round-trip).

---

## 6. CLI (`payoff-cli`) Subcommands

Global flags `--tier <dma-basic|electronic-cob|floor-institutional>`, `--max-legs <N>`, `--caps <csv>`, `--fee-model <none|per-contract|per-order|per-contract-and-order>`, `--fee-per-contract <USD>`, `--fee-per-unit <USD>`, `--fee-per-order <USD>`, and `--orders <N>` apply uniformly across every subcommand (entitlement denials exit with status `3`):

- `payoff-cli compose --symbol SPY --preset IronCondor [--anchor-strike 590] [--expiry-idx 0]`
- `payoff-cli sweep --input pos.json`
- `payoff-cli margin --input pos.json`
- `payoff-cli venue-check --input pos.json`
- `payoff-cli probability --input pos.json`
- `payoff-cli analyze --input pos.json [--comparison whatif.json]`
- `payoff-cli interop-import --input interop.json [--export-back]`
- `payoff-cli svg --input pos.json --out payoff.svg [--width 920] [--height 420]`

---

## 7. Bidirectional Tandem Integration with `options-greeks-engine`

`options-payoff-studio` and `options-greeks-engine` operate as a unified derivatives workstation over shared JSON Schemas and live transport channels:

1. **Canonical Contracts**:
   - `schemas/payoff-studio-interop.v1.json` (`OptionsPayoffStudioInteropV1`, `schemaVersion: "1.0"`): exchanges `symbol`, positive `spot`, `valuationTimestampUtc`, `rateCurve`, optional `discreteDividends`, and non-zero signed `quantity` option `legs` carrying `markPrice`, `theoreticalPrice`, `impliedVolatility`, and all 11 Greeks (`delta`, `gamma`, `vega`, `theta`, `rho`, plus optional `vanna`, `volga`, `charm`, `speed`, `zomma`, `color`).
   - `schemas/platform-entitlements.v1.json` (`PlatformEntitlementsV1`): synchronizes `tier`, `maxLegs`, `payoffMask`/`payoffCapabilities`, and `greeksMask`/`greeksCapabilities` across both engines.
2. **REST Pull from `options-greeks-engine` (`:8787`)**:
   The Studio terminal and interop adapters pull live theoretical marks and 11-Greek valuations via `POST http://127.0.0.1:8787/api/v1/export/payoff-studio` and ingest the returned `InteropPayloadV1` via `import_interop_v1` / `import_greeks_interop_json`.
3. **Zero-Latency Browser `BroadcastChannel('small2cats.trading.v1')`**:
   In side-by-side browser/WebView tabs, both terminals join `new BroadcastChannel('small2cats.trading.v1')` and exchange three live message envelopes:
   - `{ type: 'greeks-to-payoff', payload: InteropPayloadV1 }` — updates the active `StrategyPosition` inside Payoff Studio.
   - `{ type: 'payoff-to-greeks', payload: InteropPayloadV1 }` — exports the Studio blotter (via `export_interop_v1`) to `options-greeks-engine`.
   - `{ type: 'oms:set-entitlements', policy: EntitlementPolicy }` — propagates live seat tier / RBAC changes across both applications simultaneously.
