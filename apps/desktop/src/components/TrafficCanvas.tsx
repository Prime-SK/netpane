import { useEffect, useRef, useState } from "react";
import { Pause, Play, Radio } from "lucide-react";
import { formatBytes, formatClock, GraphSample } from "../data/previewData";

interface TrafficCanvasProps {
  samples: GraphSample[];
  /** Width of each bucket in seconds (used to pad right edge smoothly). */
  bucketSecs: number;
  /** Visible time window duration in seconds. */
  windowSpanSecs: number;
  /** Static visible start/end when zoomed or paused. */
  viewStartTs: number;
  viewEndTs: number;
  paused: boolean;
  onTogglePause: () => void;
  selectedAppLabel: string;
  topHostLabel: string;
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

/** Picks clean human-friendly clock tick spacing (20s, 30s, 1m, 5m, 15m, 1h, 6h, 1d...). */
function pickTickStep(spanSecs: number, widthPx: number): number {
  const targetTicks = Math.max(3, Math.floor(widthPx / 135));
  const raw = spanSecs / targetTicks;
  const niceSteps = [
    10, 15, 20, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14_400, 21_600, 43_200, 86_400,
    259_200, 604_800,
  ];
  for (const s of niceSteps) {
    if (s >= raw) return s;
  }
  return 604_800;
}

export function TrafficCanvas({
  samples,
  bucketSecs,
  windowSpanSecs,
  viewStartTs,
  viewEndTs,
  paused,
  onTogglePause,
  selectedAppLabel,
  topHostLabel,
  isZoomed,
  onResetZoom,
}: TrafficCanvasProps) {
  const mainCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const [selectionTs, setSelectionTs] = useState<[number, number] | null>(null);
  const [fixedScale, setFixedScale] = useState<number | null>(null);
  const dragStartTsRef = useRef<number | null>(null);
  const activeBoundsRef = useRef<{ leftTs: number; rightTs: number }>({
    leftTs: viewStartTs,
    rightTs: viewEndTs,
  });

  // Smooth exponential Y-axis ceiling so vertical scale never jerks abruptly during live scrolling
  const smoothMaxRef = useRef<number>(50_000);

  const autoMax = Math.max(
    16_384,
    ...samples.map((s) => Math.max(s.bytesIn, s.bytesOut) * 1.2),
  );
  const targetMax = fixedScale ?? autoMax;

  const sliceSamples = (() => {
    if (!selectionTs || samples.length === 0) return samples;
    const lo = Math.min(selectionTs[0], selectionTs[1]);
    const hi = Math.max(selectionTs[0], selectionTs[1]);
    return samples.filter((s) => s.ts >= lo - bucketSecs && s.ts <= hi + bucketSecs);
  })();

  const sumIn = sliceSamples.reduce((acc, s) => acc + s.bytesIn, 0) * bucketSecs;
  const sumOut = sliceSamples.reduce((acc, s) => acc + s.bytesOut, 0) * bucketSecs;

  const samplesRef = useRef(samples);
  samplesRef.current = samples;
  const selectionRef = useRef(selectionTs);
  selectionRef.current = selectionTs;
  const targetMaxRef = useRef(targetMax);
  targetMaxRef.current = targetMax;
  const viewBoundsRef = useRef({ viewStartTs, viewEndTs, windowSpanSecs, bucketSecs });
  viewBoundsRef.current = { viewStartTs, viewEndTs, windowSpanSecs, bucketSecs };

  useEffect(() => {
    const drawFrame = (liveMode: boolean) => {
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
      const plotH = h - topPad - bottomPad;

      const pts = samplesRef.current;
      const {
        viewStartTs: staticStart,
        viewEndTs: staticEnd,
        windowSpanSecs: spanSecs,
        bucketSecs: stepSecs,
      } = viewBoundsRef.current;

      // In live mode, continuously advance the right edge using real wall-clock time at 60 FPS,
      // trailing by 1 bucket duration so freshly completed buckets glide in seamlessly from the right!
      let rightTs = staticEnd;
      let leftTs = staticStart;
      if (liveMode) {
        const wallNow = Date.now() / 1000;
        const maxAllowedRight = staticEnd + Math.max(1.5, stepSecs);
        rightTs = Math.min(maxAllowedRight, wallNow - stepSecs);
        leftTs = rightTs - spanSecs;
      }
      activeBoundsRef.current = { leftTs, rightTs };

      // Smoothly ease Y-axis ceiling to avoid jarring vertical jumps
      const desiredPeak = targetMaxRef.current;
      if (fixedScale !== null || !liveMode) {
        smoothMaxRef.current = desiredPeak;
      } else {
        smoothMaxRef.current += (desiredPeak - smoothMaxRef.current) * 0.14;
      }
      const peak = Math.max(16_384, smoothMaxRef.current);

      ctx.clearRect(0, 0, w, h);

      // Subtle horizontal gridlines
      ctx.strokeStyle = "rgba(255,255,255,0.06)";
      ctx.lineWidth = 1;
      for (const ratio of [0.25, 0.5, 0.75]) {
        const y = Math.round(topPad + plotH * ratio) + 0.5;
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(w, y);
        ctx.stroke();
      }

      const visibleSpan = Math.max(1, rightTs - leftTs);
      const xForTs = (ts: number) => ((ts - leftTs) / visibleSpan) * w;

      const drawSmoothWave = (
        getVal: (s: GraphSample) => number,
        topColor: string,
        bottomColor: string,
        strokeColor: string,
      ) => {
        if (pts.length < 2) return;
        const coords = pts.map((s) => ({
          x: xForTs(s.ts),
          y: h - bottomPad - Math.min(1, getVal(s) / peak) * plotH,
        }));

        ctx.save();
        ctx.beginPath();
        ctx.rect(0, 0, w, h - bottomPad);
        ctx.clip();

        const grad = ctx.createLinearGradient(0, topPad, 0, h - bottomPad);
        grad.addColorStop(0, topColor);
        grad.addColorStop(1, bottomColor);

        ctx.beginPath();
        ctx.moveTo(coords[0].x, h - bottomPad);
        ctx.lineTo(coords[0].x, coords[0].y);
        for (let i = 0; i < coords.length - 1; i++) {
          const curr = coords[i];
          const next = coords[i + 1];
          const midX = (curr.x + next.x) / 2;
          const midY = (curr.y + next.y) / 2;
          ctx.quadraticCurveTo(curr.x, curr.y, midX, midY);
        }
        const last = coords[coords.length - 1];
        ctx.lineTo(last.x, last.y);
        ctx.lineTo(last.x, h - bottomPad);
        ctx.closePath();
        ctx.fillStyle = grad;
        ctx.fill();

        ctx.beginPath();
        ctx.moveTo(coords[0].x, coords[0].y);
        for (let i = 0; i < coords.length - 1; i++) {
          const curr = coords[i];
          const next = coords[i + 1];
          const midX = (curr.x + next.x) / 2;
          const midY = (curr.y + next.y) / 2;
          ctx.quadraticCurveTo(curr.x, curr.y, midX, midY);
        }
        ctx.lineTo(last.x, last.y);
        ctx.strokeStyle = strokeColor;
        ctx.lineWidth = 1.4;
        ctx.stroke();

        ctx.restore();
      };

      // Incoming (bright golden-amber)
      drawSmoothWave(
        (s) => s.bytesIn,
        "rgba(245, 200, 20, 0.92)",
        "rgba(165, 132, 16, 0.34)",
        "rgba(253, 224, 71, 0.95)",
      );

      // Outgoing (vivid crimson-magenta)
      drawSmoothWave(
        (s) => s.bytesOut,
        "rgba(225, 36, 98, 0.86)",
        "rgba(218, 72, 42, 0.45)",
        "rgba(251, 113, 133, 0.9)",
      );

      // Click-and-drag translucent green selection band (tracks smoothly with timestamps!)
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
          ctx.fillRect(clampedX1, 0, Math.max(2, clampedX2 - clampedX1), h - bottomPad);
          ctx.strokeStyle = "rgba(52, 211, 113, 0.75)";
          ctx.beginPath();
          ctx.moveTo(clampedX1, 0);
          ctx.lineTo(clampedX1, h - bottomPad);
          ctx.moveTo(clampedX2, 0);
          ctx.lineTo(clampedX2, h - bottomPad);
          ctx.stroke();

          ctx.fillStyle = "#bbf7d0";
          ctx.font = "11px Segoe UI, sans-serif";
          const label = `${formatClock(Math.round(lo))} – ${formatClock(Math.round(hi))}`;
          const textW = ctx.measureText(label).width;
          const textX = Math.max(8, Math.min(w - textW - 8, (clampedX1 + clampedX2 - textW) / 2));
          ctx.fillText(label, textX, 18);
        }
      }

      // Smoothly gliding epoch-aligned X-axis time ticks & labels
      const tickStep = pickTickStep(visibleSpan, w);
      const firstTick = Math.ceil(leftTs / tickStep) * tickStep;
      ctx.fillStyle = "#8a8a95";
      ctx.strokeStyle = "rgba(255,255,255,0.08)";
      ctx.font = "10.5px Segoe UI, sans-serif";

      for (let t = firstTick; t <= rightTs; t += tickStep) {
        const x = xForTs(t);
        if (x < 34 || x > w - 34) continue;
        ctx.beginPath();
        ctx.moveTo(x, h - bottomPad);
        ctx.lineTo(x, h - bottomPad + 4);
        ctx.stroke();

        const label = formatClock(t);
        const tw = ctx.measureText(label).width;
        ctx.fillText(label, x - tw / 2, h - 6);
      }
    };

    const isLive = !paused && !isZoomed;
    if (!isLive) {
      drawFrame(false);
      return;
    }

    let rafId = 0;
    const loop = () => {
      if (!document.hidden) {
        drawFrame(true);
      }
      rafId = window.requestAnimationFrame(loop);
    };
    rafId = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(rafId);
  }, [paused, isZoomed, fixedScale, samples, selectionTs, viewStartTs, viewEndTs, windowSpanSecs, bucketSecs]);

  const tsFromPointer = (clientX: number): number => {
    const canvas = mainCanvasRef.current;
    if (!canvas) return viewEndTs;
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
          {topHostLabel}
        </span>
        <span className="summary-hint">Drag on graph to inspect slice</span>
      </div>
    </div>
  );
}
