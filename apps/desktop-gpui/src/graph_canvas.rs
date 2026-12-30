use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    canvas, fill, hsla, linear_color_stop, linear_gradient, point, prelude::*, px, rgba, size, App,
    Bounds, ContentMask, FontWeight, Hsla, PaintQuad, PathBuilder, Pixels, Point, SharedString,
    TextAlign, TextRun, Window,
};

use crate::format::format_clock;
use crate::theme::{ui_font_at, Palette};
use crate::timeline_math::{
    compute_timeline_bounds, compute_viewport_bounds, format_axis_tick, pick_tick_step, GraphSample,
};

pub const SCRUBBER_TRACK_PAD: f32 = 14.0;

/// GPU-accelerated quadratic-Bezier filled area wave with vertical linear gradient
/// and zero-baseline noise suppression (`ratio > 0.015`).
#[allow(clippy::too_many_arguments)]
pub fn paint_smooth_traffic_wave<F>(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    samples: &[GraphSample],
    get_value: F,
    x_for_ts: impl Fn(f64) -> f32,
    top_pad: f32,
    bottom_y: f32,
    peak: f64,
    top_color: Hsla,
    bottom_color: Hsla,
    stroke_color: Hsla,
    stroke_width: f32,
) where
    F: Fn(&GraphSample) -> f64,
{
    if samples.len() < 2 {
        return;
    }
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width);
    let plot_h = (bottom_y - top_pad).max(1.0);
    let safe_peak = peak.max(1.0);

    let coords: Vec<(Point<Pixels>, bool)> = samples
        .iter()
        .map(|s| {
            let val = get_value(s);
            let ratio = (val / safe_peak).clamp(0.0, 1.0) as f32;
            let x = ox + x_for_ts(s.ts);
            let y = oy + (bottom_y - ratio * plot_h);
            (point(px(x), px(y)), ratio > 0.015)
        })
        .collect();

    let clip_bounds = Bounds {
        origin: point(px(ox), px(oy + (top_pad - 2.0).max(0.0))),
        size: size(px(w), px(plot_h + 2.0)),
    };

    // Build filled Bezier area path
    let mut fill_builder = PathBuilder::fill();
    fill_builder.move_to(point(coords[0].0.x, px(oy + bottom_y)));
    fill_builder.line_to(coords[0].0);
    for pair in coords.windows(2) {
        let curr = pair[0].0;
        let next = pair[1].0;
        let mid = point(
            px((f32::from(curr.x) + f32::from(next.x)) * 0.5),
            px((f32::from(curr.y) + f32::from(next.y)) * 0.5),
        );
        // Note: GPUI PathBuilder::curve_to takes (to, ctrl)!
        fill_builder.curve_to(mid, curr);
    }
    if let Some((last, _)) = coords.last() {
        fill_builder.line_to(*last);
        fill_builder.line_to(point(last.x, px(oy + bottom_y)));
    }
    fill_builder.close();

    // Build active-only top stroke path (suppresses flat neon hairlines along idle baseline)
    let mut stroke_builder = PathBuilder::stroke(px(stroke_width));
    let mut has_stroke = false;
    let mut drawing = false;
    for pair in coords.windows(2) {
        let (curr, curr_active) = pair[0];
        let (next, next_active) = pair[1];
        if curr_active || next_active {
            let mid = point(
                px((f32::from(curr.x) + f32::from(next.x)) * 0.5),
                px((f32::from(curr.y) + f32::from(next.y)) * 0.5),
            );
            if !drawing {
                stroke_builder.move_to(curr);
                drawing = true;
                has_stroke = true;
            }
            stroke_builder.curve_to(mid, curr);
        } else if drawing {
            stroke_builder.line_to(curr);
            drawing = false;
        }
    }
    if drawing {
        if let Some((last, _)) = coords.last() {
            stroke_builder.line_to(*last);
        }
    }

    let grad = linear_gradient(
        180.0,
        linear_color_stop(top_color, 0.0),
        linear_color_stop(bottom_color, 1.0),
    );

    window.with_content_mask(
        Some(ContentMask {
            bounds: clip_bounds,
        }),
        |window| {
            if let Ok(fill_path) = fill_builder.build() {
                window.paint_path(fill_path, grad);
            }
            if has_stroke {
                if let Ok(stroke_path) = stroke_builder.build() {
                    window.paint_path(stroke_path, stroke_color);
                }
            }
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_centered_label(
    window: &mut Window,
    cx: &mut App,
    text: String,
    center_x: f32,
    center_y: f32,
    font_size: f32,
    weight: FontWeight,
    color: Hsla,
) {
    let shared = SharedString::from(text);
    let len = shared.len();
    let run = TextRun {
        len,
        font: ui_font_at(weight),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window
        .text_system()
        .shape_line(shared, px(font_size), &[run], None);
    let text_w = f32::from(shaped.width);
    let line_h = px(font_size + 4.0);
    // Keep sub-pixel x for silky-smooth gliding without 1px stepping!
    let origin = point(
        px(center_x - text_w * 0.5),
        px(center_y - (font_size + 4.0) * 0.5),
    );
    let _ = shaped.paint(origin, line_h, TextAlign::Left, None, window, cx);
}

#[derive(Clone)]
pub struct TrafficPaintData {
    pub samples: Vec<GraphSample>,
    pub base_start_ts: f64,
    pub base_end_ts: f64,
    pub window_span_secs: f64,
    pub bucket_secs: f64,
    pub start_frac: f32,
    pub end_frac: f32,
    pub now_secs: f64,
    pub paused: bool,
    pub paused_at_secs: Option<f64>,
    pub peak: f64,
    pub selection_ts: Option<(f64, f64)>,
    pub palette: Palette,
    pub is_dark: bool,
    pub bounds_slot: Rc<Cell<Bounds<Pixels>>>,
}

pub fn traffic_canvas_element(data: TrafficPaintData) -> impl IntoElement {
    canvas(
        move |bounds, _window, _cx| {
            data.bounds_slot.set(bounds);
            data
        },
        move |bounds, data, window, cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w < 16.0 || h < 56.0 {
                return;
            }

            let top_pad = 44.0_f32;
            let bottom_pad = 26.0_f32;
            let bottom_y = (h - bottom_pad).floor();
            let plot_h = (bottom_y - top_pad).max(1.0);

            let (left_ts, right_ts, _, _) = compute_viewport_bounds(
                data.base_start_ts,
                data.base_end_ts,
                data.window_span_secs,
                data.bucket_secs,
                data.start_frac,
                data.end_frac,
                data.now_secs,
                !data.paused,
                data.paused_at_secs,
            );
            let visible_span = (right_ts - left_ts).max(1.0);
            let x_for_ts = |ts: f64| (((ts - left_ts) / visible_span) as f32) * w;

            // Subtle horizontal gridlines
            let h_grid: Hsla = if data.is_dark {
                hsla(0.0, 0.0, 1.0, 0.05)
            } else {
                hsla(0.0, 0.0, 0.0, 0.06)
            };
            for ratio in [0.25_f32, 0.5, 0.75] {
                let y = oy + (top_pad + plot_h * ratio).round();
                window.paint_quad(fill(
                    Bounds::new(point(px(ox), px(y)), size(px(w), px(1.0))),
                    h_grid,
                ));
            }

            // Gliding epoch-aligned vertical thin gridlines
            let v_grid: Hsla = if data.is_dark {
                hsla(0.0, 0.0, 1.0, 0.048)
            } else {
                hsla(0.0, 0.0, 0.0, 0.06)
            };
            let tick_step = pick_tick_step(visible_span, w, 136.0);
            let first_tick = (left_ts / tick_step).ceil() * tick_step;
            let mut tick_points: Vec<(f32, f64)> = Vec::new();
            let mut t = first_tick;
            while t <= right_ts {
                let x = x_for_ts(t);
                if x >= 0.0 && x <= w {
                    window.paint_quad(fill(
                        Bounds::new(point(px(ox + x), px(oy)), size(px(1.0), px(bottom_y + 3.0))),
                        v_grid,
                    ));
                    if x > 48.0 && x < w - 48.0 {
                        tick_points.push((x, t));
                    }
                }
                t += tick_step;
            }

            // Incoming (bright golden-amber)
            paint_smooth_traffic_wave(
                window,
                bounds,
                &data.samples,
                |s| s.bytes_in,
                x_for_ts,
                top_pad,
                bottom_y,
                data.peak,
                rgba(0xf5c814eb).into(),
                rgba(0xa5841052).into(),
                rgba(0xfde047f2).into(),
                1.4,
            );

            // Outgoing (vivid crimson-magenta)
            paint_smooth_traffic_wave(
                window,
                bounds,
                &data.samples,
                |s| s.bytes_out,
                x_for_ts,
                top_pad,
                bottom_y,
                data.peak,
                rgba(0xe12462db).into(),
                rgba(0xda482a70).into(),
                rgba(0xfb7185e6).into(),
                1.4,
            );

            // Dedicated crisp axis strip + baseline hairline
            window.paint_quad(fill(
                Bounds::new(
                    point(px(ox), px(oy + bottom_y)),
                    size(px(w), px(bottom_pad)),
                ),
                data.palette.bg_canvas,
            ));
            let baseline_col: Hsla = if data.is_dark {
                hsla(0.0, 0.0, 1.0, 0.08)
            } else {
                hsla(0.0, 0.0, 0.0, 0.10)
            };
            window.paint_quad(fill(
                Bounds::new(point(px(ox), px(oy + bottom_y)), size(px(w), px(1.0))),
                baseline_col,
            ));

            // Sub-pixel smooth DirectWrite clock labels
            let label_y = oy + bottom_y + bottom_pad * 0.5;
            for (x, ts) in tick_points {
                paint_centered_label(
                    window,
                    cx,
                    format_axis_tick(ts, visible_span),
                    ox + x,
                    label_y,
                    11.0,
                    FontWeight::NORMAL,
                    data.palette.text_muted,
                );
            }

            // Click-and-drag translucent emerald green slice band
            if let Some((a, b)) = data.selection_ts {
                let lo = a.min(b);
                let hi = a.max(b);
                let x1 = x_for_ts(lo).clamp(0.0, w);
                let x2 = x_for_ts(hi).clamp(0.0, w);
                if x2 > x1 {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(ox + x1), px(oy)),
                            size(px((x2 - x1).max(2.0)), px(bottom_y)),
                        ),
                        rgba(0x229b4c4a),
                    ));
                    let edge: Hsla = rgba(0x34d371c7).into();
                    window.paint_quad(fill(
                        Bounds::new(point(px(ox + x1), px(oy)), size(px(1.0), px(bottom_y))),
                        edge,
                    ));
                    window.paint_quad(fill(
                        Bounds::new(point(px(ox + x2), px(oy)), size(px(1.0), px(bottom_y))),
                        edge,
                    ));

                    let label = format!(
                        "{} – {}",
                        format_clock(lo.round() as i64),
                        format_clock(hi.round() as i64)
                    );
                    let mid_x = ox + ((x1 + x2) * 0.5).clamp(80.0, (w - 80.0).max(80.0));
                    paint_centered_label(
                        window,
                        cx,
                        label,
                        mid_x,
                        oy + 22.0,
                        11.0,
                        FontWeight::MEDIUM,
                        rgba(0xbbf7d0ff).into(),
                    );
                }
            }
        },
    )
    .size_full()
}

