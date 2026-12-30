//! OS-agnostic domain models, IPC message contracts, and network classifiers shared
//! across Netpane's daemon, storage engine, desktop UI, and future mobile targets.

pub mod alert;
pub mod firewall;
pub mod ipc;
pub mod protocol;
pub mod traffic;

pub use alert::{AlertEvent, AlertKind, AlertSeverity};
pub use firewall::{
    FirewallAction, FirewallAppRow, FirewallMode, FirewallProfile, FirewallRule, FirewallSnapshot,
};
pub use ipc::{
    AskDecision, CaptureMode, DaemonEvent, DaemonStatus, ExportFormat, IpcRequest, IpcResponse,
    PendingConnection, VirusTotalReport,
};
pub use protocol::{classify_port, is_lan_ip, ProtocolKind};
pub use traffic::{
    ActiveNetworkInfo, AppRecord, AppUsageRow, GraphSnapshot, HostRecord, HostUsageRow, LanDevice,
    NetworkAdapterKind, NetworkRecord, NetworkScope, ProtocolUsageRow, PublisherUsageRow,
    QuotaPeriod, QuotaStatus, SignatureStatus, TimeRange, TimeResolution, TrafficDirection,
    TrafficPoint, TrafficSample, TrafficTick, UsageQuota, UsageSummary,
};
