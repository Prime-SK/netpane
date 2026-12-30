use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::traffic::{SignatureStatus, TrafficDirection};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirewallAction {
    Allow,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirewallMode {
    ClickToBlock,
    AskToConnect,
    Lockdown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallProfile {
    pub id: i64,
    pub name: String,
    pub mode: FirewallMode,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallRule {
    pub id: i64,
    pub profile_id: i64,
    pub app_id: i64,
    pub exe_path: String,
    pub action: FirewallAction,
    pub direction: TrafficDirection,
    pub created_at: DateTime<Utc>,
}

/// Complete app row displayed in the Firewall tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallAppRow {
    pub app_id: i64,
    pub exe_path: String,
    pub display_name: String,
    pub publisher: Option<String>,
    pub signature_status: SignatureStatus,
    pub icon_data_url: Option<String>,
    pub is_blocked: bool,
    pub is_active: bool,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub recent_hosts: Vec<String>,
}

/// Full Firewall tab state returned by daemon -> desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirewallSnapshot {
    pub enabled: bool,
    pub wfp_enforced: bool,
    pub active_profile_id: i64,
    pub mode: FirewallMode,
    pub profiles: Vec<FirewallProfile>,
    pub apps: Vec<FirewallAppRow>,
}
