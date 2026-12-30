//! Tauri v2 desktop backend for Netpane.
//!
//! Connects automatically to an already-running elevated `netpane-daemon` over Windows Named Pipe,
//! or launches an embedded local `NetpaneEngine` in-process so Netpane works out of the box.
//! Manages the main window, the floating always-on-top Mini Graph window, and the System Tray.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use netpane_core_model::{
    AlertEvent, AskDecision, CaptureMode, DaemonStatus, ExportFormat, FirewallAction, FirewallMode,
    FirewallSnapshot, GraphSnapshot, IpcRequest, IpcResponse, LanDevice, NetworkRecord,
    NetworkScope, PendingConnection, ProtocolKind, QuotaStatus, TimeRange, TrafficDirection,
    UsageQuota, UsageSummary, VirusTotalReport,
};
use netpane_daemon::{default_db_path, ipc::try_pipe_request, NetpaneEngine};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tokio::sync::RwLock;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Default)]
struct DesktopState {
    embedded: RwLock<Option<Arc<NetpaneEngine>>>,
    minimize_to_tray: AtomicBool,
}

impl DesktopState {
    async fn dispatch(&self, req: IpcRequest) -> Result<IpcResponse, String> {
        if let Some(resp) = try_pipe_request(&req).await {
            if self.embedded.read().await.is_some() {
                let mut guard = self.embedded.write().await;
                if let Some(old) = guard.take() {
                    old.stop().await;
                }
            }
            return Ok(resp);
        }

        {
            let guard = self.embedded.read().await;
            if let Some(engine) = guard.as_ref().cloned() {
                drop(guard);
                return tokio::task::spawn_blocking(move || engine.handle_request(req, false))
                    .await
                    .map_err(|e| format!("Engine task failed: {e}"));
            }
        }

        let mut write_guard = self.embedded.write().await;
        if write_guard.is_none() {
            let db_path = default_db_path();
            match NetpaneEngine::start(db_path).await {
                Ok(engine) => {
                    *write_guard = Some(engine);
                }
                Err(err) => {
                    return Err(format!("Failed to start Netpane monitoring engine: {err}"));
                }
            }
        }

        if let Some(engine) = write_guard.as_ref() {
            Ok(engine.handle_request(req, false))
        } else {
            Err("Netpane monitoring engine unavailable".to_string())
        }
    }
}

fn open_or_toggle_mini_graph(app: &AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("mini-graph") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
            return Ok(false);
        }
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(true);
    }

    WebviewWindowBuilder::new(
        app,
        "mini-graph",
        WebviewUrl::App("index.html?view=mini".into()),
    )
    .title("Netpane Mini Viewer")
    .inner_size(292.0, 102.0)
    .min_inner_size(220.0, 82.0)
    .resizable(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .build()
    .map_err(|e| format!("Failed to create Mini Viewer window: {e}"))?;

    Ok(true)
}

#[tauri::command]
async fn get_daemon_status(state: State<'_, DesktopState>) -> Result<DaemonStatus, String> {
    match state.dispatch(IpcRequest::Ping).await? {
        IpcResponse::Pong(status) => Ok(status),
        IpcResponse::Error { message } => Err(message),
        _ => Ok(DaemonStatus {
            version: env!("CARGO_PKG_VERSION").to_string(),
            uptime_secs: 0,
            collector_active: false,
            capture_mode: CaptureMode::Idle,
            firewall_enabled: true,
            wfp_enforced: false,
            firewall_mode: FirewallMode::ClickToBlock,
            incognito_enabled: false,
            alerts_snoozed: false,
            threat_guard_enabled: true,
            connected_via_pipe: false,
            running_as_service: false,
            current_network_name: None,
            active_network: None,
            db_path: default_db_path().display().to_string(),
            db_size_bytes: 0,
            cpu_percent: 0,
            ram_percent: 0,
            ram_used_mb: 0,
            ram_total_mb: 0,
        }),
    }
}

