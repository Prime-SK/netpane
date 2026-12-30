#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alerts_view;
mod app;
mod assets;
mod backend;
mod calendar;
mod firewall_view;
mod flags;
mod format;
mod graph_canvas;
mod helpers;
mod mini_window;
mod prefs;
mod settings_modal;
mod text_input;
mod theme;
mod things_view;
mod timeline_math;
mod tray;
mod usage_view;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    px, size, AnyWindowHandle, App, AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowKind, WindowOptions,
};
use gpui_platform::application;
use netpane_core_model::{FirewallMode, IpcRequest, IpcResponse};
use tracing_subscriber::EnvFilter;

use crate::app::{AppShellHandles, NetpaneRoot};
use crate::assets::NetpaneAssets;
use crate::backend::BackendClient;
use crate::mini_window::MiniViewer;
use crate::prefs::UiPrefs;
use crate::theme::AppTheme;
use crate::tray::{NetpaneTray, TrayAction};

#[derive(Default)]
struct WindowRegistry {
    main: Option<AnyWindowHandle>,
    mini: Option<AnyWindowHandle>,
}

fn open_main_window(
    cx: &mut App,
    backend: BackendClient,
    handles: AppShellHandles,
    registry: Arc<Mutex<WindowRegistry>>,
) {
    if let Ok(guard) = registry.lock() {
        if let Some(existing) = guard.main {
            if existing
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
        }
    }

    let bounds = Bounds::centered(None, size(px(1280.0), px(760.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Netpane".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(960.0), px(620.0))),
        focus: true,
        ..Default::default()
    };

    let close_flag = Arc::clone(&handles.minimize_to_tray);
    let reg_for_close = Arc::clone(&registry);

    if let Ok(handle) = cx.open_window(options, move |window, cx| {
        window.on_window_should_close(cx, move |_, cx| {
            if let Ok(mut guard) = reg_for_close.lock() {
                guard.main = None;
            }
            if !close_flag.load(Ordering::Relaxed) {
                cx.quit();
            }
            true
        });
        cx.new(|cx| NetpaneRoot::new(backend, handles, window, cx))
    }) {
        if let Ok(mut guard) = registry.lock() {
            guard.main = Some(handle.into());
        }
    }
}

fn toggle_mini_window(
    cx: &mut App,
    backend: BackendClient,
    is_dark: Arc<AtomicBool>,
    registry: Arc<Mutex<WindowRegistry>>,
) {
    if let Ok(mut guard) = registry.lock() {
        if let Some(existing) = guard.mini.take() {
            let _ = existing.update(cx, |_, window, _| window.remove_window());
            return;
        }
    }

    let bounds = Bounds::centered(None, size(px(292.0), px(102.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Netpane Mini Viewer".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(size(px(220.0), px(82.0))),
        kind: WindowKind::PopUp,
        focus: true,
        ..Default::default()
    };

    let theme = if is_dark.load(Ordering::Relaxed) {
        AppTheme::Dark
    } else {
        AppTheme::Light
    };
    let reg_for_close = Arc::clone(&registry);
    if let Ok(handle) = cx.open_window(options, move |window, cx| {
        window.on_window_should_close(cx, move |_, _| {
            if let Ok(mut guard) = reg_for_close.lock() {
                guard.mini = None;
            }
            true
        });
        cx.new(|cx| MiniViewer::new(backend, theme, cx))
    }) {
        if let Ok(mut guard) = registry.lock() {
            guard.mini = Some(handle.into());
        }
    }
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("netpane=info,warn")),
        )
        .try_init();

    let app = application()
        .with_assets(NetpaneAssets)
        .with_quit_mode(QuitMode::Explicit);

    app.run(|cx: &mut App| {
        let initial_prefs = UiPrefs::load();
        let backend = BackendClient::new();
        let tray = NetpaneTray::build();
        let registry = Arc::new(Mutex::new(WindowRegistry::default()));
        let minimize_to_tray = Arc::new(AtomicBool::new(initial_prefs.minimize_to_tray));
        let is_dark_theme = Arc::new(AtomicBool::new(initial_prefs.dark_theme));

        let mini_backend = backend.clone();
        let mini_dark = Arc::clone(&is_dark_theme);
        let mini_reg = Arc::clone(&registry);
        let on_toggle_mini: Arc<dyn Fn(&mut App) + Send + Sync> = Arc::new(move |cx: &mut App| {
            toggle_mini_window(
                cx,
                mini_backend.clone(),
                Arc::clone(&mini_dark),
                Arc::clone(&mini_reg),
            );
        });

        let handles = AppShellHandles {
            minimize_to_tray: Arc::clone(&minimize_to_tray),
            is_dark_theme: Arc::clone(&is_dark_theme),
            on_toggle_mini: Arc::clone(&on_toggle_mini),
        };

        open_main_window(cx, backend.clone(), handles.clone(), Arc::clone(&registry));
        cx.activate(true);

        // Background System Tray event bridge (keeps Netpane alive at ~10-15 MB when closed to tray!)
        if let Some(tray) = tray {
            let tray_backend = backend.clone();
            let tray_handles = handles.clone();
            let tray_dark = Arc::clone(&is_dark_theme);
            let tray_reg = Arc::clone(&registry);
            cx.spawn(async move |cx| {
                // Keep tray handle alive for the entire app lifetime
                let _tray_guard = tray;
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(160))
                        .await;
                    let actions = _tray_guard.poll_actions();
                    if actions.is_empty() {
                        continue;
                    }
                    cx.update(|cx| {
                        for action in actions {
                            match action {
                                TrayAction::OpenMain => {
                                    open_main_window(
                                        cx,
                                        tray_backend.clone(),
                                        tray_handles.clone(),
                                        Arc::clone(&tray_reg),
                                    );
                                    cx.activate(true);
                                }
                                TrayAction::ToggleMiniViewer => {
                                    toggle_mini_window(
                                        cx,
                                        tray_backend.clone(),
                                        Arc::clone(&tray_dark),
                                        Arc::clone(&tray_reg),
                                    );
                                }
                                TrayAction::ToggleLockdown => {
                                    let client = tray_backend.clone();
                                    cx.background_executor()
                                        .spawn(async move {
                                            if let Ok(IpcResponse::Pong(st)) =
                                                client.dispatch_blocking(IpcRequest::Ping)
                                            {
                                                let next =
                                                    if st.firewall_mode == FirewallMode::Lockdown {
                                                        FirewallMode::ClickToBlock
                                                    } else {
                                                        FirewallMode::Lockdown
                                                    };
                                                let _ = client.dispatch_blocking(
                                                    IpcRequest::SetFirewallMode { mode: next },
                                                );
                                            }
                                        })
                                        .detach();
                                }
                                TrayAction::ToggleIncognito => {
                                    let client = tray_backend.clone();
                                    cx.background_executor()
                                        .spawn(async move {
                                            if let Ok(IpcResponse::Pong(st)) =
                                                client.dispatch_blocking(IpcRequest::Ping)
                                            {
                                                let _ = client.dispatch_blocking(
                                                    IpcRequest::SetIncognito {
                                                        enabled: !st.incognito_enabled,
                                                    },
                                                );
                                            }
                                        })
                                        .detach();
                                }
                                TrayAction::Quit => cx.quit(),
                            }
                        }
                    });
                }
            })
            .detach();
        }
    });
}
