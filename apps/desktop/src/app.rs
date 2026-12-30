use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, NaiveDate};
use gpui::{
    deferred, div, hsla, img, prelude::*, px, rgba, svg, AnyElement, Bounds, Context, Entity,
    FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Render, Window, WindowControlArea,
};
use netpane_core_model::{
    AlertEvent, CaptureMode, DaemonStatus, FirewallSnapshot, GraphSnapshot, IpcRequest,
    IpcResponse, LanDevice, NetworkAdapterKind, NetworkRecord, NetworkScope, PendingConnection,
    ProtocolKind, QuotaPeriod, QuotaStatus, TimeRange, TrafficDirection, UsageSummary,
    VirusTotalReport,
};

use crate::alerts_view::AlertFilter;
use crate::assets::Icon;
use crate::backend::{brand_logo_image, BackendClient, IconCache};
use crate::calendar::{default_usage_selection, today_local, UsageDateSelection};
use crate::firewall_view::FirewallFilter;
use crate::flags::country_flag;
use crate::format::format_bytes;
use crate::graph_canvas::{
    time_scrubber_element, traffic_canvas_element, ScrubberPaintData, TrafficPaintData,
    SCRUBBER_TRACK_PAD,
};
use crate::prefs::UiPrefs;
use crate::settings_modal::SettingsSection;
use crate::text_input::{InputChanged, InputSubmit, SimpleInput};
use crate::theme::{elev_menu, AppTheme, Palette, UiFont};
use crate::things_view::ThingsFilter;
use crate::timeline_math::{build_epoch_aligned_series, compute_viewport_bounds, GraphSample};

fn unix_now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainTab {
    #[default]
    Graph,
    Usage,
    Things,
    Firewall,
    Alerts,
}

impl MainTab {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Graph => "Graph",
            Self::Usage => "Usage",
            Self::Things => "Things",
            Self::Firewall => "Firewall",
            Self::Alerts => "Alerts",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SubFilter {
    All,
    #[default]
    Apps,
    Traffic,
    Publishers,
}

impl SubFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Apps, Self::Traffic, Self::Publishers];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Apps => "Apps",
            Self::Traffic => "Traffic",
            Self::Publishers => "Publishers",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimeWindow {
    AllTime,
    Month,
    Week,
    Hours24,
    Hours3,
    #[default]
    Minutes5,
}

