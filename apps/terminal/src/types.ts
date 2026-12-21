export type OptionRight = 'Call' | 'Put';
export type Side = 'Long' | 'Short';
export type ExerciseStyle = 'European' | 'American';
export type UnderlyingKind = 'Equity' | 'Future';
export type PriceDomainMode = 'nonNegativeSpot' | 'unboundedSigned';
export type UnderlyingClass = 'equityOrEtf' | 'broadIndex' | 'futures';
export type MarginMode = 'strategyBasedRegT' | 'portfolioMarginTims';
export type DayCountConvention = 'act365' | 'act252' | 'intradayMarketMinutes';
export type SeatTier = 'dma_basic' | 'electronic_cob' | 'floor_institutional' | 'custom';
export type MatrixAxisMode = 'horizonDays' | 'volShift';

export type ViewId = 'studio' | 'matrix' | 'venue' | 'embed' | 'interop';
export type WidgetId = 'payoff-chart' | 'blotter' | 'margin' | 'venue' | 'matrix';

export type FillPolicy =
  | { mode: 'naturalBidAsk' }
  | { mode: 'mid' }
  | { mode: 'spreadFraction'; fraction: number }
  | { mode: 'customEntry' };

export type FeeModel = 'none' | 'perContract' | 'perOrder' | 'perContractAndOrder';

export interface FeeSchedule {
  model: FeeModel;
  perOptionContract: number;
  perShareOrFuture: number;
  perOrderFee: number;
  orderCount: number;
}

export interface RatePoint {
  tenorYears: number;
  rate: number;
}

export interface DiscreteDividend {
  timeYears: number;
  amount: number;
}

export interface OptionLegSpec {
  contractId: string;
  right: OptionRight;
  side: Side;
  exerciseStyle: ExerciseStyle;
  strike: number;
  expirationIso: string;
  timeToExpiryYears: number;
  ratio: number;
  multiplier: number;
  cashInLieu: number;
  bid: number;
  ask: number;
  entryPrice: number;
  impliedVolatility: number | null;
}

export interface UnderlyingLegSpec {
  symbol: string;
  kind: UnderlyingKind;
  side: Side;
  units: number;
  multiplier: number;
  entryPrice: number;
  bid?: number | null;
  ask?: number | null;
}

export interface StrategyPosition {
  symbol: string;
  spot: number;
  packageQuantity: number;
  optionLegs: OptionLegSpec[];
  underlyingLegs: UnderlyingLegSpec[];
  fillPolicy: FillPolicy;
  fees: FeeSchedule;
  domainMode: PriceDomainMode;
  underlyingClass: UnderlyingClass;
  marginMode: MarginMode;
  dayCount: DayCountConvention;
  rateCurve: RatePoint[];
  dividendYield: number;
  discreteDividends: DiscreteDividend[];
  historicalVolatility: number;
  horizonDays: number;
  volShift: number;
  rateShift: number;
  xMinOverride?: number | null;
  xMaxOverride?: number | null;
}

export interface EntitlementPolicy {
  schemaVersion: '1.0';
  seatId?: string | null;
  tier: SeatTier;
  maxLegs: number;
  payoffMask: number;
  greeksMask: number;
  payoffCapabilities: string[];
  greeksCapabilities: string[];
}

export interface CurveVertex {
  spot: number;
  pnl: number;
  slopeRight: number;
}

export type BreakevenEvent =
  | { kind: 'point'; spot: number }
  | { kind: 'range'; start: number; end: number };

export type Extremum =
  | { kind: 'unlimited' }
  | { kind: 'bounded'; pnl: number; spot: number; atZeroBoundary: boolean };

export interface PayoffExtrema {
  maxProfit: Extremum;
  maxLoss: Extremum;
}

export interface TheoreticalPoint {
  spot: number;
  pnl: number;
  delta: number;
  gamma: number;
  theta: number;
  vega: number;
}

export interface FrontExpiryAnalysis {
  frontExpiryYears: number;
  curve: TheoreticalPoint[];
  breakevens: number[];
  extrema: PayoffExtrema;
}

export interface GreeksSnapshot {
  theoreticalValue: number;
  delta: number;
  gamma: number;
  vega: number;
  theta: number;
  rho: number;
  vanna: number;
  volga: number;
  charm: number;
  speed: number;
  zomma: number;
  color: number;
}

export interface RiskAlert {
  kind:
    | 'strikePinRisk'
    | 'exDividendCallAssignment'
    | 'deepItmPutAssignment'
    | 'unboundedTailExposure'
    | 'corporateActionAdjusted';
  severity: 'info' | 'warning' | 'critical';
  contractId: string;
  title: string;
  detail: string;
}

export interface RiskAnalytics {
  probabilityOfProfit: number;
  probabilityOfMaxProfit: number;
  probabilityOfMaxLoss: number;
  expectedValue: number;
  var95: number;
  var99: number;
  cvar95: number;
  cvar99: number;
  effectiveVolatility: number;
  horizonYears: number;
  alerts: RiskAlert[];
}

export interface MarginShockPoint {
  shockPct: number;
  spot: number;
  stressPnl: number;
}

