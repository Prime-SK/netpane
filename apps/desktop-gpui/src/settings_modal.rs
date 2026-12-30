use std::sync::atomic::Ordering;

use gpui::{
    deferred, div, img, prelude::*, px, rgba, svg, AnyElement, Context, FontWeight, MouseButton,
    Window,
};
use netpane_core_model::{CaptureMode, IpcRequest, IpcResponse};

use crate::app::{ConfirmAction, NetpaneRoot};
use crate::assets::Icon;
use crate::backend::brand_logo_image;
use crate::format::format_bytes;
use crate::helpers::copy_to_clipboard;
use crate::theme::{elev_menu, AppTheme, Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    General,
    Security,
    Service,
}

const INSTALL_SERVICE_CMD: &str = "netpane-daemon.exe --install-service";

impl NetpaneRoot {
    pub(crate) fn open_settings(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_popover = None;
        self.settings_section = section;
        self.settings_open = true;
        self.vt_reveal_key = false;

        let theme = self.theme;
        let current_key = self.vt_api_key.clone();
        self.vt_key_input.update(cx, |inp, cx| {
            inp.set_theme(theme, cx);
            inp.set_masked(true, cx);
            inp.set_value(current_key, cx);
            if section == SettingsSection::Security {
                inp.focus(window, cx);
            }
        });
        self.refresh_status_only(cx);
        cx.notify();
    }

    pub(crate) fn save_vt_api_key(&mut self, cx: &mut Context<Self>) {
        let trimmed = self.vt_key_input.read(cx).value().trim().to_string();
        self.vt_api_key = trimmed.clone();
        self.persist_prefs();
        let msg = if trimmed.is_empty() {
            "Cleared VirusTotal API key".to_string()
        } else {
            "Saved VirusTotal API key locally".to_string()
        };
        self.show_toast(msg, false, cx);
        cx.notify();
    }

