use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::backend::decode_png_rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenMain,
    ToggleMiniViewer,
    ToggleLockdown,
    ToggleIncognito,
    Quit,
}

/// Holds the live Windows System Tray icon handle so Netpane stays accessible
/// with zero open windows (minimal background RAM, 0% GPU).
pub struct NetpaneTray {
    _tray: TrayIcon,
    id_open: MenuId,
    id_mini: MenuId,
    id_lockdown: MenuId,
    id_incognito: MenuId,
    id_quit: MenuId,
}

impl std::fmt::Debug for NetpaneTray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetpaneTray").finish_non_exhaustive()
    }
}

impl NetpaneTray {
    pub fn build() -> Option<Self> {
        let menu = Menu::new();
        let open_item = MenuItem::new("Open Netpane", true, None);
        let mini_item = MenuItem::new("Show / Hide Mini Viewer", true, None);
        let lockdown_item = MenuItem::new("Toggle Lockdown Mode", true, None);
        let incognito_item = MenuItem::new("Toggle Incognito Mode", true, None);
        let quit_item = MenuItem::new("Quit Netpane", true, None);

        let id_open = open_item.id().clone();
        let id_mini = mini_item.id().clone();
        let id_lockdown = lockdown_item.id().clone();
        let id_incognito = incognito_item.id().clone();
        let id_quit = quit_item.id().clone();

        let _ = menu.append(&open_item);
        let _ = menu.append(&mini_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&lockdown_item);
        let _ = menu.append(&incognito_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);

        static ICON_PNG: &[u8] = include_bytes!("../../desktop/src-tauri/icons/32x32.png");
        let icon = decode_png_rgba(ICON_PNG)
            .and_then(|(w, h, rgba)| tray_icon::Icon::from_rgba(rgba, w, h).ok())?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Netpane — Visual Network Monitor & Firewall")
            .with_icon(icon)
            .build()
            .ok()?;

        Some(Self {
            _tray: tray,
            id_open,
            id_mini,
            id_lockdown,
            id_incognito,
            id_quit,
        })
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                actions.push(TrayAction::OpenMain);
            }
        }

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_open {
                actions.push(TrayAction::OpenMain);
            } else if ev.id == self.id_mini {
                actions.push(TrayAction::ToggleMiniViewer);
            } else if ev.id == self.id_lockdown {
                actions.push(TrayAction::ToggleLockdown);
            } else if ev.id == self.id_incognito {
                actions.push(TrayAction::ToggleIncognito);
            } else if ev.id == self.id_quit {
                actions.push(TrayAction::Quit);
            }
        }

        actions
    }
}
