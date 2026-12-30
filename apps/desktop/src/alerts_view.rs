use std::time::Duration;

use chrono::Local;
use gpui::{deferred, div, hsla, prelude::*, px, rgba, svg, AnyElement, Context, FontWeight};
use netpane_core_model::{AlertEvent, AlertKind, AlertSeverity, IpcRequest, IpcResponse};

use crate::app::{ConfirmAction, MainTab, NetpaneRoot};
use crate::assets::Icon;
use crate::theme::{elev_menu, Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlertFilter {
    Important,
    Logs,
    #[default]
    All,
}

fn alert_kind_label(kind: AlertKind) -> &'static str {
    match kind {
        AlertKind::FirstNetworkAccess => "First network activity",
        AlertKind::AppBinaryChanged => "Binary integrity monitor",
        AlertKind::HostsFileChanged => "Hosts file monitor",
        AlertKind::DnsConfigChanged => "DNS settings monitor",
        AlertKind::ProxyConfigChanged => "Proxy settings monitor",
        AlertKind::BandwidthQuotaWarning => "Bandwidth quota",
        AlertKind::UnknownLanDevice => "New LAN device",
        AlertKind::ArpSpoofingDetected => "ARP spoofing guard",
        AlertKind::EvilTwinWifi => "Evil Twin Wi-Fi guard",
        AlertKind::SuspiciousHost => "Threat list guard",
        AlertKind::InboundRdpAccess => "Inbound RDP monitor",
    }
}

fn format_day_group(ev: &AlertEvent) -> String {
    let dt = ev.created_at.with_timezone(&Local);
    let today = Local::now().date_naive();
    let d = dt.date_naive();
    let diff = (today - d).num_days();
    if diff == 0 {
        "Today".to_string()
    } else if diff == 1 {
        "Yesterday".to_string()
    } else {
        dt.format("%-d %B %Y").to_string()
    }
}

fn format_time_short(ev: &AlertEvent) -> String {
    let dt = ev.created_at.with_timezone(&Local);
    dt.format("%I:%M %p")
        .to_string()
        .trim_start_matches('0')
        .to_string()
}

