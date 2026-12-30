use std::f32::consts::{FRAC_PI_2, TAU};

use chrono::{Datelike, NaiveDate};
use gpui::{
    canvas, deferred, div, hsla, img, point, prelude::*, px, relative, rgba, svg, AnyElement,
    Context, FontWeight, PathBuilder, Window,
};
use netpane_core_model::{
    ExportFormat, IpcRequest, IpcResponse, NetworkScope, QuotaPeriod, TrafficDirection, UsageQuota,
};

use crate::app::{NetpaneRoot, OpenPopover};
use crate::assets::Icon;
use crate::calendar::{
    build_calendar_cells, can_step_forward, end_of_week, first_of_month, format_selection_label,
    resolve_usage_time_range, shift_month, start_of_week, step_selection, today_local,
    UsageDateSelection, UsagePeriodMode, MONTH_NAMES, WEEKDAYS,
};
use crate::flags::country_flag;
use crate::format::format_bytes;
use crate::helpers::save_export_file_sync;
use crate::theme::{elev_menu, Palette};

const DEFAULT_USAGE_ROWS: usize = 18;
const GB: u64 = 1024 * 1024 * 1024;

/// Anti-aliased DirectX 11 circular donut chart (`128x128`) showing incoming (yellow)
/// vs outgoing (crimson-magenta) share with a centered bold tabular total.
fn donut_ring_element(total_in: u64, total_out: u64, p: Palette, is_dark: bool) -> AnyElement {
    let total = total_in.saturating_add(total_out);
    let in_frac = if total == 0 {
        0.0_f32
    } else {
        (total_in as f64 / total as f64).clamp(0.0, 1.0) as f32
    };

    let ring = canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let cx_pt = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy_pt = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let radius =
                (f32::from(bounds.size.width).min(f32::from(bounds.size.height)) * 0.5) - 6.0;
            if radius < 10.0 {
                return;
            }

            let stroke_w = 9.0_f32;
            let track_col = if is_dark {
                hsla(0.0, 0.0, 1.0, 0.08)
            } else {
                hsla(0.0, 0.0, 0.0, 0.08)
            };

            let paint_arc = |window: &mut Window, start_a: f32, sweep_a: f32, color: gpui::Hsla| {
                if sweep_a <= 0.004 {
                    return;
                }
                let steps = ((sweep_a / TAU) * 96.0).ceil().clamp(6.0, 96.0) as usize;
                let mut pb = PathBuilder::stroke(px(stroke_w));
                for i in 0..=steps {
                    let a = start_a + sweep_a * (i as f32 / steps as f32);
                    let pt = point(px(cx_pt + radius * a.cos()), px(cy_pt + radius * a.sin()));
                    if i == 0 {
                        pb.move_to(pt);
                    } else {
                        pb.line_to(pt);
                    }
                }
                if let Ok(path) = pb.build() {
                    window.paint_path(path, color);
                }
            };

            if total == 0 {
                paint_arc(window, -FRAC_PI_2, TAU, track_col);
            } else {
                let in_sweep = in_frac * TAU;
                let out_sweep = (1.0 - in_frac) * TAU;
                if in_sweep > 0.004 {
                    paint_arc(window, -FRAC_PI_2, in_sweep, p.wave_in);
                }
                if out_sweep > 0.004 {
                    paint_arc(window, -FRAC_PI_2 + in_sweep, out_sweep, p.wave_out);
                }
            }
        },
    )
    .size_full();

    div()
        .relative()
        .size(px(128.0))
        .mx_auto()
        .my(px(4.0))
        .child(ring)
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(p.text_muted)
                        .child("Total"),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text_primary)
                        .child(format_bytes(total)),
                ),
        )
        .into_any_element()
}

fn scope_label(scope: NetworkScope) -> &'static str {
    match scope {
        NetworkScope::All => "All",
        NetworkScope::Wan => "WAN",
        NetworkScope::Lan => "LAN",
    }
}

fn direction_label(dir: TrafficDirection) -> &'static str {
    match dir {
        TrafficDirection::Both => "↓↑",
        TrafficDirection::Incoming => "↓ In",
        TrafficDirection::Outgoing => "↑ Out",
    }
}

fn render_dual_bar(b_in: u64, b_out: u64, max_total: u64, p: Palette, is_dark: bool) -> AnyElement {
    let denom = max_total.max(1) as f32;
    let in_pct = (b_in as f32 / denom).clamp(0.0, 1.0);
    let out_pct = (b_out as f32 / denom).clamp(0.0, 1.0 - in_pct);
    let track = if is_dark {
        hsla(0.0, 0.0, 1.0, 0.06)
    } else {
        hsla(0.0, 0.0, 0.0, 0.07)
    };

    div()
        .h(px(3.5))
        .w_full()
        .rounded(px(2.0))
        .bg(track)
        .overflow_hidden()
        .flex()
        .flex_row()
        .child(div().h_full().w(relative(in_pct)).bg(p.wave_in))
        .child(div().h_full().w(relative(out_pct)).bg(p.wave_out))
        .into_any_element()
}

fn v_bar_height(val: u64, max_bar: u64) -> f32 {
    if val == 0 {
        4.0
    } else {
        ((val as f64 / max_bar.max(1) as f64) * 112.0)
            .round()
            .clamp(6.0, 112.0) as f32
    }
}

