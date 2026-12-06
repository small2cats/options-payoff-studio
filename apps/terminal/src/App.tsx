import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  ArrowRightLeft,
  BarChart3,
  Check,
  Compass,
  GitCompare,
  Layers,
  Lock,
  Radio,
  Send,
  Shield,
  Sliders,
} from 'lucide-react';
import { defaultViewportFor, PayoffChartCanvas } from './components/PayoffCanvas';
import {
  FeeScheduleControl,
  InteropBridgeView,
  MarginAndAlertsWidget,
  MetricMini,
  OmsEmbedDemoView,
  PayoffBlotterWidget,
  ScenarioMatrixWidget,
  TIER_OPTIONS,
  VenueRoutingWidget,
  formatBreakevenSpot,
  formatExtremum,
  formatMoney,
} from './components/WidgetViews';
import { PAYOFF_CAP, hasCap, presetPolicy } from './entitlements';
import type {
  EntitlementPolicy,
  FeeModel,
  FeeSchedule,
  FillPolicy,
  MarketChainSnapshot,
  SeatTier,
  StrategyAnalysisReport,
  StrategyPosition,
  ViewId,
  ViewportRect,
  WidgetId,
} from './types';
import {
  analyzeStrategyWasm,
  composePresetWasm,
  ensurePayoffWasm,
  exportGreeksInteropWasm,
  importGreeksInteropWasm,
  loadDemoChain,
} from './wasmClient';

const MARKETS = [
  { id: 'SPY', label: 'SPY (ETF · American)' },
  { id: 'SPX', label: 'SPX (Broad Index · European)' },
  { id: 'NVDA', label: 'NVDA (High-Beta · Ex-Div)' },
  { id: 'QQQ', label: 'QQQ (Nasdaq ETF)' },
  { id: 'ES_FUT', label: 'ES_FUT (CME E-Mini · 50x)' },
  { id: 'CL_FUT', label: 'CL_FUT (Crude · Signed Domain)' },
];

const PRESET_LIST = [
  { id: 'IronCondor', label: 'Iron Condor (4L)' },
  { id: 'IronButterfly', label: 'Iron Butterfly (4L)' },
  { id: 'BullCallSpread', label: 'Bull Call Debit Vertical (2L)' },
  { id: 'BullPutCreditSpread', label: 'Bull Put Credit Vertical (2L)' },
  { id: 'BearPutSpread', label: 'Bear Put Vertical (2L)' },
  { id: 'BearCallCreditSpread', label: 'Bear Call Vertical (2L)' },
  { id: 'Straddle', label: 'Long Straddle (2L)' },
  { id: 'Strangle', label: 'Long Strangle (2L)' },
  { id: 'CallButterfly', label: 'Call Butterfly (3L)' },
  { id: 'BrokenWingButterfly', label: 'Broken-Wing Butterfly (3L)' },
  { id: 'Condor', label: 'Call Condor (4L)' },
  { id: 'JadeLizard', label: 'Jade Lizard (3L)' },
  { id: 'Seagull', label: 'Seagull (3L)' },
  { id: 'CallRatioBackspread', label: 'Call Ratio Backspread (1:2)' },
  { id: 'PutRatioBackspread', label: 'Put Ratio Backspread (1:2)' },
  { id: 'CoveredCall', label: 'Covered Call (Eq+Opt)' },
  { id: 'MarriedPut', label: 'Protective / Married Put' },
  { id: 'Collar', label: 'Equity Collar (3L)' },
  { id: 'BoxSpread', label: 'Box Spread (Financing bps)' },
  { id: 'CalendarSpread', label: 'Calendar Spread (Multi-Exp)' },
  { id: 'DiagonalSpread', label: 'Diagonal Spread (Multi-Exp)' },
  { id: 'DoubleDiagonal', label: 'Double Diagonal (Multi-Exp)' },
  { id: 'JellyRoll', label: 'Jelly Roll (Multi-Exp)' },
  { id: 'Cboe16LegCobStrip', label: 'Cboe 16-Leg COB Strip (Max Elec)' },
  { id: 'Floor99LegVolStrip', label: 'Cboe/BOX 100-Leg Floor Strip (99+1)' },
];

const QUICK_PRESETS = [
  { id: 'IronCondor', short: 'Iron Condor' },
  { id: 'CalendarSpread', short: 'Calendar' },
  { id: 'BoxSpread', short: 'Box' },
  { id: 'Cboe16LegCobStrip', short: '16L COB' },
  { id: 'Floor99LegVolStrip', short: '100L Floor' },
];

function defaultFeeSchedule(): FeeSchedule {
  return {
    model: 'none',
    perOptionContract: 0.65,
    perShareOrFuture: 0.005,
    perOrderFee: 1.0,
    orderCount: 1,
  };
}

