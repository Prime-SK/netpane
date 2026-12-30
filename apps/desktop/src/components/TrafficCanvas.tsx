import { useEffect, useRef, useState } from "react";
import { Cpu, Pause, Play, Radio } from "lucide-react";
import { formatBytes, formatClock, GraphSample } from "../data/previewData";
import { CountryFlag } from "./CountryFlag";
import {
  computeViewportBounds,
  drawSmoothTrafficWave,
  formatAxisTick,
  pickTickStep,
  prefersReducedMotion,
} from "../utils/timelineMath";

interface TrafficCanvasProps {
  samples: GraphSample[];
  bucketSecs: number;
  windowSpanSecs: number;
  baseStartTs: number;
  baseEndTs: number;
  startFrac: number;
  endFrac: number;
  paused: boolean;
  pausedAtSecs: number | null;
  onTogglePause: () => void;
  selectedAppLabel: string;
  topHostLabel: string;
  topHostCountry?: string | null;
  topHostIsLan?: boolean;
  showHardware?: boolean;
  cpuPercent?: number;
  ramPercent?: number;
  ramUsedMb?: number;
  ramTotalMb?: number;
  onToggleHardware?: () => void;
  isZoomed: boolean;
  onResetZoom: () => void;
}

const SCALE_PRESETS: { label: string; bytes: number | null }[] = [
  { label: "Auto", bytes: null },
  { label: "50 KB", bytes: 50 * 1024 },
  { label: "250 KB", bytes: 250 * 1024 },
  { label: "1 MB", bytes: 1024 * 1024 },
  { label: "5 MB", bytes: 5 * 1024 * 1024 },
  { label: "25 MB", bytes: 25 * 1024 * 1024 },
];

