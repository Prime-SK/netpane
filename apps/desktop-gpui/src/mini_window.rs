use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{div, prelude::*, px, svg, Context, FontWeight, Render, Window, WindowControlArea};
use netpane_core_model::{IpcRequest, IpcResponse, TimeRange};

use crate::assets::Icon;
use crate::backend::BackendClient;
use crate::format::format_bytes;
use crate::graph_canvas::mini_wave_element;
use crate::theme::{AppTheme, UiFont};
use crate::timeline_math::{build_epoch_aligned_series, GraphSample};

fn unix_now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Always-on-top translucent-style Floating Mini Viewer window (`292x102`).
pub struct MiniViewer {
    backend: BackendClient,
    theme: AppTheme,
    samples: Vec<GraphSample>,
    peak: f64,
    in_rate: u64,
    out_rate: u64,
}

impl MiniViewer {
    pub fn new(backend: BackendClient, theme: AppTheme, cx: &mut Context<Self>) -> Self {
        let view = Self {
            backend,
            theme,
            samples: Vec::new(),
            peak: 16_384.0,
            in_rate: 0,
            out_rate: 0,
        };
        view.spawn_poller(cx);
        view
    }

    fn spawn_poller(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| loop {
            let end_ts = unix_now_secs().floor() as i64;
            let start_ts = end_ts - 62;
            let req = IpcRequest::QueryGraph {
                range: TimeRange { start_ts, end_ts },
                app_id: None,
                protocol: None,
                publisher: None,
                network_filter: None,
            };
            let client = backend.clone();
            let res = cx
                .background_executor()
                .spawn(async move { client.dispatch_blocking(req) })
                .await;

            let keep_going = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::Graph(snap)) = res {
                    let raw: Vec<(i64, u64, u64)> = snap
                        .points
                        .iter()
                        .map(|pt| (pt.ts, pt.bytes_in, pt.bytes_out))
                        .collect();
                    let series =
                        build_epoch_aligned_series(&raw, snap.range.start_ts, snap.range.end_ts, 2);
                    if let Some(latest) = series
                        .len()
                        .checked_sub(2)
                        .and_then(|i| series.get(i))
                        .or_else(|| series.last())
                    {
                        state.in_rate = latest.bytes_in.round() as u64;
                        state.out_rate = latest.bytes_out.round() as u64;
                    }
                    state.samples = series;
                    cx.notify();
                }
            });
            if keep_going.is_err() {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(1)).await;
        })
        .detach();
    }
}

impl Render for MiniViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let now = unix_now_secs();
        let desired = self
            .samples
            .iter()
            .map(|s| s.bytes_in.max(s.bytes_out) * 1.25)
            .fold(16_384.0_f64, f64::max);
        self.peak += (desired - self.peak) * 0.14;

        // Smooth 60 FPS continuous wave animation
        window.request_animation_frame();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg_canvas)
            .border_1()
            .border_color(p.border_strong)
            .ui_font()
            .child(
                div()
                    .h(px(24.0))
                    .w_full()
                    .bg(p.bg_subbar)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .items_center()
                    .px(px(8.0))
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .window_control_area(WindowControlArea::Drag)
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.wave_in)
                                    .child(format!("↓ {}/s", format_bytes(self.in_rate))),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.wave_out)
                                    .child(format!("↑ {}/s", format_bytes(self.out_rate))),
                            ),
                    )
                    .child(
                        div()
                            .id("mini-close")
                            .size(px(18.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|_, _, window, _| {
                                window.remove_window();
                            }))
                            .child(
                                svg()
                                    .path(Icon::Close.path())
                                    .size(px(10.0))
                                    .text_color(p.text_secondary),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(mini_wave_element(self.samples.clone(), now, self.peak)),
            )
    }
}