#[derive(Clone)]
pub struct ScrubberPaintData {
    pub samples: Vec<GraphSample>,
    pub base_start_ts: f64,
    pub base_end_ts: f64,
    pub window_span_secs: f64,
    pub bucket_secs: f64,
    pub start_frac: f32,
    pub end_frac: f32,
    pub now_secs: f64,
    pub paused: bool,
    pub paused_at_secs: Option<f64>,
    pub peak: f64,
    pub is_dragging: bool,
    pub palette: Palette,
    pub is_dark: bool,
    pub bounds_slot: Rc<Cell<Bounds<Pixels>>>,
}

pub fn time_scrubber_element(data: ScrubberPaintData) -> impl IntoElement {
    canvas(
        move |bounds, _window, _cx| {
            data.bounds_slot.set(bounds);
            data
        },
        move |bounds, data, window, cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w < 24.0 || h < 44.0 {
                return;
            }

            let track_h = 20.0_f32;
            let overview_h = (h - track_h).floor().max(28.0);
            let clock_h = 18.0_f32;
            let wave_bottom = overview_h - clock_h;
            let wave_top = 4.0_f32;

            // Overview canvas backdrop
            window.paint_quad(fill(
                Bounds::new(point(px(ox), px(oy)), size(px(w), px(overview_h))),
                data.palette.bg_canvas,
            ));

            let (left_ts, right_ts) = compute_timeline_bounds(
                data.base_start_ts,
                data.base_end_ts,
                data.window_span_secs,
                data.bucket_secs,
                data.now_secs,
                !data.paused,
                data.paused_at_secs,
            );
            let visible_span = (right_ts - left_ts).max(1.0);
            let x_for_ts = |ts: f64| (((ts - left_ts) / visible_span) as f32) * w;

            // Gliding vertical ticks
            let v_grid: Hsla = if data.is_dark {
                hsla(0.0, 0.0, 1.0, 0.055)
            } else {
                hsla(0.0, 0.0, 0.0, 0.065)
            };
            let tick_step = pick_tick_step(visible_span, w, 118.0);
            let first_tick = (left_ts / tick_step).ceil() * tick_step;
            let mut tick_points: Vec<(f32, f64)> = Vec::new();
            let mut t = first_tick;
            while t <= right_ts {
                let x = x_for_ts(t);
                if x >= 0.0 && x <= w {
                    window.paint_quad(fill(
                        Bounds::new(point(px(ox + x), px(oy)), size(px(1.0), px(wave_bottom))),
                        v_grid,
                    ));
                    if x > 44.0 && x < w - 44.0 {
                        tick_points.push((x, t));
                    }
                }
                t += tick_step;
            }

            // Overview waves (zero-baseline clean)
            paint_smooth_traffic_wave(
                window,
                bounds,
                &data.samples,
                |s| s.bytes_in,
                x_for_ts,
                wave_top,
                wave_bottom,
                data.peak,
                rgba(0xf0c419d9).into(),
                rgba(0xc8911038).into(),
                rgba(0xfacc15e0).into(),
                1.0,
            );
            paint_smooth_traffic_wave(
                window,
                bounds,
                &data.samples,
                |s| s.bytes_out,
                x_for_ts,
                wave_top,
                wave_bottom,
                data.peak,
                rgba(0xe1265ccc).into(),
                rgba(0xb9234833).into(),
                rgba(0xf43f5ed6).into(),
                1.0,
            );

            // Dim masks outside [start_frac, end_frac]
            let dim: Hsla = if data.is_dark {
                hsla(0.0, 0.0, 0.05, 0.58)
            } else {
                hsla(0.0, 0.0, 0.15, 0.18)
            };
            let edge: Hsla = if data.is_dark {
                hsla(0.0, 0.0, 1.0, 0.22)
            } else {
                hsla(0.0, 0.0, 0.0, 0.22)
            };
            let mask_left_x = data.start_frac * w;
            let mask_right_x = data.end_frac * w;
            if data.start_frac > 0.002 {
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(ox), px(oy)),
                        size(px(mask_left_x), px(wave_bottom)),
                    ),
                    dim,
                ));
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(ox + mask_left_x), px(oy)),
                        size(px(1.0), px(wave_bottom)),
                    ),
                    edge,
                ));
            }
            if data.end_frac < 0.998 {
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(ox + mask_right_x), px(oy)),
                        size(px((w - mask_right_x).max(0.0)), px(wave_bottom)),
                    ),
                    dim,
                ));
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(ox + mask_right_x), px(oy)),
                        size(px(1.0), px(wave_bottom)),
                    ),
                    edge,
                ));
            }

            // Divider + DirectWrite timestamps
            window.paint_quad(fill(
                Bounds::new(point(px(ox), px(oy + wave_bottom)), size(px(w), px(1.0))),
                data.palette.border_subtle,
            ));
            let clock_y = oy + wave_bottom + clock_h * 0.5;
            for (x, ts) in tick_points {
                paint_centered_label(
                    window,
                    cx,
                    format_axis_tick(ts, visible_span),
                    ox + x,
                    clock_y,
                    10.0,
                    FontWeight::NORMAL,
                    data.palette.text_muted,
                );
            }

            // Slim, low-glare GlassWire-style scrubber track + compact 9px thumbs
            let track_w = (w - SCRUBBER_TRACK_PAD * 2.0).max(1.0);
            let track_y = oy + overview_h + track_h * 0.5;
            let is_zoomed = data.start_frac > 0.002 || data.end_frac < 0.998;
            let rail_col: Hsla = if data.is_dark {
                hsla(0.0, 0.0, 1.0, 0.09)
            } else {
                hsla(0.0, 0.0, 0.0, 0.11)
            };
            window.paint_quad(PaintQuad {
                bounds: Bounds::new(
                    point(px(ox + SCRUBBER_TRACK_PAD), px(track_y - 1.5)),
                    size(px(track_w), px(3.0)),
                ),
                corner_radii: px(1.5).into(),
                background: rail_col.into(),
                border_widths: px(0.0).into(),
                border_color: gpui::transparent_black(),
                border_style: Default::default(),
            });

            let bar_l = ox + SCRUBBER_TRACK_PAD + data.start_frac * track_w;
            let bar_r = ox + SCRUBBER_TRACK_PAD + data.end_frac * track_w;
            let active_bar_col: Hsla = if is_zoomed || data.is_dragging {
                rgba(0x3b82f6b8).into()
            } else if data.is_dark {
                rgba(0x9ba0ac6b).into()
            } else {
                rgba(0x646e7d6b).into()
            };
            window.paint_quad(PaintQuad {
                bounds: Bounds::new(
                    point(px(bar_l), px(track_y - 1.5)),
                    size(px((bar_r - bar_l).max(6.0)), px(3.0)),
                ),
                corner_radii: px(1.5).into(),
                background: active_bar_col.into(),
                border_widths: px(0.0).into(),
                border_color: gpui::transparent_black(),
                border_style: Default::default(),
            });

            let thumb_fill: Hsla = if is_zoomed || data.is_dragging {
                rgba(0xd1e0faff).into()
            } else if data.is_dark {
                rgba(0x9ea3b0ff).into()
            } else {
                rgba(0x737986ff).into()
            };
            let thumb_border: Hsla = if is_zoomed || data.is_dragging {
                data.palette.accent_blue
            } else {
                data.palette.bg_subbar
            };

            for cx_pos in [bar_l, bar_r] {
                window.paint_quad(PaintQuad {
                    bounds: Bounds::new(
                        point(px(cx_pos - 4.5), px(track_y - 4.5)),
                        size(px(9.0), px(9.0)),
                    ),
                    corner_radii: px(4.5).into(),
                    background: thumb_fill.into(),
                    border_widths: px(1.2).into(),
                    border_color: thumb_border,
                    border_style: Default::default(),
                });
            }
        },
    )
    .size_full()
}

