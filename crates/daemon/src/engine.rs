use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use chrono::Utc;
use directories::ProjectDirs;
use netpane_core_model::{
    AppUsageRow, CaptureMode, DaemonEvent, DaemonStatus, ExportFormat, FirewallMode, IpcRequest,
    IpcResponse, ProtocolKind, TrafficSample, TrafficTick,
};
use netpane_detector::FirstAccessDetector;
use netpane_geoip::OfflineGeoResolver;
use netpane_platform_traits::{RawTrafficEvent, TrafficCollector};
use netpane_platform_windows::{DnsCache, WindowsEtwCollector, WindowsProcessInspector};
use netpane_storage::Storage;
use tokio::sync::{broadcast, mpsc};

/// Resolves the default persistent SQLite database path under `%LOCALAPPDATA%\Netpane`.
#[must_use]
pub fn default_db_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("org", "Netpane", "Netpane") {
        return dirs.data_local_dir().join("netpane.db");
    }
    PathBuf::from("netpane.db")
}

#[derive(Debug)]
pub struct NetpaneEngine {
    db_path: PathBuf,
    storage: Arc<Mutex<Storage>>,
    collector: Arc<WindowsEtwCollector>,
    inspector: Arc<WindowsProcessInspector>,
    dns: Arc<DnsCache>,
    geo: Arc<OfflineGeoResolver>,
    detector: Arc<Mutex<FirstAccessDetector>>,
    incognito: Arc<AtomicBool>,
    firewall_mode: Arc<Mutex<FirewallMode>>,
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
    /// Opens persistent SQLite storage, starts the Windows collector (auto-selecting
    /// Elevated ETW or Standard IP Helper fallback), and spawns the 1-second aggregator loop.
    pub async fn start(db_path: PathBuf) -> Result<Arc<Self>> {
        let storage = Storage::open(&db_path)?;
        let dns = Arc::new(DnsCache::new());
        let collector = Arc::new(WindowsEtwCollector::new(dns.clone()));
        let inspector = Arc::new(WindowsProcessInspector::new());
        let geo = Arc::new(OfflineGeoResolver);
        let detector = Arc::new(Mutex::new(FirstAccessDetector::default()));
        let incognito = Arc::new(AtomicBool::new(false));
        let firewall_mode = Arc::new(Mutex::new(FirewallMode::ClickToBlock));
        let (events_tx, _) = broadcast::channel(128);

        let engine = Arc::new(Self {
            db_path,
            storage: Arc::new(Mutex::new(storage)),
            collector,
            inspector,
            dns,
            geo,
            detector,
            incognito,
            firewall_mode,
            started_at: Instant::now(),
            events_tx,
        });

        let (raw_tx, raw_rx) = mpsc::channel::<RawTrafficEvent>(8_192);
        let mode = engine.collector.start_auto(raw_tx).await?;
        tracing::info!(?mode, db = %engine.db_path.display(), "NetpaneEngine started");

        engine.spawn_aggregator(raw_rx);
        Ok(engine)
    }

    #[must_use]
    pub fn subscribe_events(&self) -> broadcast::Receiver<DaemonEvent> {
        self.events_tx.subscribe()
    }

    pub async fn stop(&self) {
        let _ = self.collector.stop().await;
    }

    #[must_use]
    pub fn status(&self, connected_via_pipe: bool) -> DaemonStatus {
        let mode = self.collector.capture_mode();
        let fw = self
            .firewall_mode
            .lock()
            .map(|m| *m)
            .unwrap_or(FirewallMode::ClickToBlock);
        DaemonStatus {
            version: env!("CARGO_PKG_VERSION").to_string(),
            uptime_secs: self.started_at.elapsed().as_secs(),
            collector_active: mode != CaptureMode::Idle,
            capture_mode: mode,
            firewall_mode: fw,
            incognito_enabled: self.incognito.load(Ordering::Relaxed),
            connected_via_pipe,
            db_path: self.db_path.display().to_string(),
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
            } => {
                let guard = match self.storage.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: format!("Storage lock poisoned: {e}"),
                        }
                    }
                };
                match guard.query_graph_snapshot(&range, app_id, protocol, publisher.as_deref()) {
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
            } => {
                let guard = match self.storage.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: format!("Storage lock poisoned: {e}"),
                        }
                    }
                };
                match guard.query_usage(&range, scope, direction) {
                    Ok(usage) => IpcResponse::Usage(usage),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::ExportUsage { range, format } => {
                let guard = match self.storage.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: format!("Storage lock poisoned: {e}"),
                        }
                    }
                };
                let exported = match format {
                    ExportFormat::Csv => guard.export_usage_csv(&range),
                    ExportFormat::Json => guard.export_usage_json(&range),
                };
                match exported {
                    Ok(content) => IpcResponse::ExportedData { format, content },
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::ClearHistory => {
                let mut guard = match self.storage.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: format!("Storage lock poisoned: {e}"),
                        }
                    }
                };
                match guard.clear_history() {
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
            IpcRequest::ListAlerts { limit, unread_only } => {
                let guard = match self.storage.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: format!("Storage lock poisoned: {e}"),
                        }
                    }
                };
                match guard.list_alerts(limit, unread_only) {
                    Ok(alerts) => IpcResponse::Alerts(alerts),
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::MarkAlertsRead { ids } => {
                let mut guard = match self.storage.lock() {
                    Ok(g) => g,
                    Err(e) => {
                        return IpcResponse::Error {
                            message: format!("Storage lock poisoned: {e}"),
                        }
                    }
                };
                match guard.mark_alerts_read(&ids) {
                    Ok(()) => IpcResponse::Ack,
                    Err(e) => IpcResponse::Error {
                        message: e.to_string(),
                    },
                }
            }
            IpcRequest::SetFirewallMode { mode } => {
                if let Ok(mut guard) = self.firewall_mode.lock() {
                    *guard = mode;
                }
                IpcResponse::Ack
            }
            IpcRequest::ListFirewallState => {
                let mode = self
                    .firewall_mode
                    .lock()
                    .map(|m| *m)
                    .unwrap_or(FirewallMode::ClickToBlock);
                IpcResponse::FirewallState {
                    mode,
                    profiles: Vec::new(),
                    rules: Vec::new(),
                }
            }
            IpcRequest::SetAppFirewallRule { .. } => IpcResponse::Error {
                message: "WFP firewall enforcement lands in Phase 2".to_string(),
            },
            IpcRequest::ListLanDevices => IpcResponse::LanDevices(Vec::new()),
        }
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
        let is_incognito = self.incognito.load(Ordering::Relaxed);

        if let Ok(mut store) = self.storage.lock() {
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
                let country = parsed_ip.and_then(|ip| self.geo.lookup(ip).country_code);

                let Ok((app_id, is_new_app)) = store.upsert_app(
                    &meta.exe_path,
                    &meta.display_name,
                    meta.publisher.as_deref(),
                    meta.sha256.as_deref(),
                    meta.icon_png.as_deref(),
                ) else {
                    continue;
                };

                if is_new_app && !is_incognito {
                    if let Ok(mut det) = self.detector.lock() {
                        if let Some(mut alert) =
                            det.observe_app(app_id, &meta.exe_path, &meta.display_name)
                        {
                            if let Ok(alert_id) = store.insert_alert(&alert) {
                                alert.id = alert_id;
                                new_alerts.push(alert);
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

                let app_row = app_totals.entry(app_id).or_insert_with(|| AppUsageRow {
                    app_id,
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
                    app_id,
                    host_id,
                    protocol: key.protocol,
                    is_lan: key.is_lan,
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
    }
}