#[tauri::command]
async fn query_graph(
    state: State<'_, DesktopState>,
    start_ts: i64,
    end_ts: i64,
    app_id: Option<i64>,
    protocol: Option<ProtocolKind>,
    publisher: Option<String>,
    network_filter: Option<String>,
) -> Result<GraphSnapshot, String> {
    let req = IpcRequest::QueryGraph {
        range: TimeRange { start_ts, end_ts },
        app_id,
        protocol,
        publisher,
        network_filter,
    };
    match state.dispatch(req).await? {
        IpcResponse::Graph(snapshot) => Ok(snapshot),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for QueryGraph".to_string()),
    }
}

#[tauri::command]
async fn query_usage(
    state: State<'_, DesktopState>,
    start_ts: i64,
    end_ts: i64,
    scope: NetworkScope,
    direction: TrafficDirection,
    network_filter: Option<String>,
) -> Result<UsageSummary, String> {
    let req = IpcRequest::QueryUsage {
        range: TimeRange { start_ts, end_ts },
        scope,
        direction,
        network_filter,
    };
    match state.dispatch(req).await? {
        IpcResponse::Usage(summary) => Ok(summary),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for QueryUsage".to_string()),
    }
}

#[tauri::command]
async fn list_networks(state: State<'_, DesktopState>) -> Result<Vec<NetworkRecord>, String> {
    match state.dispatch(IpcRequest::ListNetworks).await? {
        IpcResponse::Networks(nets) => Ok(nets),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ListNetworks".to_string()),
    }
}

#[tauri::command]
async fn set_network_group(
    state: State<'_, DesktopState>,
    network_id: i64,
    group_name: Option<String>,
) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::SetNetworkGroup {
            network_id,
            group_name,
        })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetNetworkGroup".to_string()),
    }
}

#[tauri::command]
async fn list_firewall_state(state: State<'_, DesktopState>) -> Result<FirewallSnapshot, String> {
    match state.dispatch(IpcRequest::ListFirewallState).await? {
        IpcResponse::FirewallState(snapshot) => Ok(snapshot),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ListFirewallState".to_string()),
    }
}

#[tauri::command]
async fn set_firewall_enabled(state: State<'_, DesktopState>, enabled: bool) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::SetFirewallEnabled { enabled })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetFirewallEnabled".to_string()),
    }
}

#[tauri::command]
async fn set_firewall_mode(
    state: State<'_, DesktopState>,
    mode: FirewallMode,
) -> Result<(), String> {
    match state.dispatch(IpcRequest::SetFirewallMode { mode }).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetFirewallMode".to_string()),
    }
}

#[tauri::command]
async fn switch_firewall_profile(
    state: State<'_, DesktopState>,
    profile_id: i64,
) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::SwitchFirewallProfile { profile_id })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SwitchFirewallProfile".to_string()),
    }
}

#[tauri::command]
async fn create_firewall_profile(
    state: State<'_, DesktopState>,
    name: String,
    mode: FirewallMode,
) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::CreateFirewallProfile { name, mode })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for CreateFirewallProfile".to_string()),
    }
}

#[tauri::command]
async fn set_app_firewall_rule(
    state: State<'_, DesktopState>,
    profile_id: i64,
    app_id: i64,
    action: FirewallAction,
) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::SetAppFirewallRule {
            profile_id,
            app_id,
            action,
        })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetAppFirewallRule".to_string()),
    }
}

#[tauri::command]
async fn list_pending_prompts(
    state: State<'_, DesktopState>,
) -> Result<Vec<PendingConnection>, String> {
    match state.dispatch(IpcRequest::ListPendingPrompts).await? {
        IpcResponse::PendingPrompts(list) => Ok(list),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ListPendingPrompts".to_string()),
    }
}

#[tauri::command]
async fn resolve_pending_prompt(
    state: State<'_, DesktopState>,
    prompt_id: Uuid,
    decision: AskDecision,
) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::ResolvePendingPrompt {
            prompt_id,
            decision,
        })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ResolvePendingPrompt".to_string()),
    }
}

