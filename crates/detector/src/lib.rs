//! Local security & anomaly alert detectors (100% on-device, zero telemetry).

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use netpane_core_model::{AlertEvent, AlertKind, AlertSeverity, LanDevice, QuotaStatus};

/// Detects when a previously unseen application makes its first network connection.
#[derive(Debug, Default)]
pub struct FirstAccessDetector {
    known_exe_paths: HashSet<String>,
}

impl FirstAccessDetector {
    #[must_use]
    pub fn with_known(paths: impl IntoIterator<Item = String>) -> Self {
        Self {
            known_exe_paths: paths.into_iter().map(|p| p.to_lowercase()).collect(),
        }
    }

    /// Returns a `FirstNetworkAccess` alert the first time `exe_path` connects.
    pub fn observe_app(
        &mut self,
        app_id: i64,
        exe_path: &str,
        display_name: &str,
        first_host: Option<&str>,
    ) -> Option<AlertEvent> {
        if self.known_exe_paths.insert(exe_path.to_lowercase()) {
            let target = first_host
                .map(|h| format!(" initiated its first network connection to {h}"))
                .unwrap_or_else(|| " accessed the network for the first time".to_string());
            Some(AlertEvent {
                id: 0,
                created_at: Utc::now(),
                severity: AlertSeverity::Info,
                kind: AlertKind::FirstNetworkAccess,
                title: format!("{display_name}{target}"),
                detail: format!("Executable: {exe_path}"),
                app_id: Some(app_id),
                host_id: None,
                is_read: false,
            })
        } else {
            None
        }
    }
}

/// Detects when a known executable's SHA-256 digest changes on disk (update or tampering).
#[derive(Debug, Default)]
pub struct BinaryChangeDetector {
    alerted_pairs: HashSet<(String, String)>,
}

impl BinaryChangeDetector {
    pub fn check_change(
        &mut self,
        app_id: i64,
        exe_path: &str,
        display_name: &str,
        previous_sha256: Option<&str>,
        current_sha256: Option<&str>,
    ) -> Option<AlertEvent> {
        let (Some(prev), Some(curr)) = (previous_sha256, current_sha256) else {
            return None;
        };
        if prev == curr {
            return None;
        }
        let key = (exe_path.to_lowercase(), curr.to_string());
        if !self.alerted_pairs.insert(key) {
            return None;
        }
        Some(AlertEvent {
            id: 0,
            created_at: Utc::now(),
            severity: AlertSeverity::Warning,
            kind: AlertKind::AppBinaryChanged,
            title: format!("{display_name} executable binary changed on disk"),
            detail: format!(
                "SHA-256 changed from {}… to {}… ({exe_path})",
                &prev[..prev.len().min(12)],
                &curr[..curr.len().min(12)]
            ),
            app_id: Some(app_id),
            host_id: None,
            is_read: false,
        })
    }
}

/// Snapshot of critical OS networking configuration monitored for silent tampering.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SystemIntegritySnapshot {
    pub hosts_sha256: Option<String>,
    pub dns_servers: Vec<String>,
    pub proxy_enabled: bool,
    pub proxy_server: Option<String>,
}

/// Detects changes to the OS `hosts` file, active DNS servers, or Windows proxy settings.
#[derive(Debug, Default)]
pub struct SystemIntegrityDetector {
    baseline: Option<SystemIntegritySnapshot>,
}

