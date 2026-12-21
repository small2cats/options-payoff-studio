import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  ArrowLeft,
  ArrowRightLeft,
  ArrowUpRight,
  BarChart3,
  Check,
  Compass,
  GitCompare,
  Layers,
  Lock,
  Radio,
  RotateCcw,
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
  formatDurationNs,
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

const PAYOFF_STATE_KEY = 'small2cats.payoff.state.v2';
const SHARED_TRADING_KEY = 'small2cats.trading.shared.v2';

interface PersistedPayoffState {
  updatedAt: number;
  symbol: string;
  presetName: string;
  position: StrategyPosition;
  feeSchedule: FeeSchedule;
  tier: SeatTier;
  showT0: boolean;
  showHorizon: boolean;
  showDensity: boolean;
  showComparison: boolean;
}

interface SharedTradingEnvelope {
  updatedAt: number;
  source: 'greeks' | 'payoff';
  interopPayload?: unknown;
  seatTier?: SeatTier;
}

function readJsonStorage<T>(key: string): T | null {
  try {
    const raw = window.localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

function writeJsonStorage(key: string, value: unknown): void {
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Ignore storage quota errors cleanly
  }
}

function resolvePortfolioHref(): string {
  if (typeof window !== 'undefined' && window.location.pathname.includes('/apps/')) {
    return '/#live-lab';
  }
  return 'https://small2cats.github.io/#live-lab';
}

function resolveGreeksHref(): string {
  if (typeof window !== 'undefined' && window.location.pathname.includes('/apps/')) {
    return '/apps/greeks/';
  }
  return 'http://127.0.0.1:4173/';
}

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

const GREEK_TOOLTIPS: Record<string, string> = {
  Delta: 'Net dollar Delta sensitivity per $1 underlying move',
  Gamma: 'Net dollar Gamma convexity per $1 underlying move',
  Theta: 'Net daily option value time decay ($/day)',
  Vega: 'Net P&L sensitivity per +1% implied volatility shift',
  Rho: 'Net P&L sensitivity per +1% risk-free rate shift',
  Vanna: 'Cross-derivative dDelta/dVol across all option legs',
  Volga: 'Volatility convexity d²V/dVol² (Vomma)',
  Charm: 'Daily Delta bleed dDelta/dt',
  Speed: '3rd-order spot convexity dGamma/dSpot',
  Zomma: 'Gamma sensitivity to volatility dGamma/dVol',
  Color: 'Daily Gamma decay dGamma/dt',
};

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

function safeDemoChainSymbol(sym: string): string {
  return MARKETS.some((m) => m.id === sym) ? sym : 'SPY';
}

function parseQueryParams(): {
  view: ViewId;
  widget: WidgetId | null;
  embed: boolean;
  tier: SeatTier;
  hasExplicitTier: boolean;
  symbol: string;
  preset: string;
  hasExplicitStrategyQuery: boolean;
  fees: FeeSchedule;
  hasExplicitFees: boolean;
} {
  const qs = new URLSearchParams(window.location.search);
  const hash = window.location.hash.replace(/^#\/?/, '');
  const vRaw = (qs.get('view') || hash || 'studio') as ViewId;
  const validViews: ViewId[] = ['studio', 'matrix', 'venue', 'embed', 'interop'];
  const wRaw = qs.get('widget') as WidgetId | null;
  const validWidgets: WidgetId[] = ['payoff-chart', 'blotter', 'margin', 'venue', 'matrix'];
  const tRaw = qs.get('tier') as SeatTier | null;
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
    tier: tRaw && validTiers.includes(tRaw) ? tRaw : 'floor_institutional',
    hasExplicitTier: Boolean(tRaw && validTiers.includes(tRaw)),
    symbol: qs.get('symbol') || 'SPY',
    preset: qs.get('preset') || 'IronCondor',
    hasExplicitStrategyQuery: Boolean(qs.get('symbol') || qs.get('preset')),
    fees,
    hasExplicitFees: Boolean(
      fmRaw || qs.get('feePerContract') || qs.get('feePerUnit') || qs.get('feePerOrder') || qs.get('orders'),
    ),
  };
}

export function App() {
  const initial = useMemo(parseQueryParams, []);
  const savedOnBoot = useMemo(() => readJsonStorage<PersistedPayoffState>(PAYOFF_STATE_KEY), []);
  const sharedOnBoot = useMemo(() => readJsonStorage<SharedTradingEnvelope>(SHARED_TRADING_KEY), []);

  const [wasmReady, setWasmReady] = useState(false);
  const [view, setView] = useState<ViewId>(initial.view);
  const [activeWidget, setActiveWidget] = useState<WidgetId>(initial.widget ?? 'payoff-chart');
  const [symbol, setSymbol] = useState(savedOnBoot?.symbol || initial.symbol);
  const [presetName, setPresetName] = useState(savedOnBoot?.presetName || initial.preset);
  const [chain, setChain] = useState<MarketChainSnapshot | null>(null);
  const [position, setPosition] = useState<StrategyPosition | null>(null);
  const [comparisonPos, setComparisonPos] = useState<StrategyPosition | null>(null);
  const [policy, setPolicy] = useState<EntitlementPolicy>(() => {
    if (initial.hasExplicitTier) return presetPolicy(initial.tier);
    if (
      sharedOnBoot?.seatTier &&
      sharedOnBoot.seatTier !== 'custom' &&
      (sharedOnBoot.updatedAt ?? 0) >= (savedOnBoot?.updatedAt ?? 0)
    ) {
      return presetPolicy(sharedOnBoot.seatTier);
    }
    if (savedOnBoot?.tier && savedOnBoot.tier !== 'custom') {
      return presetPolicy(savedOnBoot.tier);
    }
    return presetPolicy(initial.tier);
  });
  const [viewport, setViewport] = useState<ViewportRect>(() =>
    defaultViewportFor(780, 380, initial.embed),
  );

  const [showT0, setShowT0] = useState(savedOnBoot?.showT0 ?? true);
  const [showHorizon, setShowHorizon] = useState(savedOnBoot?.showHorizon ?? true);
  const [showDensity, setShowDensity] = useState(savedOnBoot?.showDensity ?? true);
  const [showComparison, setShowComparison] = useState(savedOnBoot?.showComparison ?? true);
  const [feeSchedule, setFeeSchedule] = useState<FeeSchedule>(() =>
    initial.hasExplicitFees
      ? initial.fees
      : savedOnBoot?.feeSchedule
        ? normalizeFeeSchedule(savedOnBoot.feeSchedule)
        : initial.fees,
  );
  const [lastChannelMsg, setLastChannelMsg] = useState<string | null>(null);
  const [broadcastFlash, setBroadcastFlash] = useState(false);
  const [policyWarning, setPolicyWarning] = useState<string | null>(null);
  const [mobileControlsOpen, setMobileControlsOpen] = useState(false);

  const channelRef = useRef<BroadcastChannel | null>(null);
  const feeScheduleRef = useRef<FeeSchedule>(feeSchedule);
  feeScheduleRef.current = feeSchedule;
  const inboundMuteRef = useRef(false);
  const lastAppliedSharedTsRef = useRef<number>(
    Math.max(savedOnBoot?.updatedAt ?? 0, sharedOnBoot?.updatedAt ?? 0),
  );

  useEffect(() => {
    ensurePayoffWasm().then(() => {
      const bootFees = initial.hasExplicitFees
        ? initial.fees
        : savedOnBoot?.feeSchedule
          ? normalizeFeeSchedule(savedOnBoot.feeSchedule)
          : initial.fees;

      if (
        !initial.hasExplicitStrategyQuery &&
        sharedOnBoot?.source === 'greeks' &&
        sharedOnBoot.interopPayload &&
        (sharedOnBoot.updatedAt ?? 0) > (savedOnBoot?.updatedAt ?? 0)
      ) {
        try {
          inboundMuteRef.current = true;
          const imported = importGreeksInteropWasm(JSON.stringify(sharedOnBoot.interopPayload));
          setChain(loadDemoChain(safeDemoChainSymbol(imported.symbol)));
          setSymbol(imported.symbol);
          setPresetName('Custom');
          setFeeSchedule(bootFees);
          setPosition({ ...imported, fees: bootFees });
          setWasmReady(true);
          return;
        } catch {
          inboundMuteRef.current = false;
        }
      }

      if (!initial.hasExplicitStrategyQuery && savedOnBoot?.position) {
        inboundMuteRef.current = true;
        const sym = savedOnBoot.symbol || savedOnBoot.position.symbol || 'SPY';
        setChain(loadDemoChain(safeDemoChainSymbol(sym)));
        setSymbol(sym);
        setPresetName(savedOnBoot.presetName || 'IronCondor');
        setFeeSchedule(bootFees);
        setPosition({ ...savedOnBoot.position, fees: bootFees });
        setWasmReady(true);
        return;
      }

      setChain(loadDemoChain(safeDemoChainSymbol(initial.symbol)));
      const initialPos = composePresetWasm(initial.symbol, initial.preset, undefined, 0);
      setPosition({ ...initialPos, fees: bootFees });
      setWasmReady(true);
    });
  }, [initial, savedOnBoot, sharedOnBoot]);

  const applyIncomingGreeksPayload = useCallback((payload: unknown, updatedAt?: number) => {
    if (updatedAt && updatedAt <= lastAppliedSharedTsRef.current) return;
    if (updatedAt) lastAppliedSharedTsRef.current = updatedAt;

    try {
      const next = importGreeksInteropWasm(JSON.stringify(payload));
      inboundMuteRef.current = true;
      setChain(loadDemoChain(safeDemoChainSymbol(next.symbol)));
      setPosition({ ...next, fees: feeScheduleRef.current });
      setSymbol(next.symbol);
      setPresetName('Custom');
      setLastChannelMsg(`Synced ${next.optionLegs.length} leg(s) (${next.symbol}) from Options Greeks Engine`);
    } catch (err) {
      setLastChannelMsg(`Interop import rejected: ${String(err)}`);
    }
  }, []);

  // Listen for Tandem BroadcastChannel + OMS Window postMessage + localStorage events
  useEffect(() => {
    if (!wasmReady) return;
    const ch = typeof BroadcastChannel !== 'undefined' ? new BroadcastChannel('small2cats.trading.v1') : null;
    channelRef.current = ch;

    const handleIncomingMessage = (data: unknown) => {
      if (!data || typeof data !== 'object') return;
      const msg = data as {
        type?: string;
        widget?: WidgetId;
        updatedAt?: number;
        payload?: unknown;
        position?: StrategyPosition;
        policy?: EntitlementPolicy;
      };
      if (msg.type === 'host:set-widget' && msg.widget) {
        const validWidgets: WidgetId[] = ['payoff-chart', 'blotter', 'margin', 'venue', 'matrix'];
        if (validWidgets.includes(msg.widget)) {
          setActiveWidget(msg.widget);
        }
        return;
      }
      if (msg.type === 'greeks-to-payoff' && msg.payload) {
        applyIncomingGreeksPayload(msg.payload, msg.updatedAt);
      } else if (msg.type === 'oms:set-position' && msg.position) {
        inboundMuteRef.current = true;
        const normalizedFees = normalizeFeeSchedule(
          msg.position.fees as Partial<FeeSchedule> & { flatTicketFee?: number },
          feeScheduleRef.current,
        );
        setFeeSchedule(normalizedFees);
        setPosition({ ...msg.position, fees: normalizedFees });
        setSymbol(msg.position.symbol || 'CUSTOM');
        setPresetName('Custom');
      } else if (msg.type === 'oms:set-entitlements' && msg.policy?.tier) {
        if (typeof (msg.policy as EntitlementPolicy).payoffMask === 'number') {
          setPolicy(msg.policy);
        } else if (msg.policy.tier !== 'custom') {
          setPolicy(presetPolicy(msg.policy.tier));
        }
      }
    };

    const onStorage = (e: StorageEvent) => {
      if (e.key === SHARED_TRADING_KEY && e.newValue) {
        try {
          const shared = JSON.parse(e.newValue) as SharedTradingEnvelope;
          if (shared.source === 'greeks' && shared.interopPayload) {
            applyIncomingGreeksPayload(shared.interopPayload, shared.updatedAt);
          }
        } catch {
          // Ignore malformed external writes
        }
      }
    };

    if (ch) {
      ch.onmessage = (ev) => handleIncomingMessage(ev.data);
    }
    const onWinMsg = (ev: MessageEvent) => handleIncomingMessage(ev.data);
    window.addEventListener('message', onWinMsg);
    window.addEventListener('storage', onStorage);
    return () => {
      ch?.close();
      window.removeEventListener('message', onWinMsg);
      window.removeEventListener('storage', onStorage);
    };
  }, [wasmReady, applyIncomingGreeksPayload]);

  // Persist Payoff Studio configuration & auto-broadcast two-way strategy changes to Greeks Engine
  useEffect(() => {
    if (!wasmReady || !position) return;
    const now = Date.now();
    const persisted: PersistedPayoffState = {
      updatedAt: now,
      symbol,
      presetName,
      position,
      feeSchedule,
      tier: policy.tier,
      showT0,
      showHorizon,
      showDensity,
      showComparison,
    };
    writeJsonStorage(PAYOFF_STATE_KEY, persisted);

    if (inboundMuteRef.current) {
      inboundMuteRef.current = false;
      return;
    }

    if (position.optionLegs.length > 0 && hasCap(policy, PAYOFF_CAP.INTEROP_BRIDGE)) {
      try {
        const payload = JSON.parse(exportGreeksInteropWasm(position));
        lastAppliedSharedTsRef.current = now;
        const envelope: SharedTradingEnvelope = {
          updatedAt: now,
          source: 'payoff',
          interopPayload: payload,
          seatTier: policy.tier,
        };
        writeJsonStorage(SHARED_TRADING_KEY, envelope);
        channelRef.current?.postMessage({ type: 'payoff-to-greeks', payload, updatedAt: now });
      } catch {
        // Ignore transient export failure while user is mid-edit
      }
    }
  }, [
    wasmReady,
    symbol,
    presetName,
    position,
    feeSchedule,
    policy,
    showT0,
    showHorizon,
    showDensity,
    showComparison,
  ]);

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
      const nextChain = loadDemoChain(safeDemoChainSymbol(sym));
      setChain(nextChain);
      const targetPreset = presetName === 'Custom' ? 'IronCondor' : presetName;
      try {
        const nextPos = composePresetWasm(sym, targetPreset, undefined, 0);
        setPresetName(targetPreset);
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
      const targetSym = safeDemoChainSymbol(symbol);
      const nextPos = composePresetWasm(targetSym, pName, undefined, 0);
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
      setSymbol(targetSym);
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
    setPresetName('Custom');
    setPosition(next);
  }, []);

  const resetAllDefaults = useCallback(() => {
    try {
      window.localStorage.removeItem(PAYOFF_STATE_KEY);
      window.localStorage.removeItem(SHARED_TRADING_KEY);
    } catch {
      // ignore
    }
    const baseFees = defaultFeeSchedule();
    setFeeSchedule(baseFees);
    setSymbol('SPY');
    setPresetName('IronCondor');
    setChain(loadDemoChain('SPY'));
    const nextPos = composePresetWasm('SPY', 'IronCondor', undefined, 0);
    setPosition({ ...nextPos, fees: baseFees });
    setComparisonPos(null);
    updatePolicy(presetPolicy('floor_institutional'));
    setLastChannelMsg('Reset configuration and strategy back to default SPY Iron Condor');
  }, [updatePolicy]);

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
      const now = Date.now();
      const payload = JSON.parse(exportGreeksInteropWasm(position));
      lastAppliedSharedTsRef.current = now;
      writeJsonStorage(SHARED_TRADING_KEY, {
        updatedAt: now,
        source: 'payoff',
        interopPayload: payload,
        seatTier: policy.tier,
      } satisfies SharedTradingEnvelope);
      channelRef.current?.postMessage({ type: 'payoff-to-greeks', payload, updatedAt: now });
      setLastChannelMsg(`Synced ${position.optionLegs.length} leg(s) (${position.symbol}) -> Options Greeks Engine`);
      setBroadcastFlash(true);
      setTimeout(() => setBroadcastFlash(false), 1500);
    } catch (err) {
      setLastChannelMsg(`Broadcast error: ${String(err)}`);
    }
  }, [position, policy.tier]);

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
    return (
      <main className="h-screen w-screen overflow-auto bg-[#070A12] p-2 text-slate-100">
        <h1 className="sr-only">Options Payoff Studio</h1>
        {activeWidget === 'payoff-chart' && (
          <div className="flex h-full flex-col rounded-lg border border-[#1C263B] bg-[#0A0F1C] p-2">
            <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2 px-1 text-[11px]">
              <div className="flex flex-wrap items-center gap-1.5">
                <label
                  title="Select underlying market chain"
                  className="flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-1.5 py-0.5"
                >
                  <span className="text-[9px] font-semibold tracking-wider text-slate-400 uppercase">
                    Market
                  </span>
                  <select
                    aria-label="Market Symbol"
                    value={safeDemoChainSymbol(symbol)}
                    onChange={(e) => selectMarket(e.target.value)}
                    className="mono bg-transparent font-semibold text-cyan-300 outline-none"
                  >
                    {MARKETS.map((m) => (
                      <option key={m.id} value={m.id} className="bg-[#0E1422]">
                        {m.id}
                      </option>
                    ))}
                  </select>
                </label>

                <label
                  title="Compose a multi-leg options strategy preset (auto-syncs with Greeks Engine)"
                  className="flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-1.5 py-0.5"
                >
                  <span className="text-[9px] font-semibold tracking-wider text-slate-400 uppercase">
                    Strategy
                  </span>
                  <select
                    aria-label="Strategy Preset"
                    value={presetName}
                    onChange={(e) => {
                      if (e.target.value !== 'Custom') selectPreset(e.target.value);
                    }}
                    className="bg-transparent font-medium text-slate-200 outline-none"
                  >
                    {presetName === 'Custom' && (
                      <option value="Custom" className="bg-[#0E1422]">
                        Custom ({position.optionLegs.length + position.underlyingLegs.length}L)
                      </option>
                    )}
                    {PRESET_LIST.map((p) => (
                      <option key={p.id} value={p.id} className="bg-[#0E1422]">
                        {p.label}
                      </option>
                    ))}
                  </select>
                </label>
              </div>

              <span
                title="Net cash flow, maximum profit, maximum loss, and T+0 P&L at spot"
                className="mono text-slate-300"
              >
                Net {formatMoney(report?.netCashFlow)} · T+0@Spot {formatMoney(report?.spotPnlNow)} · MaxP {formatExtremum(report?.extrema?.maxProfit)} · MaxL{' '}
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
            <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2 border-t border-[#151E31] px-1 pt-1.5 text-[10px] text-slate-400">
              <div className="flex flex-wrap items-center gap-3">
                <span className="flex items-center gap-1 text-slate-200">
                  <span className="h-0.5 w-3 bg-slate-100" />
                  {report?.isMultiExpiry ? 'Back Exp' : 'Expiry'}
                </span>
                {report?.isMultiExpiry && (
                  <span className="flex items-center gap-1 text-sky-300">
                    <span className="h-0.5 w-3 bg-sky-400" />
                    Front Exp
                  </span>
                )}
                <span className="flex items-center gap-1 text-cyan-300">
                  <span className="h-0.5 w-3 bg-cyan-400" />
                  T+0 Today
                </span>
                <span className="flex items-center gap-1 text-amber-300">
                  <span className="h-0.5 w-3 border-t border-dashed border-amber-400" />
                  Spot ${position.spot.toFixed(position.spot % 1 === 0 ? 0 : 2)}
                </span>
                <span className="flex items-center gap-1 text-amber-300">
                  <span className="h-1.5 w-1.5 rounded-full bg-amber-400" />
                  Breakeven
                </span>
              </div>
              <span className="mono text-slate-400">{presetName}</span>
            </div>
          </div>
        )}
        {activeWidget === 'blotter' && (
          <PayoffBlotterWidget
            position={position}
            policy={policy}
            venueReport={report?.venueReport ?? null}
            totalFees={report?.totalFees ?? 0}
            showFeeSchedule={true}
            embedBuilderControls={{
              symbol: safeDemoChainSymbol(symbol),
              markets: MARKETS,
              presetName,
              presets: PRESET_LIST,
              onSelectMarket: selectMarket,
              onSelectPreset: selectPreset,
              onSyncToGreeks: broadcastToGreeksEngine,
              broadcastFlash,
            }}
            onChangePosition={updatePosition}
          />
        )}
        {activeWidget === 'margin' && (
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
        {activeWidget === 'venue' && (
          <VenueRoutingWidget venueReport={report?.venueReport ?? null} policy={policy} />
        )}
        {activeWidget === 'matrix' && (
          <ScenarioMatrixWidget
            position={position}
            marginRef={report?.margin?.activeMargin ?? 1000}
            policy={policy}
          />
        )}
      </main>
    );
  }

  const navTabs: { id: ViewId; label: string; tip: string; icon: React.ReactNode }[] = [
    {
      id: 'studio',
      label: 'Strategy Desk',
      tip: 'Interactive payoff curve, scenario sliders, fee schedule, 11-Greek ribbon, and multi-leg blotter',
      icon: <Activity className="h-3.5 w-3.5" />,
    },
    {
      id: 'matrix',
      label: 'Scenario Matrix',
      tip: '2D Spot x Time-Decay / Implied-Vol-Shock P&L and Return-on-Margin grid',
      icon: <BarChart3 className="h-3.5 w-3.5" />,
    },
    {
      id: 'venue',
      label: 'Venue & Margin',
      tip: 'Cboe/BOX/NYSE/ISE/PHLX/CME multi-leg routing validator, Box financing bps, and Reg-T vs TIMS margin',
      icon: <Compass className="h-3.5 w-3.5" />,
    },
    {
      id: 'embed',
      label: 'OMS Embed & RBAC',
      tip: 'Simulated OMS options chain header, RBAC capability bitmask sandbox, and Web/C/C# FFI snippets',
      icon: <Layers className="h-3.5 w-3.5" />,
    },
    {
      id: 'interop',
      label: 'Tandem & Bench',
      tip: 'Two-way BroadcastChannel JSON bridge with Options Greeks Engine and 2..1,000-leg WASM sweep benchmark',
      icon: <Radio className="h-3.5 w-3.5" />,
    },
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
        <div className="mx-auto flex max-w-[1600px] flex-wrap items-center justify-between gap-2 px-3 py-2 sm:px-4 sm:py-2.5">
          <div className="flex w-full flex-wrap items-center justify-between gap-2 md:w-auto md:justify-start md:gap-3">
            <div className="flex items-center gap-2 sm:gap-3">
              <a
                href={resolvePortfolioHref()}
                title="Return to Umer Farooq Baig main portfolio website"
                className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#0E1422] px-2 py-1.5 text-xs font-semibold text-slate-200 transition hover:border-cyan-400/60 hover:text-cyan-300 sm:gap-1.5 sm:px-2.5"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
                <span className="hidden sm:inline">Portfolio</span>
              </a>

              <div className="flex items-center gap-2">
                <div className="hidden h-8 w-8 items-center justify-center rounded-lg border border-cyan-500/40 bg-cyan-500/15 text-cyan-300 sm:flex">
                  <Activity className="h-4 w-4" />
                </div>
                <div>
                  <div className="flex items-center gap-1.5 sm:gap-2">
                    <h1 className="text-sm font-bold tracking-tight text-slate-100">
                      Options Payoff Studio
                    </h1>
                    <span className="mono rounded border border-cyan-500/30 bg-cyan-500/10 px-1.5 py-0.5 text-[10px] font-normal text-cyan-300">
                      v1.1.2 · RUST · WASM
                    </span>
                  </div>
                  <div className="hidden text-[11px] text-slate-400 sm:block">
                    O(K log K) Sweep-Line &middot; Multi-Expiry &middot; Cboe/BOX/CME Routing
                  </div>
                </div>
              </div>
            </div>

            <div className="flex items-center gap-2 md:hidden">
              <span className="mono rounded border border-cyan-500/30 bg-cyan-500/10 px-2 py-1 text-[11px] font-semibold text-cyan-300">
                {symbol} ${position.spot.toFixed(0)}
              </span>
              <button
                type="button"
                aria-expanded={mobileControlsOpen}
                aria-controls="payoff-controls-drawer"
                onClick={() => setMobileControlsOpen((v) => !v)}
                className="inline-flex items-center gap-1 rounded-lg border border-cyan-500/40 bg-cyan-500/15 px-2.5 py-1.5 text-xs font-medium text-cyan-200"
              >
                {mobileControlsOpen ? 'Hide Controls' : 'Controls'}
              </button>
            </div>
          </div>

          <div
            id="payoff-controls-drawer"
            className={`${mobileControlsOpen ? 'flex' : 'hidden'} md:flex flex-wrap items-center gap-2 text-xs`}
          >
            <label
              title="Select underlying market chain (ETF, Broad Index, Single-Stock, or CME Futures)"
              className="flex items-center gap-1.5 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1"
            >
              <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                Market
              </span>
              <select
                aria-label="Market Symbol"
                value={safeDemoChainSymbol(symbol)}
                onChange={(e) => selectMarket(e.target.value)}
                className="bg-transparent text-slate-200 outline-none"
              >
                {MARKETS.map((m) => (
                  <option key={m.id} value={m.id} className="bg-[#0E1422]">
                    {m.label}
                  </option>
                ))}
              </select>
            </label>

            <label
              title="Compose a canonical multi-leg options strategy preset (2 to 100 legs)"
              className="flex items-center gap-1.5 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1"
            >
              <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                Strategy
              </span>
              <select
                aria-label="Strategy Preset"
                value={presetName}
                onChange={(e) => {
                  if (e.target.value !== 'Custom') selectPreset(e.target.value);
                }}
                className="bg-transparent font-medium text-cyan-300 outline-none"
              >
                {presetName === 'Custom' && (
                  <option value="Custom" className="bg-[#0E1422]">
                    Custom / Synced ({position.optionLegs.length + position.underlyingLegs.length}L)
                  </option>
                )}
                {PRESET_LIST.map((p) => (
                  <option key={p.id} value={p.id} className="bg-[#0E1422]">
                    {p.label}
                  </option>
                ))}
              </select>
            </label>

            <label
              title="Package quantity multiplier scaling all legs simultaneously"
              className="flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1"
            >
              <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                Pkg Qty
              </span>
              <input
                aria-label="Strategy Package Quantity"
                type="number"
                min={1}
                max={500}
                value={position.packageQuantity}
                onChange={(e) =>
                  updatePosition({
                    ...position,
                    packageQuantity: Math.max(1, Number(e.target.value)),
                  })
                }
                className="mono w-10 bg-transparent text-center text-cyan-300 outline-none"
              />
            </label>

            <label
              title="Execution fill price assumption across Bid/Ask spread (Natural Bid/Ask, Midpoint, 25% Spread Improvement, or Custom Entry)"
              className="flex items-center gap-1.5 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1"
            >
              <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                Fill
              </span>
              <select
                aria-label="Execution Fill Policy"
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
                className="bg-transparent text-slate-200 outline-none"
              >
                <option value="naturalBidAsk" className="bg-[#0E1422]">Natural Bid/Ask</option>
                <option value="mid" className="bg-[#0E1422]">Midpoint</option>
                <option value="spreadFraction" className="bg-[#0E1422]">25% Spread Imp.</option>
                <option value="customEntry" className="bg-[#0E1422]">Custom Entry</option>
              </select>
            </label>

            <label
              title="Simulated institutional OMS seat RBAC entitlement tier governing max leg count, TIMS margin, and routing"
              className="flex items-center gap-1 rounded border border-amber-500/35 bg-amber-500/10 px-2 py-1"
            >
              <Shield className="h-3.5 w-3.5 text-amber-400" />
              <span className="text-[10px] font-semibold tracking-wider text-amber-300/80 uppercase">
                Seat
              </span>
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
            </label>

            <button
              disabled={!hasCap(policy, PAYOFF_CAP.INTEROP_BRIDGE) || position.optionLegs.length === 0}
              onClick={broadcastToGreeksEngine}
              className="flex items-center gap-1 rounded border border-cyan-500/40 bg-cyan-500/15 px-2.5 py-1.5 font-medium text-cyan-300 hover:bg-cyan-500/25 disabled:opacity-40"
              title="Broadcast and persist current strategy live to Options Greeks Engine"
            >
              {broadcastFlash ? <Check className="h-3.5 w-3.5" /> : <Send className="h-3.5 w-3.5" />}
              {broadcastFlash ? 'Synced!' : 'Sync \u2192 Greeks'}
            </button>

            <a
              href={resolveGreeksHref()}
              title="Open full Options Greeks Engine terminal (retains your synced strategy)"
              className="inline-flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2.5 py-1.5 font-medium text-slate-200 transition hover:border-cyan-500/40 hover:text-cyan-300"
            >
              Greeks Engine <ArrowUpRight className="h-3.5 w-3.5" />
            </a>

            <button
              type="button"
              onClick={resetAllDefaults}
              title="Reset saved configuration and strategy back to clean SPY Iron Condor defaults"
              className="inline-flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1.5 text-slate-400 transition hover:border-slate-500 hover:text-slate-200"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              Reset
            </button>

            <div
              title="Full Rust/WebAssembly strategy sweep, margin, routing, and chart geometry wall-time"
              className="mono flex items-center gap-1 rounded border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 text-[11px] text-emerald-300"
            >
              <span>{formatDurationNs(evalMs * 1_000_000)}</span>
            </div>
          </div>
        </div>

        {/* Navigation Tabs */}
        <div className="border-t border-[#141D2E]/80">
          <div className="mx-auto flex max-w-[1600px] items-center justify-between gap-2 overflow-x-auto px-4 py-2">
            <div className="flex items-center gap-1.5">
              {navTabs.map((t) => (
                <button
                  key={t.id}
                  onClick={() => switchView(t.id)}
                  title={t.tip}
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
                  title={`Load ${qp.short} strategy preset`}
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
        {lastChannelMsg && (
          <div className="flex items-center justify-between rounded-lg border border-cyan-500/35 bg-cyan-500/10 px-3.5 py-1.5 text-xs text-cyan-200">
            <span className="mono">{lastChannelMsg}</span>
            <button onClick={() => setLastChannelMsg(null)} className="text-[11px] underline">
              Dismiss
            </button>
          </div>
        )}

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
              <div
                className={`${mobileControlsOpen ? 'flex' : 'hidden'} md:flex mb-3 flex-wrap items-center justify-between gap-2`}
              >
                <div className="flex flex-wrap items-center gap-3 text-xs">
                  <label
                    title="Reference underlying spot price ($) for pre-expiry T+n valuation, Greeks, and POP"
                    className="flex items-center gap-1.5"
                  >
                    <Sliders className="h-3.5 w-3.5 text-cyan-400" />
                    <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                      Spot $
                    </span>
                    <input
                      aria-label="Underlying Spot Price"
                      type="number"
                      step={position.spot > 1000 ? 5 : 0.5}
                      value={position.spot}
                      onChange={(e) =>
                        setPosition({ ...position, spot: Math.max(0.01, Number(e.target.value)) })
                      }
                      className="mono w-20 rounded border border-[#24324D] bg-[#070A12] px-2 py-1 text-amber-300"
                    />
                  </label>

                  <label
                    title="Forward valuation horizon slider (days elapsed from today toward expiration)"
                    className="flex items-center gap-1.5 text-slate-300"
                  >
                    <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                      Horizon T+{position.horizonDays.toFixed(0)}d
                    </span>
                    <input
                      aria-label="Valuation Horizon Days Elapsed"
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

                  <label
                    title="Parallel implied volatility shock across all option legs (percentage vol points)"
                    className="flex items-center gap-1.5 text-slate-300"
                  >
                    <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
                      IV Shock {position.volShift >= 0 ? '+' : ''}
                      {(position.volShift * 100).toFixed(0)}v
                    </span>
                    <input
                      aria-label="Parallel Implied Volatility Shock"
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
                  <ToggleChip
                    label="T+0"
                    tip="Toggle today's pre-expiry theoretical P&L curve"
                    active={showT0}
                    onClick={() => setShowT0((v) => !v)}
                    color="cyan"
                  />
                  <ToggleChip
                    label="T+k"
                    tip="Toggle forward horizon / volatility-shocked P&L curve"
                    active={showHorizon}
                    onClick={() => setShowHorizon((v) => !v)}
                    color="emerald"
                  />
                  <ToggleChip
                    label="PDF Bell"
                    tip="Toggle lognormal terminal price probability density overlay"
                    active={showDensity}
                    onClick={() => setShowDensity((v) => !v)}
                    color="sky"
                  />
                  <button
                    disabled={!hasCap(policy, PAYOFF_CAP.WHAT_IF_OVERLAY)}
                    title="Freeze current strategy as a purple dashed baseline to compare roll adjustments"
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
                  <span className="flex items-center gap-1.5 text-slate-200">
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
                    <span className="h-0.5 w-4 bg-cyan-400" /> T+0 Today ({formatMoney(report?.spotPnlNow)} at spot)
                  </span>
                  {showHorizon && position.horizonDays > 0 && (
                    <span className="flex items-center gap-1.5 text-emerald-300">
                      <span className="h-0.5 w-4 border-t border-dashed border-emerald-400" /> T+{position.horizonDays.toFixed(0)}d Horizon
                    </span>
                  )}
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
                title="Initial net credit (+) or debit (-) at entry after configured execution fees"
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
                title="Exact analytical maximum profit across the terminal underlying price domain"
                value={formatExtremum(
                  report?.frontExpiryAnalysis?.extrema.maxProfit ?? report?.extrema?.maxProfit,
                )}
                accent="text-emerald-300"
              />
              <MetricMini
                label="Max Loss"
                title="Exact analytical worst-case loss across the terminal underlying price domain"
                value={formatExtremum(
                  report?.frontExpiryAnalysis?.extrema.maxLoss ?? report?.extrema?.maxLoss,
                )}
                accent="text-rose-300"
              />
              <MetricMini
                label="Breakeven(s)"
                title="Exact underlying spot price(s) where net expiration P&L equals $0.00"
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
                title="Analytical Probability of Profit (%) and risk-neutral Expected Value ($) under lognormal density"
                value={
                  report?.riskAnalytics
                    ? `${(report.riskAnalytics.probabilityOfProfit * 100).toFixed(1)}% · ${formatMoney(report.riskAnalytics.expectedValue)}`
                    : 'Locked (RBAC)'
                }
                accent={report?.riskAnalytics ? 'text-cyan-300' : 'text-slate-500'}
              />
              <MetricMini
                label="Active Margin / VaR95"
                title="Active collateral requirement (CBOE Rule 10.3 Reg-T or TIMS Portfolio Margin) and 95% Value-at-Risk"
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
                        title={GREEK_TOOLTIPS[g.k]}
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
              onChangePosition={updatePosition}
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
            onChangePosition={updatePosition}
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
              setPresetName('Custom');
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
  tip: string;
  active: boolean;
  onClick: () => void;
  color: 'cyan' | 'emerald' | 'sky';
}> = ({ label, tip, active, onClick, color }) => {
  const styles = {
    cyan: active ? 'border-cyan-500/50 bg-cyan-500/20 text-cyan-300' : 'border-[#24324D] bg-[#070A12] text-slate-400',
    emerald: active ? 'border-emerald-500/50 bg-emerald-500/20 text-emerald-300' : 'border-[#24324D] bg-[#070A12] text-slate-400',
    sky: active ? 'border-sky-500/50 bg-sky-500/20 text-sky-300' : 'border-[#24324D] bg-[#070A12] text-slate-400',
  };
  return (
    <button title={tip} onClick={onClick} className={`rounded border px-2 py-1 text-xs transition ${styles[color]}`}>
      {label}
    </button>
  );
};

export default App;
