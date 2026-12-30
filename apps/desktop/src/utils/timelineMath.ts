import { formatClock, GraphSample } from "../data/previewData";

/** Picks clean human-friendly clock tick spacing (10s, 20s, 30s, 1m, 5m, 15m, 1h...). */
export function pickTickStep(spanSecs: number, widthPx: number, minLabelGapPx = 120): number {
  const targetTicks = Math.max(3, Math.floor(widthPx / minLabelGapPx));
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

/**
 * Universal wall-clock timeline bounds so the main Graph, bottom Time Machine Scrubber,
 * and Firewall header wave ALL glide leftward in exact sub-pixel lockstep at 60 FPS —
 * whether unzoomed ([0, 1]) or zoomed into any sub-range ([startFrac, endFrac]).
 */
export function computeTimelineBounds(
  staticStartTs: number,
  staticEndTs: number,
  spanSecs: number,
  bucketSecs: number,
  liveMode: boolean,
  frozenNowSecs?: number | null,
): { leftTs: number; rightTs: number } {
  const refNow = liveMode ? Date.now() / 1000 : (frozenNowSecs ?? null);
  if (refNow === null) {
    return { leftTs: staticStartTs, rightTs: staticEndTs };
  }
  const maxAllowedRight = staticEndTs + Math.max(1.5, bucketSecs);
  const rightTs = Math.min(maxAllowedRight, refNow - bucketSecs);
  const leftTs = rightTs - spanSecs;
  return { leftTs, rightTs };
}

/**
 * Projects any normalized scrubber window `[startFrac, endFrac]` onto the live or frozen
 * continuous overview timeline so zoomed views glide with the exact same 60 FPS fluidity
 * instead of falling back to chunky 1-second integer jumps.
 */
export function computeViewportBounds(
  staticStartTs: number,
  staticEndTs: number,
  spanSecs: number,
  bucketSecs: number,
  startFrac: number,
  endFrac: number,
  liveMode: boolean,
  frozenNowSecs?: number | null,
): { leftTs: number; rightTs: number; overviewLeftTs: number; overviewRightTs: number } {
  const { leftTs: overviewLeftTs, rightTs: overviewRightTs } = computeTimelineBounds(
    staticStartTs,
    staticEndTs,
    spanSecs,
    bucketSecs,
    liveMode,
    frozenNowSecs,
  );
  const overviewSpan = Math.max(1, overviewRightTs - overviewLeftTs);
  const s = Math.max(0, Math.min(1, startFrac));
  const e = Math.max(s + 0.01, Math.min(1, endFrac));
  return {
    leftTs: overviewLeftTs + s * overviewSpan,
    rightTs: overviewLeftTs + e * overviewSpan,
    overviewLeftTs,
    overviewRightTs,
  };
}

/** Formats tick labels cleanly based on the visible time window span. */
export function formatAxisTick(ts: number, spanSecs: number): string {
  if (spanSecs >= 3 * 86_400) {
    return new Date(ts * 1000).toLocaleDateString([], {
      month: "numeric",
      day: "numeric",
    });
  }
  if (spanSecs >= 12 * 3600) {
    return new Date(ts * 1000).toLocaleTimeString([], {
      hour: "numeric",
      minute: "2-digit",
    });
  }
  return formatClock(ts);
}

/**
 * Renders a smooth quadratic-bezier filled area wave clipped cleanly to the plot area.
 * Suppresses glowing edge strokes along zero-traffic baseline segments so idle stretches
 * stay calm and crisp instead of leaving a bright hairline along the bottom axis.
 */
export function drawSmoothTrafficWave(
  ctx: CanvasRenderingContext2D,
  samples: GraphSample[],
  getValue: (s: GraphSample) => number,
  xForTs: (ts: number) => number,
  width: number,
  topPad: number,
  bottomY: number,
  peak: number,
  topColor: string,
  bottomColor: string,
  strokeColor: string,
  strokeWidth = 1.35,
): void {
  if (samples.length < 2) return;
  const plotH = Math.max(1, bottomY - topPad);

  const coords = samples.map((s) => {
    const val = getValue(s);
    return {
      x: xForTs(s.ts),
      y: bottomY - Math.min(1, val / peak) * plotH,
      active: val > 0,
    };
  });

  ctx.save();
  ctx.beginPath();
  ctx.rect(0, topPad - 2, width, plotH + 2);
  ctx.clip();

  const grad = ctx.createLinearGradient(0, topPad, 0, bottomY);
  grad.addColorStop(0, topColor);
  grad.addColorStop(1, bottomColor);

  ctx.beginPath();
  ctx.moveTo(coords[0].x, bottomY);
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
  ctx.lineTo(last.x, bottomY);
  ctx.closePath();
  ctx.fillStyle = grad;
  ctx.fill();

  // Stroke only where at least one endpoint is non-zero (avoids glowing flat zero baseline)
  ctx.beginPath();
  let drawing = false;
  for (let i = 0; i < coords.length - 1; i++) {
    const curr = coords[i];
    const next = coords[i + 1];
    if (curr.active || next.active) {
      const midX = (curr.x + next.x) / 2;
      const midY = (curr.y + next.y) / 2;
      if (!drawing) {
        ctx.moveTo(curr.x, curr.y);
        drawing = true;
      }
      ctx.quadraticCurveTo(curr.x, curr.y, midX, midY);
    } else if (drawing) {
      ctx.lineTo(curr.x, curr.y);
      drawing = false;
    }
  }
  if (drawing) {
    ctx.lineTo(last.x, last.y);
  }
  ctx.strokeStyle = strokeColor;
  ctx.lineWidth = strokeWidth;
  ctx.stroke();

  ctx.restore();
}

/** Checks user OS accessibility preference for reduced motion. */
export function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}