pub fn mini_wave_element(samples: Vec<GraphSample>, now_secs: f64, peak: f64) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| samples,
        move |bounds, samples, window, _cx| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if samples.len() < 2 || w < 10.0 || h < 10.0 {
                return;
            }
            let last_ts = samples[samples.len() - 1].ts;
            let (left_ts, right_ts) =
                compute_timeline_bounds(last_ts - 60.0, last_ts, 60.0, 2.0, now_secs, true, None);
            let span = (right_ts - left_ts).max(1.0);
            let x_for_ts = |ts: f64| (((ts - left_ts) / span) as f32) * w;

            paint_smooth_traffic_wave(
                window,
                bounds,
                &samples,
                |s| s.bytes_in,
                x_for_ts,
                4.0,
                h,
                peak,
                rgba(0xf5c814e6).into(),
                rgba(0xa5841040).into(),
                rgba(0xfde047f2).into(),
                1.2,
            );
            paint_smooth_traffic_wave(
                window,
                bounds,
                &samples,
                |s| s.bytes_out,
                x_for_ts,
                4.0,
                h,
                peak,
                rgba(0xe12462d9).into(),
                rgba(0xda482a59).into(),
                rgba(0xfb7185e6).into(),
                1.2,
            );
        },
    )
    .size_full()
}

