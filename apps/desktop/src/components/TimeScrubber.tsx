import { useEffect, useRef } from "react";
import { GraphSample } from "../data/previewData";
import {
  computeTimelineBounds,
  drawSmoothTrafficWave,
  formatAxisTick,
  pickTickStep,
  prefersReducedMotion,
} from "../utils/timelineMath";

interface TimeScrubberProps {
  samples: GraphSample[];
  bucketSecs: number;
  windowSpanSecs: number;
  baseStartTs: number;
  baseEndTs: number;
  paused: boolean;
  pausedAtSecs: number | null;
  /** Normalized visible window [0..1, 0..1] inside the timeline overview. */
  startFrac: number;
  endFrac: number;
  onWindowChange: (startFrac: number, endFrac: number) => void;
}

export function TimeScrubber({
  samples,
  bucketSecs,
  windowSpanSecs,
  baseStartTs,
  baseEndTs,
  paused,
  pausedAtSecs,
  startFrac,
  endFrac,
  onWindowChange,
}: TimeScrubberProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const trackRef = useRef<HTMLDivElement | null>(null);
  const dragModeRef = useRef<"left" | "right" | "pan" | null>(null);
  const dragAnchorRef = useRef<{ x: number; start: number; end: number }>({
    x: 0,
    start: 0,
    end: 1,
  });

  // Refs keep the uninterrupted 60 FPS loop completely outside React's render loop
  const samplesRef = useRef(samples);
  samplesRef.current = samples;
  const fracRef = useRef({ startFrac, endFrac });
  fracRef.current = { startFrac, endFrac };
  const boundsRef = useRef({ baseStartTs, baseEndTs, windowSpanSecs, bucketSecs, pausedAtSecs });
  boundsRef.current = { baseStartTs, baseEndTs, windowSpanSecs, bucketSecs, pausedAtSecs };
  const onWindowChangeRef = useRef(onWindowChange);
  onWindowChangeRef.current = onWindowChange;
  const smoothPeakRef = useRef<number>(50_000);

  const drawFrameRef = useRef<(liveMode: boolean) => void>(() => {});
  drawFrameRef.current = (liveMode: boolean) => {
    const canvas = canvasRef.current;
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
    const waveBottom = h - 18;
    const waveTop = 4;

    const pts = samplesRef.current;
    const {
      baseStartTs: bStart,
      baseEndTs: bEnd,
      windowSpanSecs: spanSecs,
      bucketSecs: stepSecs,
      pausedAtSecs: frozenAt,
    } = boundsRef.current;
    const { startFrac: sFrac, endFrac: eFrac } = fracRef.current;

    const { leftTs, rightTs } = computeTimelineBounds(
      bStart,
      bEnd,
      spanSecs,
      stepSecs,
      liveMode,
      frozenAt,
    );
    const visibleSpan = Math.max(1, rightTs - leftTs);
    const xForTs = (ts: number) => ((ts - leftTs) / visibleSpan) * w;

    const rawPeak = Math.max(
      16_384,
      ...pts.map((s) => Math.max(s.bytesIn, s.bytesOut) * 1.15),
    );
    if (liveMode) {
      smoothPeakRef.current += (rawPeak - smoothPeakRef.current) * 0.14;
    } else {
      smoothPeakRef.current = rawPeak;
    }
    const peak = Math.max(16_384, smoothPeakRef.current);

    ctx.clearRect(0, 0, w, h);

    // Gliding epoch-aligned vertical thin lines + crisp round clock timestamps
    const tickStep = pickTickStep(visibleSpan, w, 108);
    const firstTick = Math.ceil(leftTs / tickStep) * tickStep;
    ctx.lineWidth = 1;
    ctx.fillStyle = "#7b7b86";
    ctx.font = "10.5px Segoe UI, sans-serif";

    for (let t = firstTick; t <= rightTs; t += tickStep) {
      const x = xForTs(t);
      if (x < 0 || x > w) continue;

      ctx.strokeStyle = "rgba(255, 255, 255, 0.065)";
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, waveBottom);
      ctx.stroke();

      const label = formatAxisTick(t, visibleSpan);
      const tw = ctx.measureText(label).width;
      if (x - tw / 2 > 4 && x + tw / 2 < w - 4) {
        ctx.fillText(label, x - tw / 2, h - 4);
      }
    }

    // Crisp horizontal divider between overview waves and timestamps
    ctx.strokeStyle = "rgba(255, 255, 255, 0.07)";
    ctx.beginPath();
    ctx.moveTo(0, waveBottom + 0.5);
    ctx.lineTo(w, waveBottom + 0.5);
    ctx.stroke();

    // Gliding overview waves (Incoming gold + Outgoing magenta, zero-baseline clean!)
    drawSmoothTrafficWave(
      ctx,
      pts,
      (s) => s.bytesIn,
      xForTs,
      w,
      waveTop,
      waveBottom,
      peak,
      "rgba(240, 196, 25, 0.85)",
      "rgba(200, 145, 16, 0.24)",
      "rgba(250, 204, 21, 0.9)",
      1.0,
    );
    drawSmoothTrafficWave(
      ctx,
      pts,
      (s) => s.bytesOut,
      xForTs,
      w,
      waveTop,
      waveBottom,
      peak,
      "rgba(225, 38, 92, 0.82)",
      "rgba(185, 35, 72, 0.22)",
      "rgba(244, 63, 94, 0.85)",
      1.0,
    );

    // Subtle dim mask outside active [startFrac, endFrac] zoom window
    const leftX = sFrac * w;
    const rightX = eFrac * w;
    if (sFrac > 0.002) {
      ctx.fillStyle = "rgba(18, 18, 20, 0.56)";
      ctx.fillRect(0, 0, leftX, waveBottom);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.24)";
      ctx.beginPath();
      ctx.moveTo(leftX + 0.5, 0);
      ctx.lineTo(leftX + 0.5, waveBottom);
      ctx.stroke();
    }
    if (eFrac < 0.998) {
      ctx.fillStyle = "rgba(18, 18, 20, 0.56)";
      ctx.fillRect(rightX, 0, w - rightX, waveBottom);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.24)";
      ctx.beginPath();
      ctx.moveTo(rightX + 0.5, 0);
      ctx.lineTo(rightX + 0.5, waveBottom);
      ctx.stroke();
    }
  };

  // Single uninterrupted 60 FPS loop while live — never torn down when dragging handles or polling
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

  // Immediate redraw on scrub/data updates while paused or reduced-motion
  useEffect(() => {
    if (paused || prefersReducedMotion()) {
      drawFrameRef.current(false);
    }
  }, [paused, samples, startFrac, endFrac, baseStartTs, baseEndTs, windowSpanSecs, bucketSecs, pausedAtSecs]);

  useEffect(() => {
    const handleMove = (e: PointerEvent) => {
      const mode = dragModeRef.current;
      const track = trackRef.current;
      if (!mode || !track) return;

      const rect = track.getBoundingClientRect();
      if (rect.width <= 0) return;

      const dxFrac = (e.clientX - dragAnchorRef.current.x) / rect.width;
      const minSpan = 0.08;

      if (mode === "left") {
        const nextStart = Math.max(
          0,
          Math.min(dragAnchorRef.current.end - minSpan, dragAnchorRef.current.start + dxFrac),
        );
        onWindowChangeRef.current(nextStart, dragAnchorRef.current.end);
      } else if (mode === "right") {
        const nextEnd = Math.min(
          1,
          Math.max(dragAnchorRef.current.start + minSpan, dragAnchorRef.current.end + dxFrac),
        );
        onWindowChangeRef.current(dragAnchorRef.current.start, nextEnd);
      } else {
        const span = dragAnchorRef.current.end - dragAnchorRef.current.start;
        let nextStart = dragAnchorRef.current.start + dxFrac;
        nextStart = Math.max(0, Math.min(1 - span, nextStart));
        onWindowChangeRef.current(nextStart, nextStart + span);
      }
    };

    const handleUp = () => {
      dragModeRef.current = null;
    };

    window.addEventListener("pointermove", handleMove);
    window.addEventListener("pointerup", handleUp);
    window.addEventListener("pointercancel", handleUp);
    return () => {
      window.removeEventListener("pointermove", handleMove);
      window.removeEventListener("pointerup", handleUp);
      window.removeEventListener("pointercancel", handleUp);
    };
  }, []);

  const startDrag = (mode: "left" | "right" | "pan", e: React.PointerEvent<HTMLElement>) => {
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragModeRef.current = mode;
    dragAnchorRef.current = { x: e.clientX, start: startFrac, end: endFrac };
  };

  return (
    <div className="scrubber-bar">
      <div className="scrubber-canvas-box">
        <canvas ref={canvasRef} style={{ width: "100%", height: "100%", display: "block" }} />
      </div>

      <div
        ref={trackRef}
        className="scrubber-track"
        onDoubleClick={() => onWindowChange(0, 1)}
        title="Drag handles to zoom, drag bar to pan, double-click to reset"
      >
        <div
          className="scrubber-range"
          style={{
            left: `${startFrac * 100}%`,
            width: `${Math.max(2, (endFrac - startFrac) * 100)}%`,
          }}
          onPointerDown={(e) => startDrag("pan", e)}
        />
        <button
          type="button"
          className="scrubber-thumb"
          aria-label="Adjust history start"
          style={{ left: `${startFrac * 100}%` }}
          onPointerDown={(e) => startDrag("left", e)}
        />
        <button
          type="button"
          className="scrubber-thumb"
          aria-label="Adjust history end"
          style={{ left: `${endFrac * 100}%` }}
          onPointerDown={(e) => startDrag("right", e)}
        />
      </div>
    </div>
  );
}