#[tauri::command]
async fn list_alerts(
    state: State<'_, DesktopState>,
    limit: u32,
    unread_only: bool,
) -> Result<Vec<AlertEvent>, String> {
    match state
        .dispatch(IpcRequest::ListAlerts { limit, unread_only })
        .await?
    {
        IpcResponse::Alerts(alerts) => Ok(alerts),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ListAlerts".to_string()),
    }
}

#[tauri::command]
async fn mark_alerts_read(state: State<'_, DesktopState>, ids: Vec<i64>) -> Result<(), String> {
    match state.dispatch(IpcRequest::MarkAlertsRead { ids }).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for MarkAlertsRead".to_string()),
    }
}

#[tauri::command]
async fn clear_alerts(state: State<'_, DesktopState>) -> Result<(), String> {
    match state.dispatch(IpcRequest::ClearAlerts).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ClearAlerts".to_string()),
    }
}

#[tauri::command]
async fn set_alerts_snoozed(state: State<'_, DesktopState>, snoozed: bool) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::SetAlertsSnoozed { snoozed })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetAlertsSnoozed".to_string()),
    }
}

#[tauri::command]
async fn get_quota_status(state: State<'_, DesktopState>) -> Result<QuotaStatus, String> {
    match state.dispatch(IpcRequest::GetQuotaStatus).await? {
        IpcResponse::Quota(status) => Ok(status),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for GetQuotaStatus".to_string()),
    }
}

#[tauri::command]
async fn save_quota(state: State<'_, DesktopState>, quota: UsageQuota) -> Result<(), String> {
    match state.dispatch(IpcRequest::SaveQuota { quota }).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SaveQuota".to_string()),
    }
}

#[tauri::command]
async fn set_incognito(state: State<'_, DesktopState>, enabled: bool) -> Result<(), String> {
    match state.dispatch(IpcRequest::SetIncognito { enabled }).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetIncognito".to_string()),
    }
}

#[tauri::command]
async fn set_threat_guard_enabled(
    state: State<'_, DesktopState>,
    enabled: bool,
) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::SetThreatGuardEnabled { enabled })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetThreatGuardEnabled".to_string()),
    }
}

#[tauri::command]
async fn check_virustotal(
    state: State<'_, DesktopState>,
    app_id: i64,
    api_key: String,
) -> Result<VirusTotalReport, String> {
    match state
        .dispatch(IpcRequest::CheckVirusTotal { app_id, api_key })
        .await?
    {
        IpcResponse::VirusTotal(report) => Ok(report),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for CheckVirusTotal".to_string()),
    }
}

#[tauri::command]
async fn export_usage(
    state: State<'_, DesktopState>,
    start_ts: i64,
    end_ts: i64,
    format: ExportFormat,
    network_filter: Option<String>,
) -> Result<String, String> {
    match state
        .dispatch(IpcRequest::ExportUsage {
            range: TimeRange { start_ts, end_ts },
            format,
            network_filter,
        })
        .await?
    {
        IpcResponse::ExportedData { content, .. } => Ok(content),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ExportUsage".to_string()),
    }
}

#[tauri::command]
async fn list_lan_devices(state: State<'_, DesktopState>) -> Result<Vec<LanDevice>, String> {
    match state.dispatch(IpcRequest::ListLanDevices).await? {
        IpcResponse::LanDevices(devices) => Ok(devices),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ListLanDevices".to_string()),
    }
}

#[tauri::command]
async fn scan_lan_now(state: State<'_, DesktopState>) -> Result<Vec<LanDevice>, String> {
    match state.dispatch(IpcRequest::ScanLanNow).await? {
        IpcResponse::LanDevices(devices) => Ok(devices),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ScanLanNow".to_string()),
    }
}

#[tauri::command]
async fn update_lan_device(
    state: State<'_, DesktopState>,
    mac_addr: String,
    custom_name: Option<String>,
    device_kind: Option<String>,
) -> Result<(), String> {
    match state
        .dispatch(IpcRequest::UpdateLanDevice {
            mac_addr,
            custom_name,
            device_kind,
        })
        .await?
    {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for UpdateLanDevice".to_string()),
    }
}

