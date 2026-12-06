import initWasm, {
  analyze_strategy_json,
  check_venue_json,
  compose_preset_json,
  compute_geometry_json,
  compute_margin_json,
  compute_probability_json,
  evaluate_scenario_matrix_json,
  export_greeks_interop_json,
  get_demo_chain_json,
  import_greeks_interop_json,
  normalize_ratios_json,
  run_wasm_microbenchmark,
  sweep_expiration_json,
} from './wasm/payoff_wasm';
import type {
  ChartGeometry,
  EntitlementPolicy,
  MarginSummary,
  MarketChainSnapshot,
  MatrixAxisMode,
  RiskAnalytics,
  ScenarioMatrix,
  StrategyAnalysisReport,
  StrategyPosition,
  VenueRoutingReport,
  ViewportRect,
  WasmBenchRow,
} from './types';

let wasmReadyPromise: Promise<void> | null = null;

export function ensurePayoffWasm(): Promise<void> {
  if (!wasmReadyPromise) {
    wasmReadyPromise = initWasm().then(() => undefined);
  }
  return wasmReadyPromise;
}

export function loadDemoChain(symbol: string): MarketChainSnapshot {
  return JSON.parse(get_demo_chain_json(symbol)) as MarketChainSnapshot;
}

export function composePresetWasm(
  symbol: string,
  presetName: string,
  anchorStrike?: number,
  frontExpiryIdx = 0,
): StrategyPosition {
  return JSON.parse(
    compose_preset_json(symbol, presetName, anchorStrike, frontExpiryIdx),
  ) as StrategyPosition;
}

export function analyzeStrategyWasm(
  position: StrategyPosition,
  comparison: StrategyPosition | null,
  viewport: ViewportRect,
  policy: EntitlementPolicy,
): { report: StrategyAnalysisReport; elapsedMs: number } {
  const t0 = performance.now();
  const raw = analyze_strategy_json(
    JSON.stringify(position),
    comparison ? JSON.stringify(comparison) : undefined,
    JSON.stringify(viewport),
    JSON.stringify(policy),
  );
  const elapsedMs = performance.now() - t0;
  return { report: JSON.parse(raw) as StrategyAnalysisReport, elapsedMs };
}

export function sweepIsolatedWasm(position: StrategyPosition): unknown {
  return JSON.parse(sweep_expiration_json(JSON.stringify(position)));
}

export function computeGeometryIsolatedWasm(
  position: StrategyPosition,
  viewport: ViewportRect,
): ChartGeometry {
  return JSON.parse(
    compute_geometry_json(JSON.stringify(position), JSON.stringify(viewport)),
  ) as ChartGeometry;
}

export function computeMarginIsolatedWasm(
  position: StrategyPosition,
  policy: EntitlementPolicy,
): MarginSummary {
  return JSON.parse(
    compute_margin_json(JSON.stringify(position), JSON.stringify(policy)),
  ) as MarginSummary;
}

export function checkVenueIsolatedWasm(
  position: StrategyPosition,
  policy: EntitlementPolicy,
): VenueRoutingReport {
  return JSON.parse(
    check_venue_json(JSON.stringify(position), JSON.stringify(policy)),
  ) as VenueRoutingReport;
}

export function computeProbabilityIsolatedWasm(
  position: StrategyPosition,
  policy: EntitlementPolicy,
): RiskAnalytics {
  return JSON.parse(
    compute_probability_json(JSON.stringify(position), JSON.stringify(policy)),
  ) as RiskAnalytics;
}

export function normalizeRatiosWasm(position: StrategyPosition): StrategyPosition {
  return JSON.parse(normalize_ratios_json(JSON.stringify(position))) as StrategyPosition;
}

export function evaluateScenarioMatrixWasm(
  position: StrategyPosition,
  axisMode: MatrixAxisMode,
  spotLevels: number[],
  columnValues: number[],
  marginRef: number,
): ScenarioMatrix {
  return JSON.parse(
    evaluate_scenario_matrix_json(
      JSON.stringify({ position, axisMode, spotLevels, columnValues, marginRef }),
    ),
  ) as ScenarioMatrix;
}

export function importGreeksInteropWasm(interopJson: string): StrategyPosition {
  return JSON.parse(import_greeks_interop_json(interopJson)) as StrategyPosition;
}

export function exportGreeksInteropWasm(
  position: StrategyPosition,
  timestampUtc = new Date().toISOString(),
): string {
  return export_greeks_interop_json(JSON.stringify(position), timestampUtc);
}

export function runWasmMicrobenchmark(iterations = 400): WasmBenchRow[] {
  return JSON.parse(run_wasm_microbenchmark(iterations)) as WasmBenchRow[];
}
