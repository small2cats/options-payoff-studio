import React, { useEffect, useMemo, useRef, useState } from 'react';
import type {
  MarginSummary,
  Point2D,
  StrategyAnalysisReport,
  StrategyPosition,
  ViewportRect,
  WasmBenchRow,
} from '../types';

export function setupHiDpiCanvas(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
): CanvasRenderingContext2D | null {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.max(1, Math.floor(width * dpr));
  canvas.height = Math.max(1, Math.floor(height * dpr));
  const ctx = canvas.getContext('2d');
  if (!ctx) return null;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return ctx;
}

export function useContainerSize(ref: React.RefObject<HTMLDivElement | null>, fallbackHeight = 360) {
  const [size, setSize] = useState({ width: 760, height: fallbackHeight });
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      if (rect.width > 40 && rect.height > 40) {
        setSize({ width: rect.width, height: rect.height });
      }
    };
    update();
    const obs = new ResizeObserver(update);
    obs.observe(el);
    return () => obs.disconnect();
  }, [ref]);
  return size;
}

export function defaultViewportFor(width: number, height: number, compact = false): ViewportRect {
  return compact
    ? { width, height, padLeft: 48, padRight: 14, padTop: 14, padBottom: 24 }
    : { width, height, padLeft: 68, padRight: 22, padTop: 26, padBottom: 34 };
}

