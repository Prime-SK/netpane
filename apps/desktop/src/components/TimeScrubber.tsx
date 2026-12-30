import { useEffect, useRef } from "react";
import { formatClock, GraphSample } from "../data/previewData";

interface TimeScrubberProps {
  samples: GraphSample[];
  /** Normalized visible window [0..1, 0..1] inside the timeline overview. */
  startFrac: number;
  endFrac: number;
  onWindowChange: (startFrac: number, endFrac: number) => void;
}

export function TimeScrubber({
  samples,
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

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    canvas.width = Math.round(rect.width * dpr);
    canvas.height = Math.round(rect.height * dpr);
    ctx.scale(dpr, dpr);

    const w = rect.width;
    const h = rect.height;
    const waveBottom = h - 18;
    const waveTop = 4;

    ctx.clearRect(0, 0, w, h);

    // Subtle baseline & vertical time gridlines
    const tickCount = Math.max(6, Math.min(12, Math.floor(w / 115)));
    ctx.strokeStyle = "rgba(255, 255, 255, 0.06)";
    ctx.lineWidth = 1;
    ctx.fillStyle = "#7b7b86";
    ctx.font = "10.5px Segoe UI, sans-serif";

    for (let i = 0; i <= tickCount; i++) {
      const x = Math.round((i / tickCount) * w) + 0.5;
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, waveBottom);
      ctx.stroke();

      if (i > 0 && i < tickCount && samples.length > 1) {
        const idx = Math.floor((i / tickCount) * (samples.length - 1));
        const sample = samples[idx];
        if (sample) {
          const label = formatClock(sample.ts);
          const tw = ctx.measureText(label).width;
          ctx.fillText(label, x - tw / 2, h - 4);
        }
      }
    }

    ctx.beginPath();
    ctx.moveTo(0, waveBottom + 0.5);
    ctx.lineTo(w, waveBottom + 0.5);
    ctx.stroke();

    if (samples.length >= 2) {
      const peak = Math.max(
        16_384,
        ...samples.map((s) => Math.max(s.bytesIn, s.bytesOut) * 1.15),
      );
      const usableH = waveBottom - waveTop;
      const stepX = w / (samples.length - 1);

      const drawOverviewWave = (
        vals: number[],
        fillTop: string,
        fillBot: string,
        stroke: string,
      ) => {
        const pts = vals.map((v, idx) => ({
          x: idx * stepX,
          y: waveBottom - Math.min(1, v / peak) * usableH,
        }));
        const grad = ctx.createLinearGradient(0, waveTop, 0, waveBottom);
        grad.addColorStop(0, fillTop);
        grad.addColorStop(1, fillBot);

        ctx.beginPath();
        ctx.moveTo(pts[0].x, waveBottom);
        ctx.lineTo(pts[0].x, pts[0].y);
        for (let i = 0; i < pts.length - 1; i++) {
          const midX = (pts[i].x + pts[i + 1].x) / 2;
          const midY = (pts[i].y + pts[i + 1].y) / 2;
          ctx.quadraticCurveTo(pts[i].x, pts[i].y, midX, midY);
        }
        const last = pts[pts.length - 1];
        ctx.lineTo(last.x, last.y);
        ctx.lineTo(last.x, waveBottom);
        ctx.closePath();
        ctx.fillStyle = grad;
        ctx.fill();

        ctx.beginPath();
        ctx.moveTo(pts[0].x, pts[0].y);
        for (let i = 0; i < pts.length - 1; i++) {
          const midX = (pts[i].x + pts[i + 1].x) / 2;
          const midY = (pts[i].y + pts[i + 1].y) / 2;
          ctx.quadraticCurveTo(pts[i].x, pts[i].y, midX, midY);
        }
        ctx.lineTo(last.x, last.y);
        ctx.strokeStyle = stroke;
        ctx.lineWidth = 1;
        ctx.stroke();
      };

      drawOverviewWave(
        samples.map((s) => s.bytesIn),
        "rgba(240, 196, 25, 0.85)",
        "rgba(200, 145, 16, 0.25)",
        "rgba(250, 204, 21, 0.9)",
      );
      drawOverviewWave(
        samples.map((s) => s.bytesOut),
        "rgba(225, 38, 92, 0.82)",
        "rgba(185, 35, 72, 0.22)",
        "rgba(244, 63, 94, 0.85)",
      );
    }

    // Dim regions outside active [startFrac, endFrac] zoom window
    const leftX = startFrac * w;
    const rightX = endFrac * w;
    if (startFrac > 0.002) {
      ctx.fillStyle = "rgba(18, 18, 20, 0.56)";
      ctx.fillRect(0, 0, leftX, waveBottom);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.22)";
      ctx.beginPath();
      ctx.moveTo(leftX + 0.5, 0);
      ctx.lineTo(leftX + 0.5, waveBottom);
      ctx.stroke();
    }
    if (endFrac < 0.998) {
      ctx.fillStyle = "rgba(18, 18, 20, 0.56)";
      ctx.fillRect(rightX, 0, w - rightX, waveBottom);
      ctx.strokeStyle = "rgba(255, 255, 255, 0.22)";
      ctx.beginPath();
      ctx.moveTo(rightX + 0.5, 0);
      ctx.lineTo(rightX + 0.5, waveBottom);
      ctx.stroke();
    }
  }, [samples, startFrac, endFrac]);

  useEffect(() => {
    const handleMove = (e: MouseEvent) => {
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
        onWindowChange(nextStart, dragAnchorRef.current.end);
      } else if (mode === "right") {
        const nextEnd = Math.min(
          1,
          Math.max(dragAnchorRef.current.start + minSpan, dragAnchorRef.current.end + dxFrac),
        );
        onWindowChange(dragAnchorRef.current.start, nextEnd);
      } else {
        const span = dragAnchorRef.current.end - dragAnchorRef.current.start;
        let nextStart = dragAnchorRef.current.start + dxFrac;
        nextStart = Math.max(0, Math.min(1 - span, nextStart));
        onWindowChange(nextStart, nextStart + span);
      }
    };

    const handleUp = () => {
      dragModeRef.current = null;
    };

    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
    return () => {
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
    };
  }, [onWindowChange]);

  const startDrag = (mode: "left" | "right" | "pan", clientX: number) => {
    dragModeRef.current = mode;
    dragAnchorRef.current = { x: clientX, start: startFrac, end: endFrac };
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
          onMouseDown={(e) => {
            e.stopPropagation();
            startDrag("pan", e.clientX);
          }}
        />
        <button
          type="button"
          className="scrubber-thumb"
          aria-label="Adjust history start"
          style={{ left: `${startFrac * 100}%` }}
          onMouseDown={(e) => {
            e.stopPropagation();
            startDrag("left", e.clientX);
          }}
        />
        <button
          type="button"
          className="scrubber-thumb"
          aria-label="Adjust history end"
          style={{ left: `${endFrac * 100}%` }}
          onMouseDown={(e) => {
            e.stopPropagation();
            startDrag("right", e.clientX);
          }}
        />
      </div>
    </div>
  );
}
