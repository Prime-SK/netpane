use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Utc;
use directories::ProjectDirs;
use netpane_core_model::{
    ActiveNetworkInfo, AlertEvent, AlertKind, AlertSeverity, AppUsageRow, AskDecision, CaptureMode,
    DaemonEvent, DaemonStatus, ExportFormat, FirewallAction, FirewallMode, FirewallSnapshot,
    IpcRequest, IpcResponse, PendingConnection, ProtocolKind, TrafficSample, TrafficTick,
    VirusTotalReport,
};
use netpane_detector::{
    BandwidthQuotaDetector, BinaryChangeDetector, FirstAccessDetector, LanScanObservation,
    LanSecurityDetector, SystemIntegrityDetector,
};
use netpane_geoip::{LocalThreatList, OfflineGeoResolver};
use netpane_platform_traits::{RawTrafficEvent, TrafficCollector};
use netpane_platform_windows::{
    detect_active_network, is_protected_from_blocking, lookup_virustotal_hash, scan_local_network,
    snapshot_system_integrity, DnsCache, NativeWfpController, WindowsEtwCollector,
    WindowsHardwareMonitor, WindowsProcessInspector,
};
use netpane_storage::Storage;
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;

/// Resolves the default persistent SQLite database path under `%LOCALAPPDATA%\Netpane`.
#[must_use]
pub fn default_db_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("org", "Netpane", "Netpane") {
        return dirs.data_local_dir().join("netpane.db");
    }
    PathBuf::from("netpane.db")
}

/// Resolves the shared system-wide database path (`%ProgramData%\Netpane\netpane.db`) used when
/// running as the `LOCAL SYSTEM` Windows Service.
#[must_use]
pub fn service_db_path() -> PathBuf {
    if let Ok(program_data) = std::env::var("ProgramData") {
        return PathBuf::from(program_data)
            .join("Netpane")
            .join("netpane.db");
    }
    default_db_path()
}

#[derive(Debug)]
pub struct NetpaneEngine {
    db_path: PathBuf,
    storage: Arc<Mutex<Storage>>,
    collector: Arc<WindowsEtwCollector>,
    wfp: Arc<NativeWfpController>,
    inspector: Arc<WindowsProcessInspector>,
    hardware: Arc<WindowsHardwareMonitor>,
    dns: Arc<DnsCache>,
    geo: Arc<OfflineGeoResolver>,
    threat_list: Arc<LocalThreatList>,
    threat_guard_enabled: Arc<AtomicBool>,
    alerted_threats: Arc<Mutex<HashSet<String>>>,
    first_access: Arc<Mutex<FirstAccessDetector>>,
    binary_change: Arc<Mutex<BinaryChangeDetector>>,
    integrity: Arc<Mutex<SystemIntegrityDetector>>,
    quota_det: Arc<Mutex<BandwidthQuotaDetector>>,
    lan_security: Arc<Mutex<LanSecurityDetector>>,
    incognito: Arc<AtomicBool>,
    alerts_snoozed: Arc<AtomicBool>,
    firewall_enabled: Arc<AtomicBool>,
    wfp_enforced: Arc<AtomicBool>,
    current_network_id: Arc<AtomicI64>,
    current_network_name: Arc<Mutex<Option<String>>>,
    active_network_info: Arc<Mutex<Option<ActiveNetworkInfo>>>,
    current_network_is_wifi: Arc<AtomicBool>,
    pending_prompts: Arc<Mutex<Vec<PendingConnection>>>,
    session_allowed_paths: Arc<Mutex<HashSet<String>>>,
    running_as_service: bool,
    running: Arc<AtomicBool>,
    started_at: Instant,
    events_tx: broadcast::Sender<DaemonEvent>,
}

#[derive(Hash, PartialEq, Eq)]
struct FlowKey {
    pid: u32,
    remote_ip: String,
    protocol: ProtocolKind,
    is_lan: bool,
}

impl NetpaneEngine {
    /// Opens persistent SQLite storage in interactive / embedded mode.
    pub async fn start(db_path: PathBuf) -> Result<Arc<Self>> {
        Self::start_with_mode(db_path, false).await
    }