impl TimeWindow {
    pub const ALL: [Self; 6] = [
        Self::AllTime,
        Self::Month,
        Self::Week,
        Self::Hours24,
        Self::Hours3,
        Self::Minutes5,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::AllTime => "All Time",
            Self::Month => "Month",
            Self::Week => "Week",
            Self::Hours24 => "24 Hours",
            Self::Hours3 => "3 Hours",
            Self::Minutes5 => "5 Minutes",
        }
    }

    pub const fn span_secs(self) -> i64 {
        match self {
            Self::Minutes5 => 5 * 60,
            Self::Hours3 => 3 * 3600,
            Self::Hours24 => 24 * 3600,
            Self::Week => 7 * 86_400,
            Self::Month => 30 * 86_400,
            Self::AllTime => 365 * 86_400,
        }
    }

    pub const fn bucket_secs(self) -> i64 {
        match self {
            Self::Minutes5 => 2,
            Self::Hours3 => 60,
            Self::Hours24 => 480,
            Self::Week => 3600,
            Self::Month => 14_400,
            Self::AllTime => 86_400,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScalePreset {
    #[default]
    Auto,
    Kb50,
    Kb250,
    Mb1,
    Mb5,
    Mb25,
}

impl ScalePreset {
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::Kb50,
        Self::Kb250,
        Self::Mb1,
        Self::Mb5,
        Self::Mb25,
    ];

    pub const fn bytes(self) -> Option<f64> {
        match self {
            Self::Auto => None,
            Self::Kb50 => Some(50.0 * 1024.0),
            Self::Kb250 => Some(250.0 * 1024.0),
            Self::Mb1 => Some(1024.0 * 1024.0),
            Self::Mb5 => Some(5.0 * 1024.0 * 1024.0),
            Self::Mb25 => Some(25.0 * 1024.0 * 1024.0),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto Scale",
            Self::Kb50 => "50 KB/s",
            Self::Kb250 => "250 KB/s",
            Self::Mb1 => "1 MB/s",
            Self::Mb5 => "5 MB/s",
            Self::Mb25 => "25 MB/s",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenPopover {
    BrandMenu,
    Network,
    Scale,
    UsageCalendar,
    UsagePeriodMode,
    UsageScope,
    UsageDirection,
    FirewallProfiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmAction {
    ClearHistory,
    ClearAlerts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrubberDragMode {
    Left,
    Right,
    Pan,
}

/// Shared handles consulted by window lifecycle callbacks and Floating Mini Viewer.
#[derive(Clone)]
pub struct AppShellHandles {
    pub minimize_to_tray: Arc<AtomicBool>,
    pub is_dark_theme: Arc<AtomicBool>,
    pub on_toggle_mini: Arc<dyn Fn(&mut gpui::App) + Send + Sync>,
}

pub struct NetpaneRoot {
    pub(crate) backend: BackendClient,
    pub(crate) handles: AppShellHandles,
    pub(crate) icon_cache: IconCache,
    pub(crate) focus_handle: FocusHandle,
    unfocused_tick_pending: bool,

    pub(crate) active_tab: MainTab,
    pub(crate) theme: AppTheme,
    pub(crate) open_popover: Option<OpenPopover>,
    pub(crate) incognito: bool,
    pub(crate) alerts_snoozed: bool,
    pub(crate) threat_guard_enabled: bool,
    pub(crate) show_hardware: bool,
    pub(crate) unread_alerts: usize,
    pub(crate) status: Option<DaemonStatus>,
    pub(crate) toast: Option<(u64, String, bool)>,
    toast_seq: u64,
    pub(crate) confirm_action: Option<ConfirmAction>,
    pub(crate) settings_open: bool,
    pub(crate) settings_section: SettingsSection,
    pub(crate) vt_reveal_key: bool,
    pub(crate) vt_key_input: Entity<SimpleInput>,
    pub(crate) db_vacuuming: bool,

    // Shared network picker + inline Group / Rename state
    pub(crate) selected_network: Option<String>,
    pub(crate) networks: Vec<NetworkRecord>,
    network_managing: bool,
    network_group_inputs: HashMap<i64, Entity<SimpleInput>>,

    // Graph state (universal 60 FPS continuous timeline)
    sub_filter: SubFilter,
    pub(crate) time_window: TimeWindow,
    scale_preset: ScalePreset,
    selected_app_id: Option<i64>,
    selected_protocol: Option<ProtocolKind>,
    selected_publisher: Option<String>,
    graph_snapshot: Option<GraphSnapshot>,
    pub(crate) graph_samples: Vec<GraphSample>,
    pub(crate) base_start_ts: f64,
    pub(crate) base_end_ts: f64,
    start_frac: f32,
    end_frac: f32,
    pub(crate) paused: bool,
    pub(crate) paused_at_secs: Option<f64>,
    smooth_peak: f64,
    pub(crate) overview_peak: f64,
    selection_ts: Option<(f64, f64)>,

    // Interactive canvas bounds + pointer drag state
    graph_bounds: Rc<Cell<Bounds<Pixels>>>,
    scrubber_bounds: Rc<Cell<Bounds<Pixels>>>,
    graph_drag_start_ts: Option<f64>,
    scrubber_drag: Option<(ScrubberDragMode, f32, f32, f32)>,

    // Usage tab + Calendar + Bandwidth Quota modal state
    pub(crate) usage_date: UsageDateSelection,
    pub(crate) usage_scope: NetworkScope,
    pub(crate) usage_direction: TrafficDirection,
    pub(crate) usage_summary: Option<UsageSummary>,
    pub(crate) quota_status: Option<QuotaStatus>,
    pub(crate) usage_expand_apps: bool,
    pub(crate) usage_expand_hosts: bool,
    pub(crate) usage_expand_protos: bool,
    pub(crate) cal_view_year: i32,
    pub(crate) cal_view_month: u32,
    pub(crate) cal_custom_draft_start: Option<NaiveDate>,
    pub(crate) quota_modal_open: bool,
    pub(crate) quota_period: QuotaPeriod,
    pub(crate) quota_enabled: bool,
    pub(crate) quota_name_input: Entity<SimpleInput>,
    pub(crate) quota_limit_input: Entity<SimpleInput>,
    pub(crate) quota_warn_input: Entity<SimpleInput>,

    // Firewall tab + Ask-to-Connect prompts + BYOK VirusTotal state
    pub(crate) firewall_snapshot: Option<FirewallSnapshot>,
    pub(crate) pending_prompts: Vec<PendingConnection>,
    pub(crate) fw_filter: FirewallFilter,
    pub(crate) fw_expanded_app: Option<i64>,
    pub(crate) fw_show_inactive: bool,
    pub(crate) fw_search_input: Entity<SimpleInput>,
    pub(crate) fw_new_profile_input: Entity<SimpleInput>,
    pub(crate) vt_api_key: String,
    pub(crate) vt_results: HashMap<i64, VirusTotalReport>,
    pub(crate) vt_loading_app: Option<i64>,

    // Things LAN tab state
    pub(crate) lan_devices: Vec<LanDevice>,
    pub(crate) things_filter: ThingsFilter,
    pub(crate) things_details_open: bool,
    pub(crate) things_scanning: bool,
    pub(crate) things_last_scanned_ts: Option<i64>,
    pub(crate) things_editing_mac: Option<String>,
    pub(crate) things_edit_kind: String,
    pub(crate) things_search_input: Entity<SimpleInput>,
    pub(crate) things_edit_name_input: Entity<SimpleInput>,

    // Alerts tab + live security toast state
    pub(crate) alerts: Vec<AlertEvent>,
    pub(crate) alerts_filter: AlertFilter,
    pub(crate) alerts_search_input: Entity<SimpleInput>,
    pub(crate) seen_alert_ids: HashSet<i64>,
    pub(crate) alerts_seeded: bool,
    pub(crate) alert_toasts: Vec<AlertEvent>,
}

impl NetpaneRoot {
    pub fn new(
        backend: BackendClient,
        handles: AppShellHandles,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let now = unix_now_secs();
        let default_win = TimeWindow::Minutes5;
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let today = today_local();
        let prefs = UiPrefs::load();
        let theme = prefs.theme();
        handles
            .minimize_to_tray
            .store(prefs.minimize_to_tray, Ordering::Relaxed);
        handles
            .is_dark_theme
            .store(theme.is_dark(), Ordering::Relaxed);

        let quota_name_input =
            cx.new(|cx| SimpleInput::new("Monthly ISP Cap", "Monthly ISP Cap", false, theme, cx));
        let quota_limit_input = cx.new(|cx| SimpleInput::new("500", "500", true, theme, cx));
        let quota_warn_input = cx.new(|cx| SimpleInput::new("80", "80", true, theme, cx));
        let fw_search_input = cx.new(|cx| {
            SimpleInput::new("Search apps, publishers, or hosts...", "", false, theme, cx)
        });
        let fw_new_profile_input =
            cx.new(|cx| SimpleInput::new("New profile (e.g. Gaming)...", "", false, theme, cx));
        let things_search_input =
            cx.new(|cx| SimpleInput::new("Search devices...", "", false, theme, cx));
        let things_edit_name_input =
            cx.new(|cx| SimpleInput::new("Friendly name (e.g. My Phone)", "", false, theme, cx));
        let alerts_search_input =
            cx.new(|cx| SimpleInput::new("Filter alerts...", "", false, theme, cx));
        let vt_initial = prefs.vt_api_key.clone();
        let vt_key_input = cx.new(|cx| {
            let mut inp = SimpleInput::new(
                "Paste your personal VirusTotal v3 API key",
                vt_initial,
                false,
                theme,
                cx,
            );
            inp.set_masked(true, cx);
            inp
        });

        for inp in [&quota_name_input, &quota_limit_input, &quota_warn_input] {
            cx.subscribe(inp, |this, _, _: &InputSubmit, cx| {
                if this.quota_modal_open {
                    this.save_quota_modal(cx);
                }
            })
            .detach();
        }
        for search_inp in [&fw_search_input, &things_search_input, &alerts_search_input] {
            cx.subscribe(search_inp, |_, _, _: &InputChanged, cx| {
                cx.notify();
            })
            .detach();
        }
        cx.subscribe(&fw_new_profile_input, |this, _, _: &InputSubmit, cx| {
            this.create_firewall_profile(cx);
        })
        .detach();
        cx.subscribe(&things_edit_name_input, |this, _, _: &InputSubmit, cx| {
            this.commit_edit_lan_device(cx);
        })
        .detach();
        cx.subscribe(&vt_key_input, |this, _, _: &InputSubmit, cx| {
            if this.settings_open {
                this.save_vt_api_key(cx);
            }
        })
        .detach();

        let app = Self {
            backend,
            handles,
            icon_cache: IconCache::default(),
            focus_handle,
            unfocused_tick_pending: false,
            active_tab: MainTab::Graph,
            theme,
            open_popover: None,
            incognito: false,
            alerts_snoozed: false,
            threat_guard_enabled: true,
            show_hardware: prefs.show_hardware,
            unread_alerts: 0,
            status: None,
            toast: None,
            toast_seq: 0,
            confirm_action: None,
            settings_open: false,
            settings_section: SettingsSection::General,
            vt_reveal_key: false,
            vt_key_input,
            db_vacuuming: false,
            selected_network: None,
            networks: Vec::new(),
            network_managing: false,
            network_group_inputs: HashMap::new(),
            sub_filter: SubFilter::Apps,
            time_window: default_win,
            scale_preset: ScalePreset::Auto,
            selected_app_id: None,
            selected_protocol: None,
            selected_publisher: None,
            graph_snapshot: None,
            graph_samples: Vec::new(),
            base_start_ts: now - default_win.span_secs() as f64,
            base_end_ts: now,
            start_frac: 0.0,
            end_frac: 1.0,
            paused: false,
            paused_at_secs: None,
            smooth_peak: 50_000.0,
            overview_peak: 50_000.0,
            selection_ts: None,
            graph_bounds: Rc::new(Cell::new(Bounds::default())),
            scrubber_bounds: Rc::new(Cell::new(Bounds::default())),
            graph_drag_start_ts: None,
            scrubber_drag: None,
            usage_date: default_usage_selection(),
            usage_scope: NetworkScope::All,
            usage_direction: TrafficDirection::Both,
            usage_summary: None,
            quota_status: None,
            usage_expand_apps: false,
            usage_expand_hosts: false,
            usage_expand_protos: false,
            cal_view_year: today.year(),
            cal_view_month: today.month(),
            cal_custom_draft_start: None,
            quota_modal_open: false,
            quota_period: QuotaPeriod::Monthly,
            quota_enabled: true,
            quota_name_input,
            quota_limit_input,
            quota_warn_input,
            firewall_snapshot: None,
            pending_prompts: Vec::new(),
            fw_filter: FirewallFilter::All,
            fw_expanded_app: None,
            fw_show_inactive: true,
            fw_search_input,
            fw_new_profile_input,
            vt_api_key: prefs.vt_api_key,
            vt_results: HashMap::new(),
            vt_loading_app: None,
            lan_devices: Vec::new(),
            things_filter: ThingsFilter::All,
            things_details_open: true,
            things_scanning: false,
            things_last_scanned_ts: None,
            things_editing_mac: None,
            things_edit_kind: "device".to_string(),
            things_search_input,
            things_edit_name_input,
            alerts: Vec::new(),
            alerts_filter: AlertFilter::All,
            alerts_search_input,
            seen_alert_ids: HashSet::new(),
            alerts_seeded: false,
            alert_toasts: Vec::new(),
        };

        app.refresh_graph(cx);
        app.refresh_status_and_meta(cx);
        app.refresh_pending_prompts(cx);
        app.refresh_alerts(cx);
        app.spawn_poll_loops(cx);
        app
    }

    pub(crate) fn show_toast(&mut self, msg: String, is_error: bool, cx: &mut Context<Self>) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let id = self.toast_seq;
        self.toast = Some((id, msg, is_error));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3200))
                .await;
            let _ = this.update(cx, |state, cx| {
                if state.toast.as_ref().is_some_and(|(cur, _, _)| *cur == id) {
                    state.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn persist_prefs(&self) {
        UiPrefs {
            dark_theme: self.theme.is_dark(),
            minimize_to_tray: self.handles.minimize_to_tray.load(Ordering::Relaxed),
            show_hardware: self.show_hardware,
            vt_api_key: self.vt_api_key.clone(),
        }
        .save();
    }

    pub(crate) fn set_theme(&mut self, next: AppTheme, cx: &mut Context<Self>) {
        if self.theme != next {
            self.theme = next;
            self.handles
                .is_dark_theme
                .store(next.is_dark(), Ordering::Relaxed);
            self.sync_input_themes(cx);
            self.persist_prefs();
            cx.notify();
        }
    }

    fn sync_input_themes(&self, cx: &mut Context<Self>) {
        let theme = self.theme;
        for inp in [
            &self.quota_name_input,
            &self.quota_limit_input,
            &self.quota_warn_input,
            &self.fw_search_input,
            &self.fw_new_profile_input,
            &self.things_search_input,
            &self.things_edit_name_input,
            &self.alerts_search_input,
            &self.vt_key_input,
        ] {
            inp.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        for inp in self.network_group_inputs.values() {
            inp.update(cx, |i, cx| i.set_theme(theme, cx));
        }
    }

    fn refresh_active_tab_data(&self, cx: &mut Context<Self>) {
        match self.active_tab {
            MainTab::Graph => self.refresh_graph(cx),
            MainTab::Usage => self.refresh_usage(cx),
            MainTab::Firewall => self.refresh_firewall(cx),
            MainTab::Things => self.refresh_things(cx),
            MainTab::Alerts => self.refresh_alerts(cx),
        }
    }

    fn spawn_poll_loops(&self, cx: &mut Context<Self>) {
        // Fast 1-second active-tab poll (zero polling when this window is closed!)
        cx.spawn(async move |this, cx| {
            let mut tick: u64 = 0;
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                tick = tick.wrapping_add(1);
                let alive = this.update(cx, |state, cx| {
                    if !state.paused {
                        state.refresh_status_only(cx);
                        match state.active_tab {
                            MainTab::Graph => state.refresh_graph(cx),
                            MainTab::Usage if tick.is_multiple_of(2) => state.refresh_usage(cx),
                            MainTab::Firewall => {
                                state.refresh_graph(cx);
                                if tick.is_multiple_of(2) {
                                    state.refresh_firewall(cx);
                                }
                            }
                            _ => {}
                        }
                    }
                    if tick.is_multiple_of(2) {
                        state.refresh_pending_prompts(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        // Slow 5-second metadata poll (networks + alerts + LAN devices when on Things)
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let alive = this.update(cx, |state, cx| {
                state.refresh_status_and_meta(cx);
                state.refresh_alerts(cx);
                if state.active_tab == MainTab::Things {
                    state.refresh_things(cx);
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
    }

    pub(crate) fn refresh_status_only(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::Ping) })
                .await;
            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::Pong(st)) = res {
                    state.incognito = st.incognito_enabled;
                    state.alerts_snoozed = st.alerts_snoozed;
                    state.threat_guard_enabled = st.threat_guard_enabled;
                    state.status = Some(st);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn refresh_status_and_meta(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let (st_res, nets_res, alerts_res) = cx
                .background_executor()
                .spawn(async move {
                    let st = backend.dispatch_blocking(IpcRequest::Ping);
                    let nets = backend.dispatch_blocking(IpcRequest::ListNetworks);
                    let alerts = backend.dispatch_blocking(IpcRequest::ListAlerts {
                        limit: 100,
                        unread_only: true,
                    });
                    (st, nets, alerts)
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Ok(IpcResponse::Pong(st)) = st_res {
                    state.incognito = st.incognito_enabled;
                    state.alerts_snoozed = st.alerts_snoozed;
                    state.threat_guard_enabled = st.threat_guard_enabled;
                    state.status = Some(st);
                }
                if let Ok(IpcResponse::Networks(nets)) = nets_res {
                    state.networks = nets;
                }
                if let Ok(IpcResponse::Alerts(list)) = alerts_res {
                    state.unread_alerts = list.len();
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_graph(&self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let win = self.time_window;
        let end_ts = unix_now_secs().floor() as i64;
        let start_ts = end_ts - win.span_secs();
        let req = IpcRequest::QueryGraph {
            range: TimeRange { start_ts, end_ts },
            app_id: self.selected_app_id,
            protocol: self.selected_protocol,
            publisher: self.selected_publisher.clone(),
            network_filter: self.selected_network.clone(),
        };

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(req) })
                .await;
            let _ = this.update(cx, |state, cx| {
                if state.time_window != win {
                    return;
                }
                if let Ok(IpcResponse::Graph(snap)) = res {
                    for app in &snap.apps {
                        state
                            .icon_cache
                            .ingest(app.app_id, app.icon_data_url.as_deref());
                    }
                    let raw: Vec<(i64, u64, u64)> = snap
                        .points
                        .iter()
                        .map(|pt| (pt.ts, pt.bytes_in, pt.bytes_out))
                        .collect();
                    state.graph_samples = build_epoch_aligned_series(
                        &raw,
                        snap.range.start_ts,
                        snap.range.end_ts,
                        state.time_window.bucket_secs(),
                    );
                    state.base_start_ts = snap.range.start_ts as f64;
                    state.base_end_ts = snap.range.end_ts as f64;
                    state.graph_snapshot = Some(snap);
                    if state.paused {
                        state.smooth_peak = state.target_visible_peak();
                        state.overview_peak = state.target_overview_peak();
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn send_fire_and_forget(&self, req: IpcRequest, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(req) })
                .await;
            let _ = this.update(cx, |state, cx| state.refresh_status_only(cx));
        })
        .detach();
    }

    fn target_visible_peak(&self) -> f64 {
        if let Some(fixed) = self.scale_preset.bytes() {
            return fixed;
        }
        let bucket = self.time_window.bucket_secs() as f64;
        let span = (self.base_end_ts - self.base_start_ts).max(1.0);
        let v_start = self.base_start_ts + f64::from(self.start_frac) * span - bucket;
        let v_end = self.base_start_ts + f64::from(self.end_frac) * span + bucket;
        self.graph_samples
            .iter()
            .filter(|s| s.ts >= v_start && s.ts <= v_end)
            .map(|s| s.bytes_in.max(s.bytes_out) * 1.2)
            .fold(16_384.0_f64, f64::max)
    }

    fn target_overview_peak(&self) -> f64 {
        self.graph_samples
            .iter()
            .map(|s| s.bytes_in.max(s.bytes_out) * 1.15)
            .fold(16_384.0_f64, f64::max)
    }

    fn graph_ts_from_window_x(&self, x: Pixels) -> f64 {
        let bounds = self.graph_bounds.get();
        let rel = ((f32::from(x) - f32::from(bounds.origin.x))
            / f32::from(bounds.size.width).max(1.0))
        .clamp(0.0, 1.0);
        let (left_ts, right_ts, _, _) = compute_viewport_bounds(
            self.base_start_ts,
            self.base_end_ts,
            self.time_window.span_secs() as f64,
            self.time_window.bucket_secs() as f64,
            self.start_frac,
            self.end_frac,
            unix_now_secs(),
            !self.paused,
            self.paused_at_secs,
        );
        left_ts + f64::from(rel) * (right_ts - left_ts)
    }

    fn handle_root_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ev.pressed_button != Some(MouseButton::Left) {
            if self.graph_drag_start_ts.is_some() || self.scrubber_drag.is_some() {
                self.graph_drag_start_ts = None;
                self.scrubber_drag = None;
                cx.notify();
            }
            return;
        }

        if let Some(start_ts) = self.graph_drag_start_ts {
            let ts = self.graph_ts_from_window_x(ev.position.x);
            self.selection_ts = Some((start_ts, ts));
            cx.notify();
        } else if let Some((mode, anchor_x, anchor_s, anchor_e)) = self.scrubber_drag {
            let bounds = self.scrubber_bounds.get();
            let track_w = (f32::from(bounds.size.width) - SCRUBBER_TRACK_PAD * 2.0).max(1.0);
            let dx = (f32::from(ev.position.x) - anchor_x) / track_w;
            let min_span = 0.08_f32;
            match mode {
                ScrubberDragMode::Left => {
                    self.start_frac = (anchor_s + dx).clamp(0.0, (anchor_e - min_span).max(0.0));
                    self.end_frac = anchor_e;
                }
                ScrubberDragMode::Right => {
                    self.start_frac = anchor_s;
                    self.end_frac = (anchor_e + dx).clamp((anchor_s + min_span).min(1.0), 1.0);
                }
                ScrubberDragMode::Pan => {
                    let span = anchor_e - anchor_s;
                    let s = (anchor_s + dx).clamp(0.0, (1.0 - span).max(0.0));
                    self.start_frac = s;
                    self.end_frac = s + span;
                }
            }
            if self.paused {
                self.smooth_peak = self.target_visible_peak();
            }
            cx.notify();
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "escape" {
            if self.confirm_action.take().is_some() {
                cx.notify();
            } else if self.settings_open {
                self.settings_open = false;
                cx.notify();
            } else if self.quota_modal_open {
                self.quota_modal_open = false;
                cx.notify();
            } else if self.things_editing_mac.take().is_some() {
                cx.notify();
            } else if self.open_popover.take().is_some() {
                self.network_managing = false;
                self.cal_custom_draft_start = None;
                cx.notify();
            } else if self.selection_ts.take().is_some() {
                cx.notify();
            }
        }
    }

    fn handle_root_mouse_up(
        &mut self,
        _ev: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        if self.graph_drag_start_ts.take().is_some() {
            if let Some((a, b)) = self.selection_ts {
                if (b - a).abs() < 0.5 {
                    self.selection_ts = None;
                }
            }
            changed = true;
        }
        if self.scrubber_drag.take().is_some() {
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn render_header(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.theme.palette();
        let is_max = window.is_maximized();
        let menu_open = self.open_popover == Some(OpenPopover::BrandMenu);

        let (status_label, status_color) = match self.status.as_ref().map(|s| s.capture_mode) {
            Some(CaptureMode::ElevatedEtw) => ("Live ETW", p.success),
            Some(CaptureMode::StandardFallback) => ("Standard", hsla(0.59, 0.90, 0.66, 1.0)),
            Some(CaptureMode::Idle) => ("Idle", p.text_muted),
            None => ("Connecting...", p.warning),
        };

        let logo_el: AnyElement = if let Some(logo) = brand_logo_image() {
            img(logo).size(px(20.0)).into_any_element()
        } else {
            svg()
                .path(Icon::Activity.path())
                .size(px(18.0))
                .text_color(p.accent_blue)
                .into_any_element()
        };

        // Left: vertically centered `Netpane v` trigger
        let brand_btn = div()
            .id("brand-menu-btn")
            .h(px(32.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .bg(if menu_open { p.bg_hover } else { p.bg_panel })
            .border_1()
            .border_color(if menu_open {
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
                this.open_popover = if this.open_popover == Some(OpenPopover::BrandMenu) {
                    None
                } else {
                    Some(OpenPopover::BrandMenu)
                };
                cx.notify();
            }))
            .child(logo_el)
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_primary)
                    .child("Netpane"),
            )
            .child(
                svg()
                    .path(Icon::ChevronDown.path())
                    .size(px(12.0))
                    .text_color(p.text_secondary),
            );

        // Center: 5 bold GlassWire-style nav tabs
        let tabs = div()
            .h_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(self.render_nav_tab(p, MainTab::Graph, Icon::Activity, 0, cx))
            .child(self.render_nav_tab(p, MainTab::Usage, Icon::PieChart, 0, cx))
            .child(self.render_nav_tab(p, MainTab::Things, Icon::Network, 0, cx))
            .child(self.render_nav_tab(p, MainTab::Firewall, Icon::Flame, 0, cx))
            .child(self.render_nav_tab(p, MainTab::Alerts, Icon::Bell, self.unread_alerts, cx));

        // Right: Flush top-right native Win32 caption buttons.
        // On Windows, `WindowControlArea` handles WM_NCHITTEST directly (so click, double-click,
        // Fitts's Law corner close, and Windows 11 Snap Layouts all work natively without `.on_click`).
        let win_btns = div()
            .h(px(28.0))
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .id("win-min")
                    .group("win-min")
                    .w(px(44.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Min)
                    .hover(move |s| s.bg(p.bg_hover))
                    .child(
                        svg()
                            .path(Icon::Minus.path())
                            .size(px(12.0))
                            .text_color(p.text_secondary)
                            .group_hover("win-min", move |s| s.text_color(p.text_primary)),
                    ),
            )
            .child(
                div()
                    .id("win-max")
                    .group("win-max")
                    .w(px(44.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Max)
                    .hover(move |s| s.bg(p.bg_hover))
                    .child(
                        svg()
                            .path(if is_max {
                                Icon::RestoreDown.path()
                            } else {
                                Icon::Square.path()
                            })
                            .size(px(11.5))
                            .text_color(p.text_secondary)
                            .group_hover("win-max", move |s| s.text_color(p.text_primary)),
                    ),
            )
            .child(
                div()
                    .id("win-close")
                    .group("win-close")
                    .w(px(44.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Close)
                    .hover(move |s| s.bg(p.danger_bg))
                    .child(
                        svg()
                            .path(Icon::Close.path())
                            .size(px(12.0))
                            .text_color(p.text_secondary)
                            .group_hover("win-close", |s| s.text_color(gpui::white())),
                    ),
            );

        let status_pill = div()
            .h(px(22.0))
            .px(px(9.0))
            .rounded_full()
            .bg(p.bg_canvas)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(div().size(px(6.0)).rounded_full().bg(status_color))
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(status_color)
                    .child(status_label),
            );

        // Native Windows drag regions sit ONLY on the empty horizontal stretches between controls
        // (matching Arke's `chrome.rs` rule so clicks on buttons never conflict with `HTCAPTION`!).
        div()
            .h(px(64.0))
            .w_full()
            .bg(p.bg_header)
            .border_b_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .w(px(220.0))
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .pl(px(12.0))
                    .child(brand_btn)
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(tabs)
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    ),
            )
            .child(
                div()
                    .w(px(220.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_end()
                    .justify_between()
                    .child(
                        div()
                            .w_full()
                            .h(px(28.0))
                            .flex()
                            .flex_row()
                            .child(
                                div()
                                    .flex_1()
                                    .h_full()
                                    .window_control_area(WindowControlArea::Drag),
                            )
                            .child(win_btns),
                    )
                    .child(
                        div()
                            .w_full()
                            .pb(px(7.0))
                            .pr(px(12.0))
                            .flex()
                            .flex_row()
                            .justify_end()
                            .window_control_area(WindowControlArea::Drag)
                            .child(status_pill),
                    ),
            )
            .into_any_element()
    }

    fn render_nav_tab(
        &self,
        p: Palette,
        tab: MainTab,
        ico: Icon,
        badge: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.active_tab == tab;
        let icon_col = if active {
            p.accent_blue
        } else {
            p.text_secondary
        };
        let label_col = if active {
            p.text_primary
        } else {
            p.text_secondary
        };

        let mut icon_wrap = div()
            .relative()
            .w(px(40.0))
            .h(px(26.0))
            .flex()
            .items_center()
            .justify_center()
            .child(svg().path(ico.path()).size(px(21.0)).text_color(icon_col));

        if badge > 0 {
            let txt = if badge > 99 {
                "99+".to_string()
            } else {
                badge.to_string()
            };
            icon_wrap = icon_wrap.child(
                div()
                    .absolute()
                    .top(px(-2.0))
                    .right(px(-2.0))
                    .h(px(16.0))
                    .min_w(px(16.0))
                    .px(px(4.0))
                    .rounded_full()
                    .bg(p.badge_red)
                    .border_1()
                    .border_color(p.bg_header)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::white())
                    .child(txt),
            );
        }

        div()
            .id(("nav-tab", tab as usize))
            .w(px(80.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .pt(px(8.0))
            .cursor_pointer()
            .when(!active, |d| d.hover(|s| s.bg(hsla(0.0, 0.0, 1.0, 0.035))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_tab = tab;
                this.open_popover = None;
                this.network_managing = false;
                match tab {
                    MainTab::Graph => this.refresh_graph(cx),
                    MainTab::Usage => this.refresh_usage(cx),
                    MainTab::Firewall => {
                        this.refresh_firewall(cx);
                        this.refresh_graph(cx);
                    }
                    MainTab::Things => this.refresh_things(cx),
                    MainTab::Alerts => this.refresh_alerts(cx),
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.0))
                    .child(icon_wrap)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(label_col)
                            .child(tab.label()),
                    ),
            )
            .child(div().w_full().h(px(2.0)).bg(if active {
                p.accent_blue
            } else {
                gpui::transparent_black()
            }))
            .into_any_element()
    }

    fn render_graph_tab(&self, p: Palette, now: f64, cx: &mut Context<Self>) -> AnyElement {
        let is_dark = self.theme.is_dark();
        let is_zoomed = self.start_frac > 0.002 || self.end_frac < 0.998;

        // 1. Subbar (40px, strict 4px grid)
        let seg_track = div()
            .h(px(28.0))
            .p(px(2.0))
            .rounded(px(6.0))
            .bg(p.bg_canvas)
            .border_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .children(SubFilter::ALL.into_iter().map(|key| {
                let active = key == self.sub_filter;
                div()
                    .id(("subfilter", key as usize))
                    .h(px(22.0))
                    .px(px(10.0))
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
                    .text_size(px(12.0))
                    .font_weight(if active {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active {
                        p.text_primary
                    } else {
                        p.text_secondary
                    })
                    .when(!active, |d| {
                        d.hover(move |s| s.bg(p.bg_hover).text_color(p.text_primary))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sub_filter = key;
                        this.open_popover = None;
                        if key == SubFilter::All {
                            this.selected_app_id = None;
                            this.selected_protocol = None;
                            this.selected_publisher = None;
                            this.refresh_graph(cx);
                        }
                        cx.notify();
                    }))
                    .child(key.label())
            }));

        let net_trigger = self.render_network_trigger(p, cx);

        let time_pills = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .children(TimeWindow::ALL.into_iter().map(|win| {
                let active = win == self.time_window;
                div()
                    .id(("timewin", win as usize))
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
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
                    .text_size(px(12.0))
                    .font_weight(if active {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active {
                        p.text_primary
                    } else {
                        p.text_secondary
                    })
                    .when(!active, |d| {
                        d.hover(move |s| s.bg(p.bg_hover).text_color(p.text_primary))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.time_window = win;
                        this.start_frac = 0.0;
                        this.end_frac = 1.0;
                        this.selection_ts = None;
                        this.open_popover = None;
                        this.refresh_graph(cx);
                        cx.notify();
                    }))
                    .child(win.label())
            }));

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
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(seg_track)
                    .child(div().w(px(1.0)).h(px(18.0)).bg(p.border_subtle))
                    .child(net_trigger),
            )
            .child(time_pills);

        // 2. Main Split Area: Optional Left Sidebar + Graph Canvas Stage
        let scale_open = self.open_popover == Some(OpenPopover::Scale);
        let scale_label = if self.scale_preset == ScalePreset::Auto {
            format!("{} (Auto)", format_bytes(self.smooth_peak.round() as u64))
        } else {
            self.scale_preset.label().to_string()
        };

        let scale_btn = div()
            .id("scale-picker-btn")
            .h(px(28.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .bg(if scale_open { p.bg_hover } else { p.bg_panel })
            .border_1()
            .border_color(if scale_open {
                p.border_strong
            } else {
                p.border_subtle
            })
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_hover))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_popover = if this.open_popover == Some(OpenPopover::Scale) {
                    None
                } else {
                    Some(OpenPopover::Scale)
                };
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_secondary)
                    .child(scale_label),
            )
            .child(
                svg()
                    .path(Icon::ChevronDown.path())
                    .size(px(11.5))
                    .text_color(p.text_muted),
            );

        let mut right_tools = div().flex().flex_row().items_center().gap(px(6.0));

        if self.show_hardware {
            let cpu = self.status.as_ref().map(|s| s.cpu_percent).unwrap_or(0);
            let ram = self.status.as_ref().map(|s| s.ram_percent).unwrap_or(0);
            right_tools = right_tools.child(
                div()
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .bg(p.bg_panel)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        svg()
                            .path(Icon::Cpu.path())
                            .size(px(13.0))
                            .text_color(p.text_secondary),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(format!("CPU {cpu}%")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(p.text_muted)
                            .child("•"),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(format!("RAM {ram}%")),
                    ),
            );
        }

        right_tools = right_tools.child(
            div()
                .id("hw-toggle-btn")
                .size(px(28.0))
                .rounded(px(6.0))
                .bg(if self.show_hardware {
                    p.bg_hover
                } else {
                    p.bg_panel
                })
                .border_1()
                .border_color(if self.show_hardware {
                    p.border_strong
                } else {
                    p.border_subtle
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_hover))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_hardware = !this.show_hardware;
                    this.persist_prefs();
                    cx.notify();
                }))
                .child(svg().path(Icon::Cpu.path()).size(px(14.0)).text_color(
                    if self.show_hardware {
                        p.accent_blue
                    } else {
                        p.text_secondary
                    },
                )),
        );

        if is_zoomed {
            right_tools = right_tools.child(
                div()
                    .id("live-reset-btn")
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .bg(p.bg_panel)
                    .border_1()
                    .border_color(rgba(0x22c55e8c))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_frac = 0.0;
                        this.end_frac = 1.0;
                        cx.notify();
                    }))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.success)
                    .child("● Live"),
            );
        }

        if self.selection_ts.is_some() {
            right_tools = right_tools.child(
                div()
                    .id("clear-slice-btn")
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .bg(p.bg_panel)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selection_ts = None;
                        cx.notify();
                    }))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .child("Clear"),
            );
        }

        right_tools = right_tools.child(
            div()
                .id("pause-btn")
                .size(px(28.0))
                .rounded(px(6.0))
                .bg(if self.paused { p.bg_hover } else { p.bg_panel })
                .border_1()
                .border_color(if self.paused {
                    p.border_strong
                } else {
                    p.border_subtle
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(p.bg_hover))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.paused = !this.paused;
                    this.paused_at_secs = if this.paused {
                        Some(unix_now_secs())
                    } else {
                        None
                    };
                    if !this.paused {
                        this.refresh_graph(cx);
                    }
                    cx.notify();
                }))
                .child(
                    svg()
                        .path(if self.paused {
                            Icon::Play.path()
                        } else {
                            Icon::Pause.path()
                        })
                        .size(px(13.5))
                        .text_color(if self.paused {
                            p.accent_blue
                        } else {
                            p.text_primary
                        }),
                ),
        );

        let canvas_stage = div()
            .id("graph-canvas-stage")
            .relative()
            .flex_1()
            .w_full()
            .bg(p.bg_canvas)
            .overflow_hidden()
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    let bounds = this.graph_bounds.get();
                    if f32::from(ev.position.y) - f32::from(bounds.origin.y) < 42.0 {
                        return;
                    }
                    let ts = this.graph_ts_from_window_x(ev.position.x);
                    this.graph_drag_start_ts = Some(ts);
                    this.selection_ts = Some((ts, ts));
                    this.open_popover = None;
                    cx.notify();
                }),
            )
            .child(traffic_canvas_element(TrafficPaintData {
                samples: self.graph_samples.clone(),
                base_start_ts: self.base_start_ts,
                base_end_ts: self.base_end_ts,
                window_span_secs: self.time_window.span_secs() as f64,
                bucket_secs: self.time_window.bucket_secs() as f64,
                start_frac: self.start_frac,
                end_frac: self.end_frac,
                now_secs: now,
                paused: self.paused,
                paused_at_secs: self.paused_at_secs,
                peak: self.smooth_peak,
                selection_ts: self.selection_ts,
                palette: p,
                is_dark,
                bounds_slot: Rc::clone(&self.graph_bounds),
            }))
            .child(
                div()
                    .absolute()
                    .top(px(8.0))
                    .left(px(12.0))
                    .right(px(12.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(scale_btn)
                    .child(right_tools),
            );

        let mut workspace = div().flex_1().w_full().min_h_0().flex().flex_row();

        if self.sub_filter != SubFilter::All {
            workspace = workspace.child(self.render_left_sidebar(p, cx));
        }

        workspace = workspace.child(
            div()
                .flex_1()
                .h_full()
                .min_w_0()
                .flex()
                .flex_col()
                .child(canvas_stage)
                .child(self.render_summary_strip(p)),
        );

        // 3. Bottom 70px Time Machine Scrubber
        let scrubber = div()
            .id("time-scrubber")
            .h(px(70.0))
            .w_full()
            .bg(p.bg_subbar)
            .border_t_1()
            .border_color(p.border_subtle)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    this.open_popover = None;
                    if ev.click_count >= 2 {
                        this.start_frac = 0.0;
                        this.end_frac = 1.0;
                        this.scrubber_drag = None;
                        cx.notify();
                        return;
                    }
                    let bounds = this.scrubber_bounds.get();
                    let rel_x = f32::from(ev.position.x) - f32::from(bounds.origin.x);
                    let track_w =
                        (f32::from(bounds.size.width) - SCRUBBER_TRACK_PAD * 2.0).max(1.0);
                    let left_x = SCRUBBER_TRACK_PAD + this.start_frac * track_w;
                    let right_x = SCRUBBER_TRACK_PAD + this.end_frac * track_w;

                    let mode = if (rel_x - left_x).abs() <= 12.0 {
                        ScrubberDragMode::Left
                    } else if (rel_x - right_x).abs() <= 12.0 {
                        ScrubberDragMode::Right
                    } else if rel_x > left_x && rel_x < right_x {
                        ScrubberDragMode::Pan
                    } else if rel_x < left_x {
                        ScrubberDragMode::Left
                    } else {
                        ScrubberDragMode::Right
                    };

                    this.scrubber_drag = Some((
                        mode,
                        f32::from(ev.position.x),
                        this.start_frac,
                        this.end_frac,
                    ));
                    cx.notify();
                }),
            )
            .child(time_scrubber_element(ScrubberPaintData {
                samples: self.graph_samples.clone(),
                base_start_ts: self.base_start_ts,
                base_end_ts: self.base_end_ts,
                window_span_secs: self.time_window.span_secs() as f64,
                bucket_secs: self.time_window.bucket_secs() as f64,
                start_frac: self.start_frac,
                end_frac: self.end_frac,
                now_secs: now,
                paused: self.paused,
                paused_at_secs: self.paused_at_secs,
                peak: self.overview_peak,
                is_dragging: self.scrubber_drag.is_some(),
                palette: p,
                is_dark,
                bounds_slot: Rc::clone(&self.scrubber_bounds),
            }));

        div()
            .flex_1()
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(subbar)
            .child(workspace)
            .child(scrubber)
            .into_any_element()
    }

    fn render_left_sidebar(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let col_title = match self.sub_filter {
            SubFilter::Apps | SubFilter::All => "App",
            SubFilter::Traffic => "Protocol",
            SubFilter::Publishers => "Publisher",
        };
        let all_label = match self.sub_filter {
            SubFilter::Apps | SubFilter::All => "All apps",
            SubFilter::Traffic => "All traffic",
            SubFilter::Publishers => "All publishers",
        };
        let total_in = self
            .graph_snapshot
            .as_ref()
            .map(|s| s.total_in)
            .unwrap_or(0);
        let total_out = self
            .graph_snapshot
            .as_ref()
            .map(|s| s.total_out)
            .unwrap_or(0);
        let is_all_selected = self.selected_app_id.is_none()
            && self.selected_protocol.is_none()
            && self.selected_publisher.is_none();

        let mut list = div()
            .id("sidebar-rows")
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(2.0));

        list = list.child(self.render_sidebar_row(
            p,
            ("sb-all", 0),
            is_all_selected,
            None,
            all_label.to_string(),
            total_in,
            total_out,
            cx.listener(|this, _, _, cx| {
                this.selected_app_id = None;
                this.selected_protocol = None;
                this.selected_publisher = None;
                this.refresh_graph(cx);
                cx.notify();
            }),
        ));

        if let Some(snap) = &self.graph_snapshot {
            match self.sub_filter {
                SubFilter::Apps | SubFilter::All => {
                    for (idx, app) in snap.apps.iter().enumerate() {
                        let app_id = app.app_id;
                        let selected = self.selected_app_id == Some(app_id);
                        let icon_el: AnyElement = match self.icon_cache.get(app_id) {
                            Some(handle) => img(handle).size(px(16.0)).into_any_element(),
                            None => svg()
                                .path(Icon::AppWindow.path())
                                .size(px(15.0))
                                .text_color(if selected {
                                    gpui::white()
                                } else {
                                    p.text_secondary
                                })
                                .into_any_element(),
                        };
                        list = list.child(self.render_sidebar_row(
                            p,
                            ("sb-app", idx + 1),
                            selected,
                            Some(icon_el),
                            app.display_name.clone(),
                            app.bytes_in,
                            app.bytes_out,
                            cx.listener(move |this, _, _, cx| {
                                this.selected_app_id = Some(app_id);
                                this.selected_protocol = None;
                                this.selected_publisher = None;
                                this.refresh_graph(cx);
                                cx.notify();
                            }),
                        ));
                    }
                }
                SubFilter::Traffic => {
                    for (idx, proto) in snap.protocols.iter().enumerate() {
                        let proto_kind = proto.protocol;
                        let selected = self.selected_protocol == Some(proto_kind);
                        list = list.child(self.render_sidebar_row(
                            p,
                            ("sb-proto", idx + 1),
                            selected,
                            None,
                            proto.short_label.clone(),
                            proto.bytes_in,
                            proto.bytes_out,
                            cx.listener(move |this, _, _, cx| {
                                this.selected_protocol = Some(proto_kind);
                                this.selected_app_id = None;
                                this.selected_publisher = None;
                                this.refresh_graph(cx);
                                cx.notify();
                            }),
                        ));
                    }
                }
                SubFilter::Publishers => {
                    for (idx, pub_row) in snap.publishers.iter().enumerate() {
                        let name = pub_row.publisher.clone();
                        let selected = self.selected_publisher.as_deref() == Some(name.as_str());
                        list = list.child(self.render_sidebar_row(
                            p,
                            ("sb-pub", idx + 1),
                            selected,
                            None,
                            name.clone(),
                            pub_row.bytes_in,
                            pub_row.bytes_out,
                            cx.listener(move |this, _, _, cx| {
                                this.selected_publisher = Some(name.clone());
                                this.selected_app_id = None;
                                this.selected_protocol = None;
                                this.refresh_graph(cx);
                                cx.notify();
                            }),
                        ));
                    }
                }
            }
        }

        div()
            .w(px(262.0))
            .h_full()
            .bg(p.bg_panel)
            .border_r_1()
            .border_color(p.border_subtle)
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(30.0))
                    .w_full()
                    .bg(p.bg_subbar)
                    .border_b_1()
                    .border_color(p.border_subtle)
                    .px(px(12.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .child(col_title),
                    )
                    .child(
                        div()
                            .w(px(58.0))
                            .flex()
                            .justify_end()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.wave_in)
                            .child("↓"),
                    )
                    .child(
                        div()
                            .w(px(58.0))
                            .flex()
                            .justify_end()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.wave_out)
                            .child("↑"),
                    ),
            )
            .child(list)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_sidebar_row(
        &self,
        p: Palette,
        id: (&'static str, usize),
        selected: bool,
        icon: Option<AnyElement>,
        label: String,
        bytes_in: u64,
        bytes_out: u64,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let fg = if selected {
            gpui::white()
        } else {
            p.text_primary
        };
        let num_fg = if selected {
            hsla(0.0, 0.0, 1.0, 0.90)
        } else {
            p.text_secondary
        };

        let mut left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0));
        if let Some(ico) = icon {
            left = left.child(
                div()
                    .size(px(16.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico),
            );
        }
        left = left.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.0))
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(fg)
                .child(label),
        );

        div()
            .id(id)
            .h(px(30.0))
            .w_full()
            .px(px(8.0))
            .rounded(px(5.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .bg(if selected {
                p.bg_row_selected
            } else {
                gpui::transparent_black()
            })
            .when(!selected, |d| d.hover(move |s| s.bg(p.bg_hover)))
            .on_click(on_click)
            .child(left)
            .child(
                div()
                    .w(px(58.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.0))
                    .text_color(num_fg)
                    .child(format_bytes(bytes_in)),
            )
            .child(
                div()
                    .w(px(58.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(11.0))
                    .text_color(num_fg)
                    .child(format_bytes(bytes_out)),
            )
            .into_any_element()
    }

    fn render_summary_strip(&self, p: Palette) -> AnyElement {
        let bucket_secs = self.time_window.bucket_secs() as f64;
        let span = (self.base_end_ts - self.base_start_ts).max(1.0);
        let v_start = self.base_start_ts + f64::from(self.start_frac) * span - bucket_secs;
        let v_end = self.base_start_ts + f64::from(self.end_frac) * span + bucket_secs;

        let (sum_in, sum_out) = self
            .graph_samples
            .iter()
            .filter(|s| {
                if let Some((a, b)) = self.selection_ts {
                    let lo = a.min(b);
                    let hi = a.max(b);
                    s.ts >= lo - bucket_secs && s.ts <= hi + bucket_secs
                } else {
                    s.ts >= v_start && s.ts <= v_end
                }
            })
            .fold((0.0_f64, 0.0_f64), |(acc_i, acc_o), s| {
                (
                    acc_i + s.bytes_in * bucket_secs,
                    acc_o + s.bytes_out * bucket_secs,
                )
            });

        let filter_label = if let Some(app_id) = self.selected_app_id {
            self.graph_snapshot
                .as_ref()
                .and_then(|s| s.apps.iter().find(|a| a.app_id == app_id))
                .map(|a| a.display_name.clone())
                .unwrap_or_else(|| format!("App #{app_id}"))
        } else if let Some(proto) = self.selected_protocol {
            format!("{proto:?}")
        } else if let Some(pub_name) = &self.selected_publisher {
            pub_name.clone()
        } else {
            let count = self
                .graph_snapshot
                .as_ref()
                .map(|s| s.apps.len())
                .unwrap_or(0);
            format!("All apps ({count})")
        };

        let top_host = self.graph_snapshot.as_ref().and_then(|s| s.hosts.first());
        let host_label = match (
            top_host,
            self.graph_snapshot
                .as_ref()
                .map(|s| s.hosts.len())
                .unwrap_or(0),
        ) {
            (Some(h), n) if n > 1 => format!("{} +{} more", h.label, n - 1),
            (Some(h), _) => h.label.clone(),
            (None, _) => "Waiting for traffic...".to_string(),
        };

        let mut left = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .size(px(18.0))
                            .rounded_full()
                            .bg(p.wave_in)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgba(0x18181bff))
                            .child("↓"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(format_bytes(sum_in.round() as u64)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .size(px(18.0))
                            .rounded_full()
                            .bg(p.wave_out)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui::white())
                            .child("↑"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child(format_bytes(sum_out.round() as u64)),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(p.text_secondary)
                    .child(filter_label),
            );

        if let Some(h) = top_host {
            left = left.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(country_flag(h.country_code.as_deref(), h.is_lan, p))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(p.text_muted)
                            .child(host_label),
                    ),
            );
        } else {
            left = left.child(
                div()
                    .text_size(px(12.0))
                    .text_color(p.text_muted)
                    .child(host_label),
            );
        }

        div()
            .h(px(34.0))
            .w_full()
            .bg(p.bg_subbar)
            .border_t_1()
            .border_color(p.border_subtle)
            .px(px(12.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(left)
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(p.text_muted)
                    .child("Drag on graph to inspect slice"),
            )
            .into_any_element()
    }

    /// Shared `All Networks v` trigger button used on both Graph and Usage subbars.
    pub(crate) fn render_network_trigger(&self, p: Palette, cx: &mut Context<Self>) -> AnyElement {
        let net_open = self.open_popover == Some(OpenPopover::Network);
        let net_filtered = self.selected_network.is_some();
        let net_label = self
            .selected_network
            .as_deref()
            .unwrap_or("All Networks")
            .to_string();

        let matched: Vec<&NetworkRecord> = self
            .selected_network
            .as_deref()
            .map(|sel| {
                self.networks
                    .iter()
                    .filter(|n| n.effective_name == sel)
                    .collect()
            })
            .unwrap_or_default();
        let net_ico = if matched.len() > 1 {
            Icon::Layers
        } else if let Some(first) = matched.first() {
            adapter_icon(first.adapter_kind)
        } else {
            Icon::Globe
        };
        let is_live = matched.iter().any(|n| n.is_current);

        div()
            .id("network-picker-btn")
            .h(px(28.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .bg(if net_open { p.bg_hover } else { p.bg_panel })
            .border_1()
            .border_color(if net_open || net_filtered {
                p.border_strong
            } else {
                p.border_subtle
            })
            .flex()
            .flex_row()
            .items_center()
            .gap(px(7.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_hover))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.open_popover == Some(OpenPopover::Network) {
                    this.open_popover = None;
                    this.network_managing = false;
                } else {
                    this.network_managing = false;
                    this.open_popover = Some(OpenPopover::Network);
                }
                cx.notify();
            }))
            .child(
                svg()
                    .path(net_ico.path())
                    .size(px(13.5))
                    .text_color(if net_filtered {
                        p.accent_blue
                    } else {
                        p.text_secondary
                    }),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_primary)
                    .child(net_label),
            )
            .when(is_live, |d| {
                d.child(div().size(px(6.0)).rounded_full().bg(p.success))
            })
            .child(
                svg()
                    .path(Icon::ChevronDown.path())
                    .size(px(12.0))
                    .text_color(p.text_muted),
            )
            .into_any_element()
    }

    fn open_network_manager(&mut self, cx: &mut Context<Self>) {
        let theme = self.theme;
        self.network_group_inputs.clear();
        for net in &self.networks {
            let net_id = net.id;
            let initial = net.group_name.clone().unwrap_or_default();
            let inp = cx.new(|cx| {
                SimpleInput::new("Group name (e.g. Home Network)", initial, false, theme, cx)
            });
            cx.subscribe(&inp, move |this, entity, _: &InputSubmit, cx| {
                let val = entity.read(cx).value().to_string();
                this.save_network_group(net_id, Some(val), cx);
            })
            .detach();
            self.network_group_inputs.insert(net_id, inp);
        }
        self.network_managing = true;
        cx.notify();
    }

    fn save_network_group(
        &mut self,
        network_id: i64,
        group_name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let normalized = group_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let old_net = self.networks.iter().find(|n| n.id == network_id).cloned();
        if let Some(inp) = self.network_group_inputs.get(&network_id) {
            let next_val = normalized.clone().unwrap_or_default();
            inp.update(cx, |i, cx| i.set_value(next_val, cx));
        }

        let backend = self.backend.clone();
        let req_group = normalized.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    backend.dispatch_blocking(IpcRequest::SetNetworkGroup {
                        network_id,
                        group_name: req_group,
                    })
                })
                .await;

            let _ = this.update(cx, |state, cx| match res {
                Ok(IpcResponse::Error { message }) => {
                    state.show_toast(format!("Rename failed: {message}"), true, cx);
                }
                Ok(_) => {
                    if let Some(old) = old_net {
                        if state.selected_network.as_deref() == Some(old.effective_name.as_str()) {
                            state.selected_network =
                                Some(normalized.clone().unwrap_or(old.display_name));
                        }
                    }
                    state.refresh_status_and_meta(cx);
                    state.refresh_active_tab_data(cx);
                    let msg = match normalized {
                        Some(g) => format!("Grouped network under \"{g}\""),
                        None => "Reset network to Windows name".to_string(),
                    };
                    state.show_toast(msg, false, cx);
                }
                Err(err) => {
                    state.show_toast(format!("Rename failed: {err}"), true, cx);
                }
            });
        })
        .detach();
    }

    /// Renders crisp GPU-shadowed floating popovers via `deferred(...)` + `occlude()`
    /// (zero clipping or black-box bugs on top of live canvases!).
    fn render_active_popover(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let which = self.open_popover?;
        let is_dark = self.theme.is_dark();

        let positioned: AnyElement = match which {
            OpenPopover::BrandMenu => div()
                .absolute()
                .top(px(52.0))
                .left(px(12.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.render_brand_menu_card(p, is_dark, cx))
                .into_any_element(),
            OpenPopover::Network => {
                let left_x = if self.active_tab == MainTab::Usage {
                    12.0
                } else {
                    240.0
                };
                div()
                    .absolute()
                    .top(px(106.0))
                    .left(px(left_x))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.render_network_menu_card(p, is_dark, cx))
                    .into_any_element()
            }
            OpenPopover::Scale => {
                let left_x = if self.sub_filter == SubFilter::All {
                    12.0
                } else {
                    274.0
                };
                div()
                    .absolute()
                    .top(px(144.0))
                    .left(px(left_x))
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.render_scale_menu_card(p, is_dark, cx))
                    .into_any_element()
            }
            OpenPopover::UsageCalendar => div()
                .absolute()
                .top(px(106.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(self.render_usage_calendar_card(p, is_dark, cx)),
                )
                .into_any_element(),
            OpenPopover::UsagePeriodMode => div()
                .absolute()
                .top(px(106.0))
                .right(px(12.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.render_usage_period_mode_card(p, is_dark, cx))
                .into_any_element(),
            OpenPopover::UsageScope => div()
                .absolute()
                .top(px(148.0))
                .left(px(14.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.render_usage_scope_card(p, is_dark, cx))
                .into_any_element(),
            OpenPopover::UsageDirection => div()
                .absolute()
                .top(px(148.0))
                .left(px(94.0))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.render_usage_direction_card(p, is_dark, cx))
                .into_any_element(),
            OpenPopover::FirewallProfiles => div()
                .absolute()
                .top(px(106.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(self.render_firewall_profiles_card(p, is_dark, cx)),
                )
                .into_any_element(),
        };

        let overlay = deferred(
            div()
                .id("popover-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.open_popover = None;
                        this.network_managing = false;
                        this.cal_custom_draft_start = None;
                        cx.notify();
                    }),
                )
                .child(positioned),
        )
        .with_priority(10)
        .into_any_element();

        Some(overlay)
    }

    fn render_brand_menu_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let version = self
            .status
            .as_ref()
            .map(|s| format!("v{}", s.version))
            .unwrap_or_else(|| "v0.1.0".to_string());
        let tray_on = self.handles.minimize_to_tray.load(Ordering::Relaxed);

        div()
            .w(px(244.0))
            .p(px(6.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(self.menu_row(
                p,
                "m-settings",
                Icon::Settings,
                "Settings...",
                "",
                p.text_primary,
                cx.listener(|this, _, window, cx| {
                    this.open_settings(SettingsSection::General, window, cx);
                }),
            ))
            .child(self.menu_row(
                p,
                "m-theme",
                if is_dark { Icon::Sun } else { Icon::Moon },
                "Switch Theme",
                if is_dark { "Light" } else { "Dark" },
                p.text_primary,
                cx.listener(|this, _, _, cx| {
                    let next = this.theme.toggle();
                    this.set_theme(next, cx);
                    this.open_popover = None;
                    cx.notify();
                }),
            ))
            .child(self.menu_row(
                p,
                "m-incognito",
                Icon::EyeOff,
                "Incognito Mode",
                if self.incognito { "ON" } else { "OFF" },
                p.text_primary,
                cx.listener(|this, _, _, cx| {
                    let next = !this.incognito;
                    this.incognito = next;
                    this.open_popover = None;
                    this.send_fire_and_forget(IpcRequest::SetIncognito { enabled: next }, cx);
                    cx.notify();
                }),
            ))
            .child(self.menu_row(
                p,
                "m-snooze",
                Icon::BellOff,
                "Snooze Alert Popups",
                if self.alerts_snoozed { "ON" } else { "OFF" },
                p.text_primary,
                cx.listener(|this, _, _, cx| {
                    let next = !this.alerts_snoozed;
                    this.alerts_snoozed = next;
                    this.open_popover = None;
                    this.send_fire_and_forget(IpcRequest::SetAlertsSnoozed { snoozed: next }, cx);
                    cx.notify();
                }),
            ))
            .child(self.menu_row(
                p,
                "m-tray",
                Icon::MinimizeTray,
                "Close to System Tray",
                if tray_on { "ON" } else { "OFF" },
                p.text_primary,
                cx.listener(|this, _, _, cx| {
                    let prev = this.handles.minimize_to_tray.load(Ordering::Relaxed);
                    this.handles
                        .minimize_to_tray
                        .store(!prev, Ordering::Relaxed);
                    this.persist_prefs();
                    this.open_popover = None;
                    cx.notify();
                }),
            ))
            .child(self.menu_row(
                p,
                "m-mini",
                Icon::MiniViewer,
                "Floating Mini Viewer",
                "",
                p.text_primary,
                cx.listener(|this, _, _, cx| {
                    this.open_popover = None;
                    let toggle = Arc::clone(&this.handles.on_toggle_mini);
                    cx.defer(move |cx| toggle(cx));
                    cx.notify();
                }),
            ))
            .child(div().my(px(4.0)).h(px(1.0)).w_full().bg(p.border_subtle))
            .child(self.menu_row(
                p,
                "m-clear",
                Icon::Trash,
                "Clear History...",
                "",
                p.text_primary,
                cx.listener(|this, _, _, cx| {
                    this.open_popover = None;
                    this.confirm_action = Some(ConfirmAction::ClearHistory);
                    cx.notify();
                }),
            ))
            .child(self.menu_row(
                p,
                "m-quit",
                Icon::LogOut,
                "Exit Netpane",
                &version,
                p.danger_text,
                cx.listener(|_, _, _, cx| cx.quit()),
            ))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn menu_row(
        &self,
        p: Palette,
        id: &'static str,
        ico: Icon,
        label: &'static str,
        right: &str,
        color: Hsla,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .h(px(30.0))
            .w_full()
            .px(px(10.0))
            .rounded(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .hover(move |s| s.bg(p.bg_hover))
            .on_click(on_click)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(svg().path(ico.path()).size(px(15.0)).text_color(color))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color)
                            .child(label),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(p.text_muted)
                    .child(right.to_string()),
            )
            .into_any_element()
    }

    fn render_network_menu_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.network_managing {
            return self.render_network_manager_card(p, is_dark, cx);
        }

        let mut grouped: Vec<(String, NetworkAdapterKind, u64, bool, usize)> = Vec::new();
        let mut total_all: u64 = 0;
        for net in &self.networks {
            total_all = total_all.saturating_add(net.total_bytes);
            if let Some(entry) = grouped.iter_mut().find(|g| g.0 == net.effective_name) {
                entry.2 = entry.2.saturating_add(net.total_bytes);
                if net.is_current {
                    entry.3 = true;
                }
                entry.4 += 1;
            } else {
                grouped.push((
                    net.effective_name.clone(),
                    net.adapter_kind,
                    net.total_bytes,
                    net.is_current,
                    1,
                ));
            }
        }
        grouped.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.2.cmp(&a.2)));

        let mut header = div()
            .px(px(8.0))
            .py(px(4.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("Filter by Network"),
            );

        if !self.networks.is_empty() {
            header = header.child(
                div()
                    .id("net-open-manager")
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.bg_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_network_manager(cx);
                    }))
                    .child(
                        svg()
                            .path(Icon::SlidersHorizontal.path())
                            .size(px(11.0))
                            .text_color(p.accent_blue),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.accent_blue)
                            .child("Group / Rename"),
                    ),
            );
        }

        let mut card = div()
            .w(px(292.0))
            .p(px(6.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(header);

        let all_sel = self.selected_network.is_none();
        card = card.child(self.network_menu_row(
            p,
            ("net-opt", 0),
            all_sel,
            Icon::Globe,
            "All Networks".to_string(),
            false,
            total_all,
            cx.listener(|this, _, _, cx| {
                this.selected_network = None;
                this.open_popover = None;
                this.refresh_active_tab_data(cx);
                cx.notify();
            }),
        ));

        for (idx, (name, kind, bytes, is_current, members)) in grouped.into_iter().enumerate() {
            let selected = self.selected_network.as_deref() == Some(name.as_str());
            let ico = if members > 1 {
                Icon::Layers
            } else {
                adapter_icon(kind)
            };
            let chosen = name.clone();
            card = card.child(self.network_menu_row(
                p,
                ("net-opt", idx + 1),
                selected,
                ico,
                name,
                is_current,
                bytes,
                cx.listener(move |this, _, _, cx| {
                    this.selected_network = Some(chosen.clone());
                    this.open_popover = None;
                    this.refresh_active_tab_data(cx);
                    cx.notify();
                }),
            ));
        }

        card.into_any_element()
    }

    fn render_network_manager_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list = div()
            .id("net-mgr-list")
            .max_h(px(260.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(8.0));

        for net in &self.networks {
            let net_id = net.id;
            let has_group = net.group_name.is_some();
            let input_entity = self.network_group_inputs.get(&net_id).cloned();

            let mut row_inputs = div().flex().flex_row().items_center().gap(px(4.0));
            if let Some(inp) = input_entity.clone() {
                row_inputs = row_inputs.child(div().flex_1().min_w_0().child(inp));
            }
            row_inputs = row_inputs.child(
                div()
                    .id(("net-save", net_id as usize))
                    .size(px(30.0))
                    .flex_shrink_0()
                    .rounded(px(6.0))
                    .bg(p.accent_blue)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let val = this
                            .network_group_inputs
                            .get(&net_id)
                            .map(|e| e.read(cx).value().to_string());
                        this.save_network_group(net_id, val, cx);
                    }))
                    .child(
                        svg()
                            .path(Icon::Check.path())
                            .size(px(13.0))
                            .text_color(gpui::white()),
                    ),
            );
            if has_group {
                row_inputs = row_inputs.child(
                    div()
                        .id(("net-reset", net_id as usize))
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.save_network_group(net_id, None, cx);
                        }))
                        .child(
                            svg()
                                .path(Icon::RotateCcw.path())
                                .size(px(12.5))
                                .text_color(p.text_secondary),
                        ),
                );
            }

            list = list.child(
                div()
                    .p(px(8.0))
                    .rounded(px(7.0))
                    .bg(p.bg_panel)
                    .border_1()
                    .border_color(p.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                svg()
                                    .path(adapter_icon(net.adapter_kind).path())
                                    .size(px(12.5))
                                    .text_color(p.text_secondary),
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
                                    .child(net.display_name.clone()),
                            )
                            .child(
                                div()
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(4.0))
                                    .bg(p.bg_hover)
                                    .text_size(px(10.0))
                                    .text_color(p.text_secondary)
                                    .child(adapter_label(net.adapter_kind)),
                            )
                            .when(net.is_current, |d| {
                                d.child(div().size(px(6.0)).rounded_full().bg(p.success))
                            }),
                    )
                    .child(row_inputs),
            );
        }

        div()
            .w(px(332.0))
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
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_primary)
                            .child("Group & Rename Networks"),
                    )
                    .child(
                        div()
                            .id("net-mgr-done")
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.network_managing = false;
                                cx.notify();
                            }))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.accent_blue)
                            .child("Done"),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(p.text_muted)
                    .child(
                        "Give your Wi-Fi and Ethernet cable the same group name (e.g. Home Network) to combine their usage.",
                    ),
            )
            .child(list)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn network_menu_row(
        &self,
        p: Palette,
        id: (&'static str, usize),
        selected: bool,
        ico: Icon,
        name: String,
        is_current: bool,
        bytes: u64,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .h(px(30.0))
            .w_full()
            .px(px(8.0))
            .rounded(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .cursor_pointer()
            .bg(if selected {
                hsla(0.0, 0.0, 1.0, 0.05)
            } else {
                gpui::transparent_black()
            })
            .hover(move |s| s.bg(p.bg_hover))
            .on_click(on_click)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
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
                        svg()
                            .path(ico.path())
                            .size(px(13.5))
                            .text_color(if selected {
                                p.accent_blue
                            } else {
                                p.text_secondary
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(12.0))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(p.text_primary)
                            .child(name),
                    )
                    .when(is_current, |d| {
                        d.child(div().size(px(6.0)).rounded_full().bg(p.success))
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(11.0))
                    .text_color(p.text_muted)
                    .child(format_bytes(bytes)),
            )
            .into_any_element()
    }

    pub(crate) fn clear_history_confirmed(&mut self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { backend.dispatch_blocking(IpcRequest::ClearHistory) })
                .await;
            let _ = this.update(cx, |state, cx| match res {
                Ok(IpcResponse::Error { message }) => {
                    state.show_toast(format!("Clear history failed: {message}"), true, cx);
                }
                Ok(_) => {
                    state.graph_samples.clear();
                    state.refresh_status_and_meta(cx);
                    state.refresh_active_tab_data(cx);
                    state.show_toast("Cleared all network traffic history".to_string(), false, cx);
                }
                Err(err) => {
                    state.show_toast(format!("Clear history failed: {err}"), true, cx);
                }
            });
        })
        .detach();
    }

    fn render_confirm_dialog(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let action = self.confirm_action?;
        let (title, desc, confirm_label) = match action {
            ConfirmAction::ClearHistory => (
                "Clear all network history?",
                "This permanently deletes recorded traffic graphs, usage totals, and per-network history from your local database. Firewall rules and saved settings will remain untouched.",
                "Clear History",
            ),
            ConfirmAction::ClearAlerts => (
                "Clear all security alerts?",
                "This permanently removes every recorded alert and log entry from your local database.",
                "Clear Alerts",
            ),
        };

        let card = div()
            .w(px(420.0))
            .p(px(18.0))
            .rounded(px(12.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap(px(14.0))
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
                            .gap(px(10.0))
                            .child(
                                div()
                                    .size(px(30.0))
                                    .rounded(px(8.0))
                                    .bg(rgba(0xef444426))
                                    .border_1()
                                    .border_color(rgba(0xef444466))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        svg()
                                            .path(Icon::AlertTriangle.path())
                                            .size(px(15.0))
                                            .text_color(p.danger_text),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .id("confirm-x")
                            .size(px(26.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |s| s.bg(p.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_action = None;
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
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(p.text_secondary)
                    .child(desc),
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
                            .id("confirm-cancel")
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
                                this.confirm_action = None;
                                cx.notify();
                            }))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_primary)
                            .child("Cancel"),
                    )
                    .child(
                        div()
                            .id("confirm-proceed")
                            .h(px(30.0))
                            .px(px(16.0))
                            .rounded(px(6.0))
                            .bg(p.badge_red)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.confirm_action = None;
                                match action {
                                    ConfirmAction::ClearHistory => {
                                        this.clear_history_confirmed(cx);
                                    }
                                    ConfirmAction::ClearAlerts => {
                                        this.clear_all_alerts_confirmed(cx);
                                    }
                                }
                                cx.notify();
                            }))
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .child(confirm_label),
                    ),
            );

        Some(
            deferred(
                div()
                    .id("confirm-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000084))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.confirm_action = None;
                            cx.notify();
                        }),
                    )
                    .child(card),
            )
            .with_priority(28)
            .into_any_element(),
        )
    }

    fn render_scale_menu_card(
        &self,
        p: Palette,
        is_dark: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w(px(164.0))
            .p(px(5.0))
            .rounded(px(10.0))
            .bg(p.bg_header)
            .border_1()
            .border_color(p.border_strong)
            .shadow(elev_menu(is_dark))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(ScalePreset::ALL.into_iter().map(|preset| {
                let selected = preset == self.scale_preset;
                div()
                    .id(("scale-opt", preset as usize))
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
                        this.scale_preset = preset;
                        this.open_popover = None;
                        if let Some(fixed) = preset.bytes() {
                            this.smooth_peak = fixed;
                        }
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
                            .child(preset.label()),
                    )
            }))
            .into_any_element()
    }
}

