//! Windows-specific networking, DNS cache, process metadata, and WFP firewall implementation.
//!
//! All `unsafe` Win32/ETW/WFP calls live strictly inside this crate and include
//! `// SAFETY:` documentation comments.

#![cfg_attr(windows, allow(unsafe_code))]

pub mod dns;
pub mod etw;
pub mod hardware;
pub mod icon;
pub mod iphelper;
pub mod lan;
pub mod network;
pub mod pipe;
pub mod process;
pub mod security;
pub mod service;
pub mod virustotal;
pub mod wfp;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use netpane_core_model::{CaptureMode, FirewallAction, FirewallMode};
use netpane_platform_traits::{
    FirewallEngine, PlatformError, RawTrafficEvent, Result, TrafficCollector,
};
use tokio::sync::mpsc;

pub use dns::DnsCache;
pub use hardware::{HardwareSnapshot, WindowsHardwareMonitor};
pub use lan::{scan_local_network, LanScanResult};
pub use network::{detect_active_network, DetectedNetwork};
pub use process::{is_process_elevated, WindowsProcessInspector};
pub use security::snapshot_system_integrity;
pub use service::{run_windows_service, SERVICE_DISPLAY_NAME, SERVICE_NAME};
pub use virustotal::lookup_virustotal_hash;
pub use wfp::{is_protected_from_blocking, NativeWfpController};

/// Dual-mode Windows collector:
/// - Automatically starts native Windows ETW (`Microsoft-Windows-Kernel-Network` + DNS Client)
///   when running with Administrator privileges (`CaptureMode::ElevatedEtw`).
/// - Gracefully falls back to unprivileged IP Helper (`GetExtendedTcpTable` + `GetIfTable2`)
///   when launched as a standard desktop user (`CaptureMode::StandardFallback`).
#[derive(Debug)]
pub struct WindowsEtwCollector {
    dns: Arc<DnsCache>,
    running: Arc<AtomicBool>,
    active_mode: std::sync::RwLock<CaptureMode>,
}

impl WindowsEtwCollector {
    #[must_use]
    pub fn new(dns: Arc<DnsCache>) -> Self {
        Self {
            dns,
            running: Arc::new(AtomicBool::new(false)),
            active_mode: std::sync::RwLock::new(CaptureMode::Idle),
        }
    }

    #[must_use]
    pub fn capture_mode(&self) -> CaptureMode {
        self.active_mode
            .read()
            .map(|m| *m)
            .unwrap_or(CaptureMode::Idle)
    }

    /// Starts live capture and returns whichever `CaptureMode` succeeded.
    pub async fn start_auto(&self, tx: mpsc::Sender<RawTrafficEvent>) -> Result<CaptureMode> {
        self.running.store(true, Ordering::SeqCst);

        // Seed existing Windows DNS cache immediately and refresh periodically in background
        let dns_bg = self.dns.clone();
        let running_bg = self.running.clone();
        tokio::spawn(async move {
            let dns_first = dns_bg.clone();
            let _ =
                tokio::task::spawn_blocking(move || dns_first.refresh_from_windows_cache()).await;
            let mut interval = tokio::time::interval(Duration::from_secs(20));
            while running_bg.load(Ordering::Relaxed) {
                interval.tick().await;
                let dns_tick = dns_bg.clone();
                let _ = tokio::task::spawn_blocking(move || dns_tick.refresh_from_windows_cache())
                    .await;
            }
        });

        #[cfg(windows)]
        {
            match etw::session::spawn_etw_session(
                tx.clone(),
                self.dns.clone(),
                self.running.clone(),
            ) {
                Ok(()) => {
                    tracing::info!("Started Windows ETW live capture (ElevatedEtw mode)");
                    if let Ok(mut mode) = self.active_mode.write() {
                        *mode = CaptureMode::ElevatedEtw;
                    }
                    return Ok(CaptureMode::ElevatedEtw);
                }
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "Elevated ETW unavailable; falling back to Standard IP Helper capture"
                    );
                }
            }
        }

        iphelper::spawn_iphelper_fallback(tx, self.running.clone());
        if let Ok(mut mode) = self.active_mode.write() {
            *mode = CaptureMode::StandardFallback;
        }
        Ok(CaptureMode::StandardFallback)
    }
}

#[async_trait]
impl TrafficCollector for WindowsEtwCollector {
    async fn start(&self, tx: mpsc::Sender<RawTrafficEvent>) -> Result<()> {
        let _ = self.start_auto(tx).await?;
        Ok(())
    }

    async fn stop(&self) -> Result<()> {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut mode) = self.active_mode.write() {
            *mode = CaptureMode::Idle;
        }
        Ok(())
    }
}

/// Native user-mode Windows Filtering Platform (WFP) firewall controller (Phase 2).
#[derive(Debug, Default)]
pub struct WindowsWfpFirewall;

#[async_trait]
impl FirewallEngine for WindowsWfpFirewall {
    async fn set_mode(&self, mode: FirewallMode) -> Result<()> {
        tracing::info!(?mode, "WindowsWfpFirewall::set_mode queued for Phase 2");
        Err(PlatformError::Unsupported(
            "WFP firewall enforcement lands in Phase 2".to_string(),
        ))
    }

    async fn set_app_rule(&self, exe_path: &str, action: FirewallAction) -> Result<()> {
        tracing::info!(
            exe_path,
            ?action,
            "WindowsWfpFirewall::set_app_rule queued for Phase 2"
        );
        Err(PlatformError::Unsupported(
            "WFP app rules land in Phase 2".to_string(),
        ))
    }

    async fn clear_rules(&self) -> Result<()> {
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod windows_live_tests {
    use super::*;

    #[test]
    fn inspects_current_windows_process_and_reads_nic_tables() {
        let inspector = WindowsProcessInspector::new();
        let meta = inspector.resolve_pid_cached(std::process::id());
        assert!(
            meta.exe_path.to_ascii_lowercase().ends_with(".exe"),
            "expected real Windows .exe path, got: {}",
            meta.exe_path
        );
        assert!(meta.sha256.as_ref().is_some_and(|h| h.len() == 64));

        // Verify Win32 IP Helper APIs execute safely without panicking
        let _counters = iphelper::read_interface_counters();
        let _conns = iphelper::read_active_connections();
    }
}