function normalizeFeeSchedule(
  raw: (Partial<FeeSchedule> & { flatTicketFee?: number }) | null | undefined,
  fallback: FeeSchedule = defaultFeeSchedule(),
): FeeSchedule {
  if (!raw) return fallback;
  const validModels: FeeModel[] = ['none', 'perContract', 'perOrder', 'perContractAndOrder'];
  const model = raw.model && validModels.includes(raw.model) ? raw.model : fallback.model;
  const num = (v: unknown, def: number) =>
    typeof v === 'number' && Number.isFinite(v) ? Math.max(0, v) : def;
  return {
    model,
    perOptionContract: num(raw.perOptionContract, fallback.perOptionContract),
    perShareOrFuture: num(raw.perShareOrFuture, fallback.perShareOrFuture),
    perOrderFee: num(raw.perOrderFee ?? raw.flatTicketFee, fallback.perOrderFee),
    orderCount:
      typeof raw.orderCount === 'number' && Number.isFinite(raw.orderCount)
        ? Math.max(0, Math.round(raw.orderCount))
        : fallback.orderCount,
  };
}

function parseQueryParams(): {
  view: ViewId;
  widget: WidgetId | null;
  embed: boolean;
  tier: SeatTier;
  symbol: string;
  preset: string;
  fees: FeeSchedule;
} {
  const qs = new URLSearchParams(window.location.search);
  const hash = window.location.hash.replace(/^#\/?/, '');
  const vRaw = (qs.get('view') || hash || 'studio') as ViewId;
  const validViews: ViewId[] = ['studio', 'matrix', 'venue', 'embed', 'interop'];
  const wRaw = qs.get('widget') as WidgetId | null;
  const validWidgets: WidgetId[] = ['payoff-chart', 'blotter', 'margin', 'venue', 'matrix'];
  const tRaw = (qs.get('tier') || 'floor_institutional') as SeatTier;
  const validTiers: SeatTier[] = ['dma_basic', 'electronic_cob', 'floor_institutional'];
  const fmRaw = qs.get('feeModel') as FeeModel | null;
  const validFeeModels: FeeModel[] = ['none', 'perContract', 'perOrder', 'perContractAndOrder'];
  const numParam = (key: string, def: number) => {
    const raw = qs.get(key);
    if (raw === null) return def;
    const n = Number(raw);
    return Number.isFinite(n) ? Math.max(0, n) : def;
  };
  const baseFees = defaultFeeSchedule();
  const fees: FeeSchedule = {
    model: fmRaw && validFeeModels.includes(fmRaw) ? fmRaw : baseFees.model,
    perOptionContract: numParam('feePerContract', baseFees.perOptionContract),
    perShareOrFuture: numParam('feePerUnit', baseFees.perShareOrFuture),
    perOrderFee: numParam('feePerOrder', baseFees.perOrderFee),
    orderCount: Math.round(numParam('orders', baseFees.orderCount)),
  };
  return {
    view: validViews.includes(vRaw) ? vRaw : 'studio',
    widget: wRaw && validWidgets.includes(wRaw) ? wRaw : null,
    embed: qs.get('embed') === '1' || qs.get('mode') === 'embed' || Boolean(wRaw),
    tier: validTiers.includes(tRaw) ? tRaw : 'floor_institutional',
    symbol: qs.get('symbol') || 'SPY',
    preset: qs.get('preset') || 'IronCondor',
    fees,
  };
}

export function App() {
  const initial = useMemo(parseQueryParams, []);
  const [wasmReady, setWasmReady] = useState(false);
  const [view, setView] = useState<ViewId>(initial.view);
  const [symbol, setSymbol] = useState(initial.symbol);
  const [presetName, setPresetName] = useState(initial.preset);
  const [chain, setChain] = useState<MarketChainSnapshot | null>(null);
  const [position, setPosition] = useState<StrategyPosition | null>(null);
  const [comparisonPos, setComparisonPos] = useState<StrategyPosition | null>(null);
  const [policy, setPolicy] = useState<EntitlementPolicy>(() => presetPolicy(initial.tier));
  const [viewport, setViewport] = useState<ViewportRect>(() => defaultViewportFor(780, 380, initial.embed));

  const [showT0, setShowT0] = useState(true);
  const [showHorizon, setShowHorizon] = useState(true);
  const [showDensity, setShowDensity] = useState(true);
  const [showComparison, setShowComparison] = useState(true);
  const [feeSchedule, setFeeSchedule] = useState<FeeSchedule>(() => initial.fees);
  const [lastChannelMsg, setLastChannelMsg] = useState<string | null>(null);
  const [broadcastFlash, setBroadcastFlash] = useState(false);
  const [policyWarning, setPolicyWarning] = useState<string | null>(null);

  const channelRef = useRef<BroadcastChannel | null>(null);
  const feeScheduleRef = useRef<FeeSchedule>(feeSchedule);
  feeScheduleRef.current = feeSchedule;

  useEffect(() => {
    ensurePayoffWasm().then(() => {
      setChain(loadDemoChain(initial.symbol));
      const initialPos = composePresetWasm(initial.symbol, initial.preset, undefined, 0);
      setPosition({ ...initialPos, fees: initial.fees });
      setWasmReady(true);
    });
  }, [initial.symbol, initial.preset, initial.fees]);

  // Listen for Tandem BroadcastChannel + OMS Window postMessage events
  useEffect(() => {
    if (!wasmReady) return;
    const ch = typeof BroadcastChannel !== 'undefined' ? new BroadcastChannel('small2cats.trading.v1') : null;
    channelRef.current = ch;

    const handleIncomingMessage = (data: unknown) => {
      if (!data || typeof data !== 'object') return;
      const msg = data as { type?: string; payload?: unknown; position?: StrategyPosition; policy?: EntitlementPolicy };
      if (msg.type === 'greeks-to-payoff' && msg.payload) {
        try {
          const next = importGreeksInteropWasm(JSON.stringify(msg.payload));
          setPosition({ ...next, fees: feeScheduleRef.current });
          setSymbol(next.symbol);
          setLastChannelMsg(`Received ${next.optionLegs.length} legs (${next.symbol}) from Options Greeks Engine`);
        } catch (err) {
          setLastChannelMsg(`Interop import rejected: ${String(err)}`);
        }
      } else if (msg.type === 'oms:set-position' && msg.position) {
        const normalizedFees = normalizeFeeSchedule(
          msg.position.fees as Partial<FeeSchedule> & { flatTicketFee?: number },
          feeScheduleRef.current,
        );
        setFeeSchedule(normalizedFees);
        setPosition({ ...msg.position, fees: normalizedFees });
        setSymbol(msg.position.symbol || 'CUSTOM');
      } else if (msg.type === 'oms:set-entitlements' && msg.policy) {
        setPolicy(msg.policy);
      }
    };

    if (ch) {
      ch.onmessage = (ev) => handleIncomingMessage(ev.data);
    }
    const onWinMsg = (ev: MessageEvent) => handleIncomingMessage(ev.data);
    window.addEventListener('message', onWinMsg);
    return () => {
      ch?.close();
      window.removeEventListener('message', onWinMsg);
    };
  }, [wasmReady]);

  const updatePolicy = useCallback((next: EntitlementPolicy) => {
    setPolicy(next);
    setPolicyWarning(null);
    channelRef.current?.postMessage({ type: 'oms:set-entitlements', policy: next });
  }, []);

  const selectMarket = useCallback(
    (sym: string) => {
      if (sym === 'CL_FUT' && !hasCap(policy, PAYOFF_CAP.NEGATIVE_SPOT_DOMAIN)) {
        setPolicyWarning('CL_FUT signed futures domain requires negative_spot_domain entitlement (Floor / Vol Desk tier).');
        return;
      }
      setPolicyWarning(null);
      setSymbol(sym);
      const nextChain = loadDemoChain(sym);
      setChain(nextChain);
      try {
        const nextPos = composePresetWasm(sym, presetName, undefined, 0);
        setPosition({ ...nextPos, fees: feeSchedule });
        setComparisonPos(null);
      } catch {
        const fallbackPos = composePresetWasm(sym, 'IronCondor', undefined, 0);
        setPosition({ ...fallbackPos, fees: feeSchedule });
        setPresetName('IronCondor');
      }
    },
    [policy, presetName, feeSchedule],
  );

  const selectPreset = useCallback(
    (pName: string) => {
      setPolicyWarning(null);
      const nextPos = composePresetWasm(symbol, pName, undefined, 0);
      const totalLegs = nextPos.optionLegs.length + nextPos.underlyingLegs.length;
      if (totalLegs > policy.maxLegs) {
        setPolicyWarning(
          `Preset ${pName} (${totalLegs} legs) exceeds active seat cap (${policy.maxLegs} legs on ${policy.tier}).`,
        );
        return;
      }
      if (totalLegs > 16 && !hasCap(policy, PAYOFF_CAP.FLOOR_PAR_QOO)) {
        setPolicyWarning(`Preset ${pName} (${totalLegs} legs) requires floor_par_qoo entitlement.`);
        return;
      }
      if (
        (pName === 'CalendarSpread' || pName === 'DiagonalSpread' || pName === 'DoubleDiagonal' || pName === 'JellyRoll') &&
        !hasCap(policy, PAYOFF_CAP.MULTI_EXPIRY)
      ) {
        setPolicyWarning(`Preset ${pName} requires multi_expiry entitlement.`);
        return;
      }
      setPresetName(pName);
      setPosition({
        ...nextPos,
        fees: feeSchedule,
      });
    },
    [symbol, policy, feeSchedule],
  );

  const updateFeeSchedule = useCallback((nextFees: FeeSchedule) => {
    setFeeSchedule(nextFees);
    setPosition((prev) => (prev ? { ...prev, fees: nextFees } : prev));
  }, []);

  const updatePosition = useCallback((next: StrategyPosition) => {
    setFeeSchedule(next.fees);
    setPosition(next);
  }, []);

  const { report, evalMs, evalError } = useMemo<{
    report: StrategyAnalysisReport | null;
    evalMs: number;
    evalError: string | null;
  }>(() => {
    if (!wasmReady || !position) return { report: null, evalMs: 0, evalError: null };
    try {
      const res = analyzeStrategyWasm(
        position,
        hasCap(policy, PAYOFF_CAP.WHAT_IF_OVERLAY) ? comparisonPos : null,
        viewport,
        policy,
      );
      return { report: res.report, evalMs: res.elapsedMs, evalError: null };
    } catch (err) {
      return { report: null, evalMs: 0, evalError: String(err) };
    }
  }, [wasmReady, position, comparisonPos, viewport, policy]);

  const broadcastToGreeksEngine = useCallback(() => {
    if (!position || position.optionLegs.length === 0) return;
    try {
      const payload = JSON.parse(exportGreeksInteropWasm(position));
      channelRef.current?.postMessage({ type: 'payoff-to-greeks', payload });
      setLastChannelMsg(`Broadcasted ${position.optionLegs.length} legs (${position.symbol}) to Options Greeks Engine`);
      setBroadcastFlash(true);
      setTimeout(() => setBroadcastFlash(false), 1500);
    } catch (err) {
      setLastChannelMsg(`Broadcast error: ${String(err)}`);
    }
  }, [position]);

  const switchView = (v: ViewId) => {
    setView(v);
    const url = new URL(window.location.href);
    url.searchParams.set('view', v);
    window.history.replaceState({}, '', url);
  };

  if (!wasmReady || !position || !chain) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-[#070A12] text-sm text-slate-400">
        Initializing Rust WebAssembly Payoff &amp; Margin Kernel...
      </div>
    );
  }

  // Isolated Single-Widget Chromeless Embed Mode (?widget=<id>&embed=1)
  if (initial.embed) {
    const widget = initial.widget ?? 'payoff-chart';
    return (
      <div className="h-screen w-screen overflow-auto bg-[#070A12] p-2 text-slate-100">
        {widget === 'payoff-chart' && (
          <div className="flex h-full flex-col rounded-lg border border-[#1C263B] bg-[#0A0F1C] p-2">
            <div className="mb-1 flex items-center justify-between px-1 text-[11px]">
              <span className="mono font-semibold text-cyan-300">
                {position.symbol} · {report?.venueReport?.recognizedStrategy ?? 'Dynamic Payoff'} (
                {position.optionLegs.length + position.underlyingLegs.length}L)
              </span>
              <span className="mono text-slate-300">
                Net {formatMoney(report?.netCashFlow)} · MaxP {formatExtremum(report?.extrema?.maxProfit)} · MaxL{' '}
                {formatExtremum(report?.extrema?.maxLoss)}
              </span>
            </div>
            <div className="min-h-0 flex-1">
              <PayoffChartCanvas
                report={report}
                position={position}
                showT0={true}
                showHorizon={false}
                showDensity={false}
                showComparison={false}
                compactEmbed={true}
                onViewportChange={setViewport}
              />
            </div>
          </div>
        )}
        {widget === 'blotter' && (
          <PayoffBlotterWidget
            position={position}
            policy={policy}
            venueReport={report?.venueReport ?? null}
            totalFees={report?.totalFees ?? 0}
            showFeeSchedule={true}
            onChangePosition={updatePosition}
          />
        )}
        {widget === 'margin' && (
          <MarginAndAlertsWidget
            margin={report?.margin ?? null}
            alerts={report?.riskAnalytics?.alerts ?? []}
            policy={policy}
            onToggleMarginMode={() =>
              setPosition((p) =>
                p
                  ? {
                      ...p,
                      marginMode:
                        p.marginMode === 'portfolioMarginTims'
                          ? 'strategyBasedRegT'
                          : 'portfolioMarginTims',
                    }
                  : p,
              )
            }
          />
        )}
        {widget === 'venue' && (
          <VenueRoutingWidget venueReport={report?.venueReport ?? null} policy={policy} />
        )}
        {widget === 'matrix' && (
          <ScenarioMatrixWidget
            position={position}
            marginRef={report?.margin?.activeMargin ?? 1000}
            policy={policy}
          />
        )}
      </div>
    );
  }

  const navTabs: { id: ViewId; label: string; icon: React.ReactNode }[] = [
    { id: 'studio', label: 'Strategy Desk', icon: <Activity className="h-3.5 w-3.5" /> },
    { id: 'matrix', label: 'Scenario Matrix', icon: <BarChart3 className="h-3.5 w-3.5" /> },
    { id: 'venue', label: 'Venue & Margin', icon: <Compass className="h-3.5 w-3.5" /> },
    { id: 'embed', label: 'OMS Embed & RBAC', icon: <Layers className="h-3.5 w-3.5" /> },
    { id: 'interop', label: 'Tandem & Bench', icon: <Radio className="h-3.5 w-3.5" /> },
  ];

  const greekList = report?.portfolioGreeks
    ? [
        { k: 'Delta', v: report.portfolioGreeks.delta, hi: false },
        { k: 'Gamma', v: report.portfolioGreeks.gamma, hi: false },
        { k: 'Theta', v: report.portfolioGreeks.theta, hi: false },
        { k: 'Vega', v: report.portfolioGreeks.vega, hi: false },
        { k: 'Rho', v: report.portfolioGreeks.rho, hi: false },
        { k: 'Vanna', v: report.portfolioGreeks.vanna, hi: true },
        { k: 'Volga', v: report.portfolioGreeks.volga, hi: true },
        { k: 'Charm', v: report.portfolioGreeks.charm, hi: true },
        { k: 'Speed', v: report.portfolioGreeks.speed, hi: true },
        { k: 'Zomma', v: report.portfolioGreeks.zomma, hi: true },
        { k: 'Color', v: report.portfolioGreeks.color, hi: true },
      ]
    : [];

  return (
    <div className="min-h-screen bg-[#070A12] text-[#E2E8F0]">
      {/* Sticky Telemetry & Entitlement Top Bar */}
      <header className="sticky top-0 z-30 border-b border-[#1C263B] bg-[#0A0F1C]/95 backdrop-blur">
        <div className="mx-auto flex max-w-[1600px] flex-wrap items-center justify-between gap-2 px-4 py-2.5">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-cyan-500/40 bg-cyan-500/15 text-cyan-300">
              <Activity className="h-4 w-4" />
            </div>
            <div>
              <div className="flex items-center gap-2 text-sm font-bold tracking-tight text-slate-100">
                Options Payoff Studio
                <span className="mono rounded border border-cyan-500/30 bg-cyan-500/10 px-1.5 py-0.5 text-[10px] font-normal text-cyan-300">
                  v1.1.0
                </span>
              </div>
              <div className="text-[11px] text-slate-400">
                O(K log K) Sweep-Line &middot; Multi-Expiry &middot; Cboe/BOX/CME Routing
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 text-xs">
            <select
              aria-label="Market Symbol"
              value={symbol}
              onChange={(e) => selectMarket(e.target.value)}
              className="rounded border border-[#24324D] bg-[#0E1422] px-2.5 py-1.5 text-slate-200"
            >
              {MARKETS.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.label}
                </option>
              ))}
            </select>

            <select
              aria-label="Strategy Preset"
              value={presetName}
              onChange={(e) => selectPreset(e.target.value)}
              className="rounded border border-[#24324D] bg-[#0E1422] px-2.5 py-1.5 text-cyan-300"
            >
              {PRESET_LIST.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label}
                </option>
              ))}
            </select>

            <div className="flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1">
              <span className="text-slate-400">Qty</span>
              <input
                type="number"
                min={1}
                max={500}
                value={position.packageQuantity}
                onChange={(e) =>
                  setPosition({
                    ...position,
                    packageQuantity: Math.max(1, Number(e.target.value)),
                  })
                }
                className="mono w-10 bg-transparent text-center text-cyan-300 outline-none"
              />
            </div>

            <select
              aria-label="Fill Policy"
              value={position.fillPolicy.mode}
              onChange={(e) => {
                const mode = e.target.value;
                const fillPolicy: FillPolicy =
                  mode === 'mid'
                    ? { mode: 'mid' }
                    : mode === 'spreadFraction'
                      ? { mode: 'spreadFraction', fraction: 0.25 }
                      : mode === 'customEntry'
                        ? { mode: 'customEntry' }
                        : { mode: 'naturalBidAsk' };
                setPosition({ ...position, fillPolicy });
              }}
              className="rounded border border-[#24324D] bg-[#0E1422] px-2 py-1.5 text-slate-200"
            >
              <option value="naturalBidAsk">Fill: Natural Bid/Ask</option>
              <option value="mid">Fill: Midpoint</option>
              <option value="spreadFraction">Fill: 25% Spread Imp.</option>
              <option value="customEntry">Fill: Custom</option>
            </select>

            <div className="flex items-center gap-1 rounded border border-amber-500/35 bg-amber-500/10 px-2 py-1">
              <Shield className="h-3.5 w-3.5 text-amber-400" />
              <select
                aria-label="OMS Seat Entitlement Tier"
                value={policy.tier}
                onChange={(e) => updatePolicy(presetPolicy(e.target.value as SeatTier))}
                className="bg-transparent text-xs font-medium text-amber-200 outline-none"
              >
                {TIER_OPTIONS.map((t) => (
                  <option key={t.id} value={t.id} className="bg-[#0E1422]">
                    {t.label}
                  </option>
                ))}
                {policy.tier === 'custom' && (
                  <option value="custom" className="bg-[#0E1422]">
                    Custom RBAC Policy
                  </option>
                )}
              </select>
            </div>

            <button
              disabled={!hasCap(policy, PAYOFF_CAP.INTEROP_BRIDGE)}
              onClick={broadcastToGreeksEngine}
              className="flex items-center gap-1 rounded border border-cyan-500/40 bg-cyan-500/15 px-2.5 py-1.5 font-medium text-cyan-300 hover:bg-cyan-500/25 disabled:opacity-40"
              title="Send current strategy over BroadcastChannel to Options Greeks Engine"
            >
              {broadcastFlash ? <Check className="h-3.5 w-3.5" /> : <Send className="h-3.5 w-3.5" />}
              Sync &rarr; Greeks
            </button>

            <div className="mono flex items-center gap-1 rounded border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 text-[11px] text-emerald-300">
              <span>{evalMs < 0.05 ? '<0.05 ms' : `${evalMs.toFixed(2)} ms`}</span>
            </div>
          </div>
        </div>

        {/* Navigation Tabs (symmetric py-2 + inner borders prevent top clipping) */}
        <div className="border-t border-[#141D2E]/80">
          <div className="mx-auto flex max-w-[1600px] items-center justify-between gap-2 overflow-x-auto px-4 py-2">
            <div className="flex items-center gap-1.5">
              {navTabs.map((t) => (
                <button
                  key={t.id}
                  onClick={() => switchView(t.id)}
                  className={`flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-xs font-medium whitespace-nowrap transition ${
                    view === t.id
                      ? 'border-cyan-500/50 bg-cyan-500/20 text-cyan-300'
                      : 'border-transparent text-slate-400 hover:bg-[#121A2B] hover:text-slate-200'
                  }`}
                >
                  {t.icon}
                  {t.label}
                </button>
              ))}
            </div>
            <div className="hidden items-center gap-1.5 xl:flex">
              {QUICK_PRESETS.map((qp) => (
                <button
                  key={qp.id}
                  onClick={() => selectPreset(qp.id)}
                  className={`rounded border px-2 py-1 text-[11px] whitespace-nowrap transition ${
                    presetName === qp.id
                      ? 'border-emerald-500/45 bg-emerald-500/15 text-emerald-300'
                      : 'border-[#24324D] bg-[#0E1422] text-slate-400 hover:text-slate-200'
                  }`}
                >
                  {qp.short}
                </button>
              ))}
            </div>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-[1600px] space-y-4 p-4">
        {(policyWarning || evalError) && (
          <div className="flex items-center justify-between rounded-lg border border-amber-500/40 bg-amber-500/10 px-3.5 py-2 text-xs text-amber-200">
            <div className="flex items-center gap-2">
              <Lock className="h-4 w-4 shrink-0 text-amber-400" />
              <span>{policyWarning || evalError}</span>
            </div>
            <button
              onClick={() => setPolicyWarning(null)}
              className="text-[11px] text-amber-300 underline"
            >
              Dismiss
            </button>
          </div>
        )}

        {view === 'studio' && (
          <>
            {/* Interactive Curve & Scenario Strip */}
            <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-3 text-xs">
                  <div className="flex items-center gap-1.5">
                    <Sliders className="h-3.5 w-3.5 text-cyan-400" />
                    <span className="text-slate-400">Spot</span>
                    <input
                      type="number"
                      step={position.spot > 1000 ? 5 : 0.5}
                      value={position.spot}
                      onChange={(e) =>
                        setPosition({ ...position, spot: Number(e.target.value) })
                      }
                      className="mono w-20 rounded border border-[#24324D] bg-[#070A12] px-2 py-1 text-amber-300"
                    />
                  </div>

                  <label className="flex items-center gap-1.5 text-slate-300">
                    <span className="text-slate-400">T+{position.horizonDays.toFixed(0)}d</span>
                    <input
                      type="range"
                      min={0}
                      max={Math.max(10, Math.round((position.optionLegs[0]?.timeToExpiryYears ?? 0.1) * 365))}
                      step={1}
                      disabled={!hasCap(policy, PAYOFF_CAP.PRE_EXPIRY_TN)}
                      value={position.horizonDays}
                      onChange={(e) =>
                        setPosition({ ...position, horizonDays: Number(e.target.value) })
                      }
                      className="w-24 accent-cyan-400"
                    />
                  </label>

                  <label className="flex items-center gap-1.5 text-slate-300">
                    <span className="text-slate-400">
                      &Delta;IV {position.volShift >= 0 ? '+' : ''}
                      {(position.volShift * 100).toFixed(0)}v
                    </span>
                    <input
                      type="range"
                      min={-0.15}
                      max={0.25}
                      step={0.01}
                      disabled={!hasCap(policy, PAYOFF_CAP.PRE_EXPIRY_TN)}
                      value={position.volShift}
                      onChange={(e) =>
                        setPosition({ ...position, volShift: Number(e.target.value) })
                      }
                      className="w-24 accent-emerald-400"
                    />
                  </label>

                  <FeeScheduleControl
                    fees={position.fees}
                    totalLegCount={position.optionLegs.length + position.underlyingLegs.length}
                    hasUnderlyingLegs={position.underlyingLegs.length > 0}
                    totalFees={report?.totalFees ?? 0}
                    onChange={updateFeeSchedule}
                  />
                </div>

                <div className="flex flex-wrap items-center gap-1.5 text-xs">
                  <ToggleChip label="T+0" active={showT0} onClick={() => setShowT0((v) => !v)} color="cyan" />
                  <ToggleChip label="T+k" active={showHorizon} onClick={() => setShowHorizon((v) => !v)} color="emerald" />
                  <ToggleChip label="PDF Bell" active={showDensity} onClick={() => setShowDensity((v) => !v)} color="sky" />
                  <button
                    disabled={!hasCap(policy, PAYOFF_CAP.WHAT_IF_OVERLAY)}
                    onClick={() => {
                      if (comparisonPos) {
                        setComparisonPos(null);
                      } else {
                        setComparisonPos(position);
                        setShowComparison(true);
                      }
                    }}
                    className={`flex items-center gap-1 rounded border px-2.5 py-1 text-xs transition disabled:opacity-40 ${
                      comparisonPos
                        ? 'border-purple-500/50 bg-purple-500/20 text-purple-200'
                        : 'border-[#24324D] bg-[#070A12] text-slate-300 hover:border-purple-500/40'
                    }`}
                  >
                    <GitCompare className="h-3.5 w-3.5" />
                    {comparisonPos ? 'Clear What-If Baseline' : 'Snapshot What-If Roll'}
                  </button>
                </div>
              </div>

              {report?.comparison && (
                <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-purple-500/35 bg-purple-500/10 px-3 py-2 text-xs text-purple-200">
                  <div className="flex items-center gap-2 font-medium">
                    <ArrowRightLeft className="h-3.5 w-3.5 text-purple-300" />
                    <span>What-If Comparison vs Snapshot ({report.comparison.comparisonStrategyName}):</span>
                  </div>
                  <div className="mono flex flex-wrap items-center gap-4 text-[11px]">
                    <span>&Delta;Cash: {formatMoney(report.comparison.deltaNetCashFlow)}</span>
                    <span>&Delta;Margin: {formatMoney(report.comparison.deltaMargin)}</span>
                    {report.comparison.deltaPop !== null && (
                      <span>&Delta;POP: {(report.comparison.deltaPop * 100).toFixed(1)}%</span>
                    )}
                    <span>&Delta;Delta: {report.comparison.deltaPortfolioDelta.toFixed(1)}</span>
                    <span>&Delta;Theta: {report.comparison.deltaPortfolioTheta.toFixed(1)}</span>
                  </div>
                </div>
              )}

              <PayoffChartCanvas
                report={report}
                position={position}
                showT0={showT0}
                showHorizon={showHorizon}
                showDensity={showDensity}
                showComparison={showComparison}
                height={375}
                onViewportChange={setViewport}
              />

              {/* Curve Legend */}
              <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[#151E31] pt-2 text-[11px] text-slate-400">
                <div className="flex flex-wrap items-center gap-4">
                  <span className="flex items-center gap-1.5">
                    <span className="h-0.5 w-4 bg-slate-100" />
                    {report?.isMultiExpiry ? 'Back Expiration Reference' : 'Exact Expiration'}
                  </span>
                  {report?.isMultiExpiry && (
                    <span className="flex items-center gap-1.5 text-sky-300">
                      <span className="h-0.5 w-4 bg-sky-400" />
                      Front Expiration ({Math.round((report.frontExpiryAnalysis?.frontExpiryYears ?? 0) * 365)}D BSM/BS2002)
                    </span>
                  )}
                  <span className="flex items-center gap-1.5 text-cyan-300">
                    <span className="h-0.5 w-4 bg-cyan-400" /> T+0 Today
                  </span>
                  {comparisonPos && (
                    <span className="flex items-center gap-1.5 text-purple-300">
                      <span className="h-0.5 w-4 border-t border-dashed border-purple-400" /> What-If Baseline
                    </span>
                  )}
                  <span className="flex items-center gap-1.5 text-amber-300">
                    <span className="h-2 w-2 rounded-full bg-amber-400" /> Breakeven(s)
                  </span>
                </div>
                <span className="mono text-slate-300">
                  {report?.venueReport?.recommendedRoute ?? `Tier: ${policy.tier}`}
                </span>
              </div>
            </div>

            {/* 6 Executive Telemetry Cards */}
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-6">
              <MetricMini
                label="Net Cash Flow"
                value={formatMoney(report?.netCashFlow)}
                subValue={
                  (report?.totalFees ?? 0) > 0
                    ? `Incl. ${formatMoney(report?.totalFees, 2)} fees`
                    : undefined
                }
                accent={(report?.netCashFlow ?? 0) >= 0 ? 'text-emerald-300' : 'text-rose-300'}
              />
              <MetricMini
                label="Max Profit"
                value={formatExtremum(
                  report?.frontExpiryAnalysis?.extrema.maxProfit ?? report?.extrema?.maxProfit,
                )}
                accent="text-emerald-300"
              />
              <MetricMini
                label="Max Loss"
                value={formatExtremum(
                  report?.frontExpiryAnalysis?.extrema.maxLoss ?? report?.extrema?.maxLoss,
                )}
                accent="text-rose-300"
              />
              <MetricMini
                label="Breakeven(s)"
                value={
                  report?.frontExpiryAnalysis
                    ? report.frontExpiryAnalysis.breakevens.map(formatBreakevenSpot).join(' / ') || '--'
                    : (report?.breakevens ?? [])
                        .map((b) =>
                          b.kind === 'point'
                            ? formatBreakevenSpot(b.spot)
                            : `${b.start.toFixed(1)}..${b.end.toFixed(1)}`,
                        )
                        .slice(0, 3)
                        .join(' / ') || '--'
                }
                accent="text-amber-300"
              />
              <MetricMini
                label="POP / Expected Val"
                value={
                  report?.riskAnalytics
                    ? `${(report.riskAnalytics.probabilityOfProfit * 100).toFixed(1)}% · ${formatMoney(report.riskAnalytics.expectedValue)}`
                    : 'Locked (RBAC)'
                }
                accent={report?.riskAnalytics ? 'text-cyan-300' : 'text-slate-500'}
              />
              <MetricMini
                label="Active Margin / VaR95"
                value={
                  report?.margin
                    ? `${formatMoney(report.margin.activeMargin)}${
                        report.riskAnalytics ? ` · ${formatMoney(report.riskAnalytics.var95)}` : ''
                      }`
                    : 'Locked'
                }
                accent="text-amber-300"
              />
            </div>

            {/* Portfolio 11-Greeks Ribbon */}
            {greekList.length > 0 && (
              <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-3">
                <div className="mb-2 flex items-center justify-between text-[11px] text-slate-400">
                  <span className="font-semibold tracking-wider uppercase">
                    Net Position Dollar Greeks (Spot ${position.spot.toFixed(2)})
                  </span>
                  {!report?.greeksHigherOrderIncluded && (
                    <span className="flex items-center gap-1 text-amber-300">
                      <Lock className="h-3 w-3" /> 2nd/3rd-order Greeks masked by {policy.tier} policy
                    </span>
                  )}
                </div>
                <div className="grid grid-cols-3 gap-2 sm:grid-cols-6 lg:grid-cols-11">
                  {greekList.map((g) => {
                    const locked = g.hi && !report?.greeksHigherOrderIncluded;
                    return (
                      <div
                        key={g.k}
                        className={`rounded border px-2 py-1.5 ${
                          locked
                            ? 'border-[#1C263B] bg-[#070A12]/50 opacity-45'
                            : 'border-[#1C263B] bg-[#070A12]'
                        }`}
                      >
                        <div className="text-[10px] text-slate-400 uppercase">{g.k}</div>
                        <div className="mono text-xs font-semibold text-slate-200">
                          {locked ? 'LOCK' : g.v.toFixed(2)}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            {/* Multi-Leg Position Blotter */}
            <PayoffBlotterWidget
              position={position}
              policy={policy}
              venueReport={report?.venueReport ?? null}
              onChangePosition={setPosition}
            />
          </>
        )}

        {view === 'matrix' && (
          <ScenarioMatrixWidget
            position={position}
            marginRef={report?.margin?.activeMargin ?? 1000}
            policy={policy}
          />
        )}

        {view === 'venue' && (
          <div className="space-y-4">
            <VenueRoutingWidget venueReport={report?.venueReport ?? null} policy={policy} />
            <MarginAndAlertsWidget
              margin={report?.margin ?? null}
              alerts={report?.riskAnalytics?.alerts ?? []}
              policy={policy}
              onToggleMarginMode={() =>
                setPosition({
                  ...position,
                  marginMode:
                    position.marginMode === 'portfolioMarginTims'
                      ? 'strategyBasedRegT'
                      : 'portfolioMarginTims',
                })
              }
            />
          </div>
        )}

        {view === 'embed' && (
          <OmsEmbedDemoView
            chain={chain}
            position={position}
            report={report}
            policy={policy}
            onChangePosition={setPosition}
            onChangePolicy={updatePolicy}
            onViewportChange={setViewport}
          />
        )}

        {view === 'interop' && (
          <InteropBridgeView
            position={position}
            policy={policy}
            lastChannelMsg={lastChannelMsg}
            onImportPosition={(next) => {
              setPosition({ ...next, fees: feeSchedule });
              setSymbol(next.symbol);
            }}
            onBroadcastToGreeks={broadcastToGreeksEngine}
          />
        )}
      </main>
    </div>
  );
}

const ToggleChip: React.FC<{
  label: string;
  active: boolean;
  onClick: () => void;
  color: 'cyan' | 'emerald' | 'sky';
}> = ({ label, active, onClick, color }) => {
  const styles = {
    cyan: active ? 'border-cyan-500/50 bg-cyan-500/20 text-cyan-300' : 'border-[#24324D] bg-[#070A12] text-slate-400',
    emerald: active ? 'border-emerald-500/50 bg-emerald-500/20 text-emerald-300' : 'border-[#24324D] bg-[#070A12] text-slate-400',
    sky: active ? 'border-sky-500/50 bg-sky-500/20 text-sky-300' : 'border-[#24324D] bg-[#070A12] text-slate-400',
  };
  return (
    <button onClick={onClick} className={`rounded border px-2 py-1 text-xs transition ${styles[color]}`}>
      {label}
    </button>
  );
};

export default App;
