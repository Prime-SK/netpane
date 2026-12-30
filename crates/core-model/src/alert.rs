use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    FirstNetworkAccess,
    AppBinaryChanged,
    DnsConfigChanged,
    HostsFileChanged,
    ProxyConfigChanged,
    ArpSpoofingDetected,
    EvilTwinWifi,
    UnknownLanDevice,
    BandwidthQuotaWarning,
    SuspiciousHost,
    InboundRdpAccess,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertEvent {
    pub id: i64,
    pub created_at: DateTime<Utc>,
    pub severity: AlertSeverity,
    pub kind: AlertKind,
    pub title: String,
    pub detail: String,
    pub app_id: Option<i64>,
    pub host_id: Option<i64>,
    pub is_read: bool,
}