fn adapter_icon(kind: NetworkAdapterKind) -> Icon {
    match kind {
        NetworkAdapterKind::Wifi => Icon::Wifi,
        NetworkAdapterKind::Ethernet => Icon::Cable,
        NetworkAdapterKind::Cellular => Icon::Smartphone,
        NetworkAdapterKind::Other => Icon::Network,
    }
}

fn adapter_label(kind: NetworkAdapterKind) -> &'static str {
    match kind {
        NetworkAdapterKind::Wifi => "Wi-Fi",
        NetworkAdapterKind::Ethernet => "Ethernet",
        NetworkAdapterKind::Cellular => "Mobile",
        NetworkAdapterKind::Other => "Network",
    }
}

impl Render for NetpaneRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.theme.palette();
        let now = unix_now_secs();

        // Smooth Y-axis peak interpolation + focus-aware 60 FPS continuous wave loop
        if !self.paused
            && (self.active_tab == MainTab::Graph || self.active_tab == MainTab::Firewall)
        {
            let desired = self.target_visible_peak();
            if self.scale_preset != ScalePreset::Auto {
                self.smooth_peak = desired;
            } else {
                self.smooth_peak += (desired - self.smooth_peak) * 0.14;
            }
            let desired_ov = self.target_overview_peak();
            self.overview_peak += (desired_ov - self.overview_peak) * 0.14;

            if window.is_window_active() {
                // Full vblank-synced 60 FPS when focused
                window.request_animation_frame();
            } else if !self.unfocused_tick_pending {
                // Calm 10 FPS when behind Task Manager / unfocused (keeps GPU & CPU near 0%)
                self.unfocused_tick_pending = true;
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    let _ = this.update(cx, |state, cx| {
                        state.unfocused_tick_pending = false;
                        cx.notify();
                    });
                })
                .detach();
            }
        }

        let body: AnyElement = match self.active_tab {
            MainTab::Graph => self.render_graph_tab(p, now, cx),
            MainTab::Usage => self.render_usage_tab(p, cx),
            MainTab::Firewall => self.render_firewall_tab(p, now, cx),
            MainTab::Things => self.render_things_tab(p, cx),
            MainTab::Alerts => self.render_alerts_tab(p, cx),
        };

        let mut root = div()
            .id("netpane-root")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg_app)
            .text_color(p.text_primary)
            .ui_font()
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_move(cx.listener(Self::handle_root_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_root_mouse_up))
            .child(self.render_header(window, cx))
            .child(body);

        if let Some(popover) = self.render_active_popover(p, cx) {
            root = root.child(popover);
        }

        if let Some(quota_modal) = self.render_quota_modal(p, self.theme.is_dark(), cx) {
            root = root.child(quota_modal);
        }

        if let Some(settings_modal) = self.render_settings_modal(p, self.theme.is_dark(), cx) {
            root = root.child(settings_modal);
        }

        if let Some(ask_stack) = self.render_ask_prompts(p, self.theme.is_dark(), cx) {
            root = root.child(ask_stack);
        }

        if let Some(alert_toasts) = self.render_alert_toasts(p, self.theme.is_dark(), cx) {
            root = root.child(alert_toasts);
        }

        if let Some(confirm_modal) = self.render_confirm_dialog(p, self.theme.is_dark(), cx) {
            root = root.child(confirm_modal);
        }

        if let Some((_, ref msg, is_err)) = self.toast {
            let toast_col = if is_err { p.danger_text } else { p.success };
            root = root.child(
                deferred(
                    div()
                        .absolute()
                        .bottom(px(16.0))
                        .right(px(16.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(p.bg_header)
                        .border_1()
                        .border_color(if is_err { p.badge_red } else { p.border_strong })
                        .shadow(elev_menu(self.theme.is_dark()))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().size(px(7.0)).rounded_full().bg(toast_col))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.text_primary)
                                .child(msg.clone()),
                        ),
                )
                .with_priority(30),
            );
        }

        root
    }
}
