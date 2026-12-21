import React, { useEffect, useMemo, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  ArrowRightLeft,
  Check,
  CheckCircle2,
  Code2,
  Copy,
  Cpu,
  Download,
  Lock,
  Plus,
  Receipt,
  RefreshCw,
  Scale,
  Send,
  ShieldAlert,
  Trash2,
  Upload,
} from 'lucide-react';
import { CAPABILITY_LABELS, PAYOFF_CAP, hasCap } from '../entitlements';
import type {
  EntitlementPolicy,
  Extremum,
  FeeModel,
  FeeSchedule,
  MarginSummary,
  MarketChainSnapshot,
  MatrixAxisMode,
  OptionLegSpec,
  OptionRight,
  RiskAlert,
  SeatTier,
  Side,
  StrategyAnalysisReport,
  StrategyPosition,
  UnderlyingKind,
  VenueRoutingReport,
  WasmBenchRow,
} from '../types';
import {
  evaluateScenarioMatrixWasm,
  exportGreeksInteropWasm,
  importGreeksInteropWasm,
  normalizeRatiosWasm,
  runWasmMicrobenchmark,
} from '../wasmClient';
import { BenchScaleCanvas, MarginShockCanvas, PayoffChartCanvas } from './PayoffCanvas';

export function formatDurationNs(ns: number): string {
  if (!Number.isFinite(ns) || ns <= 0) return '0 ns';
  if (ns < 1000) return `${Math.round(ns)} ns`;
  const us = ns / 1000;
  if (us < 1000) return `${us < 100 ? us.toFixed(1) : Math.round(us)} µs`;
  return `${(us / 1000).toFixed(2)} ms`;
}

export function formatMoney(v: number | null | undefined, digits?: number): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '--';
  const clean = Math.abs(v) < 0.005 ? 0 : v;
  const resolvedDigits = digits ?? (Math.abs(clean - Math.round(clean)) >= 0.005 ? 2 : 0);
  const sign = clean < 0 ? '-' : '';
  return `${sign}$${Math.abs(clean).toLocaleString('en-US', {
    minimumFractionDigits: resolvedDigits,
    maximumFractionDigits: resolvedDigits,
  })}`;
}

export function formatExtremum(e: Extremum | null | undefined): string {
  if (!e) return '--';
  if (e.kind === 'unlimited') return 'Unlimited';
  return formatMoney(e.pnl);
}

export function formatBreakevenSpot(spot: number): string {
  if (!Number.isFinite(spot)) return '--';
  const hasSubCent = Math.abs(spot * 100 - Math.round(spot * 100)) >= 0.05;
  return spot.toLocaleString('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: hasSubCent ? 3 : 2,
    useGrouping: false,
  });
}

const DraftNumericInput: React.FC<{
  ariaLabel: string;
  value: number;
  min?: number;
  step?: number;
  integer?: boolean;
  onCommit: (next: number) => void;
  className?: string;
  title?: string;
}> = ({ ariaLabel, value, min = 0, step = 0.05, integer = false, onCommit, className = '', title }) => {
  const [draft, setDraft] = useState<string>(String(value));
  const [focused, setFocused] = useState(false);

  useEffect(() => {
    if (!focused) {
      setDraft(String(value));
    }
  }, [value, focused]);

  const commitValue = (raw: string) => {
    const parsed = Number(raw);
    if (!Number.isFinite(parsed) || raw.trim() === '') {
      setDraft(String(value));
      return;
    }
    const clamped = Math.max(min, integer ? Math.round(parsed) : parsed);
    setDraft(String(clamped));
    onCommit(clamped);
  };

  return (
    <input
      aria-label={ariaLabel}
      title={title}
      type="number"
      min={min}
      step={step}
      value={draft}
      onFocus={() => setFocused(true)}
      onBlur={() => {
        setFocused(false);
        commitValue(draft);
      }}
      onChange={(e) => {
        const nextStr = e.target.value;
        setDraft(nextStr);
        const parsed = Number(nextStr);
        if (nextStr.trim() !== '' && Number.isFinite(parsed) && parsed >= min) {
          onCommit(integer ? Math.round(parsed) : parsed);
        }
      }}
      className={className}
    />
  );
};

export const FeeScheduleControl: React.FC<{
  fees: FeeSchedule;
  totalLegCount: number;
  hasUnderlyingLegs: boolean;
  totalFees: number;
  onChange: (next: FeeSchedule) => void;
}> = ({ fees, totalLegCount, hasUnderlyingLegs, totalFees, onChange }) => {
  const showContract = fees.model === 'perContract' || fees.model === 'perContractAndOrder';
  const showOrder = fees.model === 'perOrder' || fees.model === 'perContractAndOrder';

  return (
    <div className="flex flex-wrap items-center gap-1.5 rounded-lg border border-[#24324D] bg-[#070A12] px-2 py-1 text-xs">
      <label
        title="Execution, clearing, and ORF commission fee schedule model"
        className="flex items-center gap-1"
      >
        <Receipt className="h-3.5 w-3.5 text-cyan-400" />
        <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
          Fees
        </span>
        <select
          aria-label="Fee Schedule Model"
          value={fees.model}
          onChange={(e) => onChange({ ...fees, model: e.target.value as FeeModel })}
          className="bg-transparent text-xs font-medium text-slate-200 outline-none"
        >
          <option value="none" className="bg-[#0E1422]">
            Off
          </option>
          <option value="perContract" className="bg-[#0E1422]">
            Per Contract
          </option>
          <option value="perOrder" className="bg-[#0E1422]">
            Per Order
          </option>
          <option value="perContractAndOrder" className="bg-[#0E1422]">
            Contract + Order
          </option>
        </select>
      </label>

      {showContract && (
        <label
          title="Commission + exchange/clearing/ORF fee per option contract ($)"
          className="flex items-center gap-1 border-l border-[#1C263B] pl-2 text-[11px] text-slate-400"
        >
          <span>$/ct</span>
          <DraftNumericInput
            ariaLabel="Fee per option contract"
            title="Commission + clearing/ORF fee per option contract ($)"
            value={fees.perOptionContract}
            min={0}
            step={0.05}
            onCommit={(perOptionContract) => onChange({ ...fees, perOptionContract })}
            className="mono tabular w-16 rounded border border-[#24324D] bg-[#0E1422] px-2 py-0.5 text-cyan-300 outline-none focus:border-cyan-500/60"
          />
        </label>
      )}

      {showContract && hasUnderlyingLegs && (
        <label
          title="Execution fee per equity share or futures contract ($)"
          className="flex items-center gap-1 border-l border-[#1C263B] pl-2 text-[11px] text-slate-400"
        >
          <span>$/unit</span>
          <DraftNumericInput
            ariaLabel="Fee per share or future"
            title="Execution fee per share or futures contract ($)"
            value={fees.perShareOrFuture}
            min={0}
            step={0.005}
            onCommit={(perShareOrFuture) => onChange({ ...fees, perShareOrFuture })}
            className="mono tabular w-16 rounded border border-[#24324D] bg-[#0E1422] px-2 py-0.5 text-cyan-300 outline-none focus:border-cyan-500/60"
          />
        </label>
      )}

      {showOrder && (
        <>
          <label
            title="Flat ticket / order surcharge applied per order ($)"
            className="flex items-center gap-1 border-l border-[#1C263B] pl-2 text-[11px] text-slate-400"
          >
            <span>$/ord</span>
            <DraftNumericInput
              ariaLabel="Fee per order"
              title="Flat ticket / order surcharge applied per order ($)"
              value={fees.perOrderFee}
              min={0}
              step={0.25}
              onCommit={(perOrderFee) => onChange({ ...fees, perOrderFee })}
              className="mono tabular w-16 rounded border border-[#24324D] bg-[#0E1422] px-2 py-0.5 text-amber-300 outline-none focus:border-amber-500/60"
            />
          </label>
          <label
            title="Number of separate orders/tickets (1 atomic COB spread vs N legged tickets)"
            className="flex items-center gap-1 border-l border-[#1C263B] pl-2 text-[11px] text-slate-400"
          >
            <span>Orders</span>
            <DraftNumericInput
              ariaLabel="Number of orders"
              title="Separate tickets/orders (e.g. 1 atomic COB spread vs N legged tickets, or 2x round-trip)"
              value={fees.orderCount}
              min={0}
              step={1}
              integer={true}
              onCommit={(orderCount) => onChange({ ...fees, orderCount })}
              className="mono tabular w-14 rounded border border-[#24324D] bg-[#0E1422] px-2 py-0.5 text-center text-amber-300 outline-none focus:border-amber-500/60"
            />
          </label>
          {totalLegCount > 1 && (
            <button
              type="button"
              onClick={() =>
                onChange({
                  ...fees,
                  orderCount: fees.orderCount === totalLegCount ? 1 : totalLegCount,
                })
              }
              title={
                fees.orderCount === totalLegCount
                  ? 'Reset to 1 atomic Complex Order Book (COB) ticket'
                  : `Set Orders = ${totalLegCount} (one ticket per leg)`
              }
              className="mono rounded border border-[#24324D] bg-[#0E1422] px-1.5 py-0.5 text-[10px] text-slate-300 hover:border-cyan-500/40 hover:text-cyan-300"
            >
              {fees.orderCount === totalLegCount ? '1 COB' : `=Legs (${totalLegCount})`}
            </button>
          )}
        </>
      )}

      {fees.model !== 'none' && (
        <span className="mono border-l border-[#1C263B] pl-2 text-[11px] font-semibold text-amber-300">
          = {formatMoney(totalFees, 2)}
        </span>
      )}
    </div>
  );
};

