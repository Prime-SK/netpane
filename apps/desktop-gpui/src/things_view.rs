use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Utc;
use gpui::{div, hsla, prelude::*, px, rgba, svg, AnyElement, Context, FontWeight, Window};
use netpane_core_model::{IpcRequest, IpcResponse, LanDevice, NetworkAdapterKind};

use crate::app::NetpaneRoot;
use crate::assets::Icon;
use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThingsFilter {
    #[default]
    All,
    Online,
    Offline,
}

const DEVICE_KINDS: [(&str, &str, Icon); 7] = [
    ("router", "Router", Icon::Router),
    ("computer", "PC", Icon::Laptop),
    ("phone", "Phone", Icon::Smartphone),
    ("tv", "TV", Icon::Tv),
    ("printer", "Printer", Icon::Printer),
    ("iot", "IoT", Icon::Cpu),
    ("device", "Device", Icon::Monitor),
];

fn now_epoch_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn device_icon_and_color(kind: Option<&str>, p: Palette) -> (Icon, gpui::Hsla) {
    match kind {
        Some("router") => (Icon::Router, rgba(0x60a5faff).into()),
        Some("phone") => (Icon::Smartphone, rgba(0xa78bfaff).into()),
        Some("computer") => (Icon::Laptop, rgba(0x4ade80ff).into()),
        Some("tv") => (Icon::Tv, rgba(0xfacc15ff).into()),
        Some("printer") => (Icon::Printer, rgba(0xfb923cff).into()),
        Some("iot") => (Icon::Cpu, rgba(0x38bdf8ff).into()),
        _ => (Icon::Monitor, p.text_secondary),
    }
}

fn format_last_seen(dev: &LanDevice) -> String {
    if dev.is_online {
        return "Online now".to_string();
    }
    let diff = (Utc::now().timestamp() - dev.last_seen_at.timestamp()).max(0);
    if diff < 60 {
        "Just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else {
        dev.last_seen_at.format("%b %-d").to_string()
    }
}

fn format_scanned_ago(ts: Option<i64>) -> String {
    let Some(t) = ts else {
        return "Auto-scans every 45s".to_string();
    };
    let diff = (now_epoch_secs() - t).max(0);
    if diff < 15 {
        "Scanned just now".to_string()
    } else if diff < 60 {
        format!("Scanned {diff}s ago")
    } else {
        format!("Scanned {}m ago", diff / 60)
    }
}

fn friendly_device_title(dev: &LanDevice, gateway_ip: Option<&str>, network_name: &str) -> String {
    if let Some(c) = dev
        .custom_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return c.to_string();
    }
    if let Some(h) = dev
        .hostname
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return h.to_string();
    }
    if dev.device_kind.as_deref() == Some("router")
        || gateway_ip.is_some_and(|gw| gw == dev.ip_addr)
    {
        if !network_name.is_empty() && network_name != "Local Network" {
            return format!("{network_name} (Gateway)");
        }
        return "Gateway / Router".to_string();
    }
    if let Some(v) = dev
        .vendor
        .as_deref()
        .filter(|s| !s.to_ascii_lowercase().contains("randomized"))
    {
        return v.to_string();
    }
    format!("Device {}", dev.ip_addr)
}