    /// Opens persistent SQLite storage, reconciles WFP firewall rules, starts the Windows
    /// collector (auto-selecting Elevated ETW or Standard IP Helper fallback), and spawns
    /// the 1-second aggregator + 15-second system integrity watcher + LAN watcher loops.
    pub async fn start_with_mode(db_path: PathBuf, running_as_service: bool) -> Result<Arc<Self>> {
        let mut storage = Storage::open(&db_path)?;
        let data_dir = db_path.parent().map(PathBuf::from);
        let geo_csv = data_dir.as_ref().map(|d| d.join("geoip-country.csv"));
        let threat_txt = data_dir.as_ref().map(|d| d.join("threat-list.txt"));
        let geo = Arc::new(OfflineGeoResolver::load_optional(geo_csv.as_deref()));
        let threat_list = Arc::new(LocalThreatList::load_optional(threat_txt.as_deref()));

        let geo_ref = Arc::clone(&geo);
        let _ = storage.backfill_host_countries(|ip_str, host| {
            let ip = ip_str.parse::<IpAddr>().ok()?;
            geo_ref.lookup_with_host(ip, host).country_code
        });

        let dns = Arc::new(DnsCache::new());
        let collector = Arc::new(WindowsEtwCollector::new(dns.clone()));
        let wfp = Arc::new(NativeWfpController::new());
        let inspector = Arc::new(WindowsProcessInspector::new());
        let hardware = Arc::new(WindowsHardwareMonitor::new());
        let _ = hardware.sample(); // Prime baseline CPU counters
        let first_access = Arc::new(Mutex::new(FirstAccessDetector::default()));
        let binary_change = Arc::new(Mutex::new(BinaryChangeDetector::default()));
        let integrity = Arc::new(Mutex::new(SystemIntegrityDetector::default()));
        let quota_det = Arc::new(Mutex::new(BandwidthQuotaDetector::default()));
        let known_macs = storage.list_known_lan_macs().unwrap_or_default();
        let lan_security = Arc::new(Mutex::new(LanSecurityDetector::with_known_macs(known_macs)));
        let (events_tx, _) = broadcast::channel(128);

        let engine = Arc::new(Self {
            db_path,
            storage: Arc::new(Mutex::new(storage)),
            collector,
            wfp,
            inspector,
            hardware,
            dns,
            geo,
            threat_list,
            threat_guard_enabled: Arc::new(AtomicBool::new(true)),
            alerted_threats: Arc::new(Mutex::new(HashSet::new())),
            first_access,
            binary_change,
            integrity,
            quota_det,
            lan_security,
            incognito: Arc::new(AtomicBool::new(false)),
            alerts_snoozed: Arc::new(AtomicBool::new(false)),
            firewall_enabled: Arc::new(AtomicBool::new(true)),
            wfp_enforced: Arc::new(AtomicBool::new(false)),
            current_network_id: Arc::new(AtomicI64::new(0)),
            current_network_name: Arc::new(Mutex::new(None)),
            active_network_info: Arc::new(Mutex::new(None)),
            current_network_is_wifi: Arc::new(AtomicBool::new(false)),
            pending_prompts: Arc::new(Mutex::new(Vec::new())),
            session_allowed_paths: Arc::new(Mutex::new(HashSet::new())),
            running_as_service,
            running: Arc::new(AtomicBool::new(true)),
            started_at: Instant::now(),
            events_tx,
        });

        // Detect active Windows network right at startup so first samples are tagged cleanly
        engine.refresh_active_network().await;

        // Apply any persisted firewall rules via Windows Filtering Platform right at boot
        engine.reconcile_wfp();

        let (raw_tx, raw_rx) = mpsc::channel::<RawTrafficEvent>(8_192);
        let mode = engine.collector.start_auto(raw_tx).await?;
        tracing::info!(
            ?mode,
            wfp_enforced = engine.wfp_enforced.load(Ordering::Relaxed),
            db = %engine.db_path.display(),
            "NetpaneEngine started"
        );

        engine.spawn_aggregator(raw_rx);
        engine.spawn_security_watcher();
        engine.spawn_network_watcher();
        engine.spawn_lan_watcher();
        Ok(engine)
    }

    async fn refresh_active_network(&self) {
        let detected = tokio::task::spawn_blocking(detect_active_network)
            .await
            .ok()
            .flatten();
        if let Some(net) = detected {
            let is_wifi = matches!(
                net.adapter_kind,
                netpane_core_model::NetworkAdapterKind::Wifi
            );
            self.current_network_is_wifi
                .store(is_wifi, Ordering::Relaxed);
            if let Ok(mut info) = self.active_network_info.lock() {
                *info = Some(net.details.clone());
            }
            if let Ok(store) = self.storage.lock() {
                if let Ok((id, effective_name)) = store.upsert_network(
                    &net.network_key,
                    &net.display_name,
                    net.adapter_kind,
                    net.gateway_mac.as_deref(),
                ) {
                    self.current_network_id.store(id, Ordering::Relaxed);
                    if let Ok(mut name) = self.current_network_name.lock() {
                        *name = Some(effective_name);
                    }
                }
            }
        }
    }

