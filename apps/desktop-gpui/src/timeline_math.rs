use crate::format::{format_clock, format_hour_min, format_month_year, format_short_date};

/// Single timestamped bandwidth point (bytes/sec incoming & outgoing).
#[derive(Debug, Clone, Copy)]
pub struct GraphSample {
    pub ts: f64,
    pub bytes_in: f64,
    pub bytes_out: f64,
}

/// Picks clean human-friendly clock tick spacing from 10 seconds all the way up to 3 months
/// so `5 Minutes`, `3 Hours`, `24 Hours`, `Week`, `Month`, and `All Time` NEVER overlap!
pub fn pick_tick_step(span_secs: f64, width_px: f32, min_label_gap_px: f32) -> f64 {
    let target_ticks = ((width_px / min_label_gap_px).floor() as i32).max(3) as f64;
    let raw = span_secs / target_ticks;
    const NICE_STEPS: &[f64] = &[
        10.0,
        15.0,
        20.0,
        30.0,
        60.0,
        120.0,
        300.0,
        600.0,
        900.0,
        1_800.0,
        3_600.0,
        7_200.0,
        14_400.0,
        21_600.0,
        43_200.0,
        86_400.0,    // 1 day
        172_800.0,   // 2 days
        259_200.0,   // 3 days
        604_800.0,   // 1 week
        1_209_600.0, // 2 weeks
        2_592_000.0, // ~1 month (30 days)
        5_184_000.0, // ~2 months (60 days)
        7_776_000.0, // ~3 months (90 days)
    ];
    for &step in NICE_STEPS {
        if step >= raw {
            return step;
        }
    }
    7_776_000.0
}

/// Universal continuous wall-clock timeline bounds so the main Graph, bottom Time Machine
/// Scrubber, Firewall hero wave, and Mini Viewer ALL glide leftward in exact sub-pixel
/// lockstep at 60 FPS — whether unzoomed (`[0, 1]`) or zoomed (`[start_frac, end_frac]`).
pub fn compute_timeline_bounds(
    static_start_ts: f64,
    static_end_ts: f64,
    span_secs: f64,
    bucket_secs: f64,
    now_secs: f64,
    live_mode: bool,
    frozen_now_secs: Option<f64>,
) -> (f64, f64) {
    let ref_now = if live_mode {
        Some(now_secs)
    } else {
        frozen_now_secs
    };
    let Some(now) = ref_now else {
        return (static_start_ts, static_end_ts);
    };
    let max_allowed_right = static_end_ts + bucket_secs.max(1.5);
    let right_ts = max_allowed_right.min(now - bucket_secs);
    let left_ts = right_ts - span_secs;
    (left_ts, right_ts)
}

/// Projects any normalized scrubber window `[start_frac, end_frac]` onto the continuous
/// live or frozen overview timeline so zoomed views stay silky smooth at 60 FPS.
#[allow(clippy::too_many_arguments)]
pub fn compute_viewport_bounds(
    static_start_ts: f64,
    static_end_ts: f64,
    span_secs: f64,
    bucket_secs: f64,
    start_frac: f32,
    end_frac: f32,
    now_secs: f64,
    live_mode: bool,
    frozen_now_secs: Option<f64>,
) -> (f64, f64, f64, f64) {
    let (overview_left, overview_right) = compute_timeline_bounds(
        static_start_ts,
        static_end_ts,
        span_secs,
        bucket_secs,
        now_secs,
        live_mode,
        frozen_now_secs,
    );
    let overview_span = (overview_right - overview_left).max(1.0);
    let s = f64::from(start_frac.clamp(0.0, 1.0));
    let e = f64::from(end_frac).clamp(s + 0.01, 1.0);
    (
        overview_left + s * overview_span,
        overview_left + e * overview_span,
        overview_left,
        overview_right,
    )
}

/// Formats axis clock labels cleanly based on the visible span width.
pub fn format_axis_tick(ts_secs: f64, span_secs: f64) -> String {
    let ts = ts_secs.round() as i64;
    if span_secs >= 120.0 * 86_400.0 {
        format_month_year(ts)
    } else if span_secs >= 3.0 * 86_400.0 {
        format_short_date(ts)
    } else if span_secs >= 12.0 * 3600.0 {
        format_hour_min(ts)
    } else {
        format_clock(ts)
    }
}

/// Builds a dense epoch-aligned bucket series from sparse backend points (normalized to bytes/sec).
pub fn build_epoch_aligned_series(
    points: &[(i64, u64, u64)],
    start_ts: i64,
    end_ts: i64,
    step_secs: i64,
) -> Vec<GraphSample> {
    let step = step_secs.max(1);
    let first_bucket = (start_ts / step) * step - step;
    let last_bucket = (end_ts / step) * step + step;
    let count = (((last_bucket - first_bucket) / step) + 1).clamp(2, 400) as usize;

    let mut out: Vec<GraphSample> = (0..count)
        .map(|i| GraphSample {
            ts: (first_bucket + (i as i64) * step) as f64,
            bytes_in: 0.0,
            bytes_out: 0.0,
        })
        .collect();

    for &(ts, b_in, b_out) in points {
        let b_ts = (ts / step) * step;
        let idx = (b_ts - first_bucket) / step;
        if idx >= 0 && (idx as usize) < count {
            let slot = &mut out[idx as usize];
            slot.bytes_in += b_in as f64;
            slot.bytes_out += b_out as f64;
        }
    }

    if step > 1 {
        let divisor = step as f64;
        for sample in &mut out {
            sample.bytes_in = (sample.bytes_in / divisor).round();
            sample.bytes_out = (sample.bytes_out / divisor).round();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoomed_viewport_projects_continuously() {
        let (l1, r1, _, _) =
            compute_viewport_bounds(700.0, 1000.0, 300.0, 2.0, 0.2, 0.8, 1000.25, true, None);
        let (l2, r2, _, _) =
            compute_viewport_bounds(700.0, 1000.0, 300.0, 2.0, 0.2, 0.8, 1000.75, true, None);
        assert!((l2 - l1 - 0.5).abs() < 1e-6);
        assert!((r2 - r1 - 0.5).abs() < 1e-6);
        assert!(((r1 - l1) - 180.0).abs() < 1e-4);
    }

    #[test]
    fn all_time_ticks_stay_uncrowded() {
        let span = 365.0 * 86_400.0;
        let step = pick_tick_step(span, 1000.0, 136.0);
        let ticks = (span / step).floor() as usize;
        assert!(
            (4..=10).contains(&ticks),
            "expected 4..=10 ticks, got {ticks}"
        );
    }

    #[test]
    fn pause_freezes_at_exact_subsecond() {
        let (l1, r1) =
            compute_timeline_bounds(700.0, 1000.0, 300.0, 2.0, 1005.0, false, Some(1000.42));
        let (l2, r2) =
            compute_timeline_bounds(700.0, 1000.0, 300.0, 2.0, 1010.0, false, Some(1000.42));
        assert!((l1 - l2).abs() < 1e-9);
        assert!((r1 - r2).abs() < 1e-9);
    }
}