impl NetpaneRoot {
    pub(crate) fn refresh_alerts(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::ListAlerts {
                        limit: 250,
                        unread_only: false,
                    })
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::Alerts(list)) = res {
                    state.unread_alerts = list.iter().filter(|a| !a.is_read).count();

                    // Surface newly arrived unread alerts as calm bottom-right security toasts
                    // (after the initial startup snapshot has seeded `seen_alert_ids`).
                    if !state.alerts_seeded {
                        for a in &list {
                            state.seen_alert_ids.insert(a.id);
                        }
                        state.alerts_seeded = true;
                    } else if !state.alerts_snoozed {
                        let mut fresh = Vec::new();
                        for a in &list {
                            if state.seen_alert_ids.insert(a.id) && !a.is_read {
                                fresh.push(a.clone());
                            }
                        }
                        for alert in fresh.into_iter().take(3) {
                            let aid = alert.id;
                            state.alert_toasts.push(alert);
                            if state.alert_toasts.len() > 3 {
                                state.alert_toasts.remove(0);
                            }
                            cx.spawn(async move |this, cx| {
                                cx.background_executor()
                                    .timer(Duration::from_millis(6500))
                                    .await;
                                let _ = this.update(cx, |st, cx| {
                                    let before = st.alert_toasts.len();
                                    st.alert_toasts.retain(|t| t.id != aid);
                                    if st.alert_toasts.len() != before {
                                        cx.notify();
                                    }
                                });
                            })
                            .detach();
                        }
                    } else {
                        for a in &list {
                            state.seen_alert_ids.insert(a.id);
                        }
                    }

                    state.alerts = list;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn mark_all_alerts_read(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .alerts
            .iter()
            .filter(|a| !a.is_read)
            .map(|a| a.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        for a in &mut self.alerts {
            a.is_read = true;
        }
        self.unread_alerts = 0;
        self.alert_toasts.clear();
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::MarkAlertsRead { ids }) })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.refresh_alerts(cx);
                state.show_toast("Marked all alerts as read".to_string(), false, cx);
            });
        })
        .detach();
    }

    pub(crate) fn clear_all_alerts_confirmed(&mut self, cx: &mut Context<Self>) {
        self.alerts.clear();
        self.unread_alerts = 0;
        self.alert_toasts.clear();
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::ClearAlerts) })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.refresh_alerts(cx);
                state.show_toast("Cleared all alerts".to_string(), false, cx);
            });
        })
        .detach();
    }

    pub(crate) fn render_alerts_tab(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let q = self
            .alerts_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let filtered: Vec<&AlertEvent> = self
            .alerts
            .iter()
            .filter(|a| {
                if self.alerts_filter == AlertFilter::Important
                    && a.severity == AlertSeverity::Info
                    && a.kind != AlertKind::FirstNetworkAccess
                {
                    return false;
                }
                if self.alerts_filter == AlertFilter::Logs && a.severity != AlertSeverity::Info {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                a.title.to_lowercase().contains(&q)
                    || a.detail.to_lowercase().contains(&q)
                    || alert_kind_label(a.kind).to_lowercase().contains(&q)
            })
            .collect();

        // Preserve insertion order for day headings (Today -> Yesterday -> older dates)
        let mut groups: Vec<(String, Vec<&AlertEvent>)> = Vec::new();
        for item in filtered {
            let day = format_day_group(item);
            if let Some(slot) = groups.iter_mut().find(|(k, _)| *k == day) {
                slot.1.push(item);
            } else {
                groups.push((day, vec![item]));
            }
        }

        let filter_pill = |id: &'static str, target: AlertFilter, label: String| {
            let active = self.alerts_filter == target;
            div()
                .id(id)
                .h(px(26.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active {
                    p.bg_active_pill
                } else {
                    gpui::transparent_black()
                })
                .border_1()
                .border_color(if active {
                    p.border_strong
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(!active, |d| d.hover(move |s| s.bg(p.bg_hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.alerts_filter = target;
                    cx.notify();
                }))
                .text_size(px(11.5))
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
                .child(label)
        };

        let toolbar = div()
            .h(px(44.0))
            .w_full()
            .bg(p.bg_subbar)
            .border_b_1()
            .border_color(p.border_subtle)
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .child(filter_pill(
                        "al-flt-imp",
                        AlertFilter::Important,
                        "Important".to_string(),
                    ))
                    .child(filter_pill(
                        "al-flt-log",
                        AlertFilter::Logs,
                        "Logs".to_string(),
                    ))
                    .child(filter_pill(
                        "al-flt-all",
                        AlertFilter::All,
                        format!("All ({})", self.alerts.len()),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(220.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                svg()
                                    .path(Icon::Search.path())
                                    .size(px(13.0))
                                    .text_color(p.text_muted),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(self.alerts_search_input.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id("al-mark-read")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .bg(p.bg_panel)
                            .border_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.mark_all_alerts_read(cx);
                            }))
                            .child(
                                svg()
                                    .path(Icon::CheckCheck.path())
                                    .size(px(12.5))
                                    .text_color(p.text_secondary),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_primary)
                                    .child("Mark read"),
                            ),
                    )
                    .child(
                        div()
                            .id("al-clear-btn")
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .bg(p.bg_panel)
                            .border_1()
                            .border_color(p.border_subtle)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.alerts.is_empty() {
                                    this.confirm_action = Some(ConfirmAction::ClearAlerts);
                                    cx.notify();
                                }
                            }))
                            .child(
                                svg()
                                    .path(Icon::Trash.path())
                                    .size(px(12.5))
                                    .text_color(p.text_secondary),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_primary)
                                    .child("Clear"),
                            ),
                    ),
            );

        let mut scroll = div()
            .id("alerts-scroll")
            .flex_1()
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
            .bg(p.bg_app)
            .px(px(20.0))
            .py(px(16.0))
            .flex()
            .flex_col()
            .gap(px(16.0));

        if groups.is_empty() {
            scroll = scroll.child(
                div()
                    .w_full()
                    .py(px(48.0))
                    .flex()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(p.text_muted)
                    .child("No security or network alerts recorded yet."),
            );
        } else {
            for (day, items) in groups {
                let mut card = div()
                    .w_full()
                    .rounded(px(8.0))
                    .bg(p.bg_panel)
                    .border_1()
                    .border_color(p.border_subtle)
                    .overflow_hidden()
                    .flex()
                    .flex_col();

                let count = items.len();
                for (i, item) in items.into_iter().enumerate() {
                    let badge: AnyElement = if item.kind == AlertKind::FirstNetworkAccess {
                        div()
                            .size(px(30.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgba(0x3b82f62b))
                            .border_1()
                            .border_color(rgba(0x3b82f680))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgba(0x93c5fdff))
                            .child("NEW")
                            .into_any_element()
                    } else if item.severity == AlertSeverity::Critical {
                        div()
                            .size(px(30.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgba(0xef44442b))
                            .border_1()
                            .border_color(rgba(0xef444480))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(Icon::ShieldAlert.path())
                                    .size(px(14.0))
                                    .text_color(p.danger_text),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .size(px(30.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgba(0xf59e0b2b))
                            .border_1()
                            .border_color(rgba(0xf59e0b80))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(Icon::AlertTriangle.path())
                                    .size(px(14.0))
                                    .text_color(p.warning),
                            )
                            .into_any_element()
                    };

                    card = card.child(
                        div()
                            .w_full()
                            .px(px(14.0))
                            .py(px(10.0))
                            .when(i + 1 < count, |d| {
                                d.border_b_1().border_color(p.border_subtle)
                            })
                            .when(!item.is_read, |d| d.bg(hsla(0.60, 0.70, 0.55, 0.04)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(14.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(badge)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .font_weight(if item.is_read {
                                                        FontWeight::MEDIUM
                                                    } else {
                                                        FontWeight::SEMIBOLD
                                                    })
                                                    .text_color(if item.is_read {
                                                        p.text_secondary
                                                    } else {
                                                        p.text_primary
                                                    })
                                                    .child(item.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(p.text_muted)
                                                    .child(item.detail.clone()),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .flex_col()
                                    .items_end()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.text_secondary)
                                            .child(alert_kind_label(item.kind)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.text_muted)
                                            .child(format_time_short(item)),
                                    ),
                            ),
                    );
                }

                scroll = scroll.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_secondary)
                                .child(day),
                        )
                        .child(card),
                );
            }
        }

        div()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(scroll)
            .into_any_element()
    }

    /// Quiet bottom-right live security alert notifications (dismissible, click opens Alerts).
    pub(crate) fn render_alert_toasts(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.alert_toasts.is_empty() || self.alerts_snoozed {
            return None;
        }

        let bottom_offset = if !self.pending_prompts.is_empty() {
            210.0
        } else if self.toast.is_some() {
            58.0
        } else {
            16.0
        };

        let mut stack = div()
            .absolute()
            .bottom(px(bottom_offset))
            .right(px(16.0))
            .w(px(330.0))
            .flex()
            .flex_col()
            .gap(px(8.0));

        for ev in self.alert_toasts.iter().take(3) {
            let aid = ev.id;
            let accent = match ev.severity {
                AlertSeverity::Critical => p.badge_red,
                AlertSeverity::Warning => p.warning,
                AlertSeverity::Info => p.accent_blue,
            };
            stack = stack.child(
                div()
                    .w_full()
                    .p(px(10.0))
                    .rounded(px(9.0))
                    .bg(p.bg_header)
                    .border_1()
                    .border_color(accent)
                    .shadow(elev_menu(is_dark))
                    .occlude()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id(("al-toast-body", aid as usize))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.alert_toasts.retain(|t| t.id != aid);
                                this.active_tab = MainTab::Alerts;
                                this.refresh_alerts(cx);
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(if ev.severity == AlertSeverity::Info {
                                        Icon::Bell.path()
                                    } else {
                                        Icon::AlertTriangle.path()
                                    })
                                    .size(px(14.0))
                                    .text_color(accent)
                                    .mt(px(2.0)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(ev.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(p.text_secondary)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(ev.detail.clone()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id(("al-toast-x", aid as usize))
                            .size(px(22.0))
                            .flex_shrink_0()
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.alert_toasts.retain(|t| t.id != aid);
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(Icon::Close.path())
                                    .size(px(11.0))
                                    .text_color(p.text_muted),
                            ),
                    ),
            );
        }

        Some(deferred(stack).with_priority(24).into_any_element())
    }
}