export function TrafficCanvas({
  samples,
  bucketSecs,
  windowSpanSecs,
  baseStartTs,
  baseEndTs,
  startFrac,
  endFrac,
  paused,
  pausedAtSecs,
  onTogglePause,
  selectedAppLabel,
  topHostLabel,
  topHostCountry,
  topHostIsLan,
  showHardware,
  cpuPercent,
  ramPercent,
  ramUsedMb,
  ramTotalMb,
  onToggleHardware,
  isZoomed,
  onResetZoom,
}: TrafficCanvasProps) {
  const mainCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const [selectionTs, setSelectionTs] = useState<[number, number] | null>(null);
  const [fixedScale, setFixedScale] = useState<number | null>(null);
  const dragStartTsRef = useRef<number | null>(null);
  const activeBoundsRef = useRef<{ leftTs: number; rightTs: number }>({
    leftTs: baseStartTs,
    rightTs: baseEndTs,
  });

  const smoothMaxRef = useRef<number>(50_000);

  const visibleSamples = (() => {
    if (samples.length === 0) return samples;
    const span = Math.max(1, baseEndTs - baseStartTs);
    const vStart = baseStartTs + startFrac * span - bucketSecs;
    const vEnd = baseStartTs + endFrac * span + bucketSecs;
    return samples.filter((s) => s.ts >= vStart && s.ts <= vEnd);
  })();

  const autoMax = Math.max(
    16_384,
    ...visibleSamples.map((s) => Math.max(s.bytesIn, s.bytesOut) * 1.2),
  );
  const targetMax = fixedScale ?? autoMax;

  const sliceSamples = (() => {
    if (!selectionTs || visibleSamples.length === 0) return visibleSamples;
    const lo = Math.min(selectionTs[0], selectionTs[1]);
    const hi = Math.max(selectionTs[0], selectionTs[1]);
    return visibleSamples.filter((s) => s.ts >= lo - bucketSecs && s.ts <= hi + bucketSecs);
  })();

  const sumIn = sliceSamples.reduce((acc, s) => acc + s.bytesIn, 0) * bucketSecs;
  const sumOut = sliceSamples.reduce((acc, s) => acc + s.bytesOut, 0) * bucketSecs;

  // Refs keep the single uninterrupted 60 FPS loop completely decoupled from React re-renders
  const samplesRef = useRef(samples);
  samplesRef.current = samples;
  const selectionRef = useRef(selectionTs);
  selectionRef.current = selectionTs;
  const targetMaxRef = useRef(targetMax);
  targetMaxRef.current = targetMax;
  const fixedScaleRef = useRef(fixedScale);
  fixedScaleRef.current = fixedScale;
  const viewBoundsRef = useRef({
    baseStartTs,
    baseEndTs,
    windowSpanSecs,
    bucketSecs,
    startFrac,
    endFrac,
    pausedAtSecs,
  });
  viewBoundsRef.current = {
    baseStartTs,
    baseEndTs,
    windowSpanSecs,
    bucketSecs,
    startFrac,
    endFrac,
    pausedAtSecs,
  };

  const drawFrameRef = useRef<(liveMode: boolean) => void>(() => {});
  drawFrameRef.current = (liveMode: boolean) => {
    const canvas = mainCanvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    const targetW = Math.round(rect.width * dpr);
    const targetH = Math.round(rect.height * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const w = rect.width;
    const h = rect.height;
    const topPad = 36;
    const bottomPad = 24;
    const bottomY = h - bottomPad;
    const plotH = bottomY - topPad;

    const pts = samplesRef.current;
    const {
      baseStartTs: staticStart,
      baseEndTs: staticEnd,
      windowSpanSecs: spanSecs,
      bucketSecs: stepSecs,
      startFrac: sFrac,
      endFrac: eFrac,
      pausedAtSecs: frozenAt,
    } = viewBoundsRef.current;

    const { leftTs, rightTs } = computeViewportBounds(
      staticStart,
      staticEnd,
      spanSecs,
      stepSecs,
      sFrac,
      eFrac,
      liveMode,
      frozenAt,
    );
    activeBoundsRef.current = { leftTs, rightTs };

    const desiredPeak = targetMaxRef.current;
    if (fixedScaleRef.current !== null || !liveMode) {
      smoothMaxRef.current = desiredPeak;
    } else {
      smoothMaxRef.current += (desiredPeak - smoothMaxRef.current) * 0.14;
    }
    const peak = Math.max(16_384, smoothMaxRef.current);

    ctx.clearRect(0, 0, w, h);

    const visibleSpan = Math.max(1, rightTs - leftTs);
    const xForTs = (ts: number) => ((ts - leftTs) / visibleSpan) * w;

    // Subtle horizontal gridlines
    ctx.strokeStyle = "rgba(255,255,255,0.055)";
    ctx.lineWidth = 1;
    for (const ratio of [0.25, 0.5, 0.75]) {
      const y = Math.round(topPad + plotH * ratio) + 0.5;
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }

    // Gliding vertical thin time gridlines + axis timestamps (smooth at EVERY zoom level!)
    const tickStep = pickTickStep(visibleSpan, w, 130);
    const firstTick = Math.ceil(leftTs / tickStep) * tickStep;
    ctx.fillStyle = "#868692";
    ctx.font = "10.5px Segoe UI, sans-serif";

    for (let t = firstTick; t <= rightTs; t += tickStep) {
      const x = xForTs(t);
      if (x < 0 || x > w) continue;

      ctx.strokeStyle = "rgba(255,255,255,0.045)";
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, bottomY + 4);
      ctx.stroke();

      const label = formatAxisTick(t, visibleSpan);
      const tw = ctx.measureText(label).width;
      if (x - tw / 2 > 4 && x + tw / 2 < w - 4) {
        ctx.fillText(label, x - tw / 2, h - 6);
      }
    }

    // Crisp plot baseline
    ctx.strokeStyle = "rgba(255,255,255,0.07)";
    ctx.beginPath();
    ctx.moveTo(0, bottomY + 0.5);
    ctx.lineTo(w, bottomY + 0.5);
    ctx.stroke();

    // Incoming (bright golden-amber)
    drawSmoothTrafficWave(
      ctx,
      pts,
      (s) => s.bytesIn,
      xForTs,
      w,
      topPad,
      bottomY,
      peak,
      "rgba(245, 200, 20, 0.92)",
      "rgba(165, 132, 16, 0.34)",
      "rgba(253, 224, 71, 0.95)",
      1.4,
    );

    // Outgoing (vivid crimson-magenta)
    drawSmoothTrafficWave(
      ctx,
      pts,
      (s) => s.bytesOut,
      xForTs,
      w,
      topPad,
      bottomY,
      peak,
      "rgba(225, 36, 98, 0.86)",
      "rgba(218, 72, 42, 0.45)",
      "rgba(251, 113, 133, 0.9)",
      1.4,
    );

    // Click-and-drag translucent green selection band
    const sel = selectionRef.current;
    if (sel) {
      const lo = Math.min(sel[0], sel[1]);
      const hi = Math.max(sel[0], sel[1]);
      const x1 = xForTs(lo);
      const x2 = xForTs(hi);
      const clampedX1 = Math.max(0, x1);
      const clampedX2 = Math.min(w, x2);

      if (clampedX2 > clampedX1) {
        ctx.fillStyle = "rgba(34, 155, 76, 0.30)";
        ctx.fillRect(clampedX1, 0, Math.max(2, clampedX2 - clampedX1), bottomY);
        ctx.strokeStyle = "rgba(52, 211, 113, 0.75)";
        ctx.beginPath();
        ctx.moveTo(clampedX1, 0);
        ctx.lineTo(clampedX1, bottomY);
        ctx.moveTo(clampedX2, 0);
        ctx.lineTo(clampedX2, bottomY);
        ctx.stroke();

        ctx.fillStyle = "#bbf7d0";
        ctx.font = "11px Segoe UI, sans-serif";
        const label = `${formatClock(Math.round(lo))} – ${formatClock(Math.round(hi))}`;
        const textW = ctx.measureText(label).width;
        const textX = Math.max(8, Math.min(w - textW - 8, (clampedX1 + clampedX2 - textW) / 2));
        ctx.fillText(label, textX, 18);
      }
    }
  };

  // Single uninterrupted 60 FPS animation loop while live (never torn down on scrub or 1s polls!)
  useEffect(() => {
    const isLive = !paused && !prefersReducedMotion();
    if (!isLive) {
      drawFrameRef.current(false);
      return;
    }

    let rafId = 0;
    const loop = () => {
      if (!document.hidden) {
        drawFrameRef.current(true);
      }
      rafId = window.requestAnimationFrame(loop);
    };
    rafId = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(rafId);
  }, [paused]);

  // Redraw immediately on scrub/scale/selection changes when paused or in reduced-motion mode
  useEffect(() => {
    if (paused || prefersReducedMotion()) {
      drawFrameRef.current(false);
    }
  }, [paused, fixedScale, samples, selectionTs, baseStartTs, baseEndTs, startFrac, endFrac, windowSpanSecs, bucketSecs, pausedAtSecs]);

  const tsFromPointer = (clientX: number): number => {
    const canvas = mainCanvasRef.current;
    if (!canvas) return baseEndTs;
    const rect = canvas.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    const { leftTs, rightTs } = activeBoundsRef.current;
    return leftTs + ratio * (rightTs - leftTs);
  };

  return (
    <div className="canvas-stage">
      <div className="canvas-wrap">
        <div className="canvas-toolbar">
          <select
            aria-label="Graph vertical scale"
            className="scale-badge tabular"
            value={fixedScale === null ? "auto" : String(fixedScale)}
            onChange={(e) => {
              const v = e.target.value;
              setFixedScale(v === "auto" ? null : Number(v));
            }}
          >
            {SCALE_PRESETS.map((p) => (
              <option key={p.label} value={p.bytes === null ? "auto" : String(p.bytes)}>
                {p.bytes === null ? `${formatBytes(autoMax)} (Auto)` : p.label}
              </option>
            ))}
          </select>

          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            {showHardware && (
              <span
                className="hw-pill tabular"
                title={
                  ramTotalMb
                    ? `RAM: ${(ramUsedMb ?? 0) / 1024 >= 1 ? `${((ramUsedMb ?? 0) / 1024).toFixed(1)} GB` : `${ramUsedMb ?? 0} MB`} / ${(ramTotalMb / 1024).toFixed(1)} GB`
                    : "Live CPU & RAM activity"
                }
              >
                <Cpu size={11} />
                <span>CPU {cpuPercent ?? 0}%</span>
                <span className="hw-dot">•</span>
                <span>RAM {ramPercent ?? 0}%</span>
              </span>
            )}
            {onToggleHardware && (
              <button
                type="button"
                className={`pause-btn ${showHardware ? "active-hw" : ""}`}
                onClick={onToggleHardware}
                title={showHardware ? "Hide CPU/RAM strip" : "Show live CPU/RAM strip"}
              >
                <Cpu size={13} />
              </button>
            )}
            {isZoomed && (
              <button
                type="button"
                className="scale-badge"
                style={{
                  borderColor: "#22c55e",
                  color: "#86efac",
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 5,
                }}
                onClick={onResetZoom}
              >
                <Radio size={11} />
                Live
              </button>
            )}
            {selectionTs && (
              <button
                type="button"
                className="scale-badge"
                onClick={() => setSelectionTs(null)}
              >
                Clear
              </button>
            )}
            <button
              type="button"
              className="pause-btn"
              onClick={onTogglePause}
              title={paused ? "Resume live graph" : "Pause live graph"}
            >
              {paused ? <Play size={13} /> : <Pause size={13} />}
            </button>
          </div>
        </div>

        <canvas
          ref={mainCanvasRef}
          style={{ width: "100%", height: "100%", display: "block", cursor: "crosshair" }}
          onMouseDown={(e) => {
            const ts = tsFromPointer(e.clientX);
            dragStartTsRef.current = ts;
            setSelectionTs([ts, ts]);
          }}
          onMouseMove={(e) => {
            if (dragStartTsRef.current === null) return;
            setSelectionTs([dragStartTsRef.current, tsFromPointer(e.clientX)]);
          }}
          onMouseUp={() => {
            if (selectionTs && Math.abs(selectionTs[1] - selectionTs[0]) < 0.5) {
              setSelectionTs(null);
            }
            dragStartTsRef.current = null;
          }}
          onMouseLeave={() => {
            dragStartTsRef.current = null;
          }}
        />
      </div>

      <div className="summary-strip tabular">
        <span className="summary-item">
          <span className="dot-badge" style={{ background: "var(--wave-in)" }}>
            ↓
          </span>
          {formatBytes(sumIn)}
        </span>
        <span className="summary-item">
          <span className="dot-badge" style={{ background: "var(--wave-out)", color: "#fff" }}>
            ↑
          </span>
          {formatBytes(sumOut)}
        </span>
        <span className="summary-item summary-ellipsis">{selectedAppLabel}</span>
        <span className="summary-item summary-ellipsis" style={{ color: "var(--text-muted)" }}>
          {(topHostCountry || topHostIsLan) && (
            <CountryFlag code={topHostCountry} isLan={topHostIsLan} />
          )}
          {topHostLabel}
        </span>
        <span className="summary-hint">Drag on graph to inspect slice</span>
      </div>
    </div>
  );
}