impl SystemIntegrityDetector {
    /// Evaluates a fresh OS snapshot against the last known baseline and returns any new alerts.
    pub fn evaluate(&mut self, current: SystemIntegritySnapshot) -> Vec<AlertEvent> {
        let Some(prev) = self.baseline.replace(current.clone()) else {
            // First snapshot establishes baseline without noisy startup alerts
            return Vec::new();
        };

        let mut alerts = Vec::new();

        if prev.hosts_sha256.is_some()
            && current.hosts_sha256.is_some()
            && prev.hosts_sha256 != current.hosts_sha256
        {
            alerts.push(AlertEvent {
                id: 0,
                created_at: Utc::now(),
                severity: AlertSeverity::Warning,
                kind: AlertKind::HostsFileChanged,
                title: "Windows hosts file was modified".to_string(),
                detail: r"Detected a content change in C:\Windows\System32\drivers\etc\hosts."
                    .to_string(),
                app_id: None,
                host_id: None,
                is_read: false,
            });
        }

        if !prev.dns_servers.is_empty()
            && !current.dns_servers.is_empty()
            && prev.dns_servers != current.dns_servers
        {
            alerts.push(AlertEvent {
                id: 0,
                created_at: Utc::now(),
                severity: AlertSeverity::Warning,
                kind: AlertKind::DnsConfigChanged,
                title: "System DNS server configuration changed".to_string(),
                detail: format!(
                    "DNS servers changed from [{}] to [{}]",
                    prev.dns_servers.join(", "),
                    current.dns_servers.join(", ")
                ),
                app_id: None,
                host_id: None,
                is_read: false,
            });
        }

        if prev.proxy_enabled != current.proxy_enabled || prev.proxy_server != current.proxy_server
        {
            let desc = if current.proxy_enabled {
                format!(
                    "System proxy enabled ({})",
                    current.proxy_server.as_deref().unwrap_or("unspecified")
                )
            } else {
                "System proxy disabled".to_string()
            };
            alerts.push(AlertEvent {
                id: 0,
                created_at: Utc::now(),
                severity: AlertSeverity::Warning,
                kind: AlertKind::ProxyConfigChanged,
                title: "Windows proxy settings changed".to_string(),
                detail: desc,
                app_id: None,
                host_id: None,
                is_read: false,
            });
        }

        alerts
    }
}

/// Fires once when WAN usage crosses the user's configured warning threshold or 100% cap.
#[derive(Debug, Default)]
pub struct BandwidthQuotaDetector {
    warned_threshold: bool,
    warned_exceeded: bool,
}

impl BandwidthQuotaDetector {
    pub fn reset(&mut self) {
        self.warned_threshold = false;
        self.warned_exceeded = false;
    }

    pub fn evaluate(&mut self, status: &QuotaStatus) -> Option<AlertEvent> {
        let quota = status.quota.as_ref()?;
        if !quota.enabled || quota.limit_bytes == 0 {
            return None;
        }

        if status.percent_used >= 100 && !self.warned_exceeded {
            self.warned_exceeded = true;
            self.warned_threshold = true;
            return Some(AlertEvent {
                id: 0,
                created_at: Utc::now(),
                severity: AlertSeverity::Critical,
                kind: AlertKind::BandwidthQuotaWarning,
                title: format!("Bandwidth cap exceeded ({}%)", status.percent_used),
                detail: format!(
                    "Quota '{}' reached {} of {} bytes",
                    quota.name, status.used_bytes, quota.limit_bytes
                ),
                app_id: None,
                host_id: None,
                is_read: false,
            });
        }

        if status.percent_used >= quota.warn_percent && !self.warned_threshold {
            self.warned_threshold = true;
            return Some(AlertEvent {
                id: 0,
                created_at: Utc::now(),
                severity: AlertSeverity::Warning,
                kind: AlertKind::BandwidthQuotaWarning,
                title: format!(
                    "Bandwidth usage reached {}% of your cap",
                    status.percent_used
                ),
                detail: format!(
                    "Quota '{}' reached {} of {} bytes (warning at {}%)",
                    quota.name, status.used_bytes, quota.limit_bytes, quota.warn_percent
                ),
                app_id: None,
                host_id: None,
                is_read: false,
            });
        }

        None
    }
}

/// Snapshot produced by a single LAN / ARP discovery pass.
#[derive(Debug, Clone, Default)]
pub struct LanScanObservation {
    pub network_key: Option<String>,
    pub network_name: Option<String>,
    pub is_wifi: bool,
    pub gateway_ip: Option<String>,
    pub gateway_mac: Option<String>,
    pub devices: Vec<LanDevice>,
}

/// Detects unknown LAN devices joining your network, ARP spoofing (gateway/host IP flipping MAC),
/// and Evil Twin Wi-Fi (same Wi-Fi SSID suddenly broadcasting from an unfamiliar gateway MAC).
#[derive(Debug, Default)]
pub struct LanSecurityDetector {
    known_macs: HashSet<String>,
    baseline_ready: bool,
    ip_to_mac: HashMap<String, String>,
    wifi_ssid_gateways: HashMap<String, HashSet<String>>,
    alerted_arp_pairs: HashSet<(String, String)>,
    alerted_evil_twins: HashSet<(String, String)>,
}

impl LanSecurityDetector {
    #[must_use]
    pub fn with_known_macs(macs: impl IntoIterator<Item = String>) -> Self {
        let known_macs: HashSet<String> =
            macs.into_iter().map(|m| m.to_ascii_uppercase()).collect();
        let baseline_ready = !known_macs.is_empty();
        Self {
            known_macs,
            baseline_ready,
            ..Self::default()
        }
    }

