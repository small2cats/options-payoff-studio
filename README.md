<div align="center">

# Options Payoff Studio

**Zero-Allocation $O(K \log K)$ Multi-Leg Derivatives Payoff, Pre-Expiry $T+n$ Valuation, Margin & Exchange Venue Routing Engine**

[![CI](https://img.shields.io/github/actions/workflow/status/small2cats/options-payoff-studio/ci.yml?branch=main&style=flat-square&label=CI)](.github/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg?style=flat-square)](LICENSE)
[![Stack](https://img.shields.io/badge/Stack-Rust%20%2B%20WASM%20%2B%20FFI-orange.svg?style=flat-square)](Cargo.toml)
[![Release](https://img.shields.io/github/v/release/small2cats/options-payoff-studio?style=flat-square&label=Release&color=2EA44F)](https://github.com/small2cats/options-payoff-studio/releases/latest)

[Download Release](https://github.com/small2cats/options-payoff-studio/releases/latest) • [Business & Product Spec](docs/BUSINESS_AND_PRODUCT_SPEC.md) • [Mathematical Specification](docs/MATHEMATICAL_SPECIFICATION.md) • [Integration Guide](docs/INTEGRATION_GUIDE.md) • [Performance Benchmarks](docs/PERFORMANCE_BENCHMARKS.md)

</div>

---

## Why This Exists

This started from an annoyance while trading options: plenty of desktop execution platforms still show **hardcoded static PNG thumbnails** for strategy payoffs right inside the options chain window. The moment you widen a strike, trade an uneven ratio, cross a wide bid/ask spread, hold a corporate-action-adjusted deliverable, or put together a multi-expiry or multi-leg spread, that canned image tells you nothing about your actual payoff, breakevens, or time decay.

**Options Payoff Studio** replaces those static thumbnails with a deterministic, zero-allocation **$O(K \log K)$ sweep-line engine** (`payoff-core`) that compiles cleanly into **native C/C++/.NET/Python FFI**, **WebAssembly**, a **chromeless OMS chain-header widget** (`?widget=payoff-chart&embed=1`), a **CLI SVG/JSON pipe**, and an **Axum REST/WebSocket microservice**. Whether you are pricing a 2-leg straddle (**47 ns**, `0 B` heap), a 16-leg Cboe electronic COB spread (**199 ns**, `0 B` heap), a 100-leg floor strip (**1.74 µs**, `0 B` heap), or a 1,000-leg book (**17.30 µs**, `0 B` heap), every surface runs the exact same arithmetic:

- **No multi-leg or multi-expiry refusals**: Evaluates `1` to `1,000+` legs across Options (Call/Put, European BSM + American Bjerksund-Stensland 2002), Equities, and Futures (`UnderlyingKind::Future` zero upfront cash flow, plus `PriceDomainMode::UnboundedSigned` negative-spot crude/rates support), corporate-action adjusted deliverables (`133x` + `cash_in_lieu`), configurable **per-contract, per-order (`orderCount`), or combined fee schedules**, and smooth front-expiry theoretical curves for Calendars, Diagonals, Double Diagonals, and Jelly Rolls.
- **Exact analytical breakevens & dual-tail extrema**: Solves semi-infinite rays $[K_{\max}, +\infty)$ analytically and coalesces contiguous flat zero-P&L ranges (`BreakevenEvent::Range`) instead of trusting fixed spot probes.
- **Use one piece or gate by seat permissions**: Embed only pre-tessellated chart polygons (`?widget=payoff-chart&embed=1` or C ABI `payoff_compute_chart_geometry`), isolated Reg-T/TIMS margin (`POST /api/v1/margin`), or isolated exchange venue checks (`POST /api/v1/venue-check`), enforcing `dma_basic` (4L), `electronic_cob` (16L), `floor_institutional` (1,000L), or `custom` bitmasks across Rust, FFI, WASM, HTTP (`403 Forbidden`), and UI.
- **Works side-by-side with `options-greeks-engine`**: Shares [schemas/payoff-studio-interop.v1.json](schemas/payoff-studio-interop.v1.json) and [schemas/platform-entitlements.v1.json](schemas/platform-entitlements.v1.json) for 1-click strategy handoff over `BroadcastChannel`, REST (`:8787` / `:8788`), and JSON import/export.

---

## Architecture

```mermaid
flowchart LR
    CORE["payoff-core (Zero-Alloc O(K log K) Kernel + RBAC)"]

    CORE --> FFI["payoff-ffi (C11 ABI cdylib / staticlib)"]
    CORE --> WASM["payoff-wasm (wasm32 + wasm-bindgen)"]
    CORE --> CLI["payoff-cli (Isolated Subcommands & SVG Export)"]
    CORE --> SRV["payoff-server (Axum REST :8788 + WebSocket)"]

    FFI --> CPP["C / C++ OMS Win32 / Direct2D Chain Headers"]
    FFI --> CSHARP["C# .NET 8 WPF / WinForms OMS Hosts (LibraryImport + Span)"]
    FFI --> PY["Python ctypes Quantitative Validation"]

    WASM --> TERM["React 19 + Vite Workstation (5 Views)"]
    WASM --> EMBED["Chromeless Single-Widget Iframe (?widget=...&embed=1)"]
    SRV --> REST["OpenAPI 3.1 + HTTP 403 Seat RBAC"]

    TERM <-->|"BroadcastChannel + payoff-studio-interop.v1.json"| GREEKS["options-greeks-engine (v1.0.2 / :8787)"]
```

---

## Workstation Showcase (`apps/terminal`)

| Strategy & Dynamic Payoff Desk | 100-Leg Floor Dispersion & Multi-Expiry |
| :---: | :---: |
| ![Strategy & Payoff Desk](docs/screenshots/01_payoff_strategy_desk.png) | ![100-Leg Floor Strip](docs/screenshots/02_floor_100_leg_dispersion.png) |
| *Exact piecewise-linear expiration polygons, smooth `T+0`/`T+k` curves, lognormal PDF overlay, What-If roll diffing, 11 portfolio Greeks, POP/EV/VaR, and 1,000-leg blotter.* | *99 option legs across 3 expiries + 1 equity delta tie (`100` legs) evaluated in `45.5 ms` in-browser WASM with Cboe PAR / BOX QOO routing flags.* |

| Scenario Spot &times; Horizon / Vol Matrix | Exchange Venue Routing, Box Financing & Margin |
| :---: | :---: |
| ![Scenario P&L Matrix](docs/screenshots/03_scenario_pnl_matrix.png) | ![Venue Routing & Margin](docs/screenshots/04_venue_routing_and_margin.png) |
| *Interactive Spot $\times$ Time/Vol grid switchable across `$ P&L`, `ROM %`, `Delta`, `Gamma`, `Theta`, and `Vega`.* | *SPX Long Box (`$50k` par, `4.461%` yield vs `4.350%` curve = `+11.1 bps`), 8-venue Cboe/BOX/ISE/PHLX/CME routing matrix, and Reg-T vs TIMS PM savings (`15.0%`).* |

<div align="center">

| Docked OMS Chain-Header Embed & RBAC Sandbox |
| :---: |
| ![OMS Chain Header Embed](docs/screenshots/05_oms_chain_header_embed.png) |
| *Live chromeless `?widget=payoff-chart&embed=1` banner docked inside an interactive Options Chain ladder alongside the 16-bit RBAC Seat Sandbox and C/C#/Web code generator.* |

</div>

---

## Verified Exchange Multi-Leg Routing Matrix

| Venue / Mechanism | Electronic / Floor Cap | Stock-Option Limit | Engine Behavior |
| :--- | :---: | :---: | :--- |
| **Cboe Options — Electronic COB / COA** | **16 legs** | Max 1 equity leg | Flags >16 legs `IneligibleExceedsLimit`; supports non-conforming ratios post SR-CBOE-2021-046. |
| **Cboe Options — Floor PAR / FLEX** | **100 legs** | Max 1 equity leg | Marks `17..100` legs `FloorExecutionRequired` (up to `99` option + `1` stock leg). |
| **BOX Options — Electronic COB (`HSVF C7`)** | **12 legs** | Max 1 equity leg | Validates 12-leg COB limit while supporting leg ratios `> 99`. |
| **BOX Options — Trading Floor (`Rule 7600 QOO`)** | **100+ packages** | Max 1 equity leg | Recommends Floor QOO above 12 legs (no complex min contract count; split-price at 100+). |
| **NYSE Arca / Amex Pillar** | **16 legs** | Max 1 equity leg | Standard electronic COB eligibility check. |
| **Nasdaq ISE / Nasdaq PHLX** | **10 / 6 legs** | Max 1 equity leg | Routes `7..10` legs past PHLX COB; `> 10` past ISE COB. |
| **CME Globex UDS / Covered UDS** | **40 instruments** | Futures + Options | Enforces 40-leg UDS / Covered UDS cap exclusively on futures asset class. |

---

## Measured Performance Summary

Measured via `payoff-bench` (`11th Gen Intel i7-1165G7`, `rustc 1.100.1`, `--release`, `lto = "thin"`, `codegen-units = 1`) instrumented with `CountingAllocator` ([BENCHMARK_RESULTS.json](BENCHMARK_RESULTS.json) | [Full Benchmark Report](docs/PERFORMANCE_BENCHMARKS.md)):

| Benchmark | Workload | Native p50 | Native Mean | Native p99 | Heap Allocs / Iter |
| :--- | :---: | ---: | ---: | ---: | :---: |
| `sweep_zero_alloc_2_leg_straddle` | 2 legs | **47.0 ns** | 60.4 ns | 99.0 ns | **0 (0.0 B)** |
| `sweep_zero_alloc_4_leg_iron_condor` | 4 legs | **60.0 ns** | 61.6 ns | 73.0 ns | **0 (0.0 B)** |
| `sweep_zero_alloc_16_leg_cboe_cob` | 16 legs | **197.0 ns** | 196.3 ns | 220.0 ns | **0 (0.0 B)** |
| `sweep_zero_alloc_100_leg_floor_strip` | 100 legs | **1.73 µs** | 1.77 µs | 2.86 µs | **0 (0.0 B)** |
| `sweep_zero_alloc_1000_leg_book` | 1,000 legs | **18.20 µs** | 18.65 µs | 27.58 µs | **0 (0.0 B)** |
| `isolated_geometry_4_leg_ic` | Pre-tessellated 2D polys | **642.0 ns** | 648.8 ns | 711.0 ns | 19 (2,712 B) |
| `isolated_venue_100_leg_floor` | 8-venue check + GCD | **1.26 µs** | 1.27 µs | 1.37 µs | 41 (5,378 B) |
| `isolated_margin_16_leg_cob` | Reg-T + 11-pt TIMS | **818.90 µs** | 822.09 µs | 891.06 µs | 201 (11,599 B) |
| `full_analyze_4_leg_ic` | All modules + 11 Greeks | **2.61 ms** | 2.61 ms | 2.78 ms | 481 (39,127 B) |
| `full_analyze_multi_expiry_calendar` | Front slice + Brent/Golden | **13.30 ms** | 13.34 ms | 14.27 ms | 4,612 (241,970 B) |

**1T Headless Chrome WASM (v1.1.2, incl. JS ↔ WASM JSON serialization, 31 chunks):** 2L Straddle sweep `6.00 µs` p50 / `6.25 µs` mean; 4L Iron Condor sweep `9.50 µs` p50 / `9.20 µs` mean; 16L Cboe COB sweep `25.00 µs` p50 / `25.11 µs` mean; 100L Floor sweep `128.00 µs` p50 / `129.23 µs` mean; full 4L Iron Condor report `4.13 ms` p50 / `4.13 ms` mean.

---

## Quickstart

### 1. Build & Verify Rust Workspace

```bash
cargo test --workspace --release
cargo run --release -p payoff-bench
```

### 2. Run the Web Terminal or Chromeless OMS Widgets

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --release --target wasm32-unknown-unknown -p payoff-wasm
wasm-bindgen --target web --out-dir apps/terminal/src/wasm \
  target/wasm32-unknown-unknown/release/payoff_wasm.wasm

cd apps/terminal && pnpm install --frozen-lockfile && pnpm dev
# Chromeless Chain Header Widget: http://127.0.0.1:5173/?widget=payoff-chart&embed=1&tier=electronic_cob
```

### 3. CLI (`payoff-cli`) & REST/WebSocket Microservice (`payoff-server`)

```bash
# Compose a 100-leg Floor Strip with per-contract + per-order fees, check venues, and export dark SVG
cargo run --release -p payoff-cli -- --fee-model per-contract-and-order --fee-per-contract 0.65 --fee-per-order 1.50 --orders 2 compose --symbol SPY --preset Floor99LegVolStrip > /tmp/floor100.json
cargo run --release -p payoff-cli -- --tier floor-institutional venue-check --input /tmp/floor100.json
cargo run --release -p payoff-cli -- svg --input /tmp/floor100.json --out /tmp/floor100.svg

# Launch Axum REST/WebSocket server on :8788 (coexists cleanly with greeks-server on :8787)
cargo run --release -p payoff-server -- --bind 127.0.0.1:8788
```

### 4. Native FFI (C / C++ / C# .NET 8 / Python)

```bash
cargo build --release -p payoff-ffi
gcc -fsyntax-only -Wall -Wextra -std=c11 bindings/c/payoff_studio.h
g++ -x c++ -std=c++20 -Wall -Wextra -fsyntax-only bindings/c/payoff_studio.h
python3 bindings/python/test_ffi.py
```

---

## Author & License

- **Author**: **Umer Farooq Baig** · [GitHub](https://github.com/small2cats) · [LinkedIn](https://www.linkedin.com/in/ufb)
- **License**: Licensed under the **GNU General Public License v3.0 (`GPL-3.0-or-later`)**. See [LICENSE](LICENSE) and [Cargo.toml](Cargo.toml).
