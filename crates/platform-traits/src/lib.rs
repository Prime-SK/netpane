//! OS-agnostic platform interfaces so Windows, Linux, macOS, and Android backends
//! plug cleanly into the shared Netpane engine.

use async_trait::async_trait;
use netpane_core_model::{
    FirewallAction, FirewallMode, LanDevice, ProtocolKind, SignatureStatus,
};
use thiserror::Error;
use tokio::sync::mpsc;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("insufficient privileges: {0}")]
    AccessDenied(String),
    #[error("unsupported on this platform: {0}")]
    Unsupported(String),
    #[error("os api failure: {0}")]
    OsError(String),
}

pub type Result<T> = std::result::Result<T, PlatformError>;

/// Raw per-process network event produced by an OS collector (e.g., Windows ETW).
#[derive(Debug, Clone)]
pub struct RawTrafficEvent {
    pub timestamp_secs: i64,
    pub pid: u32,
    pub remote_ip: String,
    pub remote_port: u16,
    pub protocol: ProtocolKind,
    pub is_lan: bool,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[derive(Debug, Clone)]
pub struct ProcessMetadata {
    pub pid: u32,
    pub exe_path: String,
    pub display_name: String,
    pub publisher: Option<String>,
    pub sha256: Option<String>,
    pub signature_status: SignatureStatus,
    pub icon_png: Option<Vec<u8>>,
}

#[async_trait]
pub trait TrafficCollector: Send + Sync {
    async fn start(&self, tx: mpsc::Sender<RawTrafficEvent>) -> Result<()>;
    async fn stop(&self) -> Result<()>;
}

#[async_trait]
pub trait FirewallEngine: Send + Sync {
    async fn set_mode(&self, mode: FirewallMode) -> Result<()>;
    async fn set_app_rule(&self, exe_path: &str, action: FirewallAction) -> Result<()>;
    async fn clear_rules(&self) -> Result<()>;
}

#[async_trait]
pub trait ProcessInspector: Send + Sync {
    async fn inspect_pid(&self, pid: u32) -> Result<ProcessMetadata>;
}

#[async_trait]
pub trait LanScanner: Send + Sync {
    async fn scan_once(&self) -> Result<Vec<LanDevice>>;
}