    fn vacuum_database(&mut self, cx: &mut Context<Self>) {
        if self.db_vacuuming {
            return;
        }
        self.db_vacuuming = true;
        cx.notify();

        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::VacuumDatabase) })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.db_vacuuming = false;
                match res {
                    Ok(IpcResponse::Error { message }) => {
                        state.show_toast(format!("Compact DB failed: {message}"), true, cx);
                    }
                    Ok(_) => {
                        state.refresh_status_only(cx);
                        state.show_toast(
                            "Compacted SQLite database (VACUUM)".to_string(),
                            false,
                            cx,
                        );
                    }
                    Err(err) => {
                        state.show_toast(format!("Compact DB failed: {err}"), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_threat_guard(&mut self, cx: &mut Context<Self>) {
        let next = !self.threat_guard_enabled;
        self.threat_guard_enabled = next;
        self.send_fire_and_forget(IpcRequest::SetThreatGuardEnabled { enabled: next }, cx);
        cx.notify();
    }

    /// Fixed-size `588x500` Settings modal with internal scrolling so switching tabs
    /// never shifts layout or jumps vertically.
    pub(crate) fn render_settings_modal(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.settings_open {
            return None;
        }

        let logo_el: AnyElement = if let Some(logo) = brand_logo_image() {
            img(logo).size(px(18.0)).into_any_element()
        } else {
            svg()
                .path(Icon::Settings.path())
                .size(px(16.0))
                .text_color(p.accent_blue)
                .into_any_element()
        };

        let header = div()
            .h(px(50.0))
            .w_full()
            .flex_shrink_0()
            .px(px(18.0))
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(9.0))
                    .child(logo_el)
                    .child(
                        div()
                            .text_size(px(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Netpane Settings"),
                    ),
            )
            .child(
                div()
                    .id("settings-close-x")
                    .size(px(28.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_open = false;
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(Icon::Close.path())
                            .size(px(13.0))
                            .text_color(p.text_secondary),
                    ),
            );

        let tab_btn =
            |id: &'static str, target: SettingsSection, ico: Icon, label: &'static str| {
                let active = self.settings_section == target;
                div()
                    .id(id)
                    .flex_1()
                    .h(px(30.0))
                    .rounded(px(6.0))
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
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(7.0))
                    .cursor_pointer()
                    .when(!active, |d| d.hover(move |s| s.bg(p.bg_hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_section = target;
                        if target == SettingsSection::Service {
                            this.refresh_status_only(cx);
                        }
                        cx.notify();
                    }))
                    .child(svg().path(ico.path()).size(px(13.5)).text_color(if active {
                        p.accent_blue
                    } else {
                        p.text_secondary
                    }))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                p.text_primary
                            } else {
                                p.text_secondary
                            })
                            .child(label),
                    )
            };

        let tabs_bar = div()
            .w_full()
            .flex_shrink_0()
            .px(px(18.0))
            .py(px(10.0))
            .border_b_1()
            .border_color(p.border_subtle)
            .child(
                div()
                    .w_full()
                    .p(px(3.0))
                    .rounded(px(8.0))
                    .bg(p.bg_canvas)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .gap(px(3.0))
                    .child(tab_btn(
                        "set-tab-gen",
                        SettingsSection::General,
                        Icon::Sliders,
                        "General",
                    ))
                    .child(tab_btn(
                        "set-tab-sec",
                        SettingsSection::Security,
                        Icon::Shield,
                        "Security & Threat Intel",
                    ))
                    .child(tab_btn(
                        "set-tab-svc",
                        SettingsSection::Service,
                        Icon::Server,
                        "Service & Database",
                    )),
            );

        let content: AnyElement = match self.settings_section {
            SettingsSection::General => self.render_settings_general(p, is_dark, cx),
            SettingsSection::Security => self.render_settings_security(p, cx),
            SettingsSection::Service => self.render_settings_service(p, cx),
        };

        let modal_card = div()
            .w(px(588.0))
            .h(px(500.0))
            .rounded(px(12.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .overflow_hidden()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .child(header)
            .child(tabs_bar)
            .child(
                div()
                    .id("settings-scroll-body")
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(18.0))
                    .child(content),
            );

        Some(
            deferred(
                div()
                    .id("settings-modal-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000084))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.settings_open = false;
                            cx.notify();
                        }),
                    )
                    .child(modal_card),
            )
            .with_priority(22)
            .into_any_element(),
        )
    }

    fn icon_tile(&self, p: Palette, ico: Icon) -> AnyElement {
        div()
            .size(px(32.0))
            .flex_shrink_0()
            .rounded(px(8.0))
            .bg(p.bg_canvas)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(ico.path())
                    .size(px(15.5))
                    .text_color(p.text_secondary),
            )
            .into_any_element()
    }

    fn toggle_pill(
        &self,
        p: Palette,
        id: &'static str,
        on: bool,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .w(px(54.0))
            .h(px(26.0))
            .flex_shrink_0()
            .rounded_full()
            .bg(if on {
                rgba(0x16a34a33).into()
            } else {
                p.bg_canvas
            })
            .border_1()
            .border_color(if on { p.success } else { p.border_strong })
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.opacity(0.9))
            .on_click(on_click)
            .text_size(px(11.0))
            .font_weight(FontWeight::BOLD)
            .text_color(if on { p.success } else { p.text_muted })
            .child(if on { "ON" } else { "OFF" })
            .into_any_element()
    }

    fn settings_row(
        &self,
        p: Palette,
        ico: Icon,
        title: &'static str,
        subtitle: &'static str,
        control: AnyElement,
    ) -> AnyElement {
        div()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(8.0))
            .bg(p.bg_panel)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(11.0))
                    .child(self.icon_tile(p, ico))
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
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(control)
            .into_any_element()
    }

    fn render_settings_general(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tray_on = self.handles.minimize_to_tray.load(Ordering::Relaxed);

        let theme_seg =
            div()
                .p(px(2.0))
                .rounded(px(6.0))
                .bg(p.bg_canvas)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .flex_row()
                .gap(px(2.0))
                .child(
                    div()
                        .id("set-theme-dark")
                        .h(px(24.0))
                        .px(px(9.0))
                        .rounded(px(4.0))
                        .bg(if is_dark {
                            p.bg_active_pill
                        } else {
                            gpui::transparent_black()
                        })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_theme(AppTheme::Dark, cx);
                        }))
                        .child(svg().path(Icon::Moon.path()).size(px(11.5)).text_color(
                            if is_dark {
                                p.text_primary
                            } else {
                                p.text_muted
                            },
                        ))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(if is_dark {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_dark {
                                    p.text_primary
                                } else {
                                    p.text_secondary
                                })
                                .child("Dark"),
                        ),
                )
                .child(
                    div()
                        .id("set-theme-light")
                        .h(px(24.0))
                        .px(px(9.0))
                        .rounded(px(4.0))
                        .bg(if !is_dark {
                            p.bg_active_pill
                        } else {
                            gpui::transparent_black()
                        })
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_theme(AppTheme::Light, cx);
                        }))
                        .child(svg().path(Icon::Sun.path()).size(px(11.5)).text_color(
                            if !is_dark {
                                p.text_primary
                            } else {
                                p.text_muted
                            },
                        ))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(if !is_dark {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if !is_dark {
                                    p.text_primary
                                } else {
                                    p.text_secondary
                                })
                                .child("Light"),
                        ),
                )
                .into_any_element();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.settings_row(
                p,
                if is_dark { Icon::Moon } else { Icon::Sun },
                "Appearance Theme",
                "Switch between calm dark and crisp light surfaces",
                theme_seg,
            ))
            .child(self.settings_row(
                p,
                Icon::MinimizeTray,
                "Close Window to System Tray",
                "Keep monitoring silently when you click the close button",
                self.toggle_pill(
                    p,
                    "set-tray",
                    tray_on,
                    cx.listener(|this, _, _, cx| {
                        let prev = this.handles.minimize_to_tray.load(Ordering::Relaxed);
                        this.handles
                            .minimize_to_tray
                            .store(!prev, Ordering::Relaxed);
                        this.persist_prefs();
                        cx.notify();
                    }),
                ),
            ))
            .child(self.settings_row(
                p,
                Icon::Cpu,
                "Hardware Activity Strip",
                "Show live CPU % and RAM % in the Graph toolbar alongside spikes",
                self.toggle_pill(
                    p,
                    "set-hw",
                    self.show_hardware,
                    cx.listener(|this, _, _, cx| {
                        this.show_hardware = !this.show_hardware;
                        this.persist_prefs();
                        cx.notify();
                    }),
                ),
            ))
            .child(self.settings_row(
                p,
                Icon::EyeOff,
                "Incognito Mode",
                "Pause saving new traffic history and security alerts to disk",
                self.toggle_pill(
                    p,
                    "set-incognito",
                    self.incognito,
                    cx.listener(|this, _, _, cx| {
                        let next = !this.incognito;
                        this.incognito = next;
                        this.send_fire_and_forget(IpcRequest::SetIncognito { enabled: next }, cx);
                        cx.notify();
                    }),
                ),
            ))
            .child(self.settings_row(
                p,
                Icon::BellOff,
                "Snooze Alert Popups",
                "Keep logging alerts quietly without showing bottom-right popups",
                self.toggle_pill(
                    p,
                    "set-snooze",
                    self.alerts_snoozed,
                    cx.listener(|this, _, _, cx| {
                        let next = !this.alerts_snoozed;
                        this.alerts_snoozed = next;
                        this.send_fire_and_forget(
                            IpcRequest::SetAlertsSnoozed { snoozed: next },
                            cx,
                        );
                        cx.notify();
                    }),
                ),
            ))
            .into_any_element()
    }

    fn render_settings_security(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let vt_card = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(8.0))
            .bg(p.bg_panel)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(11.0))
                    .child(self.icon_tile(p, Icon::KeyRound))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("VirusTotal SHA-256 Hash Lookup"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .child("Optional, bring your own free v3 API key"),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(p.text_secondary)
                    .child(
                        "Stored only on this PC. Netpane never contacts VirusTotal automatically and never uploads executables — it checks only a file's SHA-256 hash when you manually click Check SHA-256 on VirusTotal in the Firewall tab.",
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().flex_1().min_w_0().child(self.vt_key_input.clone()))
                    .child(
                        div()
                            .id("set-vt-reveal")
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
                                this.vt_reveal_key = !this.vt_reveal_key;
                                let masked = !this.vt_reveal_key;
                                this.vt_key_input
                                    .update(cx, |inp, cx| inp.set_masked(masked, cx));
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(if self.vt_reveal_key {
                                        Icon::EyeOff.path()
                                    } else {
                                        Icon::Eye.path()
                                    })
                                    .size(px(13.5))
                                    .text_color(p.text_secondary),
                            ),
                    )
                    .child(
                        div()
                            .id("set-vt-save")
                            .h(px(30.0))
                            .px(px(14.0))
                            .flex_shrink_0()
                            .rounded(px(6.0))
                            .bg(p.accent_blue)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.save_vt_api_key(cx);
                            }))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .child("Save"),
                    ),
            );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(self.settings_row(
                p,
                Icon::ShieldAlert,
                "Local Threat List Guard",
                "100% offline check against local threat indicators (threat-list.txt)",
                self.toggle_pill(
                    p,
                    "set-threat-guard",
                    self.threat_guard_enabled,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_threat_guard(cx);
                    }),
                ),
            ))
            .child(vt_card)
            .into_any_element()
    }

    fn render_settings_service(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let is_etw = self
            .status
            .as_ref()
            .is_some_and(|s| s.capture_mode == CaptureMode::ElevatedEtw);
        let wfp_ok = self.status.as_ref().is_some_and(|s| s.wfp_enforced);
        let bg_mode = match self.status.as_ref() {
            Some(s) if s.running_as_service => "Windows Service",
            Some(s) if s.connected_via_pipe => "Elevated Daemon",
            _ => "Embedded Engine",
        };
        let db_size = self
            .status
            .as_ref()
            .map(|s| format_bytes(s.db_size_bytes))
            .unwrap_or_else(|| "—".to_string());
        let db_path = self
            .status
            .as_ref()
            .map(|s| s.db_path.clone())
            .unwrap_or_else(|| "Local SQLite WAL".to_string());

        let stat_card = |ico: Icon, lbl: &'static str, val: String, dot_col: Option<gpui::Hsla>| {
            div()
                .flex_1()
                .min_w_0()
                .p(px(11.0))
                .rounded(px(8.0))
                .bg(p.bg_panel)
                .border_1()
                .border_color(p.border_subtle)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(self.icon_tile(p, ico))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(p.text_muted)
                                .child(lbl),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .children(dot_col.map(|c| div().size(px(6.5)).rounded_full().bg(c)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(12.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.text_primary)
                                        .child(val),
                                ),
                        ),
                )
        };

        let status_grid = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(stat_card(
                        Icon::Activity,
                        "Capture Engine",
                        if is_etw {
                            "Live Windows ETW".to_string()
                        } else {
                            "Standard IP Helper".to_string()
                        },
                        Some(if is_etw { p.success } else { p.warning }),
                    ))
                    .child(stat_card(
                        Icon::ShieldCheck,
                        "WFP Firewall",
                        if wfp_ok {
                            "Kernel Enforced".to_string()
                        } else {
                            "Rules Saved (Admin)".to_string()
                        },
                        Some(if wfp_ok { p.success } else { p.warning }),
                    )),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(stat_card(
                        Icon::Server,
                        "Background Mode",
                        bg_mode.to_string(),
                        None,
                    ))
                    .child(stat_card(
                        Icon::HardDrive,
                        "SQLite Database Size",
                        db_size,
                        None,
                    )),
            );

        let boot_card = div()
            .w_full()
            .p(px(12.0))
            .rounded(px(8.0))
            .bg(p.bg_panel)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(11.0))
                    .child(self.icon_tile(p, Icon::Terminal))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("Run Automatically on Boot"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .child("Install NetpaneService once for 24/7 monitoring with zero terminal windows"),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(32.0))
                    .pl(px(10.0))
                    .pr(px(4.0))
                    .rounded(px(6.0))
                    .bg(p.bg_canvas)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(p.text_primary)
                            .child(INSTALL_SERVICE_CMD),
                    )
                    .child(
                        div()
                            .id("set-copy-svc")
                            .size(px(24.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if copy_to_clipboard(INSTALL_SERVICE_CMD).is_ok() {
                                    this.show_toast("Copied service install command".to_string(), false, cx);
                                }
                            }))
                            .child(
                                svg()
                                    .path(Icon::Copy.path())
                                    .size(px(13.0))
                                    .text_color(p.text_secondary),
                            ),
                    ),
            );

        let db_card = div()
            .w_full()
            .p(px(12.0))
            .rounded(px(8.0))
            .bg(p.bg_panel)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(11.0))
                    .child(self.icon_tile(p, Icon::Database))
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
                                    .child("Database Maintenance"),
                            )
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(11.0))
                                    .text_color(p.text_muted)
                                    .child(db_path),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("set-db-vacuum")
                            .flex_1()
                            .h(px(32.0))
                            .rounded(px(6.0))
                            .bg(p.bg_canvas)
                            .border_1()
                            .border_color(p.border_strong)
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.vacuum_database(cx);
                            }))
                            .child(
                                svg()
                                    .path(Icon::Database.path())
                                    .size(px(13.0))
                                    .text_color(p.text_secondary),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_primary)
                                    .child(if self.db_vacuuming {
                                        "Compacting..."
                                    } else {
                                        "Compact DB"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("set-db-clear")
                            .flex_1()
                            .h(px(32.0))
                            .rounded(px(6.0))
                            .bg(rgba(0xef44441f))
                            .border_1()
                            .border_color(rgba(0xef444466))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgba(0xef444433)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_action = Some(ConfirmAction::ClearHistory);
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(Icon::Trash.path())
                                    .size(px(13.0))
                                    .text_color(p.danger_text),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.danger_text)
                                    .child("Clear History"),
                            ),
                    ),
            );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(status_grid)
            .child(boot_card)
            .child(db_card)
            .into_any_element()
    }
}
