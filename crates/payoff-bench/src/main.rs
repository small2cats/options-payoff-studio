use payoff_core::geometry::ViewportRect;
use payoff_core::presets::StrategyPreset;
use payoff_core::sweep::{evaluate_compact_with_scratch, prepare_compact_legs};
use payoff_core::{
    EntitlementPolicy, PayoffScratch, StrategyPosition, analyze_strategy, analyze_venue_isolated,
    compose_preset, compute_geometry_isolated, compute_margin_isolated, demo_market_chain,
};
use serde::Serialize;
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

struct CountingAllocator;

static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

#[global_allocator]
static GLOBAL_ALLOC: CountingAllocator = CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[derive(Serialize)]
struct BenchResultRow {
    name: &'static str,
    iterations: usize,
    items_per_iter: usize,
    unit: &'static str,
    p50_ns: f64,
    p99_ns: f64,
    p999_ns: f64,
    mean_ns: f64,
    throughput_per_sec: f64,
    alloc_count_total: u64,
    alloc_bytes_total: u64,
    alloc_count_per_iter: f64,
    alloc_bytes_per_iter: f64,
}

#[derive(Serialize)]
struct BenchReport {
    engine: &'static str,
    version: &'static str,
    benchmarks: Vec<BenchResultRow>,
}

fn percentile(sorted: &[u64], pct: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * pct).round() as usize;
    sorted[idx.min(sorted.len() - 1)] as f64
}

fn run_bench<F>(
    name: &'static str,
    warmup: usize,
    iterations: usize,
    items_per_iter: usize,
    unit: &'static str,
    mut f: F,
) -> BenchResultRow
where
    F: FnMut(),
{
    for _ in 0..warmup {
        f();
    }

    let mut samples = Vec::with_capacity(iterations);
    let c0 = ALLOC_COUNT.load(Ordering::SeqCst);
    let b0 = ALLOC_BYTES.load(Ordering::SeqCst);

    for _ in 0..iterations {
        let t0 = Instant::now();
        f();
        let ns = t0.elapsed().as_nanos() as u64;
        samples.push(ns);
    }

    let c1 = ALLOC_COUNT.load(Ordering::SeqCst);
    let b1 = ALLOC_BYTES.load(Ordering::SeqCst);

    samples.sort_unstable();
    let sum_ns: u128 = samples.iter().map(|&v| v as u128).sum();
    let mean_ns = (sum_ns as f64) / (iterations as f64);
    let p50_ns = percentile(&samples, 0.50);
    let p99_ns = percentile(&samples, 0.99);
    let p999_ns = percentile(&samples, 0.999);
    let throughput_per_sec = if mean_ns > 0.0 {
        (items_per_iter as f64) * 1e9 / mean_ns
    } else {
        0.0
    };

    let alloc_count_total = c1.saturating_sub(c0);
    let alloc_bytes_total = b1.saturating_sub(b0);

    BenchResultRow {
        name,
        iterations,
        items_per_iter,
        unit,
        p50_ns,
        p99_ns,
        p999_ns,
        mean_ns,
        throughput_per_sec,
        alloc_count_total,
        alloc_bytes_total,
        alloc_count_per_iter: alloc_count_total as f64 / iterations as f64,
        alloc_bytes_per_iter: alloc_bytes_total as f64 / iterations as f64,
    }
}

fn build_n_leg_position(n: usize) -> StrategyPosition {
    let chain = demo_market_chain("SPY");
    let mut pos = compose_preset(&chain, StrategyPreset::IronCondor, None, 0).unwrap();
    while pos.option_legs.len() < n {
        let idx = pos.option_legs.len();
        let mut cloned = pos.option_legs[idx % 4].clone();
        cloned.strike += ((idx / 4) as f64) * 1.5;
        pos.option_legs.push(cloned);
    }
    pos.option_legs.truncate(n);
    pos
}

fn main() {
    let mut rows = Vec::new();
    let mut scratch = PayoffScratch::with_capacity(2048);
    let policy = EntitlementPolicy::floor_institutional();

    for (label, n, iters) in [
        ("sweep_zero_alloc_2_leg_straddle", 2usize, 20_000usize),
        ("sweep_zero_alloc_4_leg_iron_condor", 4, 20_000),
        ("sweep_zero_alloc_16_leg_cboe_cob", 16, 15_000),
        ("sweep_zero_alloc_100_leg_floor_strip", 100, 10_000),
        ("sweep_zero_alloc_1000_leg_book", 1000, 2_000),
    ] {
        let pos = build_n_leg_position(n);
        let mut compact = Vec::with_capacity(n);
        prepare_compact_legs(&pos, &mut compact);
        let row = run_bench(label, 500, iters, 1, "sweeps/s", || {
            let s = evaluate_compact_with_scratch(&compact, 0.0, pos.domain_mode, &mut scratch);
            let _ = black_box(s);
        });
        rows.push(row);
    }

    // Isolated module timings on 4-leg Iron Condor & 16-leg COB & Calendar
    let ic = build_n_leg_position(4);
    let p16 = build_n_leg_position(16);
    let p100 = build_n_leg_position(100);
    let chain = demo_market_chain("SPY");
    let cal = compose_preset(&chain, StrategyPreset::CalendarSpread, None, 0).unwrap();

    rows.push(run_bench("isolated_geometry_4_leg_ic", 100, 2_000, 1, "charts/s", || {
        let g = compute_geometry_isolated(&ic, ViewportRect::default());
        let _ = black_box(g);
    }));
    rows.push(run_bench("isolated_margin_16_leg_cob", 100, 2_000, 1, "evals/s", || {
        let m = compute_margin_isolated(&p16, &policy).unwrap();
        let _ = black_box(m);
    }));
    rows.push(run_bench("isolated_venue_100_leg_floor", 100, 2_000, 1, "checks/s", || {
        let v = analyze_venue_isolated(&p100, &policy).unwrap();
        let _ = black_box(v);
    }));
    rows.push(run_bench("full_analyze_4_leg_ic", 50, 500, 1, "reports/s", || {
        let r = analyze_strategy(&ic, None, ViewportRect::default(), &policy).unwrap();
        let _ = black_box(r);
    }));
    rows.push(run_bench("full_analyze_multi_expiry_calendar", 20, 200, 1, "reports/s", || {
        let r = analyze_strategy(&cal, None, ViewportRect::default(), &policy).unwrap();
        let _ = black_box(r);
    }));

    println!("{:<42} {:>10} {:>10} {:>14} {:>10}", "Benchmark", "p50 (ns)", "p99 (ns)", "Throughput", "Alloc B/it");
    println!("{}", "-".repeat(92));
    for r in &rows {
        println!(
            "{:<42} {:>10.1} {:>10.1} {:>14.0} {:>10.1}",
            r.name, r.p50_ns, r.p99_ns, r.throughput_per_sec, r.alloc_bytes_per_iter
        );
    }

    let report = BenchReport {
        engine: "options-payoff-studio",
        version: env!("CARGO_PKG_VERSION"),
        benchmarks: rows,
    };
    let out_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../BENCHMARK_RESULTS.json");
    let json = serde_json::to_string_pretty(&report).unwrap();
    fs::write(&out_path, format!("{json}\n")).unwrap();
    println!("Wrote {}", out_path.display());
}