impl NetpaneRoot {
    pub(crate) fn refresh_things(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::ListLanDevices) })
                .await;
            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::LanDevices(list)) = res {
                    state.lan_devices = list;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn scan_lan_now(&mut self, cx: &mut Context<Self>) {
        if self.things_scanning {
            return;
        }
        self.things_scanning = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::ScanLanNow) })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.things_scanning = false;
                state.things_last_scanned_ts = Some(now_epoch_secs());
                match res {
                    Ok(IpcResponse::LanDevices(list)) => {
                        let count = list.iter().filter(|d| d.is_online).count();
                        state.lan_devices = list;
                        state.show_toast(
                            format!("LAN scan finished — {count} active device(s)"),
                            false,
                            cx,
                        );
                    }
                    Ok(IpcResponse::Error { message }) => {
                        state.show_toast(format!("LAN scan failed: {message}"), true, cx);
                    }
                    Err(err) => {
                        state.show_toast(format!("LAN scan failed: {err}"), true, cx);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_edit_lan_device(
        &mut self,
        dev: &LanDevice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial = dev
            .custom_name
            .clone()
            .or_else(|| dev.hostname.clone())
            .unwrap_or_default();
        self.things_editing_mac = Some(dev.mac_addr.clone());
        self.things_edit_kind = dev
            .device_kind
            .clone()
            .unwrap_or_else(|| "device".to_string());
        let theme = self.theme;
        self.things_edit_name_input.update(cx, |inp, cx| {
            inp.set_theme(theme, cx);
            inp.set_value(initial, cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn commit_edit_lan_device(&mut self, cx: &mut Context<Self>) {
        let Some(mac_addr) = self.things_editing_mac.take() else {
            return;
        };
        let raw_name = self
            .things_edit_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let custom_name = if raw_name.is_empty() {
            None
        } else {
            Some(raw_name)
        };
        let device_kind = Some(self.things_edit_kind.clone());

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::UpdateLanDevice {
                        mac_addr,
                        custom_name,
                        device_kind,
                    })
                })
                .await;
            let _ = this.update(cx, |state, cx| match res {
                Ok(IpcResponse::Error { message }) => {
                    state.show_toast(format!("Device update failed: {message}"), true, cx);
                }
                Ok(_) => {
                    state.refresh_things(cx);
                    state.show_toast("Saved device label".to_string(), false, cx);
                }
                Err(err) => {
                    state.show_toast(format!("Device update failed: {err}"), true, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn render_things_tab(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let active_net = self.status.as_ref().and_then(|s| s.active_network.as_ref());
        let gateway_ip = active_net.and_then(|n| n.gateway_ip.as_deref());
        let net_name = active_net
            .map(|n| n.network_name.as_str())
            .or_else(|| {
                self.status
                    .as_ref()
                    .and_then(|s| s.current_network_name.as_deref())
            })
            .unwrap_or("Local Network");

        let online_count = self.lan_devices.iter().filter(|d| d.is_online).count();
        let offline_count = self.lan_devices.len().saturating_sub(online_count);

        let q = self
            .things_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let filtered: Vec<&LanDevice> = self
            .lan_devices
            .iter()
            .filter(|dev| {
                if self.things_filter == ThingsFilter::Online && !dev.is_online {
                    return false;
                }
                if self.things_filter == ThingsFilter::Offline && dev.is_online {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                let title = friendly_device_title(dev, gateway_ip, net_name).to_lowercase();
                title.contains(&q)
                    || dev
                        .hostname
                        .as_deref()
                        .is_some_and(|h| h.to_lowercase().contains(&q))
                    || dev
                        .vendor
                        .as_deref()
                        .is_some_and(|v| v.to_lowercase().contains(&q))
                    || dev.ip_addr.to_lowercase().contains(&q)
                    || dev.mac_addr.to_lowercase().contains(&q)
            })
            .collect();

        // 1. Top Toolbar
        let filter_pill = |id: &'static str, target: ThingsFilter, label: String| {
            let active = self.things_filter == target;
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
                    this.things_filter = target;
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

        let mut left_pills = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(filter_pill(
                "th-flt-on",
                ThingsFilter::Online,
                format!("Active ({online_count})"),
            ))
            .child(filter_pill(
                "th-flt-all",
                ThingsFilter::All,
                format!("All ({})", self.lan_devices.len()),
            ));
        if offline_count > 0 {
            left_pills = left_pills.child(filter_pill(
                "th-flt-off",
                ThingsFilter::Offline,
                format!("Offline ({offline_count})"),
            ));
        }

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
                    .gap(px(10.0))
                    .child(left_pills)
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
                                    .child(self.things_search_input.clone()),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(p.text_muted)
                            .child(format_scanned_ago(self.things_last_scanned_ts)),
                    )
                    .child(
                        div()
                            .id("th-scan-btn")
                            .h(px(28.0))
                            .px(px(11.0))
                            .rounded(px(6.0))
                            .bg(p.bg_panel)
                            .border_1()
                            .border_color(p.border_strong)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.scan_lan_now(cx);
                            }))
                            .child(
                                svg()
                                    .path(Icon::RefreshCw.path())
                                    .size(px(12.5))
                                    .text_color(p.accent_blue),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_primary)
                                    .child(if self.things_scanning {
                                        "Scanning..."
                                    } else {
                                        "Scan Now"
                                    }),
                            ),
                    ),
            );

        // 2. Collapsible Connected Network Details Card (100% Free & Unblurred!)
        let ip_display = match active_net.and_then(|n| n.ipv4_addr.as_deref()) {
            Some(ip) => match active_net.and_then(|n| n.prefix_len) {
                Some(pre) => format!("{ip} / {pre}"),
                None => ip.to_string(),
            },
            None => "—".to_string(),
        };
        let ip_full = match active_net.and_then(|n| n.ipv6_addr.as_deref()) {
            Some(v6) => format!("{ip_display}  •  {v6}"),
            None => ip_display,
        };
        let conn_type = {
            let base = match active_net.map(|n| n.adapter_kind) {
                Some(NetworkAdapterKind::Wifi) => "Wi-Fi",
                Some(NetworkAdapterKind::Ethernet) => "Ethernet",
                Some(NetworkAdapterKind::Cellular) => "Cellular",
                _ => active_net
                    .map(|n| n.adapter_name.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Network"),
            };
            match active_net.and_then(|n| n.link_speed_mbps) {
                Some(mbps) => format!("{base}  •  {mbps} Mbps"),
                None => base.to_string(),
            }
        };
        let dns_text = active_net
            .filter(|n| !n.dns_servers.is_empty())
            .map(|n| n.dns_servers.join(", "))
            .unwrap_or_else(|| "—".to_string());

        let detail_row = |key: &'static str, val: String| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_shrink_0()
                        .text_size(px(11.5))
                        .text_color(p.text_muted)
                        .child(key),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_primary)
                        .child(val),
                )
        };

        let mut net_card = div()
            .mx(px(14.0))
            .my(px(10.0))
            .rounded(px(8.0))
            .bg(p.bg_panel)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .child(
                div()
                    .id("th-net-details-toggle")
                    .h(px(38.0))
                    .px(px(12.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.things_details_open = !this.things_details_open;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                svg()
                                    .path(
                                        if active_net.map(|n| n.adapter_kind)
                                            == Some(NetworkAdapterKind::Ethernet)
                                        {
                                            Icon::Cable.path()
                                        } else {
                                            Icon::Wifi.path()
                                        },
                                    )
                                    .size(px(15.0))
                                    .text_color(p.accent_blue),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(net_name.to_string()),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded_full()
                                    .bg(rgba(0x16a34a26))
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.success)
                                    .child("● Connected"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(11.5))
                            .text_color(p.text_secondary)
                            .child(if self.things_details_open {
                                "Hide details"
                            } else {
                                "Show details"
                            })
                            .child(
                                svg()
                                    .path(if self.things_details_open {
                                        Icon::ChevronUp.path()
                                    } else {
                                        Icon::ChevronDown.path()
                                    })
                                    .size(px(14.0))
                                    .text_color(p.text_muted),
                            ),
                    ),
            );

        if self.things_details_open {
            net_card = net_card.child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .gap(px(24.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(detail_row(
                                "Description:",
                                active_net
                                    .map(|n| n.adapter_description.clone())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| "Detecting network adapter...".to_string()),
                            ))
                            .child(detail_row(
                                "MAC:",
                                active_net
                                    .and_then(|n| n.mac_addr.clone())
                                    .unwrap_or_else(|| "—".to_string()),
                            ))
                            .child(detail_row("DNS Servers:", dns_text)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(detail_row("IP Addresses:", ip_full))
                            .child(detail_row(
                                "Gateway:",
                                active_net
                                    .and_then(|n| n.gateway_ip.clone())
                                    .unwrap_or_else(|| "—".to_string()),
                            ))
                            .child(detail_row("Connection:", conn_type)),
                    ),
            );
        }

        // 3. Connected Devices Table
        let table_head = div()
            .h(px(32.0))
            .w_full()
            .bg(p.bg_panel)
            .border_t_1()
            .border_b_1()
            .border_color(p.border_subtle)
            .px(px(14.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("Device"),
            )
            .child(
                div()
                    .w(px(128.0))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("IP Address"),
            )
            .child(
                div()
                    .w(px(152.0))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("MAC Address"),
            )
            .child(
                div()
                    .w(px(210.0))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("Vendor / Details"),
            )
            .child(
                div()
                    .w(px(106.0))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("Status"),
            )
            .child(div().w(px(36.0)).flex_shrink_0());

        let mut list = div()
            .id("things-rows-scroll")
            .flex_1()
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
            .bg(p.bg_app)
            .flex()
            .flex_col();

        if filtered.is_empty() {
            list = list.child(
                div()
                    .w_full()
                    .py(px(36.0))
                    .flex()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(p.text_muted)
                    .child(if self.lan_devices.is_empty() {
                        "No devices discovered yet. Click Scan Now to sweep your local network."
                    } else {
                        "No matching devices found."
                    }),
            );
        } else {
            for (idx, dev) in filtered.into_iter().enumerate() {
                list =
                    list.child(self.render_lan_device_row(p, idx, dev, gateway_ip, net_name, cx));
            }
        }

        div()
            .flex_1()
            .w_full()
            .min_h_0()
            .bg(p.bg_app)
            .flex()
            .flex_col()
            .child(toolbar)
            .child(net_card)
            .child(table_head)
            .child(list)
            .into_any_element()
    }

    fn render_lan_device_row(
        &self,
        p: Palette,
        idx: usize,
        dev: &LanDevice,
        gateway_ip: Option<&str>,
        net_name: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_editing = self.things_editing_mac.as_deref() == Some(dev.mac_addr.as_str());
        let primary = friendly_device_title(dev, gateway_ip, net_name);
        let sub_host = dev
            .custom_name
            .as_deref()
            .and_then(|c| dev.hostname.as_deref().filter(|h| *h != c))
            .map(str::to_string);
        let (ico, ico_col) = device_icon_and_color(dev.device_kind.as_deref(), p);
        let is_randomized = dev
            .vendor
            .as_deref()
            .is_some_and(|v| v.to_ascii_lowercase().contains("randomized"));

        let dev_cell: AnyElement = if is_editing {
            div()
                .flex_1()
                .min_w_0()
                .py(px(6.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .children(DEVICE_KINDS.into_iter().enumerate().map(
                            |(ki, (val, lbl, kico))| {
                                let active = self.things_edit_kind == val;
                                div()
                                    .id(("th-kind", idx * 10 + ki))
                                    .h(px(24.0))
                                    .px(px(6.0))
                                    .rounded(px(5.0))
                                    .bg(if active {
                                        rgba(0x3b82f630).into()
                                    } else {
                                        p.bg_canvas
                                    })
                                    .border_1()
                                    .border_color(if active {
                                        p.accent_blue
                                    } else {
                                        p.border_subtle
                                    })
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.bg_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.things_edit_kind = val.to_string();
                                        cx.notify();
                                    }))
                                    .child(svg().path(kico.path()).size(px(12.0)).text_color(
                                        if active {
                                            p.accent_blue
                                        } else {
                                            p.text_secondary
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(if active {
                                                p.text_primary
                                            } else {
                                                p.text_secondary
                                            })
                                            .child(lbl),
                                    )
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(self.things_edit_name_input.clone()),
                        )
                        .child(
                            div()
                                .id(("th-save", idx))
                                .size(px(30.0))
                                .flex_shrink_0()
                                .rounded(px(6.0))
                                .bg(p.accent_blue)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.commit_edit_lan_device(cx);
                                }))
                                .child(
                                    svg()
                                        .path(Icon::Check.path())
                                        .size(px(13.0))
                                        .text_color(gpui::white()),
                                ),
                        )
                        .child(
                            div()
                                .id(("th-cancel", idx))
                                .size(px(30.0))
                                .flex_shrink_0()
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
                                    this.things_editing_mac = None;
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
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .size(px(28.0))
                        .flex_shrink_0()
                        .rounded(px(6.0))
                        .bg(p.bg_panel)
                        .border_1()
                        .border_color(p.border_subtle)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(svg().path(ico.path()).size(px(15.0)).text_color(ico_col)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_primary)
                                .child(primary),
                        )
                        .children(sub_host.map(|h| {
                            div()
                                .text_size(px(10.5))
                                .text_color(p.text_muted)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(h)
                        })),
                )
                .into_any_element()
        };

        let dev_clone = dev.clone();
        div()
            .min_h(px(46.0))
            .w_full()
            .px(px(14.0))
            .py(px(4.0))
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .when(!is_editing, |d| d.hover(move |s| s.bg(p.bg_hover)))
            .child(dev_cell)
            .child(
                div()
                    .w(px(128.0))
                    .flex_shrink_0()
                    .text_size(px(12.0))
                    .text_color(p.text_primary)
                    .child(dev.ip_addr.clone()),
            )
            .child(
                div()
                    .w(px(152.0))
                    .flex_shrink_0()
                    .text_size(px(11.5))
                    .text_color(p.text_secondary)
                    .child(dev.mac_addr.clone()),
            )
            .child(
                div()
                    .w(px(210.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(12.0))
                            .text_color(p.text_secondary)
                            .child(dev.vendor.clone().unwrap_or_else(|| "Unknown".to_string())),
                    )
                    .when(is_randomized, |d| {
                        d.child(
                            svg()
                                .path(Icon::Info.path())
                                .size(px(12.0))
                                .text_color(p.text_muted),
                        )
                    }),
            )
            .child(
                div()
                    .w(px(106.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(6.5)).rounded_full().bg(if dev.is_online {
                        p.success
                    } else {
                        hsla(0.0, 0.0, 0.55, 0.5)
                    }))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(if dev.is_online {
                                p.text_primary
                            } else {
                                p.text_muted
                            })
                            .child(format_last_seen(dev)),
                    ),
            )
            .child(
                div()
                    .w(px(36.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .when(!is_editing, |d| {
                        d.child(
                            div()
                                .id(("th-edit", idx))
                                .size(px(28.0))
                                .rounded(px(6.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.bg_active_pill))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.start_edit_lan_device(&dev_clone, window, cx);
                                }))
                                .child(
                                    svg()
                                        .path(Icon::Pencil.path())
                                        .size(px(13.0))
                                        .text_color(p.text_secondary),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }
}