export const LockedFeatureBanner: React.FC<{
  capability: string;
  description: string;
}> = ({ capability, description }) => (
  <div className="flex flex-col items-center justify-center rounded-xl border border-amber-500/30 bg-[#0E1422] p-8 text-center">
    <Lock className="mb-3 h-7 w-7 text-amber-400" />
    <div className="text-sm font-semibold text-slate-200">
      Locked by OMS Seat Entitlement Policy
    </div>
    <p className="mt-1 max-w-md text-xs text-slate-400">{description}</p>
    <span className="mono mt-3 rounded border border-amber-500/40 bg-amber-500/10 px-2.5 py-1 text-[11px] text-amber-300">
      Required capability: {capability}
    </span>
  </div>
);

export const PayoffBlotterWidget: React.FC<{
  position: StrategyPosition;
  policy: EntitlementPolicy;
  venueReport: VenueRoutingReport | null;
  totalFees?: number;
  showFeeSchedule?: boolean;
  embedBuilderControls?: {
    symbol: string;
    markets: { id: string; label: string }[];
    presetName: string;
    presets: { id: string; label: string }[];
    onSelectMarket: (sym: string) => void;
    onSelectPreset: (preset: string) => void;
    onSyncToGreeks: () => void;
    broadcastFlash: boolean;
  };
  onChangePosition: (next: StrategyPosition) => void;
}> = ({
  position,
  policy,
  venueReport,
  totalFees = 0,
  showFeeSchedule = false,
  embedBuilderControls,
  onChangePosition,
}) => {
  const totalLegs = position.optionLegs.length + position.underlyingLegs.length;
  const maxAllowed = Math.min(
    policy.maxLegs,
    hasCap(policy, PAYOFF_CAP.FLOOR_PAR_QOO) ? policy.maxLegs : 16,
  );
  const canAddLeg = totalLegs < maxAllowed;

  const addOptionLeg = () => {
    if (!canAddLeg) return;
    const baseStrike = Math.round(position.spot);
    const tau = position.optionLegs[0]?.timeToExpiryYears ?? 30 / 365;
    const expIso = position.optionLegs[0]?.expirationIso ?? '2027-01-05';
    const nextLeg: OptionLegSpec = {
      contractId: `${position.symbol}-${expIso}-${baseStrike}C`,
      right: 'Call',
      side: 'Long',
      exerciseStyle: 'American',
      strike: baseStrike,
      expirationIso: expIso,
      timeToExpiryYears: tau,
      ratio: 1,
      multiplier: position.underlyingClass === 'futures' ? 50 : 100,
      cashInLieu: 0,
      bid: 2.5,
      ask: 2.6,
      entryPrice: 2.6,
      impliedVolatility: position.historicalVolatility || 0.2,
    };
    onChangePosition({
      ...position,
      optionLegs: [...position.optionLegs, nextLeg],
    });
  };

  const addUnderlyingLeg = (kind: UnderlyingKind) => {
    if (!canAddLeg) return;
    onChangePosition({
      ...position,
      underlyingLegs: [
        ...position.underlyingLegs,
        {
          symbol: position.symbol,
          kind,
          side: 'Long',
          units: kind === 'Future' ? 1 : 100,
          multiplier: kind === 'Future' ? 50 : 1,
          entryPrice: position.spot,
          bid: position.spot,
          ask: position.spot,
        },
      ],
    });
  };

  const flipAllSides = () => {
    onChangePosition({
      ...position,
      optionLegs: position.optionLegs.map((l) => ({
        ...l,
        side: l.side === 'Long' ? 'Short' : 'Long',
        entryPrice: l.side === 'Long' ? l.bid || l.entryPrice : l.ask || l.entryPrice,
      })),
      underlyingLegs: position.underlyingLegs.map((u) => ({
        ...u,
        side: u.side === 'Long' ? 'Short' : 'Long',
      })),
    });
  };

  return (
    <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-xs font-semibold tracking-wider text-slate-300 uppercase">
            Multi-Leg Strategy Builder &amp; Blotter
          </h2>
          <span
            title="Current leg count vs maximum legs permitted by active OMS seat entitlement"
            className="mono rounded border border-[#24324D] bg-[#070A12] px-2 py-0.5 text-[11px] text-cyan-300"
          >
            {totalLegs} / {maxAllowed} Legs
          </span>
          {venueReport && venueReport.gcdFactor > 1 && (
            <button
              onClick={() => onChangePosition(normalizeRatiosWasm(position))}
              className="flex items-center gap-1 rounded border border-amber-500/40 bg-amber-500/10 px-2 py-0.5 text-[11px] text-amber-300 hover:bg-amber-500/20"
              title="Reduce reducible leg ratios by greatest common divisor and fold into Package Qty"
            >
              <Scale className="h-3 w-3" />
              GCD /{venueReport.gcdFactor} ({venueReport.canonicalRatioSignature})
            </button>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            disabled={!canAddLeg}
            onClick={addOptionLeg}
            title="Append a new Option leg at ATM strike"
            className="flex items-center gap-1 rounded border border-cyan-500/40 bg-cyan-500/15 px-2.5 py-1 text-xs font-medium text-cyan-300 hover:bg-cyan-500/25 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" /> Option
          </button>
          <button
            disabled={!canAddLeg}
            onClick={() => addUnderlyingLeg('Equity')}
            title="Append a 100-share Spot Equity leg (for Covered Call, Collar, or Married Put)"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#121A2B] px-2 py-1 text-xs text-slate-300 hover:border-cyan-500/40 disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" /> Equity
          </button>
          <button
            disabled={!canAddLeg}
            onClick={() => addUnderlyingLeg('Future')}
            title="Append an underlying Futures contract leg"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#121A2B] px-2 py-1 text-xs text-slate-300 hover:border-cyan-500/40 disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" /> Future
          </button>
          <button
            onClick={flipAllSides}
            title="Invert Long <-> Short sides across all legs"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#121A2B] px-2 py-1 text-xs text-slate-300 hover:text-cyan-300"
          >
            <ArrowRightLeft className="h-3 w-3" /> Flip
          </button>
          <button
            onClick={() =>
              onChangePosition({ ...position, optionLegs: [], underlyingLegs: [] })
            }
            title="Remove all option and underlying legs"
            className="flex items-center gap-1 rounded border border-rose-500/30 bg-rose-500/10 px-2 py-1 text-xs text-rose-300 hover:bg-rose-500/20"
          >
            <Trash2 className="h-3 w-3" /> Clear
          </button>
        </div>
      </div>

      {embedBuilderControls && (
        <div className="mb-3 flex flex-wrap items-center gap-2 rounded-lg border border-[#1C263B] bg-[#0A0F1C] p-2 text-xs">
          <label
            title="Select underlying market chain"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1"
          >
            <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
              Market
            </span>
            <select
              aria-label="Market Symbol"
              value={embedBuilderControls.symbol}
              onChange={(e) => embedBuilderControls.onSelectMarket(e.target.value)}
              className="bg-transparent text-slate-200 outline-none"
            >
              {embedBuilderControls.markets.map((m) => (
                <option key={m.id} value={m.id} className="bg-[#0E1422]">
                  {m.id}
                </option>
              ))}
            </select>
          </label>

          <label
            title="Compose a canonical multi-leg options strategy template"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1"
          >
            <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
              Strategy
            </span>
            <select
              aria-label="Strategy Preset"
              value={embedBuilderControls.presetName}
              onChange={(e) => {
                if (e.target.value !== 'Custom') {
                  embedBuilderControls.onSelectPreset(e.target.value);
                }
              }}
              className="bg-transparent font-medium text-cyan-300 outline-none"
            >
              {embedBuilderControls.presetName === 'Custom' && (
                <option value="Custom" className="bg-[#0E1422]">
                  Custom / Synced Strategy
                </option>
              )}
              {embedBuilderControls.presets.map((p) => (
                <option key={p.id} value={p.id} className="bg-[#0E1422]">
                  {p.label}
                </option>
              ))}
            </select>
          </label>

          <label
            title="Underlying reference spot price ($)"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2 py-1"
          >
            <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
              Spot $
            </span>
            <input
              aria-label="Underlying Spot Price"
              type="number"
              step={position.spot > 1000 ? 5 : 0.5}
              value={position.spot}
              onChange={(e) =>
                onChangePosition({ ...position, spot: Math.max(0.01, Number(e.target.value)) })
              }
              className="mono w-16 bg-transparent font-semibold text-amber-300 outline-none"
            />
          </label>

          <label
            title="Strategy package quantity multiplier across all legs"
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
                onChangePosition({
                  ...position,
                  packageQuantity: Math.max(1, Number(e.target.value)),
                })
              }
              className="mono w-10 bg-transparent text-center text-cyan-300 outline-none"
            />
          </label>

          <button
            type="button"
            disabled={position.optionLegs.length === 0}
            onClick={embedBuilderControls.onSyncToGreeks}
            title="Broadcast and persist current strategy legs back to Options Greeks Engine"
            className="ml-auto flex items-center gap-1 rounded border border-cyan-500/40 bg-cyan-500/15 px-2.5 py-1 font-medium text-cyan-300 hover:bg-cyan-500/25 disabled:opacity-40"
          >
            {embedBuilderControls.broadcastFlash ? (
              <Check className="h-3.5 w-3.5" />
            ) : (
              <Send className="h-3.5 w-3.5" />
            )}
            {embedBuilderControls.broadcastFlash ? 'Synced!' : 'Sync \u2192 Greeks'}
          </button>
        </div>
      )}

      {showFeeSchedule && (
        <div className="mb-3">
          <FeeScheduleControl
            fees={position.fees}
            totalLegCount={totalLegs}
            hasUnderlyingLegs={position.underlyingLegs.length > 0}
            totalFees={totalFees}
            onChange={(fees) => onChangePosition({ ...position, fees })}
          />
        </div>
      )}

      {!canAddLeg && (
        <div className="mb-2 flex items-center gap-1.5 rounded border border-amber-500/30 bg-amber-500/10 px-3 py-1.5 text-[11px] text-amber-300">
          <Lock className="h-3.5 w-3.5 shrink-0" />
          <span>
            Seat tier <span className="mono font-semibold">{policy.tier}</span> caps positions at{' '}
            <span className="mono font-semibold">{maxAllowed}</span> legs. Switch seat entitlement to add more legs.
          </span>
        </div>
      )}

      <div className="max-h-[300px] overflow-auto rounded-lg border border-[#1C263B]">
        <table className="w-full text-left text-xs">
          <thead className="sticky top-0 bg-[#0A0F1C] text-[11px] tracking-wider text-slate-400 uppercase">
            <tr>
              <th className="px-2.5 py-2" title="Leg index">#</th>
              <th className="px-2.5 py-2" title="Instrument asset class (Option, Equity, or Future)">Class</th>
              <th className="px-2.5 py-2" title="Position direction: Long (Buy) or Short (Write/Sell)">Side</th>
              <th className="px-2.5 py-2" title="Option right: Call or Put (Spot for underlying)">Right</th>
              <th className="px-2.5 py-2" title="Option strike price K ($) or underlying entry price ($)">Strike / Entry</th>
              <th className="px-2.5 py-2" title="Contract ratio per package (options) or share/contract units (underlying)">Ratio / Units</th>
              <th className="px-2.5 py-2" title="Deliverable contract multiplier (e.g. 100 shares/contract, 50x ES)">Mult</th>
              <th className="px-2.5 py-2" title="Option best Bid quote ($)">Bid</th>
              <th className="px-2.5 py-2" title="Option best Ask quote ($)">Ask</th>
              <th className="px-2.5 py-2" title="Days to expiration">DTE</th>
              <th className="px-2.5 py-2" title="Leg annualized Implied Volatility (%) for T+n valuation">IV %</th>
              <th className="px-2.5 py-2" title="Remove leg">
                <span className="sr-only">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[#151E31]">
            {position.optionLegs.map((leg, idx) => (
              <tr key={`opt-${idx}`} className="hover:bg-[#131B2E]/60">
                <td className="mono px-2.5 py-1.5 text-slate-400">{idx + 1}</td>
                <td className="px-2.5 py-1.5 text-cyan-300">Opt</td>
                <td className="px-2.5 py-1.5">
                  <select
                    aria-label={`Option leg ${idx + 1} side`}
                    value={leg.side}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      const side = e.target.value as Side;
                      next[idx] = {
                        ...leg,
                        side,
                        entryPrice: side === 'Long' ? leg.ask || leg.entryPrice : leg.bid || leg.entryPrice,
                      };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className={`mono rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-xs ${
                      leg.side === 'Long' ? 'text-emerald-300' : 'text-rose-300'
                    }`}
                  >
                    <option value="Long">Long</option>
                    <option value="Short">Short</option>
                  </select>
                </td>
                <td className="px-2.5 py-1.5">
                  <select
                    aria-label={`Option leg ${idx + 1} right`}
                    value={leg.right}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      next[idx] = { ...leg, right: e.target.value as OptionRight };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-xs text-slate-200"
                  >
                    <option value="Call">Call</option>
                    <option value="Put">Put</option>
                  </select>
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Option leg ${idx + 1} strike price`}
                    type="number"
                    step="0.5"
                    value={leg.strike}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      next[idx] = { ...leg, strike: Number(e.target.value) };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono w-20 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-200"
                  />
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Option leg ${idx + 1} contract ratio`}
                    type="number"
                    min={1}
                    value={leg.ratio}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      next[idx] = { ...leg, ratio: Math.max(1, Number(e.target.value)) };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono w-14 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-200"
                  />
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Option leg ${idx + 1} contract multiplier`}
                    type="number"
                    min={1}
                    value={leg.multiplier}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      next[idx] = { ...leg, multiplier: Math.max(1, Number(e.target.value)) };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono w-16 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-300"
                  />
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Option leg ${idx + 1} bid price`}
                    type="number"
                    step="0.05"
                    value={leg.bid}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      const bid = Number(e.target.value);
                      next[idx] = {
                        ...leg,
                        bid,
                        entryPrice: leg.side === 'Short' ? bid : leg.entryPrice,
                      };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono w-16 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-300"
                  />
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Option leg ${idx + 1} ask price`}
                    type="number"
                    step="0.05"
                    value={leg.ask}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      const ask = Number(e.target.value);
                      next[idx] = {
                        ...leg,
                        ask,
                        entryPrice: leg.side === 'Long' ? ask : leg.entryPrice,
                      };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono w-16 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-300"
                  />
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Option leg ${idx + 1} days to expiration`}
                    type="number"
                    min={0}
                    step={1}
                    value={Math.round(leg.timeToExpiryYears * 365)}
                    onChange={(e) => {
                      const days = Math.max(0, Number(e.target.value));
                      const next = [...position.optionLegs];
                      next[idx] = {
                        ...leg,
                        timeToExpiryYears: days / 365,
                        expirationIso: `${days}D`,
                      };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono w-14 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-300"
                  />
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Option leg ${idx + 1} implied volatility percent`}
                    type="number"
                    min={1}
                    step={0.5}
                    value={Number(((leg.impliedVolatility ?? position.historicalVolatility) * 100).toFixed(1))}
                    onChange={(e) => {
                      const next = [...position.optionLegs];
                      next[idx] = {
                        ...leg,
                        impliedVolatility: Math.max(0.01, Number(e.target.value) / 100),
                      };
                      onChangePosition({ ...position, optionLegs: next });
                    }}
                    className="mono w-14 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-cyan-300"
                  />
                </td>
                <td className="px-2.5 py-1.5 text-right">
                  <button
                    type="button"
                    aria-label={`Remove option leg ${idx + 1}`}
                    onClick={() =>
                      onChangePosition({
                        ...position,
                        optionLegs: position.optionLegs.filter((_, i) => i !== idx),
                      })
                    }
                    className="text-slate-400 hover:text-rose-400"
                    title="Remove leg"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </td>
              </tr>
            ))}

            {position.underlyingLegs.map((und, idx) => (
              <tr key={`und-${idx}`} className="bg-[#0B1221] hover:bg-[#131B2E]/60">
                <td className="mono px-2.5 py-1.5 text-slate-400">
                  {position.optionLegs.length + idx + 1}
                </td>
                <td className="px-2.5 py-1.5 text-amber-300">{und.kind}</td>
                <td className="px-2.5 py-1.5">
                  <select
                    aria-label={`Underlying leg ${idx + 1} side`}
                    value={und.side}
                    onChange={(e) => {
                      const next = [...position.underlyingLegs];
                      next[idx] = { ...und, side: e.target.value as Side };
                      onChangePosition({ ...position, underlyingLegs: next });
                    }}
                    className={`mono rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-xs ${
                      und.side === 'Long' ? 'text-emerald-300' : 'text-rose-300'
                    }`}
                  >
                    <option value="Long">Long</option>
                    <option value="Short">Short</option>
                  </select>
                </td>
                <td className="mono px-2.5 py-1.5 text-slate-400">Spot</td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Underlying leg ${idx + 1} entry price`}
                    type="number"
                    step="0.25"
                    value={und.entryPrice}
                    onChange={(e) => {
                      const next = [...position.underlyingLegs];
                      next[idx] = { ...und, entryPrice: Number(e.target.value) };
                      onChangePosition({ ...position, underlyingLegs: next });
                    }}
                    className="mono w-20 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-200"
                  />
                </td>
                <td className="px-2.5 py-1.5">
                  <input
                    aria-label={`Underlying leg ${idx + 1} units`}
                    type="number"
                    min={1}
                    value={und.units}
                    onChange={(e) => {
                      const next = [...position.underlyingLegs];
                      next[idx] = { ...und, units: Math.max(1, Number(e.target.value)) };
                      onChangePosition({ ...position, underlyingLegs: next });
                    }}
                    className="mono w-16 rounded border border-[#24324D] bg-[#070A12] px-1.5 py-0.5 text-slate-200"
                  />
                </td>
                <td className="mono px-2.5 py-1.5 text-slate-400">{und.multiplier}</td>
                <td className="px-2.5 py-1.5 text-slate-400">--</td>
                <td className="px-2.5 py-1.5 text-slate-400">--</td>
                <td className="px-2.5 py-1.5 text-slate-400">Perp</td>
                <td className="px-2.5 py-1.5 text-slate-400">--</td>
                <td className="px-2.5 py-1.5 text-right">
                  <button
                    type="button"
                    aria-label={`Remove underlying leg ${idx + 1}`}
                    onClick={() =>
                      onChangePosition({
                        ...position,
                        underlyingLegs: position.underlyingLegs.filter((_, i) => i !== idx),
                      })
                    }
                    className="text-slate-400 hover:text-rose-400"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
};

export const MarginAndAlertsWidget: React.FC<{
  margin: MarginSummary | null;
  alerts: RiskAlert[];
  policy: EntitlementPolicy;
  onToggleMarginMode: () => void;
}> = ({ margin, alerts, policy, onToggleMarginMode }) => {
  const pmAllowed = hasCap(policy, PAYOFF_CAP.MARGIN_PM_TIMS);

  return (
    <div className="space-y-4">
      <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-xs font-semibold tracking-wider text-slate-300 uppercase">
              Collateral, Reg-T &amp; TIMS Portfolio Margin
            </h2>
            <p className="text-[11px] text-slate-400">
              {margin ? margin.regTClassification : 'Margin module locked'}
            </p>
          </div>
          <button
            disabled={!pmAllowed}
            onClick={onToggleMarginMode}
            className="flex items-center gap-1.5 rounded border border-cyan-500/40 bg-cyan-500/10 px-2.5 py-1 text-xs text-cyan-300 hover:bg-cyan-500/20 disabled:cursor-not-allowed disabled:opacity-40"
          >
            {!pmAllowed && <Lock className="h-3 w-3 text-amber-400" />}
            Mode: {margin?.activeMode === 'portfolioMarginTims' ? 'Portfolio Margin (TIMS)' : 'Strategy Reg-T'}
          </button>
        </div>

        {margin ? (
          <>
            <div className="mb-4 grid grid-cols-2 gap-2.5 sm:grid-cols-5">
              <MetricMini label="Reg-T Margin" value={formatMoney(margin.regTMargin)} accent="text-amber-300" />
              <MetricMini
                label="TIMS PM Margin"
                value={pmAllowed ? formatMoney(margin.portfolioMargin) : 'Locked'}
                accent={pmAllowed ? 'text-cyan-300' : 'text-slate-500'}
              />
              <MetricMini label="Buying Power Eff." value={formatMoney(margin.buyingPowerEffect)} />
              <MetricMini
                label="Return on Margin"
                value={margin.returnOnMarginPct !== null ? `${margin.returnOnMarginPct.toFixed(1)}%` : 'Unbounded'}
                accent="text-emerald-300"
              />
              <MetricMini
                label="PM Capital Relief"
                value={pmAllowed ? `${margin.pmSavingsPct.toFixed(1)}%` : 'Reg-T Only'}
                accent="text-emerald-300"
              />
            </div>
            <MarginShockCanvas margin={margin} height={220} />
          </>
        ) : (
          <LockedFeatureBanner
            capability="margin_reg_t"
            description="Active OMS seat policy excludes margin inspection."
          />
        )}
      </div>

      {alerts.length > 0 && (
        <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
          <h2 className="mb-2.5 flex items-center gap-1.5 text-xs font-semibold tracking-wider text-slate-300 uppercase">
            <ShieldAlert className="h-4 w-4 text-amber-400" />
            Desk Pin, Early-Assignment &amp; Structural Alerts ({alerts.length})
          </h2>
          <div className="space-y-2">
            {alerts.map((a, idx) => (
              <div
                key={idx}
                className={`rounded-lg border px-3 py-2 text-xs ${
                  a.severity === 'critical'
                    ? 'border-rose-500/40 bg-rose-500/10 text-rose-200'
                    : a.severity === 'warning'
                      ? 'border-amber-500/40 bg-amber-500/10 text-amber-200'
                      : 'border-cyan-500/30 bg-cyan-500/10 text-cyan-200'
                }`}
              >
                <div className="flex items-center justify-between font-semibold">
                  <span>{a.title}</span>
                  <span className="mono text-[10px] uppercase">{a.contractId}</span>
                </div>
                <p className="mt-0.5 text-[11px] opacity-85">{a.detail}</p>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};

export const VenueRoutingWidget: React.FC<{
  venueReport: VenueRoutingReport | null;
  policy: EntitlementPolicy;
}> = ({ venueReport, policy }) => {
  if (!hasCap(policy, PAYOFF_CAP.VENUE_ROUTING)) {
    return (
      <LockedFeatureBanner
        capability="venue_routing"
        description="Exchange routing validation (Cboe 16/100, BOX 12/QOO, NYSE Pillar, ISE, PHLX, CME UDS) is restricted on DMA Basic seats."
      />
    );
  }
  if (!venueReport) return null;

  return (
    <div className="space-y-4">
      <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-xs font-semibold tracking-wider text-slate-300 uppercase">
              Exchange Multi-Leg Routing &amp; Ratio Validator
            </h2>
            <p className="mt-0.5 text-xs text-cyan-300">{venueReport.recommendedRoute}</p>
          </div>
          <div className="flex flex-wrap items-center gap-2 text-xs">
            <span className="mono rounded border border-[#24324D] bg-[#070A12] px-2.5 py-1 text-slate-300">
              Structure: {venueReport.recognizedStrategy}
            </span>
            <span className="mono rounded border border-[#24324D] bg-[#070A12] px-2.5 py-1 text-emerald-300">
              Ratio Sig: {venueReport.canonicalRatioSignature}
            </span>
          </div>
        </div>

        <p
          className={`mb-3 rounded border px-3 py-1.5 text-[11px] ${
            venueReport.nonConformingLegacyRatio
              ? 'border-amber-500/30 bg-amber-500/10 text-amber-200'
              : 'border-emerald-500/30 bg-emerald-500/10 text-emerald-200'
          }`}
        >
          {venueReport.legacyRatioNote}
        </p>

        <div className="overflow-x-auto rounded-lg border border-[#1C263B]">
          <table className="w-full text-left text-xs">
            <thead className="bg-[#0A0F1C] text-[11px] text-slate-400 uppercase">
              <tr>
                <th className="px-3 py-2">Venue</th>
                <th className="px-3 py-2">Channel</th>
                <th className="px-3 py-2">Max Legs</th>
                <th className="px-3 py-2">Status</th>
                <th className="px-3 py-2">Routing Rule Detail</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#151E31]">
              {venueReport.venues.map((v) => (
                <tr key={v.venueCode} className="hover:bg-[#131B2E]/50">
                  <td className="px-3 py-2 font-medium text-slate-200">{v.venueName}</td>
                  <td className="mono px-3 py-2 text-slate-400">{v.channel}</td>
                  <td className="mono px-3 py-2 text-cyan-300">{v.maxLegs}</td>
                  <td className="px-3 py-2">
                    <span
                      className={`mono inline-flex items-center gap-1 rounded px-2 py-0.5 text-[10px] font-semibold uppercase ${
                        v.status === 'eligibleElectronic'
                          ? 'bg-emerald-500/15 text-emerald-300'
                          : v.status === 'floorExecutionRequired'
                            ? 'bg-amber-500/15 text-amber-300'
                            : 'bg-slate-700/40 text-slate-400'
                      }`}
                    >
                      {v.status === 'eligibleElectronic' && <CheckCircle2 className="h-3 w-3" />}
                      {v.status === 'floorExecutionRequired' && <AlertTriangle className="h-3 w-3" />}
                      {v.status}
                    </span>
                  </td>
                  <td className="px-3 py-2 text-[11px] text-slate-400">{v.note}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      {venueReport.boxFinancing && (
        <div className="rounded-xl border border-cyan-500/30 bg-[#0E1422] p-4">
          <h3 className="mb-2 text-xs font-semibold tracking-wider text-cyan-300 uppercase">
            Box Spread Synthetic Treasury Financing Analyzer
          </h3>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-5">
            <MetricMini
              label="Direction"
              value={venueReport.boxFinancing.isBorrowingShortBox ? 'Short Box (Borrow)' : 'Long Box (Lend)'}
            />
            <MetricMini label="Par Maturity" value={formatMoney(venueReport.boxFinancing.parNotional)} />
            <MetricMini
              label="Implied Yield"
              value={`${(venueReport.boxFinancing.impliedRateCont * 100).toFixed(3)}%`}
              accent="text-cyan-300"
            />
            <MetricMini
              label="Benchmark Rate"
              value={`${(venueReport.boxFinancing.benchmarkRate * 100).toFixed(3)}%`}
            />
            <MetricMini
              label="Spread vs Curve"
              value={`${venueReport.boxFinancing.spreadBps >= 0 ? '+' : ''}${venueReport.boxFinancing.spreadBps.toFixed(1)} bps`}
              accent={venueReport.boxFinancing.spreadBps <= 35 ? 'text-emerald-300' : 'text-amber-300'}
            />
          </div>
        </div>
      )}
    </div>
  );
};

export const ScenarioMatrixWidget: React.FC<{
  position: StrategyPosition;
  marginRef: number;
  policy: EntitlementPolicy;
}> = ({ position, marginRef, policy }) => {
  const [axisMode, setAxisMode] = useState<MatrixAxisMode>('horizonDays');
  const [metric, setMetric] = useState<'pnl' | 'rom' | 'delta' | 'gamma' | 'theta' | 'vega'>('pnl');

  const allowed = hasCap(policy, PAYOFF_CAP.PRE_EXPIRY_TN);

  const matrix = useMemo(() => {
    if (!allowed || (position.optionLegs.length === 0 && position.underlyingLegs.length === 0)) {
      return null;
    }
    const base = position.spot || 100;
    const spotLevels = [-0.08, -0.06, -0.04, -0.02, 0, 0.02, 0.04, 0.06, 0.08].map(
      (pct) => Number((base * (1 + pct)).toFixed(2)),
    );
    const maxDays = Math.max(5, Math.round((position.optionLegs[0]?.timeToExpiryYears ?? 30 / 365) * 365));
    const columnValues =
      axisMode === 'horizonDays'
        ? [0, 0.25, 0.5, 0.75, 1.0].map((f) => Math.round(maxDays * f))
        : [-0.1, -0.05, 0, 0.05, 0.1];
    return evaluateScenarioMatrixWasm(position, axisMode, spotLevels, columnValues, marginRef);
  }, [position, axisMode, marginRef, allowed]);

  if (!allowed) {
    return (
      <LockedFeatureBanner
        capability="pre_expiry_tn"
        description="Spot x Time/Volatility theoretical risk matrix requires T+n valuation entitlement."
      />
    );
  }
  if (!matrix) return null;

  const vals = matrix.cells.map((c) =>
    metric === 'pnl'
      ? c.pnl
      : metric === 'rom'
        ? c.returnOnMarginPct
        : metric === 'delta'
          ? c.delta
          : metric === 'gamma'
            ? c.gamma
            : metric === 'theta'
              ? c.theta
              : c.vega,
  );
  const maxAbs = Math.max(1, ...vals.map((v) => Math.abs(v)));

  return (
    <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-xs font-semibold tracking-wider text-slate-300 uppercase">
          Spot &times; {axisMode === 'horizonDays' ? 'Horizon (Days Elapsed)' : 'Implied Vol Shift'} Matrix
        </h2>
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <label
            title="Select horizontal stress dimension: Time Decay (T+k days) or Implied Volatility Shock"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#070A12] px-2 py-1"
          >
            <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
              X-Axis
            </span>
            <select
              aria-label="Scenario Matrix Horizontal Axis"
              value={axisMode}
              onChange={(e) => setAxisMode(e.target.value as MatrixAxisMode)}
              className="bg-transparent text-slate-200 outline-none"
            >
              <option value="horizonDays" className="bg-[#0E1422]">Time Decay (T+k)</option>
              <option value="volShift" className="bg-[#0E1422]">IV Shock (&Delta;&sigma;)</option>
            </select>
          </label>
          <label
            title="Select cell value output metric across the Spot x Time/IV matrix"
            className="flex items-center gap-1 rounded border border-[#24324D] bg-[#070A12] px-2 py-1"
          >
            <span className="text-[10px] font-semibold tracking-wider text-slate-400 uppercase">
              Metric
            </span>
            <select
              aria-label="Scenario Matrix Output Metric"
              value={metric}
              onChange={(e) => setMetric(e.target.value as typeof metric)}
              className="bg-transparent text-cyan-300 outline-none"
            >
              <option value="pnl" className="bg-[#0E1422]">$ P&amp;L</option>
              <option value="rom" className="bg-[#0E1422]">Return on Margin %</option>
              <option value="delta" className="bg-[#0E1422]">Portfolio Delta</option>
              <option value="gamma" className="bg-[#0E1422]">Portfolio Gamma</option>
              <option value="theta" className="bg-[#0E1422]">Portfolio Theta</option>
              <option value="vega" className="bg-[#0E1422]">Portfolio Vega</option>
            </select>
          </label>
        </div>
      </div>

      <div className="overflow-x-auto rounded-lg border border-[#1C263B]">
        <table className="w-full text-center text-xs">
          <thead className="bg-[#0A0F1C] text-[11px] text-slate-400">
            <tr>
              <th className="px-3 py-2 text-left">Underlying Spot</th>
              {matrix.columnValues.map((cv, ci) => (
                <th key={ci} className="mono px-3 py-2">
                  {axisMode === 'horizonDays'
                    ? `T+${cv}d`
                    : `${cv >= 0 ? '+' : ''}${(cv * 100).toFixed(0)}v`}
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y divide-[#151E31]">
            {matrix.spotLevels.map((sLvl, ri) => (
              <tr key={ri}>
                <td className="mono bg-[#0A0F1C]/60 px-3 py-2 text-left font-medium text-slate-200">
                  ${sLvl.toFixed(2)}
                </td>
                {matrix.columnValues.map((_, ci) => {
                  const cell = matrix.cells.find((c) => c.rowIdx === ri && c.colIdx === ci)!;
                  const val =
                    metric === 'pnl'
                      ? cell.pnl
                      : metric === 'rom'
                        ? cell.returnOnMarginPct
                        : metric === 'delta'
                          ? cell.delta
                          : metric === 'gamma'
                            ? cell.gamma
                            : metric === 'theta'
                              ? cell.theta
                              : cell.vega;
                  const intensity = Math.min(0.45, (Math.abs(val) / maxAbs) * 0.45);
                  const bg =
                    metric === 'pnl' || metric === 'rom'
                      ? val >= 0
                        ? `rgba(16, 185, 129, ${intensity})`
                        : `rgba(244, 63, 94, ${intensity})`
                      : `rgba(6, 182, 212, ${intensity * 0.8})`;
                  return (
                    <td
                      key={ci}
                      style={{ backgroundColor: bg }}
                      className="mono px-3 py-2 font-medium text-slate-100"
                    >
                      {metric === 'pnl'
                        ? formatMoney(val)
                        : metric === 'rom'
                          ? `${val.toFixed(1)}%`
                          : val.toFixed(2)}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
};

export const OmsEmbedDemoView: React.FC<{
  chain: MarketChainSnapshot;
  position: StrategyPosition;
  report: StrategyAnalysisReport | null;
  policy: EntitlementPolicy;
  onChangePosition: (next: StrategyPosition) => void;
  onChangePolicy: (next: EntitlementPolicy) => void;
  onViewportChange?: (vp: import('../types').ViewportRect) => void;
}> = ({ chain, position, report, policy, onChangePosition, onChangePolicy, onViewportChange }) => {
  const [selectedWidget, setSelectedWidget] = useState<'payoff-chart' | 'blotter' | 'margin' | 'venue' | 'matrix'>('payoff-chart');
  const [codeTab, setCodeTab] = useState<'web' | 'c' | 'csharp'>('web');
  const [copied, setCopied] = useState(false);

  const slice = chain.expiries[0];
  const centerRows = useMemo(() => {
    if (!slice) return [];
    const mid = slice.rows.findIndex((r) => r.strike >= chain.spot);
    const start = Math.max(0, (mid >= 0 ? mid : Math.floor(slice.rows.length / 2)) - 5);
    return slice.rows.slice(start, start + 11);
  }, [slice, chain.spot]);

  const toggleMaskBit = (bit: number) => {
    const nextMask = (policy.payoffMask ^ bit) >>> 0;
    const nextCaps = CAPABILITY_LABELS.filter((c) => (nextMask & c.bit) !== 0).map((c) => c.key);
    onChangePolicy({
      ...policy,
      tier: 'custom',
      payoffMask: nextMask,
      payoffCapabilities: nextCaps,
    });
  };

  const addChainClickLeg = (strike: number, right: OptionRight, side: Side, bid: number, ask: number, iv: number) => {
    if (position.optionLegs.length + position.underlyingLegs.length >= policy.maxLegs) return;
    onChangePosition({
      ...position,
      optionLegs: [
        ...position.optionLegs,
        {
          contractId: `${chain.symbol}-${slice.expirationIso}-${strike}${right === 'Call' ? 'C' : 'P'}`,
          right,
          side,
          exerciseStyle: chain.exerciseStyle,
          strike,
          expirationIso: slice.expirationIso,
          timeToExpiryYears: slice.timeToExpiryYears,
          ratio: 1,
          multiplier: chain.multiplier,
          cashInLieu: 0,
          bid,
          ask,
          entryPrice: side === 'Long' ? ask : bid,
          impliedVolatility: iv,
        },
      ],
    });
  };

  const embedUrl = `?widget=${selectedWidget}&embed=1&tier=${policy.tier}`;
  const snippet =
    codeTab === 'web'
      ? `<iframe src="https://your-oms-host/payoff/${embedUrl}" style="height:190px;width:100%;border:0"></iframe>\n<script>\n  frame.contentWindow.postMessage({ type: 'oms:set-entitlements', policy }, '*');\n  frame.contentWindow.postMessage({ type: 'oms:set-position', position }, '*');\n</script>`
      : codeTab === 'c'
        ? `PayoffEntitlementPolicyC pol = payoff_policy_preset(PAYOFF_TIER_ELECTRONIC_COB);\npayoff_compute_chart_geometry(legs, n, &cfg, &vp, &pol,\n  poly, 256, p_verts, 512, p_lens, 16, l_verts, 512, l_lens, 16, be, 16, &stats);`
        : `var policy = PayoffStudioClient.PresetPolicy(SeatTier.ElectronicCob);\nvar geom = PayoffStudioClient.ComputeChartGeometry(legsSpan, cfg, viewport, policy);\nforeach (var poly in geom.ProfitPolygons) dc.DrawGeometry(EmeraldBrush, null, poly);`;

  return (
    <div className="space-y-4">
      {/* Simulated Desktop OMS Options Chain Header Window */}
      <div className="rounded-xl border border-cyan-500/30 bg-[#0A0F1C] p-4 shadow-[0_0_24px_rgba(6,182,212,0.08)]">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2 border-b border-[#1C263B] pb-2.5">
          <div className="flex items-center gap-2">
            <span className="h-2.5 w-2.5 rounded-full bg-emerald-400" />
            <span className="text-xs font-bold tracking-wider text-slate-100 uppercase">
              Simulated OMS Options Chain Header — Replacing Static Icons with Live Dynamic Payoff
            </span>
          </div>
          <div className="flex items-center gap-2 text-xs">
            <span className="mono rounded border border-[#24324D] bg-[#0E1422] px-2 py-0.5 text-cyan-300">
              {venuePill(report)}
            </span>
            <button
              onClick={() => onChangePosition({ ...position, optionLegs: [], underlyingLegs: [] })}
              className="rounded border border-[#24324D] px-2 py-0.5 text-slate-400 hover:text-rose-300"
            >
              Reset Chain Legs
            </button>
          </div>
        </div>

        {/* Docked Chromeless Widget Banner */}
        <div className="mb-4 grid grid-cols-1 gap-3 rounded-lg border border-[#1C263B] bg-[#070A12] p-2.5 lg:grid-cols-12">
          <div className="h-[185px] lg:col-span-9">
            <PayoffChartCanvas
              report={report}
              position={position}
              showT0={true}
              showHorizon={false}
              showDensity={false}
              showComparison={false}
              compactEmbed={true}
              height={185}
              onViewportChange={onViewportChange}
            />
          </div>
          <div className="flex flex-col justify-between gap-1.5 border-t border-[#1C263B] pt-2 text-xs lg:col-span-3 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-3">
            <div className="flex justify-between">
              <span className="text-slate-400">Net Entry</span>
              <span className="mono font-semibold text-slate-100">
                {formatMoney(report?.netCashFlow)}
              </span>
            </div>
            <div className="flex justify-between">
              <span className="text-slate-400">Max Profit</span>
              <span className="mono font-semibold text-emerald-300">
                {formatExtremum(report?.extrema?.maxProfit)}
              </span>
            </div>
            <div className="flex justify-between">
              <span className="text-slate-400">Max Loss</span>
              <span className="mono font-semibold text-rose-300">
                {formatExtremum(report?.extrema?.maxLoss)}
              </span>
            </div>
            <div className="flex justify-between">
              <span className="text-slate-400">Reg-T Margin</span>
              <span className="mono text-amber-300">
                {formatMoney(report?.margin?.regTMargin)}
              </span>
            </div>
            <div className="flex justify-between">
              <span className="text-slate-400">Active Legs</span>
              <span className="mono text-cyan-300">
                {position.optionLegs.length + position.underlyingLegs.length} / {policy.maxLegs}
              </span>
            </div>
            <p className="text-[10px] text-slate-500">
              Click any <span className="text-rose-300">Bid (Sell)</span> or{' '}
              <span className="text-emerald-300">Ask (Buy)</span> below to add legs dynamically.
            </p>
          </div>
        </div>

        {/* Clickable Options Chain Ladder */}
        {slice && (
          <div className="overflow-x-auto rounded-lg border border-[#1C263B]">
            <table className="w-full text-center text-xs">
              <thead className="bg-[#0E1422] text-[10px] tracking-wider text-slate-400 uppercase">
                <tr>
                  <th className="px-2 py-1.5">Call IV</th>
                  <th className="px-2 py-1.5">Call Bid (Sell)</th>
                  <th className="px-2 py-1.5">Call Ask (Buy)</th>
                  <th className="bg-[#131D33] px-3 py-1.5 text-cyan-300">Strike</th>
                  <th className="px-2 py-1.5">Put Bid (Sell)</th>
                  <th className="px-2 py-1.5">Put Ask (Buy)</th>
                  <th className="px-2 py-1.5">Put IV</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[#151E31]">
                {centerRows.map((row) => {
                  const isAtm = Math.abs(row.strike - chain.spot) < (chain.spot > 1000 ? 15 : 1.5);
                  return (
                    <tr key={row.strike} className={isAtm ? 'bg-amber-500/5' : 'hover:bg-[#131B2E]/50'}>
                      <td className="mono px-2 py-1 text-slate-400">{(row.callIv * 100).toFixed(1)}%</td>
                      <td className="px-2 py-1">
                        <button
                          onClick={() => addChainClickLeg(row.strike, 'Call', 'Short', row.callBid, row.callAsk, row.callIv)}
                          className="mono w-20 rounded border border-rose-500/20 bg-rose-500/10 px-2 py-0.5 text-rose-300 hover:bg-rose-500/25"
                        >
                          {row.callBid.toFixed(2)}
                        </button>
                      </td>
                      <td className="px-2 py-1">
                        <button
                          onClick={() => addChainClickLeg(row.strike, 'Call', 'Long', row.callBid, row.callAsk, row.callIv)}
                          className="mono w-20 rounded border border-emerald-500/20 bg-emerald-500/10 px-2 py-0.5 text-emerald-300 hover:bg-emerald-500/25"
                        >
                          {row.callAsk.toFixed(2)}
                        </button>
                      </td>
                      <td className="mono bg-[#131D33] px-3 py-1 font-bold text-slate-100">
                        {row.strike.toFixed(1)}
                      </td>
                      <td className="px-2 py-1">
                        <button
                          onClick={() => addChainClickLeg(row.strike, 'Put', 'Short', row.putBid, row.putAsk, row.putIv)}
                          className="mono w-20 rounded border border-rose-500/20 bg-rose-500/10 px-2 py-0.5 text-rose-300 hover:bg-rose-500/25"
                        >
                          {row.putBid.toFixed(2)}
                        </button>
                      </td>
                      <td className="px-2 py-1">
                        <button
                          onClick={() => addChainClickLeg(row.strike, 'Put', 'Long', row.putBid, row.putAsk, row.putIv)}
                          className="mono w-20 rounded border border-emerald-500/20 bg-emerald-500/10 px-2 py-0.5 text-emerald-300 hover:bg-emerald-500/25"
                        >
                          {row.putAsk.toFixed(2)}
                        </button>
                      </td>
                      <td className="mono px-2 py-1 text-slate-400">{(row.putIv * 100).toFixed(1)}%</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* Modular Isolation & RBAC Entitlement Matrix */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
          <div className="mb-3 flex items-center justify-between">
            <h2 className="text-xs font-semibold tracking-wider text-slate-300 uppercase">
              OMS Seat RBAC Capability Sandbox
            </h2>
            <span className="mono text-[11px] text-cyan-300">
              Mask: 0x{policy.payoffMask.toString(16).toUpperCase()} · Max {policy.maxLegs}L
            </span>
          </div>
          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {CAPABILITY_LABELS.map((c) => {
              const active = hasCap(policy, c.bit);
              return (
                <button
                  key={c.key}
                  onClick={() => toggleMaskBit(c.bit)}
                  className={`flex items-center justify-between rounded border px-2.5 py-1.5 text-left text-[11px] transition ${
                    active
                      ? 'border-emerald-500/35 bg-emerald-500/10 text-emerald-200'
                      : 'border-[#24324D] bg-[#070A12] text-slate-500'
                  }`}
                >
                  <span>{c.label}</span>
                  <span className="mono text-[10px]">{active ? 'ON' : 'LOCK'}</span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
            <h2 className="flex items-center gap-1.5 text-xs font-semibold tracking-wider text-slate-300 uppercase">
              <Code2 className="h-4 w-4 text-cyan-400" />
              À La Carte Single-Widget &amp; FFI Integrator
            </h2>
            <div className="flex gap-1 text-[11px]">
              {(['web', 'c', 'csharp'] as const).map((t) => (
                <button
                  key={t}
                  onClick={() => setCodeTab(t)}
                  className={`rounded border px-2 py-0.5 uppercase ${
                    codeTab === t
                      ? 'border-cyan-500/40 bg-cyan-500/15 text-cyan-300'
                      : 'border-[#24324D] text-slate-400'
                  }`}
                >
                  {t}
                </button>
              ))}
            </div>
          </div>

          <div className="mb-2.5 flex flex-wrap items-center gap-2 text-xs">
            <span className="text-slate-400">Isolated Widget:</span>
            <select
              aria-label="Isolated widget preview"
              value={selectedWidget}
              onChange={(e) => setSelectedWidget(e.target.value as typeof selectedWidget)}
              className="mono rounded border border-[#24324D] bg-[#070A12] px-2 py-1 text-cyan-300"
            >
              <option value="payoff-chart">?widget=payoff-chart</option>
              <option value="blotter">?widget=blotter</option>
              <option value="margin">?widget=margin</option>
              <option value="venue">?widget=venue</option>
              <option value="matrix">?widget=matrix</option>
            </select>
            <a
              href={embedUrl}
              target="_blank"
              rel="noreferrer"
              className="rounded border border-cyan-500/40 bg-cyan-500/10 px-2 py-1 text-xs text-cyan-300 hover:bg-cyan-500/20"
            >
              Open Chromeless Widget ↗
            </a>
          </div>

          <div className="relative">
            <pre className="mono overflow-x-auto rounded-lg border border-[#1C263B] bg-[#070A12] p-3 text-[11px] leading-relaxed text-slate-300">
              {snippet}
            </pre>
            <button
              onClick={() => {
                navigator.clipboard?.writeText(snippet);
                setCopied(true);
                setTimeout(() => setCopied(false), 1200);
              }}
              className="absolute top-2 right-2 flex items-center gap-1 rounded border border-[#24324D] bg-[#0E1422] px-2 py-0.5 text-[10px] text-slate-300 hover:text-cyan-300"
            >
              <Copy className="h-3 w-3" /> {copied ? 'Copied' : 'Copy'}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

function venuePill(report: StrategyAnalysisReport | null): string {
  if (!report?.venueReport) return 'No Route';
  return `${report.venueReport.totalLegCount}L · ${report.venueReport.recognizedStrategy}`;
}

export const InteropBridgeView: React.FC<{
  position: StrategyPosition;
  policy: EntitlementPolicy;
  lastChannelMsg: string | null;
  onImportPosition: (next: StrategyPosition) => void;
  onBroadcastToGreeks: () => void;
}> = ({ position, policy, lastChannelMsg, onImportPosition, onBroadcastToGreeks }) => {
  const [interopText, setInteropText] = useState<string>('');
  const [statusMsg, setStatusMsg] = useState<string>('');
  const [benchRows, setBenchRows] = useState<WasmBenchRow[]>([]);
  const [greeksServerUrl, setGreeksServerUrl] = useState('http://127.0.0.1:8787');

  const allowed = hasCap(policy, PAYOFF_CAP.INTEROP_BRIDGE);

  const doExport = () => {
    try {
      const json = JSON.stringify(JSON.parse(exportGreeksInteropWasm(position)), null, 2);
      setInteropText(json);
      setStatusMsg('Exported current strategy to schemas/payoff-studio-interop.v1.json');
    } catch (e) {
      setStatusMsg(`Export error: ${String(e)}`);
    }
  };

  const doImport = () => {
    try {
      const next = importGreeksInteropWasm(interopText);
      onImportPosition(next);
      setStatusMsg(`Imported ${next.optionLegs.length} legs (${next.symbol} @ $${next.spot})`);
    } catch (e) {
      setStatusMsg(`Import error: ${String(e)}`);
    }
  };

  const fetchFromGreeksServer = async () => {
    try {
      const payload = JSON.parse(exportGreeksInteropWasm(position));
      const res = await fetch(`${greeksServerUrl}/api/v1/export/payoff-studio`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          symbol: payload.symbol,
          spot: payload.spot,
          rateCurve: payload.rateCurve,
          legs: payload.legs.map((l: { strike: number; right: string; timeToExpiryYears: number; markPrice: number; quantity: number }) => ({
            strike: l.strike,
            right: l.right,
            timeToExpiryYears: l.timeToExpiryYears,
            marketPrice: l.markPrice,
            quantity: l.quantity,
          })),
        }),
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const txt = await res.text();
      setInteropText(JSON.stringify(JSON.parse(txt), null, 2));
      setStatusMsg('Synced live theoretical marks & 11 Greeks from greeks-server (:8787)');
    } catch (e) {
      setStatusMsg(`greeks-server unreachable (${String(e)}) — BroadcastChannel still active locally.`);
    }
  };

  return (
    <div className="space-y-4">
      {!allowed ? (
        <LockedFeatureBanner
          capability="interop_bridge"
          description="Tandem Greeks Engine interop bridge is locked on basic seats."
        />
      ) : (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
              <h2 className="flex items-center gap-1.5 text-xs font-semibold tracking-wider text-slate-300 uppercase">
                <Activity className="h-4 w-4 text-cyan-400" />
                Tandem Bridge with Options Greeks Engine (:8787)
              </h2>
              <span className="mono rounded border border-emerald-500/30 bg-emerald-500/10 px-2 py-0.5 text-[11px] text-emerald-300">
                BroadcastChannel: small2cats.trading.v1
              </span>
            </div>

            <p className="mb-3 text-xs text-slate-400">
              Synchronize multi-leg strategies, spot ticks, and RBAC seat entitlements live between{' '}
              <span className="mono text-slate-200">options-payoff-studio</span> and{' '}
              <span className="mono text-slate-200">options-greeks-engine</span> via{' '}
              <span className="mono text-cyan-300">payoff-studio-interop.v1.json</span>.
            </p>

            <div className="mb-3 flex flex-wrap items-center gap-2">
              <button
                onClick={onBroadcastToGreeks}
                className="flex items-center gap-1.5 rounded border border-cyan-500/40 bg-cyan-500/15 px-3 py-1.5 text-xs font-medium text-cyan-300 hover:bg-cyan-500/25"
              >
                <Send className="h-3.5 w-3.5" /> Broadcast Strategy to Greeks Engine
              </button>
              <button
                onClick={doExport}
                className="flex items-center gap-1 rounded border border-[#24324D] bg-[#121A2B] px-2.5 py-1.5 text-xs text-slate-200"
              >
                <Download className="h-3.5 w-3.5" /> Export Interop JSON
              </button>
              <button
                onClick={doImport}
                disabled={!interopText.trim()}
                className="flex items-center gap-1 rounded border border-emerald-500/40 bg-emerald-500/15 px-2.5 py-1.5 text-xs text-emerald-300 disabled:opacity-40"
              >
                <Upload className="h-3.5 w-3.5" /> Import JSON into Studio
              </button>
            </div>

            <div className="mb-3 flex items-center gap-2 text-xs">
              <input
                aria-label="Options Greeks Engine server URL"
                value={greeksServerUrl}
                onChange={(e) => setGreeksServerUrl(e.target.value)}
                className="mono flex-1 rounded border border-[#24324D] bg-[#070A12] px-2.5 py-1 text-slate-200"
              />
              <button
                onClick={fetchFromGreeksServer}
                className="flex items-center gap-1 rounded border border-[#24324D] bg-[#121A2B] px-2.5 py-1 text-slate-200 hover:border-cyan-500/40"
              >
                <RefreshCw className="h-3 w-3" /> Pull :8787 Greeks
              </button>
            </div>

            {(statusMsg || lastChannelMsg) && (
              <div className="mono mb-2 rounded border border-[#24324D] bg-[#070A12] px-3 py-1.5 text-[11px] text-cyan-300">
                {statusMsg || lastChannelMsg}
              </div>
            )}

            <textarea
              aria-label="Payoff Studio interop JSON payload"
              value={interopText}
              onChange={(e) => setInteropText(e.target.value)}
              rows={9}
              placeholder="Click 'Export Interop JSON' or paste a payoff-studio-interop.v1.json payload from options-greeks-engine..."
              className="mono w-full rounded-lg border border-[#1C263B] bg-[#070A12] p-2.5 text-[11px] text-slate-200 focus:border-cyan-500/50 focus:outline-none"
            />
          </div>

          <div className="rounded-xl border border-[#1C263B] bg-[#0E1422] p-4">
            <div className="mb-3 flex items-center justify-between">
              <h2 className="flex items-center gap-1.5 text-xs font-semibold tracking-wider text-slate-300 uppercase">
                <Cpu className="h-4 w-4 text-emerald-400" />
                In-Browser WASM Sweep-Line Scaling (2 &ndash; 1,000 Legs)
              </h2>
              <button
                onClick={() => setBenchRows(runWasmMicrobenchmark(500))}
                className="rounded border border-emerald-500/40 bg-emerald-500/15 px-3 py-1 text-xs font-medium text-emerald-300 hover:bg-emerald-500/25"
              >
                Run WASM Microbenchmark
              </button>
            </div>

            <BenchScaleCanvas rows={benchRows} height={220} />

            {benchRows.length > 0 && (
              <div className="mt-3 overflow-hidden rounded-lg border border-[#1C263B]">
                <table className="w-full text-left text-xs">
                  <thead className="bg-[#0A0F1C] text-[10px] text-slate-400 uppercase">
                    <tr>
                      <th className="px-3 py-1.5">Leg Count</th>
                      <th className="px-3 py-1.5">Iterations</th>
                      <th className="px-3 py-1.5">Total Time</th>
                      <th className="px-3 py-1.5">p50 / Sweep</th>
                      <th className="px-3 py-1.5">Mean / Sweep</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[#151E31]">
                    {benchRows.map((r) => (
                      <tr key={r.legs}>
                        <td className="mono px-3 py-1.5 text-slate-200">{r.legs} legs</td>
                        <td className="mono px-3 py-1.5 text-slate-400">{r.iterations}</td>
                        <td className="mono px-3 py-1.5 text-slate-300">{r.totalMs.toFixed(2)} ms</td>
                        <td className="mono px-3 py-1.5 font-semibold text-emerald-300">
                          {formatDurationNs(r.p50Ns ?? r.nsPerSweep)}
                        </td>
                        <td className="mono px-3 py-1.5 font-semibold text-cyan-300">
                          {formatDurationNs(r.meanNs ?? r.nsPerSweep)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
};

export const MetricMini: React.FC<{
  label: string;
  value: string;
  subValue?: string;
  accent?: string;
  title?: string;
}> = ({ label, value, subValue, accent = 'text-slate-100', title }) => (
  <div title={title} className="rounded-lg border border-[#1C263B] bg-[#070A12] px-3 py-2">
    <div className="text-[10px] tracking-wider text-slate-400 uppercase">{label}</div>
    <div className={`mono mt-0.5 text-sm font-semibold ${accent}`}>{value}</div>
    {subValue && <div className="mono mt-0.5 text-[10px] text-slate-400">{subValue}</div>}
  </div>
);

export const TIER_OPTIONS: { id: SeatTier; label: string }[] = [
  { id: 'floor_institutional', label: 'Floor / Vol Desk [100L+ · Full]' },
  { id: 'electronic_cob', label: 'Electronic COB [16L · Pro]' },
  { id: 'dma_basic', label: 'DMA Basic [4L · Reg-T]' },
];
