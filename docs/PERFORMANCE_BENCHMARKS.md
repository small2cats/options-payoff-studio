# Performance Benchmarks & Kernel Optimization Notes — Options Payoff Studio

**Author**: Umer Farooq Baig ([GitHub](https://github.com/small2cats) · [LinkedIn](https://www.linkedin.com/in/ufb))  
**Engine Version**: `1.1.2`

---

## 1. Benchmark Methodology

All native measurements are produced by `payoff-bench` (`crates/payoff-bench/src/main.rs`) and persisted verbatim alongside browser WASM results in [BENCHMARK_RESULTS.json](../BENCHMARK_RESULTS.json) (version `1.1.2`):

- **Host Profile**: 8-thread x86\_64 Linux (`11th Gen Intel(R) Core(TM) i7-1165G7 @ 2.80GHz`, `rustc 1.100.1`, Chrome `159.0.8154.112`).
- **Release Profile**: `--release` (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`).
- **Zero-Allocation Proof (`CountingAllocator`)**: `payoff-bench` installs a custom `#[global_allocator]` recording `ALLOC_COUNT` and `ALLOC_BYTES` across hot-path sweep loops.
- **Browser WASM Methodology**: 31 measured chunks per workload via `performance.now()` inside 1T headless Chrome `159.0.8154.112` **including** JS ↔ WASM JSON serialization/deserialization overhead.

---

## 2. Native Rust `payoff-bench` Results (`BENCHMARK_RESULTS.json`)

| Benchmark | Iterations | Unit | `p50_ns` | `mean_ns` | `p99_ns` | `throughput_per_sec` | `alloc_bytes_per_iter` |
| :--- | :---: | :--- | ---: | ---: | ---: | ---: | ---: |
| `sweep_zero_alloc_2_leg_straddle` | 20,000 | `sweeps/s` | **47.0** | **60.4** | 99.0 | 16,544,568 | **0.0** |
| `sweep_zero_alloc_4_leg_iron_condor` | 20,000 | `sweeps/s` | **60.0** | **61.6** | 73.0 | 16,223,245 | **0.0** |
| `sweep_zero_alloc_16_leg_cboe_cob` | 15,000 | `sweeps/s` | **197.0** | **196.3** | 220.0 | 5,094,311 | **0.0** |
| `sweep_zero_alloc_100_leg_floor_strip` | 10,000 | `sweeps/s` | **1,728.0** | **1,771.7** | 2,859.0 | 564,428 | **0.0** |
| `sweep_zero_alloc_1000_leg_book` | 2,000 | `sweeps/s` | **18,200.0** | **18,652.4** | 27,578.0 | 53,612 | **0.0** |
| `isolated_geometry_4_leg_ic` | 2,000 | `charts/s` | **642.0** | **648.8** | 711.0 | 1,541,418 | 2,712.0 |
| `isolated_margin_16_leg_cob` | 2,000 | `evals/s` | **818,897.0** | **822,086.3** | 891,059.0 | 1,216 | 11,599.0 |
| `isolated_venue_100_leg_floor` | 2,000 | `checks/s` | **1,261.0** | **1,268.4** | 1,371.0 | 788,417 | 5,378.0 |
| `full_analyze_4_leg_ic` | 500 | `reports/s` | **2,609,490.0** | **2,612,982.8** | 2,775,006.0 | 383 | 39,127.0 |
| `full_analyze_multi_expiry_calendar` | 200 | `reports/s` | **13,295,495.0** | **13,337,348.4** | 14,274,844.0 | 75 | 241,970.0 |

---

## 3. 1T Headless Chrome WASM Results (incl. JS ↔ WASM JSON)

| Benchmark | Chunks × Iters | Unit | `p50` | `mean` | `p99` | Throughput |
| :--- | :---: | :--- | ---: | ---: | ---: | ---: |
| `sweep_2_leg_straddle_json` | 31 × 1,000 | `sweeps/s` | **6.00 µs** | **6.25 µs** | 10.40 µs | 159,959 |
| `sweep_4_leg_iron_condor_json` | 31 × 800 | `sweeps/s` | **9.50 µs** | **9.20 µs** | 9.75 µs | 108,724 |
| `sweep_16_leg_cboe_cob_json` | 31 × 300 | `sweeps/s` | **25.00 µs** | **25.11 µs** | 27.67 µs | 39,829 |
| `sweep_100_leg_floor_strip_json` | 31 × 50 | `sweeps/s` | **128.00 µs** | **129.23 µs** | 140.00 µs | 7,738 |
| `full_analyze_4_leg_ic_json` | 31 × 4 | `reports/s` | **4.13 ms** | **4.13 ms** | 4.33 ms | 242 |

---

## 4. Kernel Optimization Notes

1. **Single $O(K \log K)$ Unstable Sort on Compact `Copy` Kinks**: `evaluate_compact_with_scratch` sorts flat `KinkNode` structs completely in-place with zero heap allocation.
2. **In-Place Kink Coalescing & Linear Prefix Sweep**: Two-pointer coalescing merges coincident strikes within `1e-9` and prunes flat kinks before emitting vertices, breakevens, and extrema.
3. **`PayoffScratch` Buffer Reuse (`0.0 B/iter`)**: Reuses retained `kinks`, `vertices`, and `breakevens` capacities from 2-leg straddles (**47.0 ns** p50) to 1,000-leg books (**18.20 µs** p50).
4. **Fast Scalar `evaluate_theoretical_pnl_at`**: Avoids 21× finite-difference Greek overhead during dense curve and TIMS stress sweeps.