    pub fn evaluate(&mut self, obs: &LanScanObservation) -> Vec<AlertEvent> {
        let mut alerts = Vec::new();
        let net_label = obs.network_name.as_deref().unwrap_or("your local network");

        // 1. Evil Twin Wi-Fi check: same Wi-Fi SSID suddenly backed by a different gateway MAC
        if obs.is_wifi {
            if let (Some(ssid), Some(gw_mac_raw)) =
                (obs.network_name.as_deref(), obs.gateway_mac.as_deref())
            {
                let ssid_key = ssid.trim().to_ascii_lowercase();
                let gw_mac = gw_mac_raw.to_ascii_uppercase();
                let known_gws = self.wifi_ssid_gateways.entry(ssid_key.clone()).or_default();
                if !known_gws.is_empty()
                    && !known_gws.contains(&gw_mac)
                    && self
                        .alerted_evil_twins
                        .insert((ssid_key.clone(), gw_mac.clone()))
                {
                    alerts.push(AlertEvent {
                        id: 0,
                        created_at: Utc::now(),
                        severity: AlertSeverity::Warning,
                        kind: AlertKind::EvilTwinWifi,
                        title: format!("Possible Evil Twin Wi-Fi detected on '{ssid}'"),
                        detail: format!(
                            "Wi-Fi '{ssid}' now uses unfamiliar gateway MAC {gw_mac}. Verify you connected to your real router."
                        ),
                        app_id: None,
                        host_id: None,
                        is_read: false,
                    });
                }
                known_gws.insert(gw_mac);
            }
        }

        // 2. ARP Spoofing check on gateway IP + active LAN hosts
        if let (Some(gw_ip), Some(gw_mac_raw)) =
            (obs.gateway_ip.as_deref(), obs.gateway_mac.as_deref())
        {
            let gw_mac = gw_mac_raw.to_ascii_uppercase();
            if let Some(prev_mac) = self.ip_to_mac.get(gw_ip) {
                if prev_mac != &gw_mac
                    && self
                        .alerted_arp_pairs
                        .insert((gw_ip.to_string(), gw_mac.clone()))
                {
                    alerts.push(AlertEvent {
                        id: 0,
                        created_at: Utc::now(),
                        severity: AlertSeverity::Critical,
                        kind: AlertKind::ArpSpoofingDetected,
                        title: format!("Possible ARP spoofing on router {gw_ip}"),
                        detail: format!(
                            "Gateway {gw_ip} MAC address changed unexpectedly from {prev_mac} to {gw_mac} on {net_label}."
                        ),
                        app_id: None,
                        host_id: None,
                        is_read: false,
                    });
                }
            }
            self.ip_to_mac.insert(gw_ip.to_string(), gw_mac);
        }

        // 3. Unknown LAN Device discovery (skip noisy alerts on initial baseline scan)
        for dev in &obs.devices {
            let mac = dev.mac_addr.to_ascii_uppercase();
            let is_new = self.known_macs.insert(mac.clone());
            if is_new && self.baseline_ready {
                let label = dev
                    .custom_name
                    .as_deref()
                    .or(dev.hostname.as_deref())
                    .or(dev.vendor.as_deref())
                    .unwrap_or("Unknown device");
                alerts.push(AlertEvent {
                    id: 0,
                    created_at: Utc::now(),
                    severity: AlertSeverity::Info,
                    kind: AlertKind::UnknownLanDevice,
                    title: format!("New device joined {net_label}: {label} ({})", dev.ip_addr),
                    detail: format!(
                        "MAC: {mac} • Vendor: {}",
                        dev.vendor.as_deref().unwrap_or("Unknown")
                    ),
                    app_id: None,
                    host_id: None,
                    is_read: false,
                });
            }
        }

        if !obs.devices.is_empty() {
            self.baseline_ready = true;
        }

        alerts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use netpane_core_model::{QuotaPeriod, UsageQuota};

    #[test]
    fn alerts_only_on_first_seen_app() {
        let mut detector = FirstAccessDetector::default();
        let first = detector.observe_app(1, r"C:\App\tool.exe", "Tool", Some("api.github.com"));
        let second = detector.observe_app(1, r"c:\app\tool.exe", "Tool", Some("api.github.com"));
        assert!(first.is_some());
        assert!(second.is_none());
    }

    #[test]
    fn alerts_when_binary_hash_changes_once_per_new_hash() {
        let mut det = BinaryChangeDetector::default();
        assert!(det
            .check_change(1, r"C:\a.exe", "App", Some("aaa"), Some("aaa"))
            .is_none());
        assert!(det
            .check_change(1, r"C:\a.exe", "App", Some("aaa"), Some("bbb"))
            .is_some());
        assert!(det
            .check_change(1, r"C:\a.exe", "App", Some("aaa"), Some("bbb"))
            .is_none());
    }

    #[test]
    fn detects_hosts_dns_and_proxy_changes() {
        let mut det = SystemIntegrityDetector::default();
        let base = SystemIntegritySnapshot {
            hosts_sha256: Some("h1".to_string()),
            dns_servers: vec!["1.1.1.1".to_string()],
            proxy_enabled: false,
            proxy_server: None,
        };
        assert!(det.evaluate(base).is_empty());

        let modified = SystemIntegritySnapshot {
            hosts_sha256: Some("h2".to_string()),
            dns_servers: vec!["8.8.8.8".to_string()],
            proxy_enabled: true,
            proxy_server: Some("127.0.0.1:8888".to_string()),
        };
        let alerts = det.evaluate(modified);
        assert_eq!(alerts.len(), 3);
    }

    #[test]
    fn detects_bandwidth_quota_thresholds() {
        let mut det = BandwidthQuotaDetector::default();
        let quota = UsageQuota {
            id: 1,
            name: "Home Plan".to_string(),
            limit_bytes: 1_000,
            period: QuotaPeriod::Monthly,
            reset_day: 1,
            warn_percent: 80,
            enabled: true,
        };
        let under = QuotaStatus {
            quota: Some(quota.clone()),
            used_bytes: 500,
            percent_used: 50,
        };
        assert!(det.evaluate(&under).is_none());

        let warn = QuotaStatus {
            quota: Some(quota.clone()),
            used_bytes: 850,
            percent_used: 85,
        };
        assert_eq!(
            det.evaluate(&warn).map(|a| a.severity),
            Some(AlertSeverity::Warning)
        );
        assert!(det.evaluate(&warn).is_none());

        let over = QuotaStatus {
            quota: Some(quota),
            used_bytes: 1_050,
            percent_used: 105,
        };
        assert_eq!(
            det.evaluate(&over).map(|a| a.severity),
            Some(AlertSeverity::Critical)
        );
    }

    #[test]
    fn detects_new_lan_device_arp_spoof_and_evil_twin_wifi() {
        let mut det = LanSecurityDetector::default();
        let make_dev = |ip: &str, mac: &str, vendor: &str| LanDevice {
            mac_addr: mac.to_string(),
            ip_addr: ip.to_string(),
            hostname: None,
            vendor: Some(vendor.to_string()),
            custom_name: None,
            device_kind: Some("device".to_string()),
            first_seen_at: Utc::now(),
            last_seen_at: Utc::now(),
            is_online: true,
        };

        // First scan sets baseline (no noisy alerts)
        let first = det.evaluate(&LanScanObservation {
            network_key: Some("wifi:homewifi".to_string()),
            network_name: Some("HomeWiFi".to_string()),
            is_wifi: true,
            gateway_ip: Some("192.168.1.1".to_string()),
            gateway_mac: Some("AA:BB:CC:00:00:01".to_string()),
            devices: vec![make_dev("192.168.1.1", "AA:BB:CC:00:00:01", "TP-Link")],
        });
        assert!(first.is_empty());

        // Second scan sees a brand-new phone + gateway MAC suddenly spoofed
        let second = det.evaluate(&LanScanObservation {
            network_key: Some("wifi:homewifi".to_string()),
            network_name: Some("HomeWiFi".to_string()),
            is_wifi: true,
            gateway_ip: Some("192.168.1.1".to_string()),
            gateway_mac: Some("DE:AD:BE:EF:00:99".to_string()),
            devices: vec![
                make_dev("192.168.1.1", "DE:AD:BE:EF:00:99", "Unknown"),
                make_dev("192.168.1.44", "A4:83:E7:11:22:33", "Apple"),
            ],
        });
        assert!(second.iter().any(|a| a.kind == AlertKind::EvilTwinWifi));
        assert!(second
            .iter()
            .any(|a| a.kind == AlertKind::ArpSpoofingDetected));
        assert!(second.iter().any(|a| a.kind == AlertKind::UnknownLanDevice));
    }
}