#[tauri::command]
async fn clear_history(state: State<'_, DesktopState>) -> Result<(), String> {
    match state.dispatch(IpcRequest::ClearHistory).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ClearHistory".to_string()),
    }
}

#[tauri::command]
async fn vacuum_database(state: State<'_, DesktopState>) -> Result<(), String> {
    match state.dispatch(IpcRequest::VacuumDatabase).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for VacuumDatabase".to_string()),
    }
}

#[tauri::command]
async fn toggle_mini_graph(app: AppHandle) -> Result<bool, String> {
    open_or_toggle_mini_graph(&app)
}

#[tauri::command]
async fn hide_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
    Ok(())
}

#[tauri::command]
async fn set_minimize_to_tray(state: State<'_, DesktopState>, enabled: bool) -> Result<(), String> {
    state.minimize_to_tray.store(enabled, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
async fn quit_app(app: AppHandle) {
    app.exit(0);
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("netpane=info,warn")),
        )
        .try_init();

    let builder = tauri::Builder::default()
        .manage(DesktopState::default())
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let state = window.state::<DesktopState>();
                    if state.minimize_to_tray.load(Ordering::Relaxed) {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .setup(|app| {
            let show_item = MenuItem::with_id(app, "show", "Open Netpane", true, None::<&str>)?;
            let mini_item =
                MenuItem::with_id(app, "mini", "Show / Hide Mini Viewer", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let lockdown_item =
                MenuItem::with_id(app, "lockdown", "Toggle Lockdown Mode", true, None::<&str>)?;
            let incognito_item = MenuItem::with_id(
                app,
                "incognito",
                "Toggle Incognito Mode",
                true,
                None::<&str>,
            )?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Netpane", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &mini_item,
                    &sep1,
                    &lockdown_item,
                    &incognito_item,
                    &sep2,
                    &quit_item,
                ],
            )?;

            let mut tray = TrayIconBuilder::with_id("netpane-tray")
                .menu(&menu)
                .tooltip("Netpane — Visual Network Monitor & Firewall")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "mini" => {
                        let _ = open_or_toggle_mini_graph(app);
                    }
                    "lockdown" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<DesktopState>();
                            if let Ok(IpcResponse::Pong(status)) =
                                state.dispatch(IpcRequest::Ping).await
                            {
                                let next = if status.firewall_mode == FirewallMode::Lockdown {
                                    FirewallMode::ClickToBlock
                                } else {
                                    FirewallMode::Lockdown
                                };
                                let _ = state
                                    .dispatch(IpcRequest::SetFirewallMode { mode: next })
                                    .await;
                            }
                        });
                    }
                    "incognito" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<DesktopState>();
                            if let Ok(IpcResponse::Pong(status)) =
                                state.dispatch(IpcRequest::Ping).await
                            {
                                let _ = state
                                    .dispatch(IpcRequest::SetIncognito {
                                        enabled: !status.incognito_enabled,
                                    })
                                    .await;
                            }
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(window) = tray.app_handle().get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray = tray.icon(icon);
            }

            let _ = tray.build(app)?;

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<DesktopState>();
                let _ = state.dispatch(IpcRequest::Ping).await;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_daemon_status,
            query_graph,
            query_usage,
            list_networks,
            set_network_group,
            list_firewall_state,
            set_firewall_enabled,
            set_firewall_mode,
            switch_firewall_profile,
            create_firewall_profile,
            set_app_firewall_rule,
            list_pending_prompts,
            resolve_pending_prompt,
            list_alerts,
            mark_alerts_read,
            clear_alerts,
            set_alerts_snoozed,
            get_quota_status,
            save_quota,
            set_incognito,
            set_threat_guard_enabled,
            check_virustotal,
            export_usage,
            list_lan_devices,
            scan_lan_now,
            update_lan_device,
            clear_history,
            vacuum_database,
            toggle_mini_graph,
            hide_main_window,
            set_minimize_to_tray,
            quit_app
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        tracing::error!(error = %err, "Failed to launch Netpane desktop app");
    }
}
