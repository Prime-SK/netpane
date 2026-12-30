//! Tauri v2 desktop backend for Netpane.
//!
//! Connects automatically to an already-running `netpane-daemon` over Windows Named Pipe,
//! or launches an embedded local `NetpaneEngine` in-process so launching Netpane works
//! immediately out of the box with zero extra setup.

use std::sync::Arc;

use netpane_core_model::{
    AlertEvent, CaptureMode, DaemonStatus, ExportFormat, FirewallMode, GraphSnapshot, IpcRequest,
    IpcResponse, NetworkScope, ProtocolKind, TimeRange, TrafficDirection, UsageSummary,
};
use netpane_daemon::{default_db_path, ipc::try_pipe_request, NetpaneEngine};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, State,
};
use tokio::sync::RwLock;
use tracing_subscriber::EnvFilter;

#[derive(Default)]
struct DesktopState {
    embedded: RwLock<Option<Arc<NetpaneEngine>>>,
}

impl DesktopState {
    async fn dispatch(&self, req: IpcRequest) -> Result<IpcResponse, String> {
        if let Some(resp) = try_pipe_request(&req).await {
            // If an embedded fallback was running earlier, stop it cleanly so only the
            // elevated daemon writes to SQLite.
            if self.embedded.read().await.is_some() {
                let mut guard = self.embedded.write().await;
                if let Some(old) = guard.take() {
                    old.stop().await;
                }
            }
            return Ok(resp);
        }

        // Lazy-ensure embedded engine if no external daemon is listening
        {
            let guard = self.embedded.read().await;
            if let Some(engine) = guard.as_ref() {
                return Ok(engine.handle_request(req, false));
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
            firewall_mode: FirewallMode::ClickToBlock,
            incognito_enabled: false,
            connected_via_pipe: false,
            db_path: default_db_path().display().to_string(),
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
) -> Result<GraphSnapshot, String> {
    let req = IpcRequest::QueryGraph {
        range: TimeRange { start_ts, end_ts },
        app_id,
        protocol,
        publisher,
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
) -> Result<UsageSummary, String> {
    let req = IpcRequest::QueryUsage {
        range: TimeRange { start_ts, end_ts },
        scope,
        direction,
    };
    match state.dispatch(req).await? {
        IpcResponse::Usage(summary) => Ok(summary),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for QueryUsage".to_string()),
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
async fn set_incognito(state: State<'_, DesktopState>, enabled: bool) -> Result<(), String> {
    match state.dispatch(IpcRequest::SetIncognito { enabled }).await? {
        IpcResponse::Ack => Ok(()),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for SetIncognito".to_string()),
    }
}

#[tauri::command]
async fn export_usage(
    state: State<'_, DesktopState>,
    start_ts: i64,
    end_ts: i64,
    format: ExportFormat,
) -> Result<String, String> {
    match state
        .dispatch(IpcRequest::ExportUsage {
            range: TimeRange { start_ts, end_ts },
            format,
        })
        .await?
    {
        IpcResponse::ExportedData { content, .. } => Ok(content),
        IpcResponse::Error { message } => Err(message),
        _ => Err("Unexpected response for ExportUsage".to_string()),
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

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("netpane=info,warn")),
        )
        .try_init();

    let builder = tauri::Builder::default()
        .manage(DesktopState::default())
        .setup(|app| {
            let show_item = MenuItem::with_id(app, "show", "Open Netpane", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Netpane", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray = TrayIconBuilder::with_id("netpane-tray")
                .menu(&menu)
                .tooltip("Netpane — Visual Network Monitor")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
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

            // Warm up embedded engine immediately if external daemon is not running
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
            list_alerts,
            mark_alerts_read,
            set_incognito,
            export_usage,
            clear_history
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        tracing::error!(error = %err, "Failed to launch Netpane desktop app");
    }
}
