import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { fetchGraphSnapshot, isTauriRuntime } from "../api/netpaneApi";
import { createInitialSeries, formatBytes, GraphSample } from "../data/previewData";
import {
  computeTimelineBounds,
  drawSmoothTrafficWave,
  prefersReducedMotion,
} from "../utils/timelineMath";

const SPAN_SECS = 60;
const BUCKET_SECS = 1;

async function miniWindowAction(action: "drag" | "hide") {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    if (action === "drag") await win.startDragging();
    if (action === "hide") await win.hide();
  } catch {
    // Browser preview
  }
}

export function MiniGraphApp() {
  const inTauri = isTauriRuntime();
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [samples, setSamples] = useState<GraphSample[]>(() =>
    inTauri ? [] : createInitialSeries(60),
  );
  const [liveRates, setLiveRates] = useState({ inRate: 0, outRate: 0 });
  const samplesRef = useRef(samples);
  samplesRef.current = samples;
  const smoothPeakRef = useRef(16_384);

  useEffect(() => {
    let cancelled = false;

    const poll = async () => {
      const endTs = Math.floor(Date.now() / 1000);
      const startTs = endTs - SPAN_SECS - 2;
      if (!inTauri) {
        setSamples((prev) => {
          const nextTs = (prev[prev.length - 1]?.ts ?? endTs) + 1;
          const bIn = Math.round((Math.sin(nextTs / 3) * 0.5 + 0.5) * 28_000);
          const bOut = Math.round((Math.cos(nextTs / 4) * 0.4 + 0.4) * 11_000);
          setLiveRates({ inRate: bIn, outRate: bOut });
          return [...prev.slice(-61), { ts: nextTs, bytesIn: bIn, bytesOut: bOut }];
        });
        return;
      }

      try {
        const snap = await fetchGraphSnapshot({ startTs, endTs });
        if (cancelled || !snap) return;

        const map = new Map<number, { i: number; o: number }>();
        for (const p of snap.points) {
          map.set(p.ts, { i: p.bytes_in, o: p.bytes_out });
        }
        const dense: GraphSample[] = [];
        for (let t = startTs; t <= endTs; t++) {
          const hit = map.get(t);
          dense.push({ ts: t, bytesIn: hit?.i ?? 0, bytesOut: hit?.o ?? 0 });
        }
        const latest = dense[dense.length - 2] ?? dense[dense.length - 1];
        setLiveRates({ inRate: latest?.bytesIn ?? 0, outRate: latest?.bytesOut ?? 0 });
        setSamples(dense);
      } catch {
        // Keep previous frame
      }
    };

    void poll();
    const id = window.setInterval(() => void poll(), 1000);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [inTauri]);

  const drawFrameRef = useRef<(liveMode: boolean) => void>(() => {});
  drawFrameRef.current = (liveMode: boolean) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    const tw = Math.round(rect.width * dpr);
    const th = Math.round(rect.height * dpr);
    if (canvas.width !== tw || canvas.height !== th) {
      canvas.width = tw;
      canvas.height = th;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, rect.width, rect.height);

    const pts = samplesRef.current;
    if (pts.length < 2) return;

    const lastTs = pts[pts.length - 1].ts;
    const { leftTs, rightTs } = computeTimelineBounds(
      lastTs - SPAN_SECS,
      lastTs,
      SPAN_SECS,
      BUCKET_SECS,
      liveMode,
    );
    const span = Math.max(1, rightTs - leftTs);
    const xForTs = (ts: number) => ((ts - leftTs) / span) * rect.width;

    const rawPeak = Math.max(
      16_384,
      ...pts.map((s) => Math.max(s.bytesIn, s.bytesOut) * 1.25),
    );
    if (liveMode) {
      smoothPeakRef.current += (rawPeak - smoothPeakRef.current) * 0.14;
    } else {
      smoothPeakRef.current = rawPeak;
    }
    const peak = Math.max(16_384, smoothPeakRef.current);

    drawSmoothTrafficWave(
      ctx,
      pts,
      (s) => s.bytesIn,
      xForTs,
      rect.width,
      6,
      rect.height,
      peak,
      "rgba(245, 200, 20, 0.90)",
      "rgba(165, 132, 16, 0.25)",
      "rgba(253, 224, 71, 0.95)",
      1.2,
    );
    drawSmoothTrafficWave(
      ctx,
      pts,
      (s) => s.bytesOut,
      xForTs,
      rect.width,
      6,
      rect.height,
      peak,
      "rgba(225, 36, 98, 0.85)",
      "rgba(218, 72, 42, 0.35)",
      "rgba(251, 113, 133, 0.90)",
      1.2,
    );
  };

  // Single uninterrupted 60 FPS loop (never torn down on 1-second data polls)
  useEffect(() => {
    if (prefersReducedMotion()) {
      drawFrameRef.current(false);
      return;
    }
    let raf = 0;
    const loop = () => {
      if (!document.hidden) drawFrameRef.current(true);
      raf = window.requestAnimationFrame(loop);
    };
    raf = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(raf);
  }, []);

  // Immediate redraw on sample updates when reduced motion is enabled
  useEffect(() => {
    if (prefersReducedMotion()) {
      drawFrameRef.current(false);
    }
  }, [samples]);

  return (
    <div
      className="mini-shell"
      onMouseDown={(e) => {
        if (e.button === 0 && !(e.target as HTMLElement).closest("button")) {
          void miniWindowAction("drag");
        }
      }}
    >
      <div className="mini-header">
        <div className="mini-rates tabular">
          <span style={{ color: "var(--wave-in)" }}>↓ {formatBytes(liveRates.inRate)}/s</span>
          <span style={{ color: "var(--wave-out)" }}>↑ {formatBytes(liveRates.outRate)}/s</span>
        </div>
        <button
          type="button"
          className="mini-close"
          aria-label="Hide Mini Viewer"
          onClick={() => void miniWindowAction("hide")}
        >
          <X size={12} />
        </button>
      </div>
      <div className="mini-canvas-wrap">
        <canvas ref={canvasRef} style={{ width: "100%", height: "100%", display: "block" }} />
      </div>
    </div>
  );
}
