use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::protocol::ProtocolKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrafficDirection {
    Incoming,
    Outgoing,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkScope {
    All,
    Wan,
    Lan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeResolution {
    Second,
    Minute,
    Hour,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureStatus {
    Verified,
    Unsigned,
    Invalid,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeRange {
    pub start_ts: i64,
    pub end_ts: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRecord {
    pub id: i64,
    pub exe_path: String,
    pub display_name: String,
    pub publisher: Option<String>,
    pub sha256: Option<String>,
    pub signature_status: SignatureStatus,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostRecord {
    pub id: i64,
    pub ip_addr: String,
    pub hostname: Option<String>,
    pub is_lan: bool,
    pub country_code: Option<String>,
    pub asn: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkAdapterKind {
    Wifi,
    Ethernet,
    Cellular,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkRecord {
    pub id: i64,
    pub network_key: String,
    pub display_name: String,
    pub group_name: Option<String>,
    pub effective_name: String,
    pub adapter_kind: NetworkAdapterKind,
    pub gateway_mac: Option<String>,
    pub is_current: bool,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrafficSample {
    pub bucket_ts: i64,
    pub app_id: i64,
    pub host_id: i64,
    pub protocol: ProtocolKind,
    pub is_lan: bool,
    pub network_id: i64,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrafficPoint {
    pub ts: i64,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// Live 1-second traffic snapshot streamed from daemon to desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrafficTick {
    pub ts: i64,
    pub total_in: u64,
    pub total_out: u64,
    pub lan_in: u64,
    pub lan_out: u64,
    pub active_apps: Vec<AppUsageRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUsageRow {
    pub app_id: i64,
    pub exe_path: String,
    pub display_name: String,
    pub publisher: Option<String>,
    pub country_code: Option<String>,
    pub icon_data_url: Option<String>,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostUsageRow {
    pub host_id: i64,
    pub label: String,
    pub ip_addr: String,
    pub is_lan: bool,
    pub country_code: Option<String>,
    pub primary_app_name: Option<String>,
    pub primary_app_icon: Option<String>,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolUsageRow {
    pub protocol: ProtocolKind,
    pub label: String,
    pub short_label: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublisherUsageRow {
    pub publisher: String,
    pub app_count: u32,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphSnapshot {
    pub range: TimeRange,
    pub resolution: TimeResolution,
    pub total_in: u64,
    pub total_out: u64,
    pub points: Vec<TrafficPoint>,
    pub apps: Vec<AppUsageRow>,
    pub hosts: Vec<HostUsageRow>,
    pub protocols: Vec<ProtocolUsageRow>,
    pub publishers: Vec<PublisherUsageRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSummary {
    pub range: TimeRange,
    pub total_in: u64,
    pub total_out: u64,
    pub lan_in: u64,
    pub lan_out: u64,
    pub wan_in: u64,
    pub wan_out: u64,
    pub apps: Vec<AppUsageRow>,
    pub hosts: Vec<HostUsageRow>,
    pub protocols: Vec<ProtocolUsageRow>,
    pub publishers: Vec<PublisherUsageRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaPeriod {
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageQuota {
    pub id: i64,
    pub name: String,
    pub limit_bytes: u64,
    pub period: QuotaPeriod,
    pub reset_day: u32,
    pub warn_percent: u32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaStatus {
    pub quota: Option<UsageQuota>,
    pub used_bytes: u64,
    pub percent_used: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveNetworkInfo {
    pub network_name: String,
    pub adapter_name: String,
    pub adapter_description: String,
    pub adapter_kind: NetworkAdapterKind,
    pub mac_addr: Option<String>,
    pub ipv4_addr: Option<String>,
    pub prefix_len: Option<u8>,
    pub ipv6_addr: Option<String>,
    pub gateway_ip: Option<String>,
    pub dns_servers: Vec<String>,
    pub link_speed_mbps: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanDevice {
    pub mac_addr: String,
    pub ip_addr: String,
    pub hostname: Option<String>,
    pub vendor: Option<String>,
    pub custom_name: Option<String>,
    pub device_kind: Option<String>,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub is_online: bool,
}
