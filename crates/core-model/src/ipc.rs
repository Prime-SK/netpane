use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    alert::AlertEvent,
    firewall::{FirewallAction, FirewallMode, FirewallSnapshot},
    protocol::ProtocolKind,
    traffic::{
        ActiveNetworkInfo, GraphSnapshot, LanDevice, NetworkRecord, NetworkScope, QuotaStatus,
        SignatureStatus, TimeRange, TrafficDirection, TrafficTick, UsageQuota, UsageSummary,
    },
};

/// Named Pipe path used on Windows between `netpane-daemon` and `netpane-desktop`.
pub const WINDOWS_IPC_PIPE: &str = r"\\.\pipe\netpane-daemon-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    /// Elevated Windows ETW (`Microsoft-Windows-Kernel-Network` + DNS Client) per-PID byte capture.
    ElevatedEtw,
    /// Unprivileged Windows IP Helper (`GetExtendedTcpTable` + `GetIfTable2`) fallback capture.
    StandardFallback,
    /// Collector not running.
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Csv,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub version: String,
    pub uptime_secs: u64,
    pub collector_active: bool,
    pub capture_mode: CaptureMode,
    pub firewall_enabled: bool,
    pub wfp_enforced: bool,
    pub firewall_mode: FirewallMode,
    pub incognito_enabled: bool,
    pub alerts_snoozed: bool,
    pub threat_guard_enabled: bool,
    pub connected_via_pipe: bool,
    pub running_as_service: bool,
    pub current_network_name: Option<String>,
    pub active_network: Option<ActiveNetworkInfo>,
    pub db_path: String,
    pub db_size_bytes: u64,
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskDecision {
    Allow,
    Block,
    AllowOnce,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingConnection {
    pub prompt_id: Uuid,
    pub app_id: i64,
    pub exe_path: String,
    pub display_name: String,
    pub publisher: Option<String>,
    pub signature_status: SignatureStatus,
    pub icon_data_url: Option<String>,
    pub remote_host: String,
    pub remote_port: u16,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirusTotalReport {
    pub sha256: String,
    pub found: bool,
    pub malicious: u32,
    pub suspicious: u32,
    pub harmless: u32,
    pub undetected: u32,
    pub permalink: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcRequest {
    Ping,
    QueryGraph {
        range: TimeRange,
        app_id: Option<i64>,
        protocol: Option<ProtocolKind>,
        publisher: Option<String>,
        network_filter: Option<String>,
    },
    QueryUsage {
        range: TimeRange,
        scope: NetworkScope,
        direction: TrafficDirection,
        network_filter: Option<String>,
    },
    ExportUsage {
        range: TimeRange,
        format: ExportFormat,
        network_filter: Option<String>,
    },
    ListNetworks,
    SetNetworkGroup {
        network_id: i64,
        group_name: Option<String>,
    },
    ClearHistory,
    VacuumDatabase,
    ListFirewallState,
    SetFirewallEnabled {
        enabled: bool,
    },
    SetFirewallMode {
        mode: FirewallMode,
    },
    SwitchFirewallProfile {
        profile_id: i64,
    },
    CreateFirewallProfile {
        name: String,
        mode: FirewallMode,
    },
    SetAppFirewallRule {
        profile_id: i64,
        app_id: i64,
        action: FirewallAction,
    },
    ListPendingPrompts,
    ResolvePendingPrompt {
        prompt_id: Uuid,
        decision: AskDecision,
    },
    ListAlerts {
        limit: u32,
        unread_only: bool,
    },
    MarkAlertsRead {
        ids: Vec<i64>,
    },
    ClearAlerts,
    SetAlertsSnoozed {
        snoozed: bool,
    },
    GetQuotaStatus,
    SaveQuota {
        quota: UsageQuota,
    },
    ListLanDevices,
    ScanLanNow,
    UpdateLanDevice {
        mac_addr: String,
        custom_name: Option<String>,
        device_kind: Option<String>,
    },
    SetIncognito {
        enabled: bool,
    },
    SetThreatGuardEnabled {
        enabled: bool,
    },
    CheckVirusTotal {
        app_id: i64,
        api_key: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcResponse {
    Pong(DaemonStatus),
    Graph(GraphSnapshot),
    Usage(UsageSummary),
    Networks(Vec<NetworkRecord>),
    ExportedData {
        format: ExportFormat,
        content: String,
    },
    FirewallState(FirewallSnapshot),
    PendingPrompts(Vec<PendingConnection>),
    Alerts(Vec<AlertEvent>),
    Quota(QuotaStatus),
    LanDevices(Vec<LanDevice>),
    VirusTotal(VirusTotalReport),
    Ack,
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DaemonEvent {
    LiveTick(TrafficTick),
    AlertRaised(AlertEvent),
    AskToConnectPrompt(PendingConnection),
}