export interface MarginSummary {
  activeMode: MarginMode;
  regTMargin: number;
  portfolioMargin: number;
  activeMargin: number;
  buyingPowerEffect: number;
  capitalAtRisk: number;
  returnOnMarginPct: number | null;
  pmSavingsPct: number;
  regTClassification: string;
  timsShockProfile: MarginShockPoint[];
}

export interface VenueEligibility {
  venueCode: string;
  venueName: string;
  channel: string;
  maxLegs: number;
  maxEquityLegs: number;
  status: 'eligibleElectronic' | 'floorExecutionRequired' | 'ineligibleExceedsLimit' | 'assetClassMismatch';
  note: string;
}

export interface BoxFinancingMetrics {
  isBorrowingShortBox: boolean;
  lowerStrike: number;
  upperStrike: number;
  parNotional: number;
  netUpfrontCash: number;
  tenorYears: number;
  impliedRateCont: number;
  benchmarkRate: number;
  spreadBps: number;
}

export interface VenueRoutingReport {
  optionLegCount: number;
  underlyingLegCount: number;
  totalLegCount: number;
  gcdFactor: number;
  canonicalRatioSignature: string;
  nonConformingLegacyRatio: boolean;
  legacyRatioNote: string;
  recommendedRoute: string;
  recognizedStrategy: string;
  boxFinancing: BoxFinancingMetrics | null;
  venues: VenueEligibility[];
}

export interface Point2D {
  x: number;
  y: number;
}

export interface AxisTick {
  value: number;
  screenCoord: number;
}

export interface ViewportRect {
  width: number;
  height: number;
  padLeft: number;
  padRight: number;
  padTop: number;
  padBottom: number;
}

export interface ChartGeometry {
  viewport: ViewportRect;
  axes: {
    xMin: number;
    xMax: number;
    yMin: number;
    yMax: number;
    xTicks: AxisTick[];
    yTicks: AxisTick[];
  };
  zeroLineY: number;
  spotLineX: number | null;
  expirationPolyline: Point2D[];
  profitPolygons: Point2D[][];
  lossPolygons: Point2D[][];
  t0Polyline: Point2D[];
  horizonPolyline: Point2D[];
  comparisonPolyline: Point2D[];
  breakevenMarkers: Point2D[];
}

export interface ComparisonSummary {
  comparisonStrategyName: string;
  netCashFlow: number;
  extrema: PayoffExtrema;
  breakevens: BreakevenEvent[];
  activeMargin: number;
  probabilityOfProfit: number | null;
  deltaNetCashFlow: number;
  deltaMargin: number;
  deltaPop: number | null;
  deltaPortfolioDelta: number;
  deltaPortfolioTheta: number;
  deltaPortfolioVega: number;
}

export interface StrategyAnalysisReport {
  symbol: string;
  spot: number;
  entitlementTier: SeatTier;
  omittedByPolicy: string[];
  netCashFlow: number;
  totalFees: number;
  spotPnlExpiration: number;
  spotPnlNow: number | null;
  isMultiExpiry: boolean;
  distinctExpirations: number;
  leftSlope: number;
  rightSlope: number;
  vertices: CurveVertex[];
  breakevens: BreakevenEvent[];
  extrema: PayoffExtrema | null;
  frontExpiryAnalysis: FrontExpiryAnalysis | null;
  t0Curve: TheoreticalPoint[] | null;
  horizonCurve: TheoreticalPoint[] | null;
  portfolioGreeks: GreeksSnapshot | null;
  greeksHigherOrderIncluded: boolean;
  riskAnalytics: RiskAnalytics | null;
  margin: MarginSummary | null;
  venueReport: VenueRoutingReport | null;
  comparison: ComparisonSummary | null;
  chartGeometry: ChartGeometry | null;
}

export interface ChainRow {
  strike: number;
  callBid: number;
  callAsk: number;
  callIv: number;
  putBid: number;
  putAsk: number;
  putIv: number;
}

export interface ChainExpirySlice {
  label: string;
  expirationIso: string;
  timeToExpiryYears: number;
  rows: ChainRow[];
}

export interface MarketChainSnapshot {
  symbol: string;
  spot: number;
  multiplier: number;
  exerciseStyle: ExerciseStyle;
  underlyingClass: UnderlyingClass;
  domainMode: PriceDomainMode;
  isFutureUnderlying: boolean;
  dividendYield: number;
  rateCurve: RatePoint[];
  discreteDividends: DiscreteDividend[];
  historicalVolatility: number;
  expiries: ChainExpirySlice[];
}

export interface ScenarioMatrix {
  axisMode: MatrixAxisMode;
  spotLevels: number[];
  columnValues: number[];
  cells: {
    rowIdx: number;
    colIdx: number;
    spot: number;
    shockValue: number;
    pnl: number;
    returnOnMarginPct: number;
    delta: number;
    gamma: number;
    vega: number;
    theta: number;
  }[];
}

export interface WasmBenchRow {
  legs: number;
  iterations: number;
  totalMs: number;
  nsPerSweep: number;
  p50Ns?: number;
  meanNs?: number;
}