/// Synchronized 60 FPS subtle background traffic wave painted inside the Firewall hero banner.
#[allow(clippy::too_many_arguments)]
pub fn firewall_hero_wave_element(
    samples: Vec<GraphSample>,
    base_start_ts: f64,
    base_end_ts: f64,
    window_span_secs: f64,
    bucket_secs: f64,
    now_secs: f64,
    paused: bool,
    paused_at_secs: Option<f64>,
    peak: f64,
) -> impl IntoElement {
    canvas(
        move |_bounds, _window, _cx| samples,
        move |bounds, samples, window, _cx| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if samples.len() < 2 || w < 16.0 || h < 16.0 {
                return;
            }
            let (left_ts, right_ts) = compute_timeline_bounds(
                base_start_ts,
                base_end_ts,
                window_span_secs,
                bucket_secs,
                now_secs,
                !paused,
                paused_at_secs,
            );
            let span = (right_ts - left_ts).max(1.0);
            let x_for_ts = |ts: f64| (((ts - left_ts) / span) as f32) * w;

            paint_smooth_traffic_wave(
                window,
                bounds,
                &samples,
                |s| s.bytes_in,
                x_for_ts,
                8.0,
                h,
                peak,
                rgba(0xf0c4198c).into(),
                rgba(0xb4821024).into(),
                rgba(0xfacc15a6).into(),
                1.1,
            );
            paint_smooth_traffic_wave(
                window,
                bounds,
                &samples,
                |s| s.bytes_out,
                x_for_ts,
                8.0,
                h,
                peak,
                rgba(0xe1265c85).into(),
                rgba(0xb9234824).into(),
                rgba(0xf43f5e99).into(),
                1.1,
            );
        },
    )
    .size_full()
}
