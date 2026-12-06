# Performance Benchmarks & Kernel Optimization Notes — Options Payoff Studio

**Author**: Umer Farooq Baig — Product Owner (Institutional Trading Platforms & AI-Augmented Delivery) ([GitHub](https://github.com/small2cats) · [LinkedIn](https://www.linkedin.com/in/ufb))

---

## 1. Benchmark Methodology

All measurements are produced by the standalone Rust harness `payoff-bench` (`crates/payoff-bench/src/main.rs`) and persisted verbatim in `BENCHMARK_RESULTS.json` (version `1.0.0`):

- **Release Compilation Profile**: Built with `--release` under the workspace `[profile.release]` configuration (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`).
- **Global Heap Allocation Instrumentation**: `payoff-bench` installs a custom `#[global_allocator]` (`CountingAllocator` implementing `std::alloc::GlobalAlloc` around `std::alloc::System`) that atomically records every `alloc`, `alloc_zeroed`, and `realloc` call (`ALLOC_COUNT`, `ALLOC_BYTES`) across the measured loop.
- **Hot-Path Scratch Pre-Sizing**: For the five sweep-line benchmarks, `PayoffScratch::with_capacity(2048)` and a `Vec<CompactLeg>` buffer (`prepare_compact_legs`) are initialized outside the timed closure, proving **0.0 B** and **0.0 allocations per iteration** on `evaluate_compact_with_scratch`.
- **Timing & Tail Percentiles**: Each benchmark executes a warmup pass (`500` iterations for sweeps, `100` for isolated modules, `50` for `full_analyze_4_leg_ic`, `20` for `full_analyze_multi_expiry_calendar`), prevents dead-code elimination via `std::hint::black_box`, records per-iteration `std::time::Instant` nanosecond durations, and sorts samples to report exact `p50_ns`, `p99_ns`, `p999_ns`, `mean_ns`, and `throughput_per_sec` (`1e9 / mean_ns`).

---

## 2. Exact Benchmark Results (`BENCHMARK_RESULTS.json`)

The table below quotes **only exact values** recorded in `BENCHMARK_RESULTS.json`:

| Benchmark | Iterations | Unit | `p50_ns` | `p99_ns` | `p999_ns` | `throughput_per_sec` | `alloc_bytes_per_iter` | `alloc_count_per_iter` |
| :--- | :---: | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `sweep_zero_alloc_2_leg_straddle` | 20000 | `sweeps/s` | 47.0 | 76.0 | 96.0 | 20787816.68 | 0.0 | 0.0 |
| `sweep_zero_alloc_4_leg_iron_condor` | 20000 | `sweeps/s` | 68.0 | 90.0 | 130.0 | 14372018.26 | 0.0 | 0.0 |
| `sweep_zero_alloc_16_leg_cboe_cob` | 15000 | `sweeps/s` | 199.0 | 226.0 | 234.0 | 5127572.29 | 0.0 | 0.0 |
| `sweep_zero_alloc_100_leg_floor_strip` | 10000 | `sweeps/s` | 1735.0 | 3013.0 | 4520.0 | 578833.07 | 0.0 | 0.0 |
| `sweep_zero_alloc_1000_leg_book` | 2000 | `sweeps/s` | 17301.0 | 21436.0 | 209766.0 | 53870.78 | 0.0 | 0.0 |
| `isolated_geometry_4_leg_ic` | 2000 | `charts/s` | 598.0 | 661.0 | 1892.0 | 1655753.87 | 2712.0 | 19.0 |
| `isolated_margin_16_leg_cob` | 2000 | `evals/s` | 763876.0 | 828146.0 | 940937.0 | 1301.69 | 11599.0 | 201.0 |
| `isolated_venue_100_leg_floor` | 2000 | `checks/s` | 1208.0 | 1342.0 | 2681.0 | 815858.00 | 5378.0 | 41.0 |
| `full_analyze_4_leg_ic` | 500 | `reports/s` | 2319542.0 | 2444193.0 | 2541593.0 | 430.49 | 39127.0 | 481.0 |
| `full_analyze_multi_expiry_calendar` | 200 | `reports/s` | 12916573.0 | 14335583.0 | 16133488.0 | 77.10 | 242018.0 | 4614.0 |

---

## 3. Kernel Optimization Notes

1. **Single $O(K \log K)$ Unstable Sort on Compact `Copy` Kinks**:
   `evaluate_compact_with_scratch` projects each option leg onto a flat `KinkNode { strike, delta_slope }` (`Copy`) inside `scratch.kinks` and executes a single `sort_unstable_by` (`total_cmp`). Because `KinkNode` is a `Copy` primitive-field struct, Rust's unstable sort executes completely in-place with zero heap allocation.
2. **In-Place Kink Coalescing & Linear Prefix Sweep**:
   After sorting, a two-pointer in-place pass (`read_idx` / `write_idx`) coalesces coincident strikes within `KINK_EPS = 1e-9` and prunes zero-net-slope kinks within `SLOPE_EPS = 1e-12`, followed by a single $O(K)$ linear pass emitting `CurveVertex` nodes, exact breakevens (`solve_breakevens_into`), and extrema (`compute_extrema`).
3. **`PayoffScratch` Buffer Reuse (`0.0 B/iter`)**:
   `PayoffScratch` retains allocated `kinks`, `vertices`, and `breakevens` capacities across calls (`scratch.clear()` only resets vector lengths). Across all five sweep sizes — from a 2-leg straddle (`47.0 ns` p50) to a 1,000-leg institutional book (`17301.0 ns` p50) — `CountingAllocator` confirms `0` heap allocations and `0.0 B` allocated per iteration.
4. **Fast Scalar `evaluate_theoretical_pnl_at` (17x Speedup on `full_analyze_4_leg_ic`)**:
   Sampling $T+0$ / horizon curves (`sample_theoretical_curve`), front-expiry multi-leg analysis (`analyze_front_expiration`), and TIMS Portfolio Margin stress grids (`compute_portfolio_margin`) only require scalar theoretical P&L rather than the 21-evaluation central finite-difference loop in `leg_greeks` (used for American-exercise 1st/2nd/3rd-order Greeks at spot). Replacing full `evaluate_portfolio_at` curve-point sweeps with `evaluate_theoretical_pnl_at` (calling `option_theoretical_price` directly) eliminates 21x redundant Bjerksund-Stensland 2002 evaluations per curve point, delivering a 17x speedup on `full_analyze_4_leg_ic` (`p50_ns = 2319542.0` ns; `430.49` full institutional reports/sec).