    fn run_lan_scan_sync(&self, active_sweep: bool) -> Vec<netpane_core_model::LanDevice> {
        let result = scan_local_network(active_sweep);
        let net_name = self
            .current_network_name
            .lock()
            .ok()
            .and_then(|n| n.clone());
        let is_wifi = self.current_network_is_wifi.load(Ordering::Relaxed);

        let obs = LanScanObservation {
            network_key: None,
            network_name: net_name,
            is_wifi,
            gateway_ip: result.gateway_ip.clone(),
            gateway_mac: result.gateway_mac.clone(),
            devices: result.devices.clone(),
        };

        let mut raised = Vec::new();
        if !self.incognito.load(Ordering::Relaxed) {
            if let Ok(mut det) = self.lan_security.lock() {
                raised.extend(det.evaluate(&obs));
            }
        }

        if let Ok(mut store) = self.storage.lock() {
            if !result.devices.is_empty() {
                let _ = store.upsert_lan_scan(&result.devices);
            }
            for mut alert in raised {
                if let Ok(id) = store.insert_alert(&alert) {
                    alert.id = id;
                    let _ = self.events_tx.send(DaemonEvent::AlertRaised(alert));
                }
            }
            return store.list_lan_devices().unwrap_or(result.devices);
        }

        result.devices
    }