function fmtMoneyShort(v: number): string {
  const abs = Math.abs(v);
  const sign = v < 0 ? '-' : '';
  if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(2)}M`;
  if (abs >= 10_000) return `${sign}$${(abs / 1_000).toFixed(1)}k`;
  if (abs >= 1_000) return `${sign}$${(abs / 1_000).toFixed(2)}k`;
  return `${sign}$${abs.toFixed(0)}`;
}

function drawPolyline(ctx: CanvasRenderingContext2D, pts: Point2D[], color: string, width: number, dash: number[] = []) {
  if (pts.length < 2) return;
  ctx.save();
  ctx.strokeStyle = color;
  ctx.lineWidth = width;
  ctx.setLineDash(dash);
  ctx.lineJoin = 'round';
  ctx.beginPath();
  ctx.moveTo(pts[0].x, pts[0].y);
  for (let i = 1; i < pts.length; i++) {
    ctx.lineTo(pts[i].x, pts[i].y);
  }
  ctx.stroke();
  ctx.restore();
}

function interpolatePolylineY(pts: Point2D[], targetX: number): number | null {
  if (pts.length === 0) return null;
  if (targetX <= pts[0].x) return pts[0].y;
  if (targetX >= pts[pts.length - 1].x) return pts[pts.length - 1].y;
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    if (targetX >= a.x && targetX <= b.x) {
      const span = b.x - a.x;
      if (span <= 1e-9) return a.y;
      return a.y + ((targetX - a.x) / span) * (b.y - a.y);
    }
  }
  return null;
}

export const PayoffChartCanvas: React.FC<{
  report: StrategyAnalysisReport | null;
  position: StrategyPosition;
  showT0: boolean;
  showHorizon: boolean;
  showDensity: boolean;
  showComparison: boolean;
  compactEmbed?: boolean;
  height?: number;
  onViewportChange?: (vp: ViewportRect) => void;
}> = ({
  report,
  position,
  showT0,
  showHorizon,
  showDensity,
  showComparison,
  compactEmbed = false,
  height = 380,
  onViewportChange,
}) => {
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const container = useContainerSize(wrapRef, height);
  const effectiveHeight = compactEmbed ? Math.max(150, container.height) : height;
  const [hoverX, setHoverX] = useState<number | null>(null);

  const viewport = useMemo(
    () => defaultViewportFor(container.width, effectiveHeight, compactEmbed),
    [container.width, effectiveHeight, compactEmbed],
  );

  useEffect(() => {
    onViewportChange?.(viewport);
  }, [viewport, onViewportChange]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = setupHiDpiCanvas(canvas, container.width, effectiveHeight);
    if (!ctx) return;

    const w = container.width;
    const h = effectiveHeight;
    ctx.fillStyle = '#0A0F1C';
    ctx.fillRect(0, 0, w, h);

    const geom = report?.chartGeometry;
    if (!report || !geom) {
      ctx.fillStyle = '#64748B';
      ctx.font = '12px ui-monospace, monospace';
      ctx.fillText(
        report?.omittedByPolicy.includes('chart_geometry')
          ? 'Chart Geometry locked by active OMS seat policy'
          : 'Add or compose legs to compute exact dynamic payoff...',
        24,
        h * 0.5,
      );
      return;
    }

    const { padLeft, padRight, padTop, padBottom } = geom.viewport;
    const pw = Math.max(10, w - padLeft - padRight);
    const ph = Math.max(10, h - padTop - padBottom);
    const { xMin, xMax, yMin, yMax, xTicks, yTicks } = geom.axes;

    const mapX = (sx: number) => padLeft + ((sx - xMin) / Math.max(1e-9, xMax - xMin)) * pw;
    const mapY = (py: number) => padTop + (1 - (py - yMin) / Math.max(1e-9, yMax - yMin)) * ph;
    const invX = (px: number) => xMin + ((px - padLeft) / Math.max(1e-9, pw)) * (xMax - xMin);
    const invY = (py: number) => yMin + (1 - (py - padTop) / Math.max(1e-9, ph)) * (yMax - yMin);

    // Subtle institutional gridlines
    ctx.strokeStyle = '#151E31';
    ctx.lineWidth = 1;
    for (const xt of xTicks) {
      ctx.beginPath();
      ctx.moveTo(xt.screenCoord, padTop);
      ctx.lineTo(xt.screenCoord, h - padBottom);
      ctx.stroke();
    }
    for (const yt of yTicks) {
      ctx.beginPath();
      ctx.moveTo(padLeft, yt.screenCoord);
      ctx.lineTo(w - padRight, yt.screenCoord);
      ctx.stroke();
    }

    // Optional probability density bell curve under payoff area
    if (showDensity && position.spot > 0 && report.riskAnalytics) {
      const vol = Math.max(0.05, report.riskAnalytics.effectiveVolatility);
      const t = Math.max(1 / 365, report.riskAnalytics.horizonYears);
      const sd = vol * Math.sqrt(t);
      const mu = Math.log(position.spot) + (0.045 - position.dividendYield - 0.5 * vol * vol) * t;
      ctx.save();
      ctx.beginPath();
      const baseLine = h - padBottom;
      ctx.moveTo(padLeft, baseLine);
      for (let i = 0; i <= 96; i++) {
        const px = padLeft + (i / 96) * pw;
        const sx = Math.max(1e-6, invX(px));
        const z = (Math.log(sx) - mu) / sd;
        const pdf = Math.exp(-0.5 * z * z);
        ctx.lineTo(px, baseLine - pdf * ph * 0.36);
      }
      ctx.lineTo(w - padRight, baseLine);
      ctx.closePath();
      ctx.fillStyle = 'rgba(56, 189, 248, 0.08)';
      ctx.fill();
      ctx.strokeStyle = 'rgba(56, 189, 248, 0.28)';
      ctx.lineWidth = 1;
      ctx.stroke();
      ctx.restore();
    }

    // Clipped area shading (Profit = emerald, Loss = rose)
    ctx.save();
    ctx.beginPath();
    ctx.rect(padLeft, padTop, pw, ph);
    ctx.clip();

    for (const poly of geom.profitPolygons) {
      if (poly.length < 3) continue;
      ctx.beginPath();
      ctx.moveTo(poly[0].x, poly[0].y);
      for (let i = 1; i < poly.length; i++) ctx.lineTo(poly[i].x, poly[i].y);
      ctx.closePath();
      ctx.fillStyle = 'rgba(16, 185, 129, 0.22)';
      ctx.fill();
    }
    for (const poly of geom.lossPolygons) {
      if (poly.length < 3) continue;
      ctx.beginPath();
      ctx.moveTo(poly[0].x, poly[0].y);
      for (let i = 1; i < poly.length; i++) ctx.lineTo(poly[i].x, poly[i].y);
      ctx.closePath();
      ctx.fillStyle = 'rgba(244, 63, 94, 0.22)';
      ctx.fill();
    }

    // Zero P&L axis
    ctx.save();
    ctx.strokeStyle = '#475569';
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(padLeft, geom.zeroLineY);
    ctx.lineTo(w - padRight, geom.zeroLineY);
    ctx.stroke();
    ctx.restore();

    // Spot reference line
    if (geom.spotLineX !== null) {
      ctx.save();
      ctx.strokeStyle = '#F59E0B';
      ctx.lineWidth = 1.1;
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.moveTo(geom.spotLineX, padTop);
      ctx.lineTo(geom.spotLineX, h - padBottom);
      ctx.stroke();
      ctx.restore();
    }

    // What-If Roll Comparison overlay
    if (showComparison && geom.comparisonPolyline.length > 1) {
      drawPolyline(ctx, geom.comparisonPolyline, '#A855F7', 1.8, [6, 3]);
    }

    // T+0 curve
    if (showT0 && geom.t0Polyline.length > 1) {
      drawPolyline(ctx, geom.t0Polyline, '#06B6D4', compactEmbed ? 1.4 : 1.7);
    }

    // Horizon / Vol shock curve
    if (showHorizon && geom.horizonPolyline.length > 1) {
      drawPolyline(ctx, geom.horizonPolyline, '#34D399', 1.5, [4, 3]);
    }

    // Front-expiry multi-expiry theoretical curve vs exact single-expiry hockey stick
    if (report.isMultiExpiry && report.frontExpiryAnalysis && report.frontExpiryAnalysis.curve.length > 1) {
      drawPolyline(ctx, geom.expirationPolyline, 'rgba(226, 232, 240, 0.35)', 1.3, [3, 3]);
      const frontPts = report.frontExpiryAnalysis.curve.map((pt) => ({
        x: mapX(pt.spot),
        y: mapY(pt.pnl),
      }));
      drawPolyline(ctx, frontPts, '#38BDF8', 2.4);
    } else {
      drawPolyline(ctx, geom.expirationPolyline, '#F8FAFC', compactEmbed ? 1.8 : 2.3);
    }

    // Breakeven pins
    for (const m of geom.breakevenMarkers) {
      ctx.beginPath();
      ctx.arc(m.x, m.y, compactEmbed ? 3.5 : 4.6, 0, Math.PI * 2);
      ctx.fillStyle = '#F59E0B';
      ctx.fill();
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = '#070A12';
      ctx.stroke();
    }

    ctx.restore();

    // Axis ticks & labels
    ctx.fillStyle = '#94A3B8';
    ctx.font = `${compactEmbed ? 10 : 11}px ui-monospace, monospace`;
    ctx.textAlign = 'center';
    for (const xt of xTicks) {
      ctx.fillText(xt.value.toFixed(Math.abs(xt.value) < 50 ? 1 : 0), xt.screenCoord, h - padBottom + 15);
    }
    ctx.textAlign = 'right';
    for (const yt of yTicks) {
      ctx.fillText(fmtMoneyShort(yt.value), padLeft - 8, yt.screenCoord + 4);
    }

    // Spot tag
    if (geom.spotLineX !== null && !compactEmbed) {
      ctx.fillStyle = '#F59E0B';
      ctx.textAlign = 'center';
      ctx.fillText(`Spot ${position.spot.toFixed(2)}`, geom.spotLineX, padTop - 8);
    }

    // Hover crosshair & live P&L readout
    if (hoverX !== null && hoverX >= padLeft && hoverX <= w - padRight) {
      const sHover = invX(hoverX);
      const expY = interpolatePolylineY(geom.expirationPolyline, hoverX);
      const t0Y = showT0 ? interpolatePolylineY(geom.t0Polyline, hoverX) : null;
      const compY = showComparison ? interpolatePolylineY(geom.comparisonPolyline, hoverX) : null;

      ctx.save();
      ctx.strokeStyle = 'rgba(226, 232, 240, 0.35)';
      ctx.lineWidth = 1;
      ctx.setLineDash([2, 2]);
      ctx.beginPath();
      ctx.moveTo(hoverX, padTop);
      ctx.lineTo(hoverX, h - padBottom);
      ctx.stroke();
      ctx.restore();

      if (expY !== null) {
        const expPnl = invY(expY);
        ctx.beginPath();
        ctx.arc(hoverX, expY, 4.5, 0, Math.PI * 2);
        ctx.fillStyle = expPnl >= 0 ? '#10B981' : '#F43F5E';
        ctx.fill();
        ctx.strokeStyle = '#F8FAFC';
        ctx.lineWidth = 1.5;
        ctx.stroke();

        const lines = [
          `S: ${sHover.toFixed(2)}`,
          `Exp: ${fmtMoneyShort(expPnl)}`,
        ];
        if (t0Y !== null) lines.push(`T+0: ${fmtMoneyShort(invY(t0Y))}`);
        if (compY !== null) lines.push(`What-If: ${fmtMoneyShort(invY(compY))}`);

        const boxW = compactEmbed ? 124 : 148;
        const boxH = 14 + lines.length * 16;
        const boxX = hoverX + boxW + 16 < w ? hoverX + 10 : hoverX - boxW - 10;
        const boxY = padTop + 8;

        ctx.fillStyle = 'rgba(10, 15, 28, 0.92)';
        ctx.strokeStyle = '#24324D';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.roundRect(boxX, boxY, boxW, boxH, 6);
        ctx.fill();
        ctx.stroke();

        ctx.textAlign = 'left';
        ctx.font = '11px ui-monospace, monospace';
        lines.forEach((line, idx) => {
          ctx.fillStyle = idx === 0 ? '#F8FAFC' : idx === 1 ? (expPnl >= 0 ? '#34D399' : '#FB7185') : '#38BDF8';
          ctx.fillText(line, boxX + 9, boxY + 18 + idx * 16);
        });
      }
    }
  }, [report, position, container.width, effectiveHeight, showT0, showHorizon, showDensity, showComparison, compactEmbed, hoverX]);

  return (
    <div
      ref={wrapRef}
      className="relative w-full select-none"
      style={{ height: compactEmbed ? '100%' : `${height}px` }}
      onMouseMove={(e) => {
        const rect = e.currentTarget.getBoundingClientRect();
        setHoverX(e.clientX - rect.left);
      }}
      onMouseLeave={() => setHoverX(null)}
    >
      <canvas ref={canvasRef} className="block h-full w-full rounded-lg" />
    </div>
  );
};

export const MarginShockCanvas: React.FC<{
  margin: MarginSummary | null;
  height?: number;
}> = ({ margin, height = 270 }) => {
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const { width } = useContainerSize(wrapRef, height);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = setupHiDpiCanvas(canvas, width, height);
    if (!ctx) return;

    ctx.fillStyle = '#0A0F1C';
    ctx.fillRect(0, 0, width, height);

    if (!margin || margin.timsShockProfile.length === 0) {
      ctx.fillStyle = '#64748B';
      ctx.font = '12px ui-monospace, monospace';
      ctx.fillText(
        'Portfolio Margin (TIMS) shock profile requires margin_portfolio_tims entitlement',
        20,
        height * 0.5,
      );
      return;
    }

    const pad = { l: 64, r: 20, t: 28, b: 32 };
    const pw = Math.max(20, width - pad.l - pad.r);
    const ph = Math.max(20, height - pad.t - pad.b);

    const pts = margin.timsShockProfile;
    const minY = Math.min(-margin.regTMargin * 1.1, ...pts.map((p) => p.stressPnl), 0);
    const maxY = Math.max(...pts.map((p) => p.stressPnl), 50);

    const mapY = (v: number) => pad.t + (1 - (v - minY) / Math.max(1e-6, maxY - minY)) * ph;
    const y0 = mapY(0);
    const yRegT = mapY(-margin.regTMargin);

    // Zero baseline
    ctx.strokeStyle = '#334155';
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(pad.l, y0);
    ctx.lineTo(width - pad.r, y0);
    ctx.stroke();

    // Reg-T line
    ctx.strokeStyle = '#F59E0B';
    ctx.beginPath();
    ctx.moveTo(pad.l, yRegT);
    ctx.lineTo(width - pad.r, yRegT);
    ctx.stroke();
    ctx.setLineDash([]);

    ctx.fillStyle = '#F59E0B';
    ctx.font = '11px ui-monospace, monospace';
    ctx.textAlign = 'left';
    ctx.fillText(`Reg-T Cap: ${fmtMoneyShort(-margin.regTMargin)}`, pad.l + 6, yRegT - 6);

    const barW = Math.max(10, (pw / pts.length) * 0.6);
    pts.forEach((p, idx) => {
      const cx = pad.l + ((idx + 0.5) / pts.length) * pw;
      const yVal = mapY(p.stressPnl);
      const top = Math.min(y0, yVal);
      const barH = Math.max(2, Math.abs(yVal - y0));
      ctx.fillStyle = p.stressPnl >= 0 ? 'rgba(16, 185, 129, 0.72)' : 'rgba(244, 63, 94, 0.72)';
      ctx.fillRect(cx - barW * 0.5, top, barW, barH);

      ctx.fillStyle = '#94A3B8';
      ctx.font = '10px ui-monospace, monospace';
      ctx.textAlign = 'center';
      ctx.fillText(`${p.shockPct > 0 ? '+' : ''}${p.shockPct.toFixed(0)}%`, cx, height - 10);
    });
  }, [margin, width, height]);

  return (
    <div ref={wrapRef} className="w-full" style={{ height: `${height}px` }}>
      <canvas ref={canvasRef} className="block h-full w-full rounded-lg" />
    </div>
  );
};

export const BenchScaleCanvas: React.FC<{
  rows: WasmBenchRow[];
  height?: number;
}> = ({ rows, height = 220 }) => {
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const { width } = useContainerSize(wrapRef, height);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = setupHiDpiCanvas(canvas, width, height);
    if (!ctx) return;

    ctx.fillStyle = '#0A0F1C';
    ctx.fillRect(0, 0, width, height);

    if (rows.length === 0) {
      ctx.fillStyle = '#64748B';
      ctx.font = '12px ui-monospace, monospace';
      ctx.fillText('Click Run WASM Microbenchmark to measure sweep-line scaling', 20, height * 0.5);
      return;
    }

    const pad = { l: 64, r: 20, t: 24, b: 34 };
    const pw = width - pad.l - pad.r;
    const ph = height - pad.t - pad.b;
    const maxNs = Math.max(...rows.map((r) => r.nsPerSweep), 100);

    const barW = Math.min(54, (pw / rows.length) * 0.55);
    rows.forEach((r, idx) => {
      const cx = pad.l + ((idx + 0.5) / rows.length) * pw;
      const hBar = (r.nsPerSweep / maxNs) * ph;
      const y = height - pad.b - hBar;
      ctx.fillStyle = '#06B6D4';
      ctx.fillRect(cx - barW * 0.5, y, barW, hBar);

      ctx.fillStyle = '#E2E8F0';
      ctx.font = '11px ui-monospace, monospace';
      ctx.textAlign = 'center';
      const lbl =
        r.nsPerSweep >= 1_000_000
          ? `${(r.nsPerSweep / 1_000_000).toFixed(2)} ms`
          : r.nsPerSweep >= 1000
            ? `${(r.nsPerSweep / 1000).toFixed(2)} µs`
            : `${r.nsPerSweep.toFixed(0)} ns`;
      ctx.fillText(lbl, cx, Math.max(14, y - 6));

      ctx.fillStyle = '#94A3B8';
      ctx.fillText(`${r.legs}L`, cx, height - 12);
    });
  }, [rows, width, height]);

  return (
    <div ref={wrapRef} className="w-full" style={{ height: `${height}px` }}>
      <canvas ref={canvasRef} className="block h-full w-full rounded-lg" />
    </div>
  );
};
