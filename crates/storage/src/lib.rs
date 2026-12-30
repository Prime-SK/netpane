//! Local SQLite WAL persistence, real-time multi-resolution rollups (`1s` / `1m` / `1h`),
//! per-network traffic tracking & grouping, firewall profiles/rules, bandwidth quotas,
//! alert logging, and unlimited CSV/JSON export.

mod firewall;
mod lan;
mod networks;
mod schema;

use std::path::Path;

use base64::Engine as _;
use chrono::{TimeZone, Utc};
use netpane_core_model::{
    AlertEvent, AlertKind, AlertSeverity, AppUsageRow, GraphSnapshot, HostUsageRow, NetworkScope,
    ProtocolKind, ProtocolUsageRow, PublisherUsageRow, SignatureStatus, TimeRange, TimeResolution,
    TrafficDirection, TrafficPoint, TrafficSample, UsageSummary,
};
use rusqlite::{params, Connection};
use thiserror::Error;

const RETENTION_1S_SECS: i64 = 24 * 60 * 60;
const RETENTION_1M_SECS: i64 = 30 * 24 * 60 * 60;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, StorageError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaintenanceReport {
    pub pruned_1s: usize,
    pub pruned_1m: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsertAppOutcome {
    pub app_id: i64,
    pub is_new: bool,
    pub previous_sha256: Option<String>,
}

#[derive(Debug)]
pub struct Storage {
    pub(crate) conn: Connection,
}

impl Storage {
    /// Opens or creates a persistent SQLite WAL database on disk and applies migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// Opens an isolated in-memory SQLite database (ideal for deterministic unit/replay tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA temp_store = MEMORY;
             PRAGMA busy_timeout = 5000;",
        )?;

        let existing_version: Option<i64> = conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM schema_meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .ok();

        match existing_version {
            None => {
                conn.execute_batch(schema::SCHEMA_BASE)?;
            }
            Some(v) if v < 2 => {
                let tx = conn.transaction()?;
                tx.execute_batch(schema::MIGRATE_V1_TO_V2)?;
                tx.commit()?;
            }
            Some(_) => {
                // Ensure default rows exist idempotently
                conn.execute_batch(
                    "INSERT OR IGNORE INTO networks (id, network_key, display_name, adapter_kind, first_seen_at, last_seen_at)
                     VALUES (0, 'unknown', 'Unclassified / Earlier', 'other', 0, 0);",
                )?;
            }
        }

        Ok(Self { conn })
    }

    /// Inserts or updates a tracked application and returns its ID, whether it was newly seen,
    /// and its previously stored SHA-256 digest (for detecting silent binary modifications).
    pub fn upsert_app(
        &self,
        exe_path: &str,
        display_name: &str,
        publisher: Option<&str>,
        sha256: Option<&str>,
        signature_status: SignatureStatus,
        icon_png: Option<&[u8]>,
    ) -> Result<UpsertAppOutcome> {
        let existing: Option<(i64, Option<String>)> = self
            .conn
            .query_row(
                "SELECT id, sha256 FROM apps WHERE exe_path = ?1",
                params![exe_path],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();

        let sig_str = serde_json::to_string(&signature_status)?;
        let sig_clean = sig_str.trim_matches('"');
        let now = Utc::now().timestamp();

        self.conn.execute(
            "INSERT INTO apps (exe_path, display_name, publisher, sha256, signature_status, icon_png, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
             ON CONFLICT(exe_path) DO UPDATE SET
               display_name = excluded.display_name,
               publisher = COALESCE(excluded.publisher, apps.publisher),
               sha256 = COALESCE(excluded.sha256, apps.sha256),
               signature_status = CASE WHEN excluded.signature_status = 'unknown' THEN apps.signature_status ELSE excluded.signature_status END,
               icon_png = COALESCE(excluded.icon_png, apps.icon_png),
               last_seen_at = excluded.last_seen_at",
            params![exe_path, display_name, publisher, sha256, sig_clean, icon_png, now],
        )?;

        match existing {
            Some((app_id, previous_sha256)) => Ok(UpsertAppOutcome {
                app_id,
                is_new: false,
                previous_sha256,
            }),
            None => {
                let app_id = self.conn.query_row(
                    "SELECT id FROM apps WHERE exe_path = ?1",
                    params![exe_path],
                    |row| row.get(0),
                )?;
                Ok(UpsertAppOutcome {
                    app_id,
                    is_new: true,
                    previous_sha256: None,
                })
            }
        }
    }

    /// Inserts or updates a tracked remote/local host and returns its primary key ID.
    pub fn upsert_host(
        &self,
        ip_addr: &str,
        hostname: Option<&str>,
        is_lan: bool,
        country_code: Option<&str>,
    ) -> Result<i64> {
        let now = Utc::now().timestamp();
        let norm_host = hostname.unwrap_or("");
        self.conn.execute(
            "INSERT INTO hosts (ip_addr, hostname, is_lan, country_code, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(ip_addr, hostname) DO UPDATE SET
               country_code = COALESCE(excluded.country_code, hosts.country_code),
               last_seen_at = excluded.last_seen_at",
            params![ip_addr, norm_host, i32::from(is_lan), country_code, now],
        )?;

        let id = self.conn.query_row(
            "SELECT id FROM hosts WHERE ip_addr = ?1 AND hostname = ?2",
            params![ip_addr, norm_host],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    /// Records a single traffic sample across `1s`, `1m`, and `1h` rollup tables.
    pub fn record_sample(&mut self, sample: &TrafficSample) -> Result<()> {
        self.record_samples_batch(std::slice::from_ref(sample))
    }

    /// Records a batch of 1-second traffic samples inside a single atomic transaction,
    /// maintaining exact real-time consistency across `traffic_1s`, `traffic_1m`, and `traffic_1h`.
    pub fn record_samples_batch(&mut self, samples: &[TrafficSample]) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }

        let tx = self.conn.transaction()?;
        {
            let mut stmt_1s = tx.prepare_cached(
                "INSERT INTO traffic_1s (bucket_ts, app_id, host_id, protocol, is_lan, network_id, bytes_in, bytes_out)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(bucket_ts, app_id, host_id, protocol, is_lan, network_id) DO UPDATE SET
                   bytes_in = traffic_1s.bytes_in + excluded.bytes_in,
                   bytes_out = traffic_1s.bytes_out + excluded.bytes_out",
            )?;
            let mut stmt_1m = tx.prepare_cached(
                "INSERT INTO traffic_1m (bucket_ts, app_id, host_id, protocol, is_lan, network_id, bytes_in, bytes_out)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(bucket_ts, app_id, host_id, protocol, is_lan, network_id) DO UPDATE SET
                   bytes_in = traffic_1m.bytes_in + excluded.bytes_in,
                   bytes_out = traffic_1m.bytes_out + excluded.bytes_out",
            )?;
            let mut stmt_1h = tx.prepare_cached(
                "INSERT INTO traffic_1h (bucket_ts, app_id, host_id, protocol, is_lan, network_id, bytes_in, bytes_out)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(bucket_ts, app_id, host_id, protocol, is_lan, network_id) DO UPDATE SET
                   bytes_in = traffic_1h.bytes_in + excluded.bytes_in,
                   bytes_out = traffic_1h.bytes_out + excluded.bytes_out",
            )?;

            for sample in samples {
                let proto = protocol_to_str(sample.protocol)?;
                let is_lan = i32::from(sample.is_lan);
                let b_in = sample.bytes_in as i64;
                let b_out = sample.bytes_out as i64;
                let ts_1m = (sample.bucket_ts / 60) * 60;
                let ts_1h = (sample.bucket_ts / 3600) * 3600;

                stmt_1s.execute(params![
                    sample.bucket_ts,
                    sample.app_id,
                    sample.host_id,
                    proto,
                    is_lan,
                    sample.network_id,
                    b_in,
                    b_out
                ])?;
                stmt_1m.execute(params![
                    ts_1m,
                    sample.app_id,
                    sample.host_id,
                    proto,
                    is_lan,
                    sample.network_id,
                    b_in,
                    b_out
                ])?;
                stmt_1h.execute(params![
                    ts_1h,
                    sample.app_id,
                    sample.host_id,
                    proto,
                    is_lan,
                    sample.network_id,
                    b_in,
                    b_out
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Prunes expired high-resolution buckets while keeping `traffic_1h` forever.
    pub fn run_maintenance(&self, now_ts: i64) -> Result<MaintenanceReport> {
        let cutoff_1s = now_ts - RETENTION_1S_SECS;
        let cutoff_1m = now_ts - RETENTION_1M_SECS;

        let pruned_1s = self.conn.execute(
            "DELETE FROM traffic_1s WHERE bucket_ts < ?1",
            params![cutoff_1s],
        )?;
        let pruned_1m = self.conn.execute(
            "DELETE FROM traffic_1m WHERE bucket_ts < ?1",
            params![cutoff_1m],
        )?;

        Ok(MaintenanceReport {
            pruned_1s,
            pruned_1m,
        })
    }

    /// Clears all recorded traffic history (used by privacy controls / Clear History).
    pub fn clear_history(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM traffic_1s;
             DELETE FROM traffic_1m;
             DELETE FROM traffic_1h;",
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Returns the optimal rollup table and resolution for a requested time range.
    #[must_use]
    pub fn select_table(range: &TimeRange) -> (&'static str, TimeResolution) {
        let span = (range.end_ts - range.start_ts).max(0);
        if span <= 6 * 3600 {
            ("traffic_1s", TimeResolution::Second)
        } else if span <= 14 * 86_400 {
            ("traffic_1m", TimeResolution::Minute)
        } else {
            ("traffic_1h", TimeResolution::Hour)
        }
    }

    /// Queries the Graph tab series + synchronized Apps, Hosts, Traffic Types, and Publishers,
    /// optionally scoped to a specific network or custom network group.
    pub fn query_graph_snapshot(
        &self,
        range: &TimeRange,
        app_id: Option<i64>,
        protocol: Option<ProtocolKind>,
        publisher: Option<&str>,
        network_filter: Option<&str>,
    ) -> Result<GraphSnapshot> {
        let (table, resolution) = Self::select_table(range);
        let proto_filter = match protocol {
            Some(p) => Some(protocol_to_str(p)?),
            None => None,
        };
        let norm_net = network_filter.map(str::trim).filter(|s| !s.is_empty());

        let sql_points = format!(
            "SELECT t.bucket_ts, SUM(t.bytes_in), SUM(t.bytes_out)
             FROM {table} t
             JOIN apps a ON a.id = t.app_id
             JOIN networks n ON n.id = t.network_id
             WHERE t.bucket_ts >= ?1 AND t.bucket_ts <= ?2
               AND (?3 IS NULL OR t.app_id = ?3)
               AND (?4 IS NULL OR t.protocol = ?4)
               AND (?5 IS NULL OR COALESCE(a.publisher, 'Unknown Publisher') = ?5)
               AND (?6 IS NULL OR COALESCE(NULLIF(TRIM(n.group_name), ''), n.display_name) = ?6)
             GROUP BY t.bucket_ts
             ORDER BY t.bucket_ts ASC"
        );
        let mut stmt = self.conn.prepare(&sql_points)?;
        let points = stmt
            .query_map(
                params![
                    range.start_ts,
                    range.end_ts,
                    app_id,
                    proto_filter,
                    publisher,
                    norm_net
                ],
                |row| {
                    Ok(TrafficPoint {
                        ts: row.get(0)?,
                        bytes_in: row.get::<_, i64>(1)?.max(0) as u64,
                        bytes_out: row.get::<_, i64>(2)?.max(0) as u64,
                    })
                },
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let total_in = points.iter().map(|p| p.bytes_in).sum();
        let total_out = points.iter().map(|p| p.bytes_out).sum();

        let usage = self.query_usage(range, NetworkScope::All, TrafficDirection::Both, norm_net)?;

        Ok(GraphSnapshot {
            range: range.clone(),
            resolution,
            total_in,
            total_out,
            points,
            apps: usage.apps,
            hosts: usage.hosts,
            protocols: usage.protocols,
            publishers: usage.publishers,
        })
    }

    /// Queries the Usage tab summary (LAN/WAN totals + ranked Apps, Hosts, Traffic Types, Publishers),
    /// optionally filtered to a single network or grouped network (e.g., `"Home Network"`).
    pub fn query_usage(
        &self,
        range: &TimeRange,
        scope: NetworkScope,
        direction: TrafficDirection,
        network_filter: Option<&str>,
    ) -> Result<UsageSummary> {
        let (table, _) = Self::select_table(range);
        let norm_net = network_filter.map(str::trim).filter(|s| !s.is_empty());
        let scope_clause = match scope {
            NetworkScope::All => "",
            NetworkScope::Wan => "AND t.is_lan = 0",
            NetworkScope::Lan => "AND t.is_lan = 1",
        };
        let order_expr = match direction {
            TrafficDirection::Incoming => "SUM(t.bytes_in)",
            TrafficDirection::Outgoing => "SUM(t.bytes_out)",
            TrafficDirection::Both => "(SUM(t.bytes_in) + SUM(t.bytes_out))",
        };

        let totals_sql = format!(
            "SELECT
                COALESCE(SUM(CASE WHEN t.is_lan = 1 THEN t.bytes_in ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN t.is_lan = 1 THEN t.bytes_out ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN t.is_lan = 0 THEN t.bytes_in ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN t.is_lan = 0 THEN t.bytes_out ELSE 0 END), 0)
             FROM {table} t
             JOIN networks n ON n.id = t.network_id
             WHERE t.bucket_ts >= ?1 AND t.bucket_ts <= ?2
               AND (?3 IS NULL OR COALESCE(NULLIF(TRIM(n.group_name), ''), n.display_name) = ?3)"
        );
        let (lan_in, lan_out, wan_in, wan_out): (u64, u64, u64, u64) = self.conn.query_row(
            &totals_sql,
            params![range.start_ts, range.end_ts, norm_net],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?.max(0) as u64,
                    row.get::<_, i64>(1)?.max(0) as u64,
                    row.get::<_, i64>(2)?.max(0) as u64,
                    row.get::<_, i64>(3)?.max(0) as u64,
                ))
            },
        )?;

        let (total_in, total_out) = match scope {
            NetworkScope::All => (lan_in + wan_in, lan_out + wan_out),
            NetworkScope::Wan => (wan_in, wan_out),
            NetworkScope::Lan => (lan_in, lan_out),
        };

        let apps_sql = format!(
            "SELECT a.id, a.exe_path, a.display_name, a.publisher,
                    MAX(h.country_code), a.icon_png,
                    SUM(t.bytes_in), SUM(t.bytes_out)
             FROM {table} t
             JOIN apps a ON a.id = t.app_id
             JOIN hosts h ON h.id = t.host_id
             JOIN networks n ON n.id = t.network_id
             WHERE t.bucket_ts >= ?1 AND t.bucket_ts <= ?2
               AND (?3 IS NULL OR COALESCE(NULLIF(TRIM(n.group_name), ''), n.display_name) = ?3)
               {scope_clause}
             GROUP BY a.id
             ORDER BY {order_expr} DESC
             LIMIT 100"
        );
        let mut app_stmt = self.conn.prepare(&apps_sql)?;
        let apps = app_stmt
            .query_map(params![range.start_ts, range.end_ts, norm_net], |row| {
                let icon_blob: Option<Vec<u8>> = row.get(5)?;
                Ok(AppUsageRow {
                    app_id: row.get(0)?,
                    exe_path: row.get(1)?,
                    display_name: row.get(2)?,
                    publisher: row.get(3)?,
                    country_code: row.get(4)?,
                    icon_data_url: png_to_data_url(icon_blob.as_deref()),
                    bytes_in: row.get::<_, i64>(6)?.max(0) as u64,
                    bytes_out: row.get::<_, i64>(7)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let hosts_sql = format!(
            "SELECT MIN(h.id),
                    CASE WHEN LENGTH(h.hostname) > 0 THEN h.hostname ELSE h.ip_addr END AS host_label,
                    MIN(h.ip_addr),
                    MIN(h.is_lan),
                    MAX(h.country_code),
                    MAX(a.display_name),
                    MAX(a.icon_png),
                    SUM(t.bytes_in),
                    SUM(t.bytes_out)
             FROM {table} t
             JOIN hosts h ON h.id = t.host_id
             JOIN apps a ON a.id = t.app_id
             JOIN networks n ON n.id = t.network_id
             WHERE t.bucket_ts >= ?1 AND t.bucket_ts <= ?2
               AND (?3 IS NULL OR COALESCE(NULLIF(TRIM(n.group_name), ''), n.display_name) = ?3)
               {scope_clause}
             GROUP BY host_label
             ORDER BY {order_expr} DESC
             LIMIT 150"
        );
        let mut host_stmt = self.conn.prepare(&hosts_sql)?;
        let hosts = host_stmt
            .query_map(params![range.start_ts, range.end_ts, norm_net], |row| {
                let icon_blob: Option<Vec<u8>> = row.get(6)?;
                Ok(HostUsageRow {
                    host_id: row.get(0)?,
                    label: row.get(1)?,
                    ip_addr: row.get(2)?,
                    is_lan: row.get::<_, i32>(3)? != 0,
                    country_code: row.get(4)?,
                    primary_app_name: row.get(5)?,
                    primary_app_icon: png_to_data_url(icon_blob.as_deref()),
                    bytes_in: row.get::<_, i64>(7)?.max(0) as u64,
                    bytes_out: row.get::<_, i64>(8)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let proto_sql = format!(
            "SELECT t.protocol, SUM(t.bytes_in), SUM(t.bytes_out)
             FROM {table} t
             JOIN networks n ON n.id = t.network_id
             WHERE t.bucket_ts >= ?1 AND t.bucket_ts <= ?2
               AND (?3 IS NULL OR COALESCE(NULLIF(TRIM(n.group_name), ''), n.display_name) = ?3)
               {scope_clause}
             GROUP BY t.protocol
             ORDER BY {order_expr} DESC"
        );
        let mut proto_stmt = self.conn.prepare(&proto_sql)?;
        let protocols = proto_stmt
            .query_map(params![range.start_ts, range.end_ts, norm_net], |row| {
                let raw: String = row.get(0)?;
                let kind: ProtocolKind =
                    serde_json::from_str(&format!("\"{raw}\"")).unwrap_or(ProtocolKind::Other);
                Ok(ProtocolUsageRow {
                    protocol: kind,
                    label: kind.display_name().to_string(),
                    short_label: kind.short_label().to_string(),
                    bytes_in: row.get::<_, i64>(1)?.max(0) as u64,
                    bytes_out: row.get::<_, i64>(2)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let pub_sql = format!(
            "SELECT COALESCE(a.publisher, 'Unknown Publisher') AS pub_name,
                    COUNT(DISTINCT a.id),
                    SUM(t.bytes_in),
                    SUM(t.bytes_out)
             FROM {table} t
             JOIN apps a ON a.id = t.app_id
             JOIN networks n ON n.id = t.network_id
             WHERE t.bucket_ts >= ?1 AND t.bucket_ts <= ?2
               AND (?3 IS NULL OR COALESCE(NULLIF(TRIM(n.group_name), ''), n.display_name) = ?3)
               {scope_clause}
             GROUP BY pub_name
             ORDER BY {order_expr} DESC
             LIMIT 100"
        );
        let mut pub_stmt = self.conn.prepare(&pub_sql)?;
        let publishers = pub_stmt
            .query_map(params![range.start_ts, range.end_ts, norm_net], |row| {
                Ok(PublisherUsageRow {
                    publisher: row.get(0)?,
                    app_count: row.get::<_, i64>(1)?.max(0) as u32,
                    bytes_in: row.get::<_, i64>(2)?.max(0) as u64,
                    bytes_out: row.get::<_, i64>(3)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(UsageSummary {
            range: range.clone(),
            total_in,
            total_out,
            lan_in,
            lan_out,
            wan_in,
            wan_out,
            apps,
            hosts,
            protocols,
            publishers,
        })
    }

    /// Inserts a security/network alert and returns its persisted row ID.
    pub fn insert_alert(&self, alert: &AlertEvent) -> Result<i64> {
        let sev = serde_json::to_string(&alert.severity)?;
        let kind = serde_json::to_string(&alert.kind)?;
        self.conn.execute(
            "INSERT INTO alerts (created_at, severity, kind, title, detail, app_id, host_id, is_read)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                alert.created_at.timestamp(),
                sev.trim_matches('"'),
                kind.trim_matches('"'),
                alert.title,
                alert.detail,
                alert.app_id,
                alert.host_id,
                i32::from(alert.is_read)
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Lists chronological alerts (newest first).
    pub fn list_alerts(&self, limit: u32, unread_only: bool) -> Result<Vec<AlertEvent>> {
        let where_clause = if unread_only { "WHERE is_read = 0" } else { "" };
        let sql = format!(
            "SELECT id, created_at, severity, kind, title, detail, app_id, host_id, is_read
             FROM alerts {where_clause}
             ORDER BY created_at DESC, id DESC
             LIMIT ?1"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![i64::from(limit.min(500))], |row| {
                let ts: i64 = row.get(1)?;
                let sev_raw: String = row.get(2)?;
                let kind_raw: String = row.get(3)?;
                let severity: AlertSeverity =
                    serde_json::from_str(&format!("\"{sev_raw}\"")).unwrap_or(AlertSeverity::Info);
                let kind: AlertKind = serde_json::from_str(&format!("\"{kind_raw}\""))
                    .unwrap_or(AlertKind::FirstNetworkAccess);
                let created_at = Utc.timestamp_opt(ts, 0).single().unwrap_or_else(Utc::now);
                Ok(AlertEvent {
                    id: row.get(0)?,
                    created_at,
                    severity,
                    kind,
                    title: row.get(4)?,
                    detail: row.get(5)?,
                    app_id: row.get(6)?,
                    host_id: row.get(7)?,
                    is_read: row.get::<_, i32>(8)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Marks specified alert IDs (or all alerts if `ids` is empty) as read.
    pub fn mark_alerts_read(&mut self, ids: &[i64]) -> Result<()> {
        if ids.is_empty() {
            self.conn.execute("UPDATE alerts SET is_read = 1", [])?;
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached("UPDATE alerts SET is_read = 1 WHERE id = ?1")?;
            for id in ids {
                stmt.execute(params![id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Exports usage summary for `range` as RFC-4180 CSV (unlimited & free).
    pub fn export_usage_csv(
        &self,
        range: &TimeRange,
        network_filter: Option<&str>,
    ) -> Result<String> {
        let summary = self.query_usage(
            range,
            NetworkScope::All,
            TrafficDirection::Both,
            network_filter,
        )?;
        let mut out = String::from("category,name,extra,bytes_in,bytes_out,total_bytes\n");
        for app in &summary.apps {
            let pub_str = app.publisher.as_deref().unwrap_or("");
            out.push_str(&format!(
                "app,{},{},{},{},{}\n",
                csv_escape(&app.display_name),
                csv_escape(pub_str),
                app.bytes_in,
                app.bytes_out,
                app.bytes_in + app.bytes_out
            ));
        }
        for host in &summary.hosts {
            let scope = if host.is_lan { "LAN" } else { "WAN" };
            out.push_str(&format!(
                "host,{},{},{},{},{}\n",
                csv_escape(&host.label),
                scope,
                host.bytes_in,
                host.bytes_out,
                host.bytes_in + host.bytes_out
            ));
        }
        for proto in &summary.protocols {
            out.push_str(&format!(
                "protocol,{},{},{},{},{}\n",
                csv_escape(&proto.label),
                csv_escape(&proto.short_label),
                proto.bytes_in,
                proto.bytes_out,
                proto.bytes_in + proto.bytes_out
            ));
        }
        Ok(out)
    }

    /// Compacts the SQLite WAL file and reclaims unused disk space.
    pub fn vacuum(&self) -> Result<()> {
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
        Ok(())
    }

    /// Backfills `country_code` for existing remote hosts where it is currently `NULL`.
    pub fn backfill_host_countries<F>(&mut self, mut lookup: F) -> Result<usize>
    where
        F: FnMut(&str, Option<&str>) -> Option<String>,
    {
        let missing: Vec<(i64, String, String)> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, ip_addr, hostname FROM hosts WHERE is_lan = 0 AND country_code IS NULL",
            )?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };

        if missing.is_empty() {
            return Ok(0);
        }

        let mut updated = 0usize;
        let tx = self.conn.transaction()?;
        {
            let mut upd = tx.prepare_cached("UPDATE hosts SET country_code = ?1 WHERE id = ?2")?;
            for (id, ip, host) in missing {
                let host_opt = if host.is_empty() {
                    None
                } else {
                    Some(host.as_str())
                };
                if let Some(cc) = lookup(&ip, host_opt) {
                    upd.execute(params![cc, id])?;
                    updated += 1;
                }
            }
        }
        tx.commit()?;
        Ok(updated)
    }

    /// Returns the stored SHA-256 hex digest for `app_id` (used for opt-in VirusTotal lookups).
    pub fn get_app_sha256(&self, app_id: i64) -> Result<Option<String>> {
        let hash = self
            .conn
            .query_row(
                "SELECT sha256 FROM apps WHERE id = ?1",
                params![app_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten();
        Ok(hash)
    }

    /// Exports usage summary for `range` as pretty JSON.
    pub fn export_usage_json(
        &self,
        range: &TimeRange,
        network_filter: Option<&str>,
    ) -> Result<String> {
        let summary = self.query_usage(
            range,
            NetworkScope::All,
            TrafficDirection::Both,
            network_filter,
        )?;
        Ok(serde_json::to_string_pretty(&summary)?)
    }
}

pub(crate) fn png_to_data_url(png: Option<&[u8]>) -> Option<String> {
    let bytes = png?;
    if bytes.is_empty() {
        return None;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/png;base64,{encoded}"))
}

fn protocol_to_str(protocol: ProtocolKind) -> Result<String> {
    let raw = serde_json::to_string(&protocol)?;
    Ok(raw.trim_matches('"').to_string())
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use netpane_core_model::{
        FirewallAction, FirewallMode, NetworkAdapterKind, QuotaPeriod, UsageQuota,
    };

    #[derive(serde::Deserialize)]
    struct FixtureFile {
        samples: Vec<FixtureSample>,
    }

    #[derive(serde::Deserialize)]
    struct FixtureSample {
        bucket_ts: i64,
        app_exe: String,
        app_name: String,
        publisher: Option<String>,
        remote_ip: String,
        hostname: Option<String>,
        country_code: Option<String>,
        protocol: ProtocolKind,
        is_lan: bool,
        bytes_in: u64,
        bytes_out: u64,
    }

    #[test]
    fn replays_fixture_verifies_rollups_scopes_and_csv_export() -> Result<()> {
        let mut store = Storage::open_in_memory()?;
        let fixture_raw = include_str!("../../../fixtures/sample_traffic_trace.json");
        let fixture: FixtureFile = serde_json::from_str(fixture_raw)?;

        let mut batch = Vec::new();
        for item in &fixture.samples {
            let outcome = store.upsert_app(
                &item.app_exe,
                &item.app_name,
                item.publisher.as_deref(),
                Some("deadbeef"),
                SignatureStatus::Verified,
                None,
            )?;
            let host_id = store.upsert_host(
                &item.remote_ip,
                item.hostname.as_deref(),
                item.is_lan,
                item.country_code.as_deref(),
            )?;
            batch.push(TrafficSample {
                bucket_ts: item.bucket_ts,
                app_id: outcome.app_id,
                host_id,
                protocol: item.protocol,
                is_lan: item.is_lan,
                network_id: 0,
                bytes_in: item.bytes_in,
                bytes_out: item.bytes_out,
            });
        }
        store.record_samples_batch(&batch)?;

        let short_range = TimeRange {
            start_ts: 1_767_038_390,
            end_ts: 1_767_038_420,
        };
        let graph = store.query_graph_snapshot(&short_range, None, None, None, None)?;
        assert_eq!(graph.resolution, TimeResolution::Second);
        assert_eq!(graph.points.len(), 3);
        assert_eq!(graph.total_in, 192_400);
        assert_eq!(graph.total_out, 36_900);
        assert_eq!(graph.publishers.len(), 3);

        let long_range = TimeRange {
            start_ts: 1_767_038_000 - (40 * 86_400),
            end_ts: 1_767_038_500,
        };
        let long_graph = store.query_graph_snapshot(&long_range, None, None, None, None)?;
        assert_eq!(long_graph.resolution, TimeResolution::Hour);
        assert_eq!(long_graph.total_in, 192_400);

        let wan_only = store.query_usage(
            &short_range,
            NetworkScope::Wan,
            TrafficDirection::Both,
            None,
        )?;
        assert_eq!(wan_only.total_in, 190_000);
        assert_eq!(wan_only.lan_in, 2_400);
        assert_eq!(wan_only.apps.len(), 2);

        let csv = store.export_usage_csv(&short_range, None)?;
        assert!(csv.contains("Brave Browser"));
        assert!(csv.contains("storage.googleapis.com"));

        let report = store.run_maintenance(1_767_038_400 + (40 * 86_400))?;
        assert_eq!(report.pruned_1s, 3);
        assert_eq!(report.pruned_1m, 3);
        let after_prune = store.query_graph_snapshot(&long_range, None, None, None, None)?;
        assert_eq!(after_prune.total_in, 192_400);
        Ok(())
    }

    #[test]
    fn filters_and_groups_wifi_and_ethernet_under_one_network_name() -> Result<()> {
        let mut store = Storage::open_in_memory()?;
        let (home_wifi, _) =
            store.upsert_network("wifi:homewifi", "HomeWiFi", NetworkAdapterKind::Wifi, None)?;
        let (home_eth, _) = store.upsert_network(
            "ethernet:network 2",
            "Network 2",
            NetworkAdapterKind::Ethernet,
            None,
        )?;
        let (hotspot, _) = store.upsert_network(
            "wifi:pixel hotspot",
            "Pixel Hotspot",
            NetworkAdapterKind::Wifi,
            None,
        )?;

        // Group Home Wi-Fi and Home Ethernet together under "Home Network"
        store.set_network_group(home_wifi, Some("Home Network"))?;
        store.set_network_group(home_eth, Some("Home Network"))?;

        let app = store.upsert_app(
            r"C:\Apps\brave.exe",
            "Brave",
            None,
            None,
            SignatureStatus::Verified,
            None,
        )?;
        let host = store.upsert_host("1.1.1.1", Some("cloudflare.com"), false, Some("US"))?;

        store.record_samples_batch(&[
            TrafficSample {
                bucket_ts: 1_767_000_010,
                app_id: app.app_id,
                host_id: host,
                protocol: ProtocolKind::Https,
                is_lan: false,
                network_id: home_wifi,
                bytes_in: 100_000,
                bytes_out: 10_000,
            },
            TrafficSample {
                bucket_ts: 1_767_000_020,
                app_id: app.app_id,
                host_id: host,
                protocol: ProtocolKind::Https,
                is_lan: false,
                network_id: home_eth,
                bytes_in: 250_000,
                bytes_out: 25_000,
            },
            TrafficSample {
                bucket_ts: 1_767_000_030,
                app_id: app.app_id,
                host_id: host,
                protocol: ProtocolKind::Https,
                is_lan: false,
                network_id: hotspot,
                bytes_in: 500_000,
                bytes_out: 50_000,
            },
        ])?;

        let range = TimeRange {
            start_ts: 1_767_000_000,
            end_ts: 1_767_000_100,
        };

        // Combined "Home Network" includes Wi-Fi + Ethernet (350 KB in), excludes Hotspot (500 KB)
        let home_usage = store.query_usage(
            &range,
            NetworkScope::All,
            TrafficDirection::Both,
            Some("Home Network"),
        )?;
        assert_eq!(home_usage.total_in, 350_000);
        assert_eq!(home_usage.total_out, 35_000);

        let hotspot_usage = store.query_usage(
            &range,
            NetworkScope::All,
            TrafficDirection::Both,
            Some("Pixel Hotspot"),
        )?;
        assert_eq!(hotspot_usage.total_in, 500_000);

        let all_usage =
            store.query_usage(&range, NetworkScope::All, TrafficDirection::Both, None)?;
        assert_eq!(all_usage.total_in, 850_000);

        let nets = store.list_networks(hotspot)?;
        assert_eq!(nets.len(), 3);
        assert!(nets[0].is_current);
        assert_eq!(nets[0].display_name, "Pixel Hotspot");
        Ok(())
    }

    #[test]
    fn manages_firewall_profiles_rules_and_bandwidth_quotas() -> Result<()> {
        let mut store = Storage::open_in_memory()?;
        let profiles = store.list_firewall_profiles()?;
        assert_eq!(profiles.len(), 3);

        let gaming_id = store.create_firewall_profile("Gaming", FirewallMode::ClickToBlock)?;
        store.set_active_profile(gaming_id)?;
        assert_eq!(store.active_firewall_profile()?.name, "Gaming");

        let app = store.upsert_app(
            r"C:\Apps\demo.exe",
            "Demo App",
            Some("Demo Co"),
            Some("hash_v1"),
            SignatureStatus::Verified,
            None,
        )?;
        assert!(app.is_new);

        let app2 = store.upsert_app(
            r"C:\Apps\demo.exe",
            "Demo App",
            Some("Demo Co"),
            Some("hash_v2"),
            SignatureStatus::Verified,
            None,
        )?;
        assert!(!app2.is_new);
        assert_eq!(app2.previous_sha256.as_deref(), Some("hash_v1"));

        store.set_app_firewall_rule(gaming_id, app.app_id, FirewallAction::Block)?;
        let blocked = store.list_blocked_exe_paths(gaming_id)?;
        assert_eq!(blocked, vec![r"C:\Apps\demo.exe".to_string()]);

        let other = store.upsert_app(
            r"C:\Apps\browser.exe",
            "Browser",
            None,
            None,
            SignatureStatus::Verified,
            None,
        )?;
        assert!(!store.app_has_firewall_rule(gaming_id, other.app_id)?);
        let grandfathered = store.grandfather_existing_apps_as_allowed(gaming_id)?;
        assert_eq!(grandfathered, 1);
        assert!(store.app_has_firewall_rule(gaming_id, other.app_id)?);
        assert_eq!(
            store.list_allowed_exe_paths(gaming_id)?,
            vec![r"C:\Apps\browser.exe".to_string()]
        );

        let fw_apps = store.list_firewall_apps(gaming_id, Utc::now().timestamp())?;
        assert_eq!(fw_apps.len(), 2);
        assert!(fw_apps.iter().any(|a| a.exe_path == r"C:\Apps\demo.exe"
            && a.is_blocked
            && a.signature_status == SignatureStatus::Verified));

        store.save_quota(&UsageQuota {
            id: 0,
            name: "Monthly ISP Cap".to_string(),
            limit_bytes: 1_000_000,
            period: QuotaPeriod::Monthly,
            reset_day: 1,
            warn_percent: 80,
            enabled: true,
        })?;
        let status = store.get_quota_status(Utc::now().timestamp())?;
        assert_eq!(
            status.quota.as_ref().map(|q| q.limit_bytes),
            Some(1_000_000)
        );
        Ok(())
    }

    #[test]
    fn persists_lan_devices_and_preserves_custom_labels_across_scans() -> Result<()> {
        let mut store = Storage::open_in_memory()?;
        let now = Utc::now();
        store.upsert_lan_scan(&[
            netpane_core_model::LanDevice {
                mac_addr: "A4:83:E7:11:22:33".to_string(),
                ip_addr: "192.168.1.20".to_string(),
                hostname: Some("iphone.local".to_string()),
                vendor: Some("Apple".to_string()),
                custom_name: None,
                device_kind: Some("phone".to_string()),
                first_seen_at: now,
                last_seen_at: now,
                is_online: true,
            },
            netpane_core_model::LanDevice {
                mac_addr: "50:C7:BF:00:00:01".to_string(),
                ip_addr: "192.168.1.1".to_string(),
                hostname: None,
                vendor: Some("TP-Link".to_string()),
                custom_name: None,
                device_kind: Some("router".to_string()),
                first_seen_at: now,
                last_seen_at: now,
                is_online: true,
            },
        ])?;

        store.update_lan_device_label("a4:83:e7:11:22:33", Some("My iPhone"), Some("phone"))?;

        // Second scan sees only router online; iPhone goes offline but keeps custom_name
        store.upsert_lan_scan(&[netpane_core_model::LanDevice {
            mac_addr: "50:C7:BF:00:00:01".to_string(),
            ip_addr: "192.168.1.1".to_string(),
            hostname: Some("router.lan".to_string()),
            vendor: Some("TP-Link".to_string()),
            custom_name: None,
            device_kind: Some("router".to_string()),
            first_seen_at: now,
            last_seen_at: now,
            is_online: true,
        }])?;

        let list = store.list_lan_devices()?;
        assert_eq!(list.len(), 2);
        assert!(list[0].is_online);
        assert_eq!(list[0].ip_addr, "192.168.1.1");
        assert!(!list[1].is_online);
        assert_eq!(list[1].custom_name.as_deref(), Some("My iPhone"));
        assert_eq!(store.list_known_lan_macs()?.len(), 2);
        Ok(())
    }
}