    fn spawn_lan_watcher(self: &Arc<Self>) {
        let engine = Arc::clone(self);
        tokio::spawn(async move {
            // Quick passive ARP read on startup, then periodic refresh every 45s
            let mut interval = tokio::time::interval(Duration::from_secs(45));
            let mut first = true;
            while engine.running.load(Ordering::Relaxed) {
                interval.tick().await;
                let eng = Arc::clone(&engine);
                let sweep = !first;
                first = false;
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = eng.run_lan_scan_sync(sweep);
                })
                .await;
            }
        });
    }

    fn spawn_network_watcher(self: &Arc<Self>) {
        let engine = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            while engine.running.load(Ordering::Relaxed) {
                interval.tick().await;
                engine.refresh_active_network().await;
            }
        });
    }

    #[must_use]
    pub fn subscribe_events(&self) -> broadcast::Receiver<DaemonEvent> {
        self.events_tx.subscribe()
    }

    pub async fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        let _ = self.collector.stop().await;
        let _ = self
            .wfp
            .sync_state(false, FirewallMode::ClickToBlock, &[], &[]);
    }

    fn active_firewall_mode(&self) -> FirewallMode {
        self.storage
            .lock()
            .ok()
            .and_then(|s| s.active_firewall_profile().ok())
            .map(|p| p.mode)
            .unwrap_or(FirewallMode::ClickToBlock)
    }

    /// Reconciles active SQLite firewall profile & allow/block rules against Windows WFP.
    fn reconcile_wfp(&self) {
        let enabled = self.firewall_enabled.load(Ordering::Relaxed);
        let (mode, blocked_paths, mut allowed_paths) = match self.storage.lock() {
            Ok(store) => match store.active_firewall_profile() {
                Ok(profile) => {
                    let blocked = store.list_blocked_exe_paths(profile.id).unwrap_or_default();
                    let allowed = store.list_allowed_exe_paths(profile.id).unwrap_or_default();
                    (profile.mode, blocked, allowed)
                }
                Err(_) => (FirewallMode::ClickToBlock, Vec::new(), Vec::new()),
            },
            Err(_) => (FirewallMode::ClickToBlock, Vec::new(), Vec::new()),
        };

        if let Ok(sess) = self.session_allowed_paths.lock() {
            for p in sess.iter() {
                allowed_paths.push(p.clone());
            }
        }

        match self
            .wfp
            .sync_state(enabled, mode, &blocked_paths, &allowed_paths)
        {
            Ok(enforced) => {
                self.wfp_enforced.store(enforced, Ordering::SeqCst);
            }
            Err(err) => {
                tracing::warn!(error = %err, "Failed to reconcile WFP firewall rules");
            }
        }
    }

    #[must_use]
    pub fn status(&self, connected_via_pipe: bool) -> DaemonStatus {
        let mode = self.collector.capture_mode();
        let hw = self.hardware.sample();
        let db_size_bytes = std::fs::metadata(&self.db_path)
            .map(|m| m.len())
            .unwrap_or(0);
        DaemonStatus {
            version: env!("CARGO_PKG_VERSION").to_string(),
            uptime_secs: self.started_at.elapsed().as_secs(),
            collector_active: mode != CaptureMode::Idle,
            capture_mode: mode,
            firewall_enabled: self.firewall_enabled.load(Ordering::Relaxed),
            wfp_enforced: self.wfp_enforced.load(Ordering::Relaxed),
            firewall_mode: self.active_firewall_mode(),
            incognito_enabled: self.incognito.load(Ordering::Relaxed),
            alerts_snoozed: self.alerts_snoozed.load(Ordering::Relaxed),
            threat_guard_enabled: self.threat_guard_enabled.load(Ordering::Relaxed),
            connected_via_pipe,
            running_as_service: self.running_as_service,
            current_network_name: self
                .current_network_name
                .lock()
                .ok()
                .and_then(|n| n.clone()),
            active_network: self.active_network_info.lock().ok().and_then(|i| i.clone()),
            db_path: self.db_path.display().to_string(),
            db_size_bytes,
            cpu_percent: hw.cpu_percent,
            ram_percent: hw.ram_percent,
            ram_used_mb: hw.ram_used_mb,
            ram_total_mb: hw.ram_total_mb,
        }
    }

    /// Processes a single IPC request synchronously against the engine state & SQLite store.
    #[must_use]
    pub fn handle_request(&self, req: IpcRequest, via_pipe: bool) -> IpcResponse {
        match req {
            IpcRequest::Ping => IpcResponse::Pong(self.status(via_pipe)),
            IpcRequest::QueryGraph {
                range,
                app_id,
                protocol,
                publisher,
                network_filter,
            } => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.query_graph_snapshot(
                    &range,
                    app_id,
                    protocol,
                    publisher.as_deref(),
                    network_filter.as_deref(),
                ) {
                    Ok(snapshot) => IpcResponse::Graph(snapshot),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::QueryUsage {
                range,
                scope,
                direction,
                network_filter,
            } => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.query_usage(&range, scope, direction, network_filter.as_deref()) {
                    Ok(usage) => IpcResponse::Usage(usage),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::ExportUsage {
                range,
                format,
                network_filter,
            } => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                let exported = match format {
                    ExportFormat::Csv => guard.export_usage_csv(&range, network_filter.as_deref()),
                    ExportFormat::Json => {
                        guard.export_usage_json(&range, network_filter.as_deref())
                    }
                };
                match exported {
                    Ok(content) => IpcResponse::ExportedData { format, content },
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::ListNetworks => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                let cur_id = self.current_network_id.load(Ordering::Relaxed);
                match guard.list_networks(cur_id) {
                    Ok(nets) => IpcResponse::Networks(nets),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::SetNetworkGroup {
                network_id,
                group_name,
            } => {
                let res = self
                    .storage
                    .lock()
                    .map_err(|e| e.to_string())
                    .and_then(|s| {
                        s.set_network_group(network_id, group_name.as_deref())
                            .map_err(|e| e.to_string())
                    });
                match res {
                    Ok(()) => IpcResponse::Ack,
                    Err(message) => IpcResponse::Error { message },
                }
            }
            IpcRequest::ClearHistory => {
                let Ok(mut guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.clear_history() {
                    Ok(()) => IpcResponse::Ack,
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::VacuumDatabase => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.vacuum() {
                    Ok(()) => IpcResponse::Ack,
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::SetIncognito { enabled } => {
                self.incognito.store(enabled, Ordering::SeqCst);
                tracing::info!(enabled, "Updated Incognito mode");
                IpcResponse::Ack
            }
            IpcRequest::SetThreatGuardEnabled { enabled } => {
                self.threat_guard_enabled.store(enabled, Ordering::SeqCst);
                IpcResponse::Ack
            }
            IpcRequest::CheckVirusTotal { app_id, api_key } => {
                let sha_opt = self
                    .storage
                    .lock()
                    .ok()
                    .and_then(|s| s.get_app_sha256(app_id).ok().flatten());
                match sha_opt {
                    Some(sha256) => {
                        let report = lookup_virustotal_hash(&sha256, &api_key);
                        IpcResponse::VirusTotal(report)
                    }
                    None => IpcResponse::VirusTotal(VirusTotalReport {
                        sha256: String::new(),
                        found: false,
                        malicious: 0,
                        suspicious: 0,
                        harmless: 0,
                        undetected: 0,
                        permalink: String::new(),
                        message: Some(
                            "Executable SHA-256 hash not recorded for this app".to_string(),
                        ),
                    }),
                }
            }
            IpcRequest::SetAlertsSnoozed { snoozed } => {
                self.alerts_snoozed.store(snoozed, Ordering::SeqCst);
                IpcResponse::Ack
            }
            IpcRequest::ListFirewallState => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                let now_ts = Utc::now().timestamp();
                let profiles = match guard.list_firewall_profiles() {
                    Ok(p) => p,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: e.to_string(),
                        }
                    }
                };
                let active = match guard.active_firewall_profile() {
                    Ok(a) => a,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: e.to_string(),
                        }
                    }
                };
                let apps = match guard.list_firewall_apps(active.id, now_ts) {
                    Ok(a) => a,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: e.to_string(),
                        }
                    }
                };
                IpcResponse::FirewallState(FirewallSnapshot {
                    enabled: self.firewall_enabled.load(Ordering::Relaxed),
                    wfp_enforced: self.wfp_enforced.load(Ordering::Relaxed),
                    active_profile_id: active.id,
                    mode: active.mode,
                    profiles,
                    apps,
                })
            }
            IpcRequest::SetFirewallEnabled { enabled } => {
                self.firewall_enabled.store(enabled, Ordering::SeqCst);
                self.reconcile_wfp();
                IpcResponse::Ack
            }
            IpcRequest::SetFirewallMode { mode } => {
                let res = self
                    .storage
                    .lock()
                    .map_err(|e| e.to_string())
                    .and_then(|s| {
                        let active = s.active_firewall_profile().map_err(|e| e.to_string())?;
                        if mode == FirewallMode::AskToConnect {
                            let _ = s.grandfather_existing_apps_as_allowed(active.id);
                        }
                        s.set_profile_mode(active.id, mode)
                            .map_err(|e| e.to_string())
                    });
                if mode != FirewallMode::AskToConnect {
                    if let Ok(mut queue) = self.pending_prompts.lock() {
                        queue.clear();
                    }
                }
                match res {
                    Ok(()) => {
                        self.reconcile_wfp();
                        IpcResponse::Ack
                    }
                    Err(message) => IpcResponse::Error { message },
                }
            }
            IpcRequest::SwitchFirewallProfile { profile_id } => {
                let res = self
                    .storage
                    .lock()
                    .map_err(|e| e.to_string())
                    .and_then(|mut s| {
                        s.set_active_profile(profile_id)
                            .map_err(|e| e.to_string())?;
                        if let Ok(active) = s.active_firewall_profile() {
                            if active.mode == FirewallMode::AskToConnect {
                                let _ = s.grandfather_existing_apps_as_allowed(active.id);
                            }
                        }
                        Ok(())
                    });
                match res {
                    Ok(()) => {
                        self.reconcile_wfp();
                        IpcResponse::Ack
                    }
                    Err(message) => IpcResponse::Error { message },
                }
            }
            IpcRequest::CreateFirewallProfile { name, mode } => {
                let res = self
                    .storage
                    .lock()
                    .map_err(|e| e.to_string())
                    .and_then(|mut s| {
                        let id = s
                            .create_firewall_profile(&name, mode)
                            .map_err(|e| e.to_string())?;
                        s.set_active_profile(id).map_err(|e| e.to_string())
                    });
                match res {
                    Ok(()) => {
                        self.reconcile_wfp();
                        IpcResponse::Ack
                    }
                    Err(message) => IpcResponse::Error { message },
                }
            }
            IpcRequest::SetAppFirewallRule {
                profile_id,
                app_id,
                action,
            } => {
                let res = self
                    .storage
                    .lock()
                    .map_err(|e| e.to_string())
                    .and_then(|s| {
                        let target_profile = if profile_id > 0 {
                            profile_id
                        } else {
                            s.active_firewall_profile().map_err(|e| e.to_string())?.id
                        };
                        s.set_app_firewall_rule(target_profile, app_id, action)
                            .map_err(|e| e.to_string())
                    });
                if let Ok(mut queue) = self.pending_prompts.lock() {
                    queue.retain(|p| p.app_id != app_id);
                }
                match res {
                    Ok(()) => {
                        self.reconcile_wfp();
                        IpcResponse::Ack
                    }
                    Err(message) => IpcResponse::Error { message },
                }
            }
            IpcRequest::ListPendingPrompts => {
                let list = self
                    .pending_prompts
                    .lock()
                    .map(|q| q.clone())
                    .unwrap_or_default();
                IpcResponse::PendingPrompts(list)
            }
            IpcRequest::ResolvePendingPrompt {
                prompt_id,
                decision,
            } => {
                let prompt = self.pending_prompts.lock().ok().and_then(|mut q| {
                    let pos = q.iter().position(|p| p.prompt_id == prompt_id)?;
                    Some(q.remove(pos))
                });
                let Some(prompt) = prompt else {
                    return IpcResponse::Ack;
                };
                match decision {
                    AskDecision::Allow | AskDecision::Block => {
                        let action = if decision == AskDecision::Allow {
                            FirewallAction::Allow
                        } else {
                            FirewallAction::Block
                        };
                        let res = self
                            .storage
                            .lock()
                            .map_err(|e| e.to_string())
                            .and_then(|s| {
                                let active =
                                    s.active_firewall_profile().map_err(|e| e.to_string())?;
                                s.set_app_firewall_rule(active.id, prompt.app_id, action)
                                    .map_err(|e| e.to_string())
                            });
                        if let Err(message) = res {
                            return IpcResponse::Error { message };
                        }
                    }
                    AskDecision::AllowOnce => {
                        if let Ok(mut sess) = self.session_allowed_paths.lock() {
                            sess.insert(prompt.exe_path);
                        }
                    }
                }
                self.reconcile_wfp();
                IpcResponse::Ack
            }
            IpcRequest::ListAlerts { limit, unread_only } => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.list_alerts(limit, unread_only) {
                    Ok(alerts) => IpcResponse::Alerts(alerts),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::MarkAlertsRead { ids } => {
                let Ok(mut guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.mark_alerts_read(&ids) {
                    Ok(()) => IpcResponse::Ack,
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::ClearAlerts => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.clear_alerts() {
                    Ok(()) => IpcResponse::Ack,
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::GetQuotaStatus => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.get_quota_status(Utc::now().timestamp()) {
                    Ok(status) => IpcResponse::Quota(status),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::SaveQuota { quota } => {
                let res = self
                    .storage
                    .lock()
                    .map_err(|e| e.to_string())
                    .and_then(|s| {
                        s.save_quota(&quota).map_err(|e| e.to_string())?;
                        Ok(())
                    });
                if let Ok(mut det) = self.quota_det.lock() {
                    det.reset();
                }
                match res {
                    Ok(()) => IpcResponse::Ack,
                    Err(message) => IpcResponse::Error { message },
                }
            }
            IpcRequest::ListLanDevices => {
                let Ok(guard) = self.storage.lock() else {
                    return IpcResponse::Error {
                        message: "Storage lock poisoned".to_string(),
                    };
                };
                match guard.list_lan_devices() {
                    Ok(devices) => IpcResponse::LanDevices(devices),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::ScanLanNow => {
                let devices = self.run_lan_scan_sync(true);
                IpcResponse::LanDevices(devices)
            }
            IpcRequest::UpdateLanDevice {
                mac_addr,
                custom_name,
                device_kind,
            } => {
                let res = self
                    .storage
                    .lock()
                    .map_err(|e| e.to_string())
                    .and_then(|s| {
                        s.update_lan_device_label(
                            &mac_addr,
                            custom_name.as_deref(),
                            device_kind.as_deref(),
                        )
                        .map_err(|e| e.to_string())
                    });
                match res {
                    Ok(()) => IpcResponse::Ack,
                    Err(message) => IpcResponse::Error { message },
                }
            }
        }
    }

    fn spawn_security_watcher(self: &Arc<Self>) {
        let engine = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(15));
            while engine.running.load(Ordering::Relaxed) {
                interval.tick().await;
                if engine.incognito.load(Ordering::Relaxed) {
                    continue;
                }

                let snap = tokio::task::spawn_blocking(snapshot_system_integrity)
                    .await
                    .ok();
                let mut raised = Vec::new();
                if let Some(s) = snap {
                    if let Ok(mut det) = engine.integrity.lock() {
                        raised.extend(det.evaluate(s));
                    }
                }

                let quota_status = engine
                    .storage
                    .lock()
                    .ok()
                    .and_then(|s| s.get_quota_status(Utc::now().timestamp()).ok());
                if let Some(qs) = quota_status {
                    if let Ok(mut qdet) = engine.quota_det.lock() {
                        if let Some(alert) = qdet.evaluate(&qs) {
                            raised.push(alert);
                        }
                    }
                }

                if !raised.is_empty() {
                    if let Ok(store) = engine.storage.lock() {
                        for mut alert in raised {
                            if let Ok(id) = store.insert_alert(&alert) {
                                alert.id = id;
                                let _ = engine.events_tx.send(DaemonEvent::AlertRaised(alert));
                            }
                        }
                    }
                }
            }
        });
    }

    fn spawn_aggregator(self: &Arc<Self>, mut raw_rx: mpsc::Receiver<RawTrafficEvent>) {
        let engine = Arc::clone(self);
        tokio::spawn(async move {
            let mut flows: HashMap<FlowKey, (u64, u64)> = HashMap::new();
            let mut flush_tick = tokio::time::interval(Duration::from_secs(1));
            let mut tick_count: u64 = 0;

            loop {
                tokio::select! {
                    maybe_evt = raw_rx.recv() => {
                        match maybe_evt {
                            Some(evt) => {
                                let key = FlowKey {
                                    pid: evt.pid,
                                    remote_ip: evt.remote_ip,
                                    protocol: evt.protocol,
                                    is_lan: evt.is_lan,
                                };
                                let entry = flows.entry(key).or_insert((0, 0));
                                entry.0 = entry.0.saturating_add(evt.bytes_in);
                                entry.1 = entry.1.saturating_add(evt.bytes_out);
                            }
                            None => break,
                        }
                    }
                    _ = flush_tick.tick() => {
                        tick_count = tick_count.saturating_add(1);
                        let now_ts = Utc::now().timestamp();
                        let drained = std::mem::take(&mut flows);
                        engine.flush_second(now_ts, drained, tick_count % 60 == 0);
                    }
                }
            }
        });
    }

    fn flush_second(
        &self,
        now_ts: i64,
        flows: HashMap<FlowKey, (u64, u64)>,
        run_maintenance: bool,
    ) {
        let mut total_in = 0u64;
        let mut total_out = 0u64;
        let mut lan_in = 0u64;
        let mut lan_out = 0u64;
        let mut samples = Vec::with_capacity(flows.len());
        let mut app_totals: HashMap<i64, AppUsageRow> = HashMap::new();
        let mut new_alerts = Vec::new();
        let mut new_prompts = Vec::new();
        let is_incognito = self.incognito.load(Ordering::Relaxed);
        let active_network_id = self.current_network_id.load(Ordering::Relaxed);
        let fw_enabled = self.firewall_enabled.load(Ordering::Relaxed);

        if let Ok(mut store) = self.storage.lock() {
            let active_profile = store.active_firewall_profile().ok();
            let ask_profile_id = if fw_enabled {
                active_profile
                    .filter(|p| p.mode == FirewallMode::AskToConnect)
                    .map(|p| p.id)
            } else {
                None
            };

            for (key, (b_in, b_out)) in flows {
                if b_in == 0 && b_out == 0 {
                    continue;
                }
                total_in = total_in.saturating_add(b_in);
                total_out = total_out.saturating_add(b_out);
                if key.is_lan {
                    lan_in = lan_in.saturating_add(b_in);
                    lan_out = lan_out.saturating_add(b_out);
                }

                let meta = self.inspector.resolve_pid_cached(key.pid);
                let parsed_ip = key.remote_ip.parse::<IpAddr>().ok();
                let hostname = parsed_ip.and_then(|ip| self.dns.lookup(ip));
                let country = parsed_ip.and_then(|ip| {
                    self.geo
                        .lookup_with_host(ip, hostname.as_deref())
                        .country_code
                });
                let target_label = hostname.as_deref().unwrap_or(&key.remote_ip);

                if !is_incognito && self.threat_guard_enabled.load(Ordering::Relaxed) {
                    if let Some(reason) = self.threat_list.check(parsed_ip, hostname.as_deref()) {
                        let dedup_key = format!("{}:{target_label}", meta.exe_path.to_lowercase());
                        if self
                            .alerted_threats
                            .lock()
                            .map(|mut s| s.insert(dedup_key))
                            .unwrap_or(false)
                        {
                            let mut alert = AlertEvent {
                                id: 0,
                                created_at: Utc::now(),
                                severity: AlertSeverity::Critical,
                                kind: AlertKind::SuspiciousHost,
                                title: format!(
                                    "{} contacted flagged host {target_label}",
                                    meta.display_name
                                ),
                                detail: format!("{reason} • App: {}", meta.exe_path),
                                app_id: None,
                                host_id: None,
                                is_read: false,
                            };
                            if let Ok(alert_id) = store.insert_alert(&alert) {
                                alert.id = alert_id;
                                new_alerts.push(alert);
                            }
                        }
                    }
                }

                let Ok(outcome) = store.upsert_app(
                    &meta.exe_path,
                    &meta.display_name,
                    meta.publisher.as_deref(),
                    meta.sha256.as_deref(),
                    meta.signature_status,
                    meta.icon_png.as_deref(),
                ) else {
                    continue;
                };

                if !is_incognito {
                    if outcome.is_new {
                        if let Ok(mut det) = self.first_access.lock() {
                            if let Some(mut alert) = det.observe_app(
                                outcome.app_id,
                                &meta.exe_path,
                                &meta.display_name,
                                Some(target_label),
                            ) {
                                if let Ok(alert_id) = store.insert_alert(&alert) {
                                    alert.id = alert_id;
                                    new_alerts.push(alert);
                                }
                            }
                        }
                    } else if let Ok(mut bdet) = self.binary_change.lock() {
                        if let Some(mut alert) = bdet.check_change(
                            outcome.app_id,
                            &meta.exe_path,
                            &meta.display_name,
                            outcome.previous_sha256.as_deref(),
                            meta.sha256.as_deref(),
                        ) {
                            if let Ok(alert_id) = store.insert_alert(&alert) {
                                alert.id = alert_id;
                                new_alerts.push(alert);
                            }
                        }
                    }
                }

                // Queue an Ask-to-Connect prompt when a new app without a rule appears
                if let Some(profile_id) = ask_profile_id {
                    if !is_protected_from_blocking(&meta.exe_path) {
                        let has_rule = store
                            .app_has_firewall_rule(profile_id, outcome.app_id)
                            .unwrap_or(true);
                        let is_session_allowed = self
                            .session_allowed_paths
                            .lock()
                            .map(|s| s.contains(&meta.exe_path))
                            .unwrap_or(false);
                        if !has_rule && !is_session_allowed {
                            if let Ok(mut queue) = self.pending_prompts.lock() {
                                if !queue.iter().any(|p| p.app_id == outcome.app_id)
                                    && queue.len() < 12
                                {
                                    let prompt = PendingConnection {
                                        prompt_id: Uuid::new_v4(),
                                        app_id: outcome.app_id,
                                        exe_path: meta.exe_path.clone(),
                                        display_name: meta.display_name.clone(),
                                        publisher: meta.publisher.clone(),
                                        signature_status: meta.signature_status,
                                        icon_data_url: None,
                                        remote_host: target_label.to_string(),
                                        remote_port: 0,
                                        created_at: Utc::now(),
                                    };
                                    queue.push(prompt.clone());
                                    new_prompts.push(prompt);
                                }
                            }
                        }
                    }
                }

                let Ok(host_id) = store.upsert_host(
                    &key.remote_ip,
                    hostname.as_deref(),
                    key.is_lan,
                    country.as_deref(),
                ) else {
                    continue;
                };

                let app_row = app_totals
                    .entry(outcome.app_id)
                    .or_insert_with(|| AppUsageRow {
                        app_id: outcome.app_id,
                        exe_path: meta.exe_path.clone(),
                        display_name: meta.display_name.clone(),
                        publisher: meta.publisher.clone(),
                        country_code: country.clone(),
                        icon_data_url: None,
                        bytes_in: 0,
                        bytes_out: 0,
                    });
                app_row.bytes_in = app_row.bytes_in.saturating_add(b_in);
                app_row.bytes_out = app_row.bytes_out.saturating_add(b_out);

                samples.push(TrafficSample {
                    bucket_ts: now_ts,
                    app_id: outcome.app_id,
                    host_id,
                    protocol: key.protocol,
                    is_lan: key.is_lan,
                    network_id: active_network_id,
                    bytes_in: b_in,
                    bytes_out: b_out,
                });
            }

            if !is_incognito && !samples.is_empty() {
                if let Err(err) = store.record_samples_batch(&samples) {
                    tracing::error!(error = %err, "Failed to persist 1s traffic batch");
                }
            }

            if run_maintenance {
                if let Err(err) = store.run_maintenance(now_ts) {
                    tracing::warn!(error = %err, "Storage maintenance failed");
                }
            }
        }

        let mut active_apps: Vec<AppUsageRow> = app_totals.into_values().collect();
        active_apps.sort_by_key(|a| std::cmp::Reverse(a.bytes_in + a.bytes_out));

        let _ = self.events_tx.send(DaemonEvent::LiveTick(TrafficTick {
            ts: now_ts,
            total_in,
            total_out,
            lan_in,
            lan_out,
            active_apps,
        }));

        for alert in new_alerts {
            let _ = self.events_tx.send(DaemonEvent::AlertRaised(alert));
        }
        for prompt in new_prompts {
            let _ = self.events_tx.send(DaemonEvent::AskToConnectPrompt(prompt));
        }
    }
}
