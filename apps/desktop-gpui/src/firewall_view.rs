use gpui::{deferred, div, hsla, img, prelude::*, px, rgba, svg, AnyElement, Context, FontWeight};
use netpane_core_model::{
    AskDecision, FirewallAction, FirewallAppRow, FirewallMode, IpcRequest, IpcResponse,
    SignatureStatus,
};
use uuid::Uuid;

use crate::app::{NetpaneRoot, OpenPopover};
use crate::assets::Icon;
use crate::format::format_bytes;
use crate::graph_canvas::firewall_hero_wave_element;
use crate::settings_modal::SettingsSection;
use crate::theme::{elev_menu, Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FirewallFilter {
    #[default]
    All,
    Active,
    Blocked,
}

fn mode_short_label(mode: FirewallMode) -> &'static str {
    match mode {
        FirewallMode::ClickToBlock => "Click to Block",
        FirewallMode::AskToConnect => "Ask to Connect",
        FirewallMode::Lockdown => "Lockdown",
    }
}

impl NetpaneRoot {
    pub(crate) fn refresh_firewall(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let (fw_res, prompts_res) = cx
                .background_executor()
                .spawn(async move {
                    let fw = backend.dispatch_blocking(IpcRequest::ListFirewallState);
                    let pr = backend.dispatch_blocking(IpcRequest::ListPendingPrompts);
                    (fw, pr)
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::FirewallState(snap)) = fw_res {
                    for app in &snap.apps {
                        state
                            .icon_cache
                            .ingest(app.app_id, app.icon_data_url.as_deref());
                    }
                    state.firewall_snapshot = Some(snap);
                }
                if let Ok(IpcResponse::PendingPrompts(prompts)) = prompts_res {
                    for p in &prompts {
                        state
                            .icon_cache
                            .ingest(p.app_id, p.icon_data_url.as_deref());
                    }
                    state.pending_prompts = prompts;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn refresh_pending_prompts(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::ListPendingPrompts) })
                .await;
            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::PendingPrompts(prompts)) = res {
                    let changed = state.pending_prompts.len() != prompts.len()
                        || state
                            .pending_prompts
                            .iter()
                            .zip(prompts.iter())
                            .any(|(a, b)| a.prompt_id != b.prompt_id);
                    for p in &prompts {
                        state
                            .icon_cache
                            .ingest(p.app_id, p.icon_data_url.as_deref());
                    }
                    state.pending_prompts = prompts;
                    if changed {
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn set_firewall_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Some(snap) = &mut self.firewall_snapshot {
            snap.enabled = enabled;
        }
        cx.notify();
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::SetFirewallEnabled { enabled })
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.refresh_firewall(cx);
                state.refresh_status_only(cx);
            });
        })
        .detach();
    }

    fn set_firewall_mode(&mut self, mode: FirewallMode, cx: &mut Context<Self>) {
        let need_enable = self.firewall_snapshot.as_ref().is_some_and(|s| !s.enabled);
        if let Some(snap) = &mut self.firewall_snapshot {
            snap.enabled = true;
            snap.mode = mode;
        }
        cx.notify();
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move {
                    if need_enable {
                        let _ = backend
                            .dispatch_blocking(IpcRequest::SetFirewallEnabled { enabled: true });
                    }
                    backend.dispatch_blocking(IpcRequest::SetFirewallMode { mode })
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.refresh_firewall(cx);
                state.refresh_status_only(cx);
                state.show_toast(
                    format!("Firewall mode set to {}", mode_short_label(mode)),
                    false,
                    cx,
                );
            });
        })
        .detach();
    }

    fn switch_firewall_profile(&mut self, profile_id: i64, cx: &mut Context<Self>) {
        self.open_popover = None;
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::SwitchFirewallProfile { profile_id })
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.refresh_firewall(cx);
                state.refresh_status_only(cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn create_firewall_profile(&mut self, cx: &mut Context<Self>) {
        let name = self
            .fw_new_profile_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty() {
            return;
        }
        self.fw_new_profile_input
            .update(cx, |inp, cx| inp.set_value("", cx));
        self.open_popover = None;

        let backend = self.backend.clone();
        let created_name = name.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::CreateFirewallProfile {
                        name,
                        mode: FirewallMode::ClickToBlock,
                    })
                })
                .await;
            let _ = this.update(cx, |state, cx| match res {
                Ok(IpcResponse::Error { message }) => {
                    state.show_toast(format!("Profile failed: {message}"), true, cx);
                }
                Ok(_) => {
                    state.refresh_firewall(cx);
                    state.show_toast(format!("Created profile \"{created_name}\""), false, cx);
                }
                Err(err) => {
                    state.show_toast(format!("Profile failed: {err}"), true, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_app_firewall_rule(
        &mut self,
        app_id: i64,
        action: FirewallAction,
        cx: &mut Context<Self>,
    ) {
        let Some(profile_id) = self.firewall_snapshot.as_ref().map(|s| s.active_profile_id) else {
            return;
        };
        if let Some(snap) = &mut self.firewall_snapshot {
            if let Some(row) = snap.apps.iter_mut().find(|a| a.app_id == app_id) {
                row.is_blocked = action == FirewallAction::Block;
            }
        }
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::SetAppFirewallRule {
                        profile_id,
                        app_id,
                        action,
                    })
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::Error { message }) = res {
                    state.show_toast(format!("Rule update failed: {message}"), true, cx);
                }
                state.refresh_firewall(cx);
            });
        })
        .detach();
    }

    fn check_app_virustotal(
        &mut self,
        app_id: i64,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let api_key = self.vt_api_key.trim().to_string();
        if api_key.is_empty() {
            self.open_settings(SettingsSection::Security, window, cx);
            return;
        }
        self.vt_loading_app = Some(app_id);
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::CheckVirusTotal { app_id, api_key })
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                if state.vt_loading_app == Some(app_id) {
                    state.vt_loading_app = None;
                }
                match res {
                    Ok(IpcResponse::VirusTotal(report)) => {
                        state.vt_results.insert(app_id, report);
                    }
                    Ok(IpcResponse::Error { message }) => {
                        state.show_toast(format!("VirusTotal check failed: {message}"), true, cx);
                    }
                    Err(err) => {
                        state.show_toast(format!("VirusTotal check failed: {err}"), true, cx);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn resolve_ask_prompt(
        &mut self,
        prompt_id: Uuid,
        decision: AskDecision,
        cx: &mut Context<Self>,
    ) {
        self.pending_prompts.retain(|p| p.prompt_id != prompt_id);
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::ResolvePendingPrompt {
                        prompt_id,
                        decision,
                    })
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.refresh_firewall(cx);
                state.refresh_pending_prompts(cx);
            });
        })
        .detach();
    }

    pub(crate) fn render_firewall_tab(
        &self,
        p: Palette,
        now: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let snap = self.firewall_snapshot.as_ref();
        let enabled = snap.is_some_and(|s| s.enabled);
        let wfp_enforced = snap.is_some_and(|s| s.wfp_enforced);
        let mode = snap.map(|s| s.mode).unwrap_or(FirewallMode::ClickToBlock);
        let active_profile_name = snap
            .and_then(|s| {
                s.profiles
                    .iter()
                    .find(|pr| pr.id == s.active_profile_id)
                    .or_else(|| s.profiles.first())
            })
            .map(|pr| pr.name.as_str())
            .unwrap_or("Home");

        let prof_open = self.open_popover == Some(OpenPopover::FirewallProfiles);

        // 1. Centered Firewall Profiles subbar (40px)
        let profile_bar = div()
            .h(px(40.0))
            .w_full()
            .bg(p.bg_subbar)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("fw-profile-trigger")
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded(px(6.0))
                    .bg(if prof_open { p.bg_hover } else { p.bg_panel })
                    .border_1()
                    .border_color(if prof_open {
                        p.border_strong
                    } else {
                        p.border_subtle
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_popover =
                            if this.open_popover == Some(OpenPopover::FirewallProfiles) {
                                None
                            } else {
                                Some(OpenPopover::FirewallProfiles)
                            };
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(format!("Firewall Profiles: {active_profile_name}")),
                    )
                    .child(
                        svg()
                            .path(Icon::ChevronDown.path())
                            .size(px(12.0))
                            .text_color(p.text_muted),
                    ),
            );

        // 2. Live 60 FPS Hero Control Strip (94px)
        let is_lockdown = enabled && mode == FirewallMode::Lockdown;
        let explain_copy = if !enabled {
            "Firewall is off — all apps can connect freely."
        } else {
            match mode {
                FirewallMode::Lockdown => {
                    "Lockdown active — ALL internet traffic is blocked immediately for every app."
                }
                FirewallMode::AskToConnect => {
                    "Prompt mode — known apps keep working, while brand-new apps pause and ask you to Allow or Block."
                }
                FirewallMode::ClickToBlock => {
                    "Normal mode — apps connect freely until you click a flame icon below to block them."
                }
            }
        };

        let mode_btn = |id: &'static str,
                        target: FirewallMode,
                        ico: Icon,
                        label: &'static str,
                        active_bg: gpui::Hsla,
                        active_border: gpui::Hsla,
                        active_fg: gpui::Hsla| {
            let active = enabled && mode == target;
            div()
                .id(id)
                .h(px(26.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(if active {
                    active_bg
                } else {
                    gpui::transparent_black()
                })
                .border_1()
                .border_color(if active {
                    active_border
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .when(!active, |d| d.hover(move |s| s.bg(p.bg_hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_firewall_mode(target, cx);
                }))
                .child(svg().path(ico.path()).size(px(12.5)).text_color(if active {
                    active_fg
                } else {
                    p.text_secondary
                }))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active { active_fg } else { p.text_secondary })
                        .child(label),
                )
        };

        let hero_strip = div()
            .relative()
            .h(px(94.0))
            .w_full()
            .bg(if is_lockdown {
                rgba(0x3a141aff).into()
            } else {
                p.bg_canvas
            })
            .border_b_1()
            .border_color(if is_lockdown {
                rgba(0xef444466).into()
            } else {
                p.border_subtle
            })
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(firewall_hero_wave_element(
                        self.graph_samples.clone(),
                        self.base_start_ts,
                        self.base_end_ts,
                        self.time_window.span_secs() as f64,
                        self.time_window.bucket_secs() as f64,
                        now,
                        self.paused,
                        self.paused_at_secs,
                        self.overview_peak,
                    )),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .px(px(16.0))
                    .py(px(12.0))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        div()
                            .w_full()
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
                                    .child(
                                        div()
                                            .text_size(px(14.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child("Firewall"),
                                    )
                                    .child(
                                        div()
                                            .id("fw-power-pill")
                                            .h(px(24.0))
                                            .px(px(11.0))
                                            .rounded_full()
                                            .bg(if enabled {
                                                rgba(0x16a34a38).into()
                                            } else {
                                                p.bg_panel
                                            })
                                            .border_1()
                                            .border_color(if enabled {
                                                p.success
                                            } else {
                                                p.border_strong
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.9))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_firewall_enabled(!enabled, cx);
                                            }))
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if enabled {
                                                p.success
                                            } else {
                                                p.text_muted
                                            })
                                            .child(if enabled { "ON" } else { "OFF" }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.text_secondary)
                                            .child("Mode"),
                                    )
                                    .child(
                                        div()
                                            .p(px(3.0))
                                            .rounded(px(7.0))
                                            .bg(p.bg_header)
                                            .border_1()
                                            .border_color(p.border_subtle)
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(3.0))
                                            .child(mode_btn(
                                                "fw-mode-normal",
                                                FirewallMode::ClickToBlock,
                                                Icon::Shield,
                                                "Click to Block",
                                                rgba(0x3b82f630).into(),
                                                p.accent_blue,
                                                rgba(0x93c5fdff).into(),
                                            ))
                                            .child(mode_btn(
                                                "fw-mode-ask",
                                                FirewallMode::AskToConnect,
                                                Icon::ShieldQuestion,
                                                "Ask to Connect",
                                                rgba(0xf59e0b30).into(),
                                                p.warning,
                                                rgba(0xfcd34dff).into(),
                                            ))
                                            .child(mode_btn(
                                                "fw-mode-lockdown",
                                                FirewallMode::Lockdown,
                                                Icon::Lock,
                                                "Lockdown",
                                                rgba(0xef444438).into(),
                                                p.badge_red,
                                                rgba(0xfca5a5ff).into(),
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(11.5))
                                    .text_color(p.text_secondary)
                                    .child(explain_copy),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if wfp_enforced {
                                        p.success
                                    } else {
                                        p.warning
                                    })
                                    .child(if wfp_enforced {
                                        "● Native Windows WFP Active"
                                    } else {
                                        "● Rules saved — run netpane-daemon as Admin for live blocks"
                                    }),
                            ),
                    ),
            );

        // 3. Search & filter toolbar
        let all_apps = snap.map(|s| s.apps.as_slice()).unwrap_or(&[]);
        let total_count = all_apps.len();
        let active_count = all_apps.iter().filter(|a| a.is_active).count();
        let blocked_count = all_apps.iter().filter(|a| a.is_blocked).count();

        let q = self.fw_search_input.read(cx).value().trim().to_lowercase();
        let filtered: Vec<&FirewallAppRow> = all_apps
            .iter()
            .filter(|a| {
                if self.fw_filter == FirewallFilter::Blocked && !a.is_blocked {
                    return false;
                }
                if self.fw_filter == FirewallFilter::Active && !a.is_active {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                a.display_name.to_lowercase().contains(&q)
                    || a.publisher
                        .as_deref()
                        .is_some_and(|pub_n| pub_n.to_lowercase().contains(&q))
                    || a.recent_hosts.iter().any(|h| h.to_lowercase().contains(&q))
            })
            .collect();

        let active_rows: Vec<&FirewallAppRow> =
            filtered.iter().copied().filter(|a| a.is_active).collect();
        let inactive_rows: Vec<&FirewallAppRow> =
            filtered.iter().copied().filter(|a| !a.is_active).collect();

        let filter_pill = |id: &'static str, target: FirewallFilter, label: String| {
            let active = self.fw_filter == target;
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
                    this.fw_filter = target;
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
                    .w(px(280.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        svg()
                            .path(Icon::Search.path())
                            .size(px(13.5))
                            .text_color(p.text_muted),
                    )
                    .child(div().flex_1().min_w_0().child(self.fw_search_input.clone())),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .child(filter_pill(
                        "fw-flt-all",
                        FirewallFilter::All,
                        format!("All ({total_count})"),
                    ))
                    .child(filter_pill(
                        "fw-flt-act",
                        FirewallFilter::Active,
                        format!("Active ({active_count})"),
                    ))
                    .child(filter_pill(
                        "fw-flt-blk",
                        FirewallFilter::Blocked,
                        format!("Blocked ({blocked_count})"),
                    )),
            );

        // 4. Table Header + Scrollable Rows
        let table_head = div()
            .h(px(32.0))
            .w_full()
            .bg(p.bg_panel)
            .border_b_1()
            .border_color(p.border_subtle)
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(34.0)).flex_shrink_0())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("Apps"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("Hosts"),
            )
            .child(
                div()
                    .w(px(84.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.wave_in)
                    .child("↓"),
            )
            .child(
                div()
                    .w(px(84.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.wave_out)
                    .child("↑"),
            );

        let mut rows_list = div()
            .id("fw-rows-scroll")
            .flex_1()
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
            .bg(p.bg_app)
            .flex()
            .flex_col();

        if !active_rows.is_empty() {
            rows_list = rows_list.child(
                div()
                    .h(px(28.0))
                    .w_full()
                    .px(px(14.0))
                    .bg(p.bg_subbar)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child(format!("Active Apps ({})", active_rows.len())),
            );
            for row in active_rows {
                rows_list = rows_list.child(self.render_firewall_app_row(p, row, cx));
            }
        }

        if !inactive_rows.is_empty() {
            rows_list = rows_list.child(
                div()
                    .id("fw-toggle-inactive")
                    .h(px(28.0))
                    .w_full()
                    .px(px(14.0))
                    .bg(p.bg_subbar)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.fw_show_inactive = !this.fw_show_inactive;
                        cx.notify();
                    }))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child(format!(
                        "{} Inactive Apps ({})",
                        if self.fw_show_inactive { "▾" } else { "▸" },
                        inactive_rows.len()
                    )),
            );
            if self.fw_show_inactive {
                for row in inactive_rows {
                    rows_list = rows_list.child(self.render_firewall_app_row(p, row, cx));
                }
            }
        }

        if filtered.is_empty() {
            rows_list = rows_list.child(
                div()
                    .w_full()
                    .py(px(36.0))
                    .flex()
                    .justify_center()
                    .text_size(px(12.5))
                    .text_color(p.text_muted)
                    .child("No matching applications recorded yet."),
            );
        }

        div()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(profile_bar)
            .child(hero_strip)
            .child(toolbar)
            .child(table_head)
            .child(rows_list)
            .into_any_element()
    }

    fn render_firewall_app_row(
        &self,
        p: Palette,
        app: &FirewallAppRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let app_id = app.app_id;
        let is_blocked = app.is_blocked;
        let is_expanded = self.fw_expanded_app == Some(app_id);
        let primary_host = app.recent_hosts.first().cloned();
        let extra_hosts = app.recent_hosts.len().saturating_sub(1);
        let icon_el: AnyElement = match self.icon_cache.get(app_id) {
            Some(h) => img(h).size(px(16.0)).flex_shrink_0().into_any_element(),
            None => svg()
                .path(Icon::AppWindow.path())
                .size(px(15.0))
                .text_color(p.text_muted)
                .flex_shrink_0()
                .into_any_element(),
        };

        let flame_btn = div()
            .id(("fw-flame", app_id as usize))
            .size(px(28.0))
            .rounded(px(6.0))
            .bg(if is_blocked {
                rgba(0xef44442e).into()
            } else {
                gpui::transparent_black()
            })
            .border_1()
            .border_color(if is_blocked {
                rgba(0xef444480).into()
            } else {
                gpui::transparent_black()
            })
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                let next = if is_blocked {
                    FirewallAction::Allow
                } else {
                    FirewallAction::Block
                };
                this.toggle_app_firewall_rule(app_id, next, cx);
            }))
            .child(
                svg()
                    .path(Icon::Flame.path())
                    .size(px(15.5))
                    .text_color(if is_blocked {
                        rgba(0xf97316ff).into()
                    } else {
                        p.text_muted
                    }),
            );

        let sig_badge: Option<AnyElement> = match app.signature_status {
            SignatureStatus::Verified => Some(
                svg()
                    .path(Icon::ShieldCheck.path())
                    .size(px(13.0))
                    .text_color(p.success)
                    .flex_shrink_0()
                    .into_any_element(),
            ),
            SignatureStatus::Invalid => Some(
                svg()
                    .path(Icon::ShieldAlert.path())
                    .size(px(13.0))
                    .text_color(p.danger_text)
                    .flex_shrink_0()
                    .into_any_element(),
            ),
            _ => None,
        };

        let host_col: AnyElement = if let Some(host) = primary_host {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(12.0))
                        .text_color(p.text_secondary)
                        .child(host),
                )
                .when(extra_hosts > 0, |d| {
                    d.child(
                        div()
                            .id(("fw-more-hosts", app_id as usize))
                            .flex_shrink_0()
                            .px(px(6.0))
                            .py(px(1.5))
                            .rounded(px(4.0))
                            .bg(p.bg_panel)
                            .border_1()
                            .border_color(p.border_subtle)
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.fw_expanded_app = if this.fw_expanded_app == Some(app_id) {
                                    None
                                } else {
                                    Some(app_id)
                                };
                                cx.notify();
                            }))
                            .text_size(px(10.5))
                            .text_color(p.text_secondary)
                            .child(format!("+{extra_hosts} more")),
                    )
                })
                .into_any_element()
        } else {
            div()
                .flex_1()
                .text_size(px(12.0))
                .text_color(p.text_muted)
                .child("—")
                .into_any_element()
        };

        let main_row = div()
            .h(px(38.0))
            .w_full()
            .px(px(12.0))
            .bg(if is_blocked {
                rgba(0xef444412).into()
            } else {
                gpui::transparent_black()
            })
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .hover(move |s| s.bg(p.bg_hover))
            .child(div().w(px(34.0)).flex_shrink_0().child(flame_btn))
            .child(
                div()
                    .id(("fw-app-expand", app_id as usize))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.fw_expanded_app = if this.fw_expanded_app == Some(app_id) {
                            None
                        } else {
                            Some(app_id)
                        };
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(14.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!app.recent_hosts.is_empty(), |d| {
                                d.child(
                                    svg()
                                        .path(if is_expanded {
                                            Icon::ChevronDown.path()
                                        } else {
                                            Icon::ChevronRight.path()
                                        })
                                        .size(px(12.0))
                                        .text_color(p.text_muted),
                                )
                            }),
                    )
                    .child(icon_el)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_blocked {
                                p.danger_text
                            } else {
                                p.text_primary
                            })
                            .child(app.display_name.clone()),
                    )
                    .children(sig_badge),
            )
            .child(host_col)
            .child(
                div()
                    .w(px(84.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.5))
                    .text_color(p.text_secondary)
                    .child(format_bytes(app.bytes_in)),
            )
            .child(
                div()
                    .w(px(84.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.5))
                    .text_color(p.text_secondary)
                    .child(format_bytes(app.bytes_out)),
            );

        if !is_expanded {
            return main_row.into_any_element();
        }

        // Expanded details drawer: exe path, publisher, manual VirusTotal lookup, all host chips
        let vt_widget: AnyElement = if let Some(rep) = self.vt_results.get(&app_id) {
            let total_engines = rep.malicious + rep.suspicious + rep.harmless + rep.undetected;
            let txt = if let Some(msg) = &rep.message {
                msg.clone()
            } else if rep.found {
                format!(
                    "VirusTotal: {} malicious / {total_engines} engines",
                    rep.malicious
                )
            } else {
                "VirusTotal: Hash not seen yet".to_string()
            };
            let badge_col = if rep.malicious > 0 {
                p.danger_text
            } else if rep.found {
                p.success
            } else {
                p.text_secondary
            };
            div()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .bg(p.bg_canvas)
                .border_1()
                .border_color(p.border_strong)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(badge_col)
                .child(txt)
                .into_any_element()
        } else {
            let loading = self.vt_loading_app == Some(app_id);
            let label = if loading {
                "Checking hash..."
            } else if self.vt_api_key.trim().is_empty() {
                "Set VirusTotal API Key"
            } else {
                "Check SHA-256 on VirusTotal"
            };
            div()
                .id(("fw-vt-btn", app_id as usize))
                .h(px(26.0))
                .px(px(9.0))
                .rounded(px(5.0))
                .bg(p.bg_canvas)
                .border_1()
                .border_color(p.border_strong)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.check_app_virustotal(app_id, window, cx);
                }))
                .child(
                    svg()
                        .path(Icon::Sparkles.path())
                        .size(px(11.5))
                        .text_color(p.accent_blue),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_primary)
                        .child(label),
                )
                .into_any_element()
        };

        let meta_line = match &app.publisher {
            Some(pub_name) if !pub_name.is_empty() => format!("{}  •  {}", app.exe_path, pub_name),
            _ => app.exe_path.clone(),
        };

        let mut drawer = div()
            .w_full()
            .pl(px(54.0))
            .pr(px(14.0))
            .py(px(10.0))
            .bg(p.bg_panel)
            .border_b_1()
            .border_color(p.border_subtle)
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
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(11.0))
                            .text_color(p.text_muted)
                            .child(meta_line),
                    )
                    .child(vt_widget),
            );

        if !app.recent_hosts.is_empty() {
            drawer = drawer.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(app.recent_hosts.iter().map(|host| {
                        div()
                            .px(px(7.0))
                            .py(px(2.5))
                            .rounded(px(4.0))
                            .bg(p.bg_canvas)
                            .border_1()
                            .border_color(p.border_subtle)
                            .text_size(px(11.0))
                            .text_color(p.text_secondary)
                            .child(host.clone())
                    })),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(main_row)
            .child(drawer)
            .into_any_element()
    }

    pub(crate) fn render_firewall_profiles_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let profiles = self
            .firewall_snapshot
            .as_ref()
            .map(|s| s.profiles.as_slice())
            .unwrap_or(&[]);
        let active_id = self
            .firewall_snapshot
            .as_ref()
            .map(|s| s.active_profile_id)
            .unwrap_or(0);

        let mut card = div()
            .w(px(280.0))
            .p(px(6.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(3.0));

        for prof in profiles {
            let pid = prof.id;
            let selected = pid == active_id;
            card = card.child(
                div()
                    .id(("fw-prof-opt", pid as usize))
                    .h(px(32.0))
                    .w_full()
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .bg(if selected {
                        hsla(0.0, 0.0, 1.0, 0.05)
                    } else {
                        gpui::transparent_black()
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_firewall_profile(pid, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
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
                                    .child(prof.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(p.text_muted)
                            .child(mode_short_label(prof.mode)),
                    ),
            );
        }

        card = card
            .child(div().my(px(4.0)).h(px(1.0)).w_full().bg(p.border_subtle))
            .child(
                div()
                    .px(px(2.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.fw_new_profile_input.clone()),
                    )
                    .child(
                        div()
                            .id("fw-create-prof-btn")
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
                                this.create_firewall_profile(cx);
                            }))
                            .child(
                                svg()
                                    .path(Icon::Plus.path())
                                    .size(px(14.0))
                                    .text_color(gpui::white()),
                            ),
                    ),
            );

        card.into_any_element()
    }

    /// Floating bottom-right interactive Ask-to-Connect cards shown across ALL tabs.
    pub(crate) fn render_ask_prompts(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.pending_prompts.is_empty() {
            return None;
        }

        let mut stack = div()
            .absolute()
            .bottom(px(56.0))
            .right(px(16.0))
            .w(px(348.0))
            .flex()
            .flex_col()
            .gap(px(10.0));

        for prompt in self.pending_prompts.iter().take(3) {
            let pid = prompt.prompt_id;
            let verified = prompt.signature_status == SignatureStatus::Verified;
            let icon_el: AnyElement = match self.icon_cache.get(prompt.app_id) {
                Some(h) => img(h).size(px(28.0)).rounded(px(6.0)).into_any_element(),
                None => div()
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .bg(p.bg_canvas)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(Icon::AppWindow.path())
                            .size(px(16.0))
                            .text_color(p.text_secondary),
                    )
                    .into_any_element(),
            };

            let card = div()
                .w_full()
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(p.bg_header)
                .border_1()
                .border_color(rgba(0xf59e0b80))
                .shadow(elev_menu(is_dark))
                .occlude()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    svg()
                                        .path(Icon::ShieldQuestion.path())
                                        .size(px(13.5))
                                        .text_color(p.warning),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.warning)
                                        .child("Ask to Connect"),
                                ),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(if verified {
                                    rgba(0x16a34a26)
                                } else {
                                    rgba(0xf59e0b26)
                                })
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    svg()
                                        .path(if verified {
                                            Icon::ShieldCheck.path()
                                        } else {
                                            Icon::ShieldAlert.path()
                                        })
                                        .size(px(11.0))
                                        .text_color(if verified { p.success } else { p.warning }),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if verified { p.success } else { p.warning })
                                        .child(if verified { "Verified" } else { "Unsigned" }),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(10.0))
                        .child(icon_el)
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
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(prompt.display_name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(p.text_secondary)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(format!(
                                            "wants to connect to {}:{}",
                                            prompt.remote_host, prompt.remote_port
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(p.text_muted)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(prompt.exe_path.clone()),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(6.0))
                        .child(
                            div()
                                .id(("ask-allow", pid.as_u128() as usize))
                                .flex_1()
                                .h(px(28.0))
                                .rounded(px(6.0))
                                .bg(rgba(0x16a34a33))
                                .border_1()
                                .border_color(p.success)
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(5.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.resolve_ask_prompt(pid, AskDecision::Allow, cx);
                                }))
                                .child(
                                    svg()
                                        .path(Icon::Check.path())
                                        .size(px(12.5))
                                        .text_color(p.success),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.success)
                                        .child("Allow"),
                                ),
                        )
                        .child(
                            div()
                                .id(("ask-once", pid.as_u128() as usize))
                                .flex_1()
                                .h(px(28.0))
                                .rounded(px(6.0))
                                .bg(p.bg_canvas)
                                .border_1()
                                .border_color(p.border_strong)
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(5.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(p.bg_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.resolve_ask_prompt(pid, AskDecision::AllowOnce, cx);
                                }))
                                .child(
                                    svg()
                                        .path(Icon::Clock.path())
                                        .size(px(12.0))
                                        .text_color(p.text_secondary),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.text_primary)
                                        .child("Once"),
                                ),
                        )
                        .child(
                            div()
                                .id(("ask-block", pid.as_u128() as usize))
                                .flex_1()
                                .h(px(28.0))
                                .rounded(px(6.0))
                                .bg(rgba(0xef444433))
                                .border_1()
                                .border_color(p.badge_red)
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(5.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.resolve_ask_prompt(pid, AskDecision::Block, cx);
                                }))
                                .child(
                                    svg()
                                        .path(Icon::Close.path())
                                        .size(px(12.0))
                                        .text_color(p.danger_text),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.danger_text)
                                        .child("Block"),
                                ),
                        ),
                );

            stack = stack.child(card);
        }

        Some(deferred(stack).with_priority(25).into_any_element())
    }
}