impl NetpaneRoot {
    pub(crate) fn refresh_usage(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let range = resolve_usage_time_range(&self.usage_date);
        let scope = self.usage_scope;
        let direction = self.usage_direction;
        let network_filter = self.selected_network.clone();

        cx.spawn(async move |this, cx| {
            let (usage_res, quota_res) = cx
                .background_executor()
                .spawn(async move {
                    let u = backend.dispatch_blocking(IpcRequest::QueryUsage {
                        range,
                        scope,
                        direction,
                        network_filter,
                    });
                    let q = backend.dispatch_blocking(IpcRequest::GetQuotaStatus);
                    (u, q)
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::Usage(summary)) = usage_res {
                    for app in &summary.apps {
                        state
                            .icon_cache
                            .ingest(app.app_id, app.icon_data_url.as_deref());
                    }
                    for host in &summary.hosts {
                        state
                            .icon_cache
                            .ingest_url(host.primary_app_icon.as_deref());
                    }
                    state.usage_summary = Some(summary);
                }
                if let Ok(IpcResponse::Quota(q)) = quota_res {
                    state.quota_status = Some(q);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn export_usage(&mut self, format: ExportFormat, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let range = resolve_usage_time_range(&self.usage_date);
        let network_filter = self.selected_network.clone();
        let today = today_local();
        let ext = match format {
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
        };
        let filter_label = match format {
            ExportFormat::Csv => "CSV Spreadsheet",
            ExportFormat::Json => "JSON Data",
        };
        let default_name = format!("netpane-usage-{today}.{ext}");

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let resp = backend.dispatch_blocking(IpcRequest::ExportUsage {
                        range,
                        format,
                        network_filter,
                    })?;
                    match resp {
                        IpcResponse::ExportedData { content, .. } => {
                            save_export_file_sync(&default_name, ext, filter_label, &content)
                        }
                        IpcResponse::Error { message } => Err(message),
                        _ => Err("Unexpected export response".to_string()),
                    }
                })
                .await;

            let _ = this.update(cx, |state, cx| match res {
                Ok(Some(saved_name)) => {
                    state.show_toast(format!("Exported {saved_name}"), false, cx);
                }
                Ok(None) => {}
                Err(err) => {
                    state.show_toast(format!("Export failed: {err}"), true, cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn open_quota_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let existing = self
            .quota_status
            .as_ref()
            .and_then(|s| s.quota.as_ref())
            .cloned();

        let name = existing
            .as_ref()
            .map(|q| q.name.clone())
            .unwrap_or_else(|| "Monthly ISP Cap".to_string());
        let limit_gb = existing
            .as_ref()
            .map(|q| (q.limit_bytes / GB).max(1))
            .unwrap_or(500);
        let warn_pct = existing.as_ref().map(|q| q.warn_percent).unwrap_or(80);
        self.quota_period = existing
            .as_ref()
            .map(|q| q.period)
            .unwrap_or(QuotaPeriod::Monthly);
        self.quota_enabled = existing.as_ref().map(|q| q.enabled).unwrap_or(true);

        let theme = self.theme;
        self.quota_name_input.update(cx, |inp, cx| {
            inp.set_theme(theme, cx);
            inp.set_value(name, cx);
            inp.focus(window, cx);
        });
        self.quota_limit_input.update(cx, |inp, cx| {
            inp.set_theme(theme, cx);
            inp.set_value(limit_gb.to_string(), cx);
        });
        self.quota_warn_input.update(cx, |inp, cx| {
            inp.set_theme(theme, cx);
            inp.set_value(warn_pct.to_string(), cx);
        });

        self.open_popover = None;
        self.quota_modal_open = true;
        cx.notify();
    }

    pub(crate) fn save_quota_modal(&mut self, cx: &mut Context<Self>) {
        let raw_name = self.quota_name_input.read(cx).value().trim().to_string();
        let name = if raw_name.is_empty() {
            "Data Cap".to_string()
        } else {
            raw_name
        };
        let limit_gb = self
            .quota_limit_input
            .read(cx)
            .value()
            .trim()
            .parse::<u64>()
            .unwrap_or(500)
            .clamp(1, 100_000);
        let warn_pct = self
            .quota_warn_input
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .unwrap_or(80)
            .clamp(10, 100);

        let existing = self.quota_status.as_ref().and_then(|s| s.quota.as_ref());
        let quota = UsageQuota {
            id: existing.map(|q| q.id).unwrap_or(0),
            name: name.clone(),
            limit_bytes: limit_gb.saturating_mul(GB),
            period: self.quota_period,
            reset_day: existing.map(|q| q.reset_day).unwrap_or(1),
            warn_percent: warn_pct,
            enabled: self.quota_enabled,
        };

        self.quota_modal_open = false;
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::SaveQuota { quota }) })
                .await;
            let _ = this.update(cx, |state, cx| match res {
                Ok(IpcResponse::Error { message }) => {
                    state.show_toast(format!("Quota save failed: {message}"), true, cx);
                }
                Ok(_) => {
                    state.refresh_usage(cx);
                    state.show_toast(
                        format!("Saved data cap \"{name}\" ({limit_gb} GB)"),
                        false,
                        cx,
                    );
                }
                Err(err) => {
                    state.show_toast(format!("Quota save failed: {err}"), true, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn render_usage_tab(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let is_dark = self.theme.is_dark();
        let today = today_local();
        let can_fwd = can_step_forward(&self.usage_date, today);
        let cal_open = self.open_popover == Some(OpenPopover::UsageCalendar);
        let mode_open = self.open_popover == Some(OpenPopover::UsagePeriodMode);
        let scope_open = self.open_popover == Some(OpenPopover::UsageScope);
        let dir_open = self.open_popover == Some(OpenPopover::UsageDirection);

        // 1. 40px Usage Calendar & Network Filter Subbar
        let mut center_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(4.0));

        if self.usage_date.mode != UsagePeriodMode::Custom {
            center_bar = center_bar.child(
                div()
                    .id("usage-prev-period")
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.usage_date = step_selection(&this.usage_date, -1, today_local());
                        this.open_popover = None;
                        this.refresh_usage(cx);
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(Icon::ChevronLeft.path())
                            .size(px(14.0))
                            .text_color(p.text_secondary),
                    ),
            );
        }

        center_bar = center_bar.child(
            div()
                .id("usage-date-trigger")
                .h(px(28.0))
                .px(px(12.0))
                .rounded(px(6.0))
                .bg(if cal_open { p.bg_hover } else { p.bg_panel })
                .border_1()
                .border_color(if cal_open {
                    p.border_strong
                } else {
                    p.border_subtle
                })
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.open_popover == Some(OpenPopover::UsageCalendar) {
                        this.open_popover = None;
                        this.cal_custom_draft_start = None;
                    } else {
                        let focus = if this.usage_date.mode == UsagePeriodMode::Custom {
                            this.usage_date.custom_end
                        } else {
                            this.usage_date.anchor
                        };
                        this.cal_view_year = focus.year();
                        this.cal_view_month = focus.month();
                        this.cal_custom_draft_start = None;
                        this.open_popover = Some(OpenPopover::UsageCalendar);
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_primary)
                        .child(format_selection_label(&self.usage_date, today)),
                ),
        );

        if self.usage_date.mode != UsagePeriodMode::Custom {
            let mut next_btn = div()
                .id("usage-next-period")
                .size(px(28.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(Icon::ChevronRight.path())
                        .size(px(14.0))
                        .text_color(if can_fwd {
                            p.text_secondary
                        } else {
                            hsla(0.0, 0.0, 0.5, 0.35)
                        }),
                );
            if can_fwd {
                next_btn = next_btn
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.usage_date = step_selection(&this.usage_date, 1, today_local());
                        this.open_popover = None;
                        this.refresh_usage(cx);
                        cx.notify();
                    }));
            }
            center_bar = center_bar.child(next_btn);
        }

        let mode_btn = div()
            .id("usage-mode-trigger")
            .h(px(28.0))
            .min_w(px(90.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .bg(if mode_open { p.bg_hover } else { p.bg_panel })
            .border_1()
            .border_color(if mode_open {
                p.border_strong
            } else {
                p.border_subtle
            })
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_hover))
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_popover = if this.open_popover == Some(OpenPopover::UsagePeriodMode) {
                    None
                } else {
                    Some(OpenPopover::UsagePeriodMode)
                };
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .child(self.usage_date.mode.label()),
            )
            .child(
                svg()
                    .path(Icon::ChevronDown.path())
                    .size(px(12.0))
                    .text_color(p.text_muted),
            );

        let subbar = div()
            .h(px(40.0))
            .w_full()
            .bg(p.bg_subbar)
            .border_b_1()
            .border_color(p.border_subtle)
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(self.render_network_trigger(p, cx)),
            )
            .child(center_bar)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .child(mode_btn),
            );

        // 2. Summary data
        let (total_in, total_out, lan_in, lan_out, wan_in, wan_out) =
            if let Some(u) = &self.usage_summary {
                (
                    u.total_in,
                    u.total_out,
                    u.lan_in,
                    u.lan_out,
                    u.wan_in,
                    u.wan_out,
                )
            } else {
                (0, 0, 0, 0, 0, 0)
            };
        let lan_total = lan_in.saturating_add(lan_out);
        let wan_total = wan_in.saturating_add(wan_out);
        let max_bar = lan_in.max(lan_out).max(wan_in).max(wan_out).max(1);

        let quota_active = self
            .quota_status
            .as_ref()
            .and_then(|s| s.quota.as_ref())
            .is_some_and(|q| q.enabled);

        let left_controls = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .mb(px(12.0))
            .child(
                div()
                    .id("usage-scope-btn")
                    .flex_1()
                    .min_w_0()
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .bg(if scope_open { p.bg_hover } else { p.bg_canvas })
                    .border_1()
                    .border_color(if scope_open {
                        p.border_strong
                    } else {
                        p.border_subtle
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_popover = if this.open_popover == Some(OpenPopover::UsageScope) {
                            None
                        } else {
                            Some(OpenPopover::UsageScope)
                        };
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(scope_label(self.usage_scope)),
                    )
                    .child(
                        svg()
                            .path(Icon::ChevronDown.path())
                            .size(px(11.0))
                            .text_color(p.text_muted),
                    ),
            )
            .child(
                div()
                    .id("usage-dir-btn")
                    .flex_1()
                    .min_w_0()
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .bg(if dir_open { p.bg_hover } else { p.bg_canvas })
                    .border_1()
                    .border_color(if dir_open {
                        p.border_strong
                    } else {
                        p.border_subtle
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_popover =
                            if this.open_popover == Some(OpenPopover::UsageDirection) {
                                None
                            } else {
                                Some(OpenPopover::UsageDirection)
                            };
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(direction_label(self.usage_direction)),
                    )
                    .child(
                        svg()
                            .path(Icon::ChevronDown.path())
                            .size(px(11.0))
                            .text_color(p.text_muted),
                    ),
            )
            .child(
                div()
                    .id("usage-quota-btn")
                    .size(px(28.0))
                    .flex_shrink_0()
                    .rounded(px(6.0))
                    .bg(if quota_active {
                        hsla(0.60, 0.85, 0.56, 0.16)
                    } else {
                        p.bg_canvas
                    })
                    .border_1()
                    .border_color(if quota_active {
                        p.accent_blue
                    } else {
                        p.border_subtle
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_quota_modal(window, cx);
                    }))
                    .child(svg().path(Icon::BellPlus.path()).size(px(13.5)).text_color(
                        if quota_active {
                            p.accent_blue
                        } else {
                            p.text_secondary
                        },
                    )),
            );

        let quota_chip: Option<AnyElement> = self
            .quota_status
            .as_ref()
            .and_then(|st| st.quota.as_ref().filter(|q| q.enabled).map(|q| (st, q)))
            .map(|(st, _)| {
                let pct = st.percent_used.min(100) as f32 / 100.0;
                let bar_col = if st.percent_used >= 90 {
                    p.badge_red
                } else {
                    p.accent_blue
                };
                div()
                    .id("usage-quota-chip")
                    .w_full()
                    .mt(px(10.0))
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(p.bg_canvas)
                    .border_1()
                    .border_color(p.border_subtle)
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_quota_modal(window, cx);
                    }))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .text_size(px(10.5))
                            .child(div().text_color(p.text_muted).child("Data Cap"))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if st.percent_used >= 90 {
                                        p.danger_text
                                    } else {
                                        p.text_primary
                                    })
                                    .child(format!("{}% used", st.percent_used)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .w_full()
                            .rounded(px(2.0))
                            .bg(hsla(0.0, 0.0, 1.0, 0.07))
                            .overflow_hidden()
                            .child(div().h_full().w(relative(pct)).bg(bar_col)),
                    )
                    .into_any_element()
            });

        let summary_col = div()
            .w(px(216.0))
            .h_full()
            .flex_shrink_0()
            .bg(p.bg_panel)
            .border_r_1()
            .border_color(p.border_subtle)
            .px(px(14.0))
            .py(px(14.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(left_controls)
                    .child(donut_ring_element(total_in, total_out, p, is_dark))
                    .child(
                        div()
                            .w_full()
                            .mt(px(12.0))
                            .flex()
                            .flex_row()
                            .justify_around()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.wave_in)
                                            .child("↓ Incoming"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(format_bytes(total_in)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.wave_out)
                                            .child("↑ Outgoing"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(format_bytes(total_out)),
                                    ),
                            ),
                    )
                    .children(quota_chip),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .h(px(150.0))
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_end()
                            .justify_around()
                            .child(self.render_lan_wan_bar_group(
                                p, "LAN", lan_in, lan_out, lan_total, max_bar,
                            ))
                            .child(self.render_lan_wan_bar_group(
                                p, "WAN", wan_in, wan_out, wan_total, max_bar,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("usage-export-csv")
                                    .flex_1()
                                    .h(px(28.0))
                                    .rounded(px(6.0))
                                    .bg(p.bg_canvas)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(5.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_usage(ExportFormat::Csv, cx);
                                    }))
                                    .child(
                                        svg()
                                            .path(Icon::Download.path())
                                            .size(px(12.0))
                                            .text_color(p.text_secondary),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .child("CSV"),
                                    ),
                            )
                            .child(
                                div()
                                    .id("usage-export-json")
                                    .flex_1()
                                    .h(px(28.0))
                                    .rounded(px(6.0))
                                    .bg(p.bg_canvas)
                                    .border_1()
                                    .border_color(p.border_subtle)
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(5.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.export_usage(ExportFormat::Json, cx);
                                    }))
                                    .child(
                                        svg()
                                            .path(Icon::Download.path())
                                            .size(px(12.0))
                                            .text_color(p.text_secondary),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_primary)
                                            .child("JSON"),
                                    ),
                            ),
                    ),
            );

        let body = div()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_row()
            .bg(p.bg_canvas)
            .child(summary_col)
            .child(self.render_usage_apps_col(p, is_dark, cx))
            .child(self.render_usage_hosts_col(p, is_dark, cx))
            .child(self.render_usage_protos_col(p, is_dark, cx));

        div()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(subbar)
            .child(body)
            .into_any_element()
    }

    fn render_lan_wan_bar_group(
        &self,
        p: Palette,
        label: &'static str,
        b_in: u64,
        b_out: u64,
        total: u64,
        max_bar: u64,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .h(px(114.0))
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(4.0))
                    .child(
                        div()
                            .w(px(7.0))
                            .h(px(v_bar_height(b_in, max_bar)))
                            .rounded(px(3.5))
                            .bg(p.wave_in),
                    )
                    .child(
                        div()
                            .w(px(7.0))
                            .h(px(v_bar_height(b_out, max_bar)))
                            .rounded(px(3.5))
                            .bg(p.wave_out),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(p.text_muted)
                    .child(label),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .child(format_bytes(total)),
            )
            .into_any_element()
    }

    fn render_usage_apps_col(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let apps = self
            .usage_summary
            .as_ref()
            .map(|u| u.apps.as_slice())
            .unwrap_or(&[]);
        let max_val = apps
            .iter()
            .map(|a| a.bytes_in.saturating_add(a.bytes_out))
            .max()
            .unwrap_or(1)
            .max(1);
        let limit = if self.usage_expand_apps {
            apps.len()
        } else {
            apps.len().min(DEFAULT_USAGE_ROWS)
        };

        let mut col = div()
            .id("usage-col-apps")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.border_subtle)
            .px(px(14.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .child("Apps"),
            );

        if apps.is_empty() {
            col = col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(p.text_muted)
                    .child("No app traffic recorded in this period."),
            );
        } else {
            for app in &apps[..limit] {
                let icon_el: AnyElement = match self.icon_cache.get(app.app_id) {
                    Some(h) => img(h).size(px(15.0)).flex_shrink_0().into_any_element(),
                    None => svg()
                        .path(Icon::AppWindow.path())
                        .size(px(14.0))
                        .text_color(p.text_muted)
                        .flex_shrink_0()
                        .into_any_element(),
                };
                col = col.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(7.0))
                                        .child(icon_el)
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .text_size(px(12.0))
                                                .text_color(p.text_primary)
                                                .child(app.display_name.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.5))
                                        .text_color(p.text_secondary)
                                        .child(format_bytes(
                                            app.bytes_in.saturating_add(app.bytes_out),
                                        )),
                                ),
                        )
                        .child(render_dual_bar(
                            app.bytes_in,
                            app.bytes_out,
                            max_val,
                            p,
                            is_dark,
                        )),
                );
            }

            if apps.len() > DEFAULT_USAGE_ROWS {
                let extra = apps.len() - DEFAULT_USAGE_ROWS;
                col = col.child(
                    div()
                        .id("usage-more-apps")
                        .self_start()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.bg_hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.usage_expand_apps = !this.usage_expand_apps;
                            cx.notify();
                        }))
                        .text_size(px(11.5))
                        .text_color(p.text_secondary)
                        .child(if self.usage_expand_apps {
                            "Show less".to_string()
                        } else {
                            format!("+{extra} more")
                        }),
                );
            }
        }

        col.into_any_element()
    }

    fn render_usage_hosts_col(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hosts = self
            .usage_summary
            .as_ref()
            .map(|u| u.hosts.as_slice())
            .unwrap_or(&[]);
        let max_val = hosts
            .iter()
            .map(|h| h.bytes_in.saturating_add(h.bytes_out))
            .max()
            .unwrap_or(1)
            .max(1);
        let limit = if self.usage_expand_hosts {
            hosts.len()
        } else {
            hosts.len().min(DEFAULT_USAGE_ROWS)
        };

        let mut col = div()
            .id("usage-col-hosts")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.border_subtle)
            .px(px(14.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .child("Hosts"),
            );

        if hosts.is_empty() {
            col = col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(p.text_muted)
                    .child("No remote hosts recorded in this period."),
            );
        } else {
            for host in &hosts[..limit] {
                let app_ico = host
                    .primary_app_icon
                    .as_deref()
                    .and_then(|url| self.icon_cache.get_url(url));
                col = col.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(7.0))
                                        .child(country_flag(
                                            host.country_code.as_deref(),
                                            host.is_lan,
                                            p,
                                        ))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .text_size(px(12.0))
                                                .text_color(p.text_primary)
                                                .child(host.label.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(p.text_secondary)
                                                .child(format_bytes(
                                                    host.bytes_in.saturating_add(host.bytes_out),
                                                )),
                                        )
                                        .children(
                                            app_ico.map(|h| img(h).size(px(14.0)).flex_shrink_0()),
                                        ),
                                ),
                        )
                        .child(render_dual_bar(
                            host.bytes_in,
                            host.bytes_out,
                            max_val,
                            p,
                            is_dark,
                        )),
                );
            }

            if hosts.len() > DEFAULT_USAGE_ROWS {
                let extra = hosts.len() - DEFAULT_USAGE_ROWS;
                col = col.child(
                    div()
                        .id("usage-more-hosts")
                        .self_start()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.bg_hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.usage_expand_hosts = !this.usage_expand_hosts;
                            cx.notify();
                        }))
                        .text_size(px(11.5))
                        .text_color(p.text_secondary)
                        .child(if self.usage_expand_hosts {
                            "Show less".to_string()
                        } else {
                            format!("+{extra} more")
                        }),
                );
            }
        }

        col.into_any_element()
    }

    fn render_usage_protos_col(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let protos = self
            .usage_summary
            .as_ref()
            .map(|u| u.protocols.as_slice())
            .unwrap_or(&[]);
        let max_val = protos
            .iter()
            .map(|pr| pr.bytes_in.saturating_add(pr.bytes_out))
            .max()
            .unwrap_or(1)
            .max(1);
        let limit = if self.usage_expand_protos {
            protos.len()
        } else {
            protos.len().min(DEFAULT_USAGE_ROWS)
        };

        let mut col = div()
            .id("usage-col-protos")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .px(px(14.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .child("Traffic Type"),
            );

        if protos.is_empty() {
            col = col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(p.text_muted)
                    .child("No protocol breakdown recorded in this period."),
            );
        } else {
            for proto in &protos[..limit] {
                col = col.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(12.0))
                                        .text_color(p.text_primary)
                                        .child(proto.label.clone()),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.5))
                                        .text_color(p.text_secondary)
                                        .child(format_bytes(
                                            proto.bytes_in.saturating_add(proto.bytes_out),
                                        )),
                                ),
                        )
                        .child(render_dual_bar(
                            proto.bytes_in,
                            proto.bytes_out,
                            max_val,
                            p,
                            is_dark,
                        )),
                );
            }

            if protos.len() > DEFAULT_USAGE_ROWS {
                let extra = protos.len() - DEFAULT_USAGE_ROWS;
                col = col.child(
                    div()
                        .id("usage-more-protos")
                        .self_start()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.bg_hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.usage_expand_protos = !this.usage_expand_protos;
                            cx.notify();
                        }))
                        .text_size(px(11.5))
                        .text_color(p.text_secondary)
                        .child(if self.usage_expand_protos {
                            "Show less".to_string()
                        } else {
                            format!("+{extra} more")
                        }),
                );
            }
        }

        col.into_any_element()
    }

    pub(crate) fn render_usage_calendar_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let today = today_local();

        // Month picker popover
        if self.usage_date.mode == UsagePeriodMode::Month {
            let max_m = if self.cal_view_year == today.year() {
                today.month()
            } else {
                12
            };
            let can_next_yr = self.cal_view_year < today.year();

            return div()
                .w(px(236.0))
                .p(px(10.0))
                .rounded(px(10.0))
                .bg(p.bg_header)
                .border_1()
                .border_color(p.border_strong)
                .shadow(elev_menu(is_dark))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id("cal-prev-yr")
                                .size(px(26.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.bg_hover))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.cal_view_year -= 1;
                                    cx.notify();
                                }))
                                .child(
                                    svg()
                                        .path(Icon::ChevronLeft.path())
                                        .size(px(14.0))
                                        .text_color(p.text_secondary),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(self.cal_view_year.to_string()),
                        )
                        .child(
                            div()
                                .id("cal-next-yr")
                                .size(px(26.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(can_next_yr, |d| {
                                    d.cursor_pointer()
                                        .hover(move |s| s.bg(p.bg_hover))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cal_view_year =
                                                (this.cal_view_year + 1).min(today_local().year());
                                            cx.notify();
                                        }))
                                })
                                .child(
                                    svg()
                                        .path(Icon::ChevronRight.path())
                                        .size(px(14.0))
                                        .text_color(if can_next_yr {
                                            p.text_secondary
                                        } else {
                                            hsla(0.0, 0.0, 0.5, 0.35)
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("cal-month-list")
                        .max_h(px(250.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children((1..=max_m).map(|m| {
                            let selected = self.usage_date.anchor.year() == self.cal_view_year
                                && self.usage_date.anchor.month() == m;
                            let year = self.cal_view_year;
                            div()
                                .id(("cal-m", m as usize))
                                .h(px(30.0))
                                .px(px(10.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .bg(if selected {
                                    p.accent_blue
                                } else {
                                    gpui::transparent_black()
                                })
                                .when(!selected, |d| d.hover(move |s| s.bg(p.bg_hover)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.usage_date.anchor = first_of_month(year, m);
                                    this.open_popover = None;
                                    this.refresh_usage(cx);
                                    cx.notify();
                                }))
                                .text_size(px(12.0))
                                .font_weight(if selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if selected {
                                    gpui::white()
                                } else {
                                    p.text_primary
                                })
                                .child(format!("{} {}", MONTH_NAMES[m as usize - 1], year))
                        })),
                )
                .into_any_element();
        }

        // Day / Week / Custom 6x7 Calendar grid
        let cells = build_calendar_cells(self.cal_view_year, self.cal_view_month);
        let can_next_m = self.cal_view_year < today.year()
            || (self.cal_view_year == today.year() && self.cal_view_month < today.month());
        let sel_w_lo = start_of_week(self.usage_date.anchor);
        let sel_w_hi = end_of_week(self.usage_date.anchor);
        let (cust_lo, cust_hi) = if let Some(draft) = self.cal_custom_draft_start {
            (draft, draft)
        } else if self.usage_date.custom_start <= self.usage_date.custom_end {
            (self.usage_date.custom_start, self.usage_date.custom_end)
        } else {
            (self.usage_date.custom_end, self.usage_date.custom_start)
        };

        let mut rows = div().flex().flex_col().gap(px(2.0));
        for row_idx in 0..6 {
            let mut row = div().flex().flex_row().gap(px(2.0));
            for col_idx in 0..7 {
                let d = cells[row_idx * 7 + col_idx];
                let is_future = d > today;
                let is_today = d == today;
                let is_other_m = d.month() != self.cal_view_month;
                let is_selected = match self.usage_date.mode {
                    UsagePeriodMode::Day => d == self.usage_date.anchor,
                    UsagePeriodMode::Week => !is_future && d >= sel_w_lo && d <= sel_w_hi,
                    UsagePeriodMode::Custom => !is_future && d >= cust_lo && d <= cust_hi,
                    UsagePeriodMode::Month => false,
                };

                let text_col = if is_selected {
                    gpui::white()
                } else if is_future {
                    hsla(0.0, 0.0, 0.5, 0.32)
                } else if is_other_m {
                    p.text_muted
                } else {
                    p.text_primary
                };

                let mut cell = div()
                    .id(("cal-d", row_idx * 7 + col_idx))
                    .size(px(34.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(if is_selected {
                        p.accent_blue
                    } else {
                        gpui::transparent_black()
                    })
                    .when(is_today && !is_selected, |el| {
                        el.border_1().border_color(p.accent_blue)
                    })
                    .text_size(px(12.0))
                    .font_weight(if is_selected || is_today {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(text_col)
                    .child(d.day().to_string());

                if !is_future {
                    cell = cell
                        .cursor_pointer()
                        .when(!is_selected, |el| el.hover(move |s| s.bg(p.bg_hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.handle_calendar_cell_click(d, cx);
                        }));
                }

                row = row.child(cell);
            }
            rows = rows.child(row);
        }

        let footer: AnyElement = if self.usage_date.mode == UsagePeriodMode::Custom {
            div()
                .pt(px(6.0))
                .border_t_1()
                .border_color(p.border_subtle)
                .text_size(px(11.0))
                .text_color(p.text_muted)
                .child(if self.cal_custom_draft_start.is_some() {
                    "Click an end date to complete range"
                } else {
                    "Click a start date, then an end date"
                })
                .into_any_element()
        } else {
            let label = if self.usage_date.mode == UsagePeriodMode::Week {
                "Jump to This Week"
            } else {
                "Jump to Today"
            };
            div()
                .pt(px(6.0))
                .border_t_1()
                .border_color(p.border_subtle)
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("cal-jump-today")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.bg_hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let t = today_local();
                            this.usage_date.anchor =
                                if this.usage_date.mode == UsagePeriodMode::Week {
                                    start_of_week(t)
                                } else {
                                    t
                                };
                            this.open_popover = None;
                            this.refresh_usage(cx);
                            cx.notify();
                        }))
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent_blue)
                        .child(label),
                )
                .into_any_element()
        };

        div()
            .w(px(270.0))
            .p(px(10.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("cal-prev-m")
                            .size(px(26.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let (ny, nm) =
                                    shift_month(this.cal_view_year, this.cal_view_month, -1);
                                this.cal_view_year = ny;
                                this.cal_view_month = nm;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(Icon::ChevronLeft.path())
                                    .size(px(14.0))
                                    .text_color(p.text_secondary),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child(format!(
                                "{} {}",
                                MONTH_NAMES[(self.cal_view_month as usize - 1).min(11)]
                                    .to_uppercase(),
                                self.cal_view_year
                            )),
                    )
                    .child(
                        div()
                            .id("cal-next-m")
                            .size(px(26.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(can_next_m, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(p.bg_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let (ny, nm) =
                                            shift_month(this.cal_view_year, this.cal_view_month, 1);
                                        this.cal_view_year = ny;
                                        this.cal_view_month = nm;
                                        cx.notify();
                                    }))
                            })
                            .child(
                                svg()
                                    .path(Icon::ChevronRight.path())
                                    .size(px(14.0))
                                    .text_color(if can_next_m {
                                        p.text_secondary
                                    } else {
                                        hsla(0.0, 0.0, 0.5, 0.35)
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(2.0))
                    .children(WEEKDAYS.into_iter().map(|wd| {
                        div()
                            .w(px(34.0))
                            .flex()
                            .justify_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .child(wd)
                    })),
            )
            .child(rows)
            .child(footer)
            .into_any_element()
    }

    fn handle_calendar_cell_click(&mut self, date: NaiveDate, cx: &mut Context<Self>) {
        match self.usage_date.mode {
            UsagePeriodMode::Day => {
                self.usage_date.anchor = date;
                self.open_popover = None;
                self.refresh_usage(cx);
            }
            UsagePeriodMode::Week => {
                self.usage_date.anchor = start_of_week(date);
                self.open_popover = None;
                self.refresh_usage(cx);
            }
            UsagePeriodMode::Custom => {
                if let Some(start) = self.cal_custom_draft_start.take() {
                    let (lo, hi) = if start <= date {
                        (start, date)
                    } else {
                        (date, start)
                    };
                    self.usage_date.custom_start = lo;
                    self.usage_date.custom_end = hi;
                    self.usage_date.anchor = hi;
                    self.open_popover = None;
                    self.refresh_usage(cx);
                } else {
                    self.cal_custom_draft_start = Some(date);
                }
            }
            UsagePeriodMode::Month => {}
        }
        cx.notify();
    }

    pub(crate) fn render_usage_period_mode_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w(px(140.0))
            .p(px(5.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(UsagePeriodMode::ALL.into_iter().map(|mode| {
                let selected = self.usage_date.mode == mode;
                div()
                    .id(("usage-mode-opt", mode as usize))
                    .h(px(30.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .bg(if selected {
                        hsla(0.0, 0.0, 1.0, 0.05)
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let next = UsageDateSelection {
                            mode,
                            anchor: match mode {
                                UsagePeriodMode::Month => first_of_month(
                                    this.usage_date.anchor.year(),
                                    this.usage_date.anchor.month(),
                                ),
                                UsagePeriodMode::Week => start_of_week(this.usage_date.anchor),
                                _ => this.usage_date.anchor,
                            },
                            custom_start: this.usage_date.custom_start,
                            custom_end: this.usage_date.custom_end,
                        };
                        this.usage_date = next;
                        if mode == UsagePeriodMode::Custom {
                            this.cal_view_year = this.usage_date.custom_end.year();
                            this.cal_view_month = this.usage_date.custom_end.month();
                            this.cal_custom_draft_start = None;
                            this.open_popover = Some(OpenPopover::UsageCalendar);
                        } else {
                            this.open_popover = None;
                        }
                        this.refresh_usage(cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |d| {
                                d.child(
                                    svg()
                                        .path(Icon::Check.path())
                                        .size(px(13.0))
                                        .text_color(p.accent_blue),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(p.text_primary)
                            .child(mode.label()),
                    )
            }))
            .into_any_element()
    }

    pub(crate) fn render_usage_scope_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const SCOPES: [(NetworkScope, &str); 3] = [
            (NetworkScope::All, "All Traffic"),
            (NetworkScope::Wan, "WAN (Internet)"),
            (NetworkScope::Lan, "LAN (Local)"),
        ];
        div()
            .w(px(154.0))
            .p(px(5.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(SCOPES.into_iter().enumerate().map(|(i, (scope, label))| {
                let selected = self.usage_scope == scope;
                div()
                    .id(("usage-scope-opt", i))
                    .h(px(30.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .bg(if selected {
                        hsla(0.0, 0.0, 1.0, 0.05)
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.usage_scope = scope;
                        this.open_popover = None;
                        this.refresh_usage(cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |d| {
                                d.child(
                                    svg()
                                        .path(Icon::Check.path())
                                        .size(px(13.0))
                                        .text_color(p.accent_blue),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(p.text_primary)
                            .child(label),
                    )
            }))
            .into_any_element()
    }

    pub(crate) fn render_usage_direction_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const DIRS: [(TrafficDirection, &str); 3] = [
            (TrafficDirection::Both, "↓↑ Both"),
            (TrafficDirection::Incoming, "↓ Incoming"),
            (TrafficDirection::Outgoing, "↑ Outgoing"),
        ];
        div()
            .w(px(146.0))
            .p(px(5.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(DIRS.into_iter().enumerate().map(|(i, (dir, label))| {
                let selected = self.usage_direction == dir;
                div()
                    .id(("usage-dir-opt", i))
                    .h(px(30.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .bg(if selected {
                        hsla(0.0, 0.0, 1.0, 0.05)
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.usage_direction = dir;
                        this.open_popover = None;
                        this.refresh_usage(cx);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |d| {
                                d.child(
                                    svg()
                                        .path(Icon::Check.path())
                                        .size(px(13.0))
                                        .text_color(p.accent_blue),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(p.text_primary)
                            .child(label),
                    )
            }))
            .into_any_element()
    }

    pub(crate) fn render_quota_modal(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.quota_modal_open {
            return None;
        }

        let live_bar: Option<AnyElement> = self
            .quota_status
            .as_ref()
            .and_then(|st| st.quota.as_ref().map(|q| (st, q)))
            .map(|(st, q)| {
                let pct = st.percent_used.min(100) as f32 / 100.0;
                let bar_col = if st.percent_used >= 90 {
                    p.badge_red
                } else {
                    p.accent_blue
                };
                div()
                    .w_full()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(p.bg_canvas)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .text_size(px(11.5))
                            .child(
                                div()
                                    .text_color(p.text_secondary)
                                    .child("Current period usage"),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(format!(
                                        "{} / {} ({}%)",
                                        format_bytes(st.used_bytes),
                                        format_bytes(q.limit_bytes),
                                        st.percent_used
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .h(px(5.0))
                            .w_full()
                            .rounded(px(3.0))
                            .bg(hsla(0.0, 0.0, 1.0, 0.07))
                            .overflow_hidden()
                            .child(div().h_full().w(relative(pct)).bg(bar_col)),
                    )
                    .into_any_element()
            });

        const PERIODS: [(QuotaPeriod, &str); 3] = [
            (QuotaPeriod::Daily, "Daily"),
            (QuotaPeriod::Weekly, "Weekly"),
            (QuotaPeriod::Monthly, "Monthly"),
        ];

        let card = div()
            .w(px(420.0))
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                svg()
                                    .path(Icon::BellPlus.path())
                                    .size(px(16.0))
                                    .text_color(p.accent_blue),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("Bandwidth Data Cap & Alert"),
                            ),
                    )
                    .child(
                        div()
                            .id("quota-close-x")
                            .size(px(26.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.quota_modal_open = false;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(Icon::Close.path())
                                    .size(px(12.0))
                                    .text_color(p.text_secondary),
                            ),
                    ),
            )
            .children(live_bar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_secondary)
                            .child("Plan Name"),
                    )
                    .child(self.quota_name_input.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_secondary)
                                    .child("Limit (GB)"),
                            )
                            .child(self.quota_limit_input.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_secondary)
                                    .child("Warn at (%)"),
                            )
                            .child(self.quota_warn_input.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_secondary)
                            .child("Reset Period"),
                    )
                    .child(
                        div()
                            .h(px(30.0))
                            .p(px(2.0))
                            .rounded(px(6.0))
                            .bg(p.bg_canvas)
                            .border_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .flex_row()
                            .gap(px(2.0))
                            .children(PERIODS.into_iter().enumerate().map(|(i, (per, lbl))| {
                                let active = self.quota_period == per;
                                div()
                                    .id(("quota-per", i))
                                    .flex_1()
                                    .h_full()
                                    .rounded(px(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .bg(if active {
                                        p.bg_active_pill
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .when(!active, |d| d.hover(move |s| s.bg(p.bg_hover)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.quota_period = per;
                                        cx.notify();
                                    }))
                                    .text_size(px(12.0))
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if active {
                                        p.text_primary
                                    } else {
                                        p.text_secondary
                                    })
                                    .child(lbl)
                            })),
                    ),
            )
            .child(
                div()
                    .id("quota-enable-toggle")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.quota_enabled = !this.quota_enabled;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(16.0))
                            .rounded(px(4.0))
                            .bg(if self.quota_enabled {
                                p.accent_blue
                            } else {
                                p.bg_canvas
                            })
                            .border_1()
                            .border_color(if self.quota_enabled {
                                p.accent_blue
                            } else {
                                p.border_strong
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(self.quota_enabled, |d| {
                                d.child(
                                    svg()
                                        .path(Icon::Check.path())
                                        .size(px(11.0))
                                        .text_color(gpui::white()),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_primary)
                            .child("Enable bandwidth cap alerts"),
                    ),
            )
            .child(
                div()
                    .pt(px(4.0))
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("quota-cancel")
                            .h(px(30.0))
                            .px(px(14.0))
                            .rounded(px(6.0))
                            .bg(p.bg_canvas)
                            .border_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.quota_modal_open = false;
                                cx.notify();
                            }))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("Cancel"),
                    )
                    .child(
                        div()
                            .id("quota-save")
                            .h(px(30.0))
                            .px(px(16.0))
                            .rounded(px(6.0))
                            .bg(p.accent_blue)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.92))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_quota_modal(cx);
                            }))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .child("Save Cap"),
                    ),
            );

        Some(
            deferred(
                div()
                    .id("quota-modal-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000084))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.quota_modal_open = false;
                            cx.notify();
                        }),
                    )
                    .child(card),
            )
            .with_priority(20)
            .into_any_element(),
        )
    }
}
