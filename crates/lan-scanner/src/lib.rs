//! Local network (Things tab) device discovery helpers, offline IEEE OUI hardware vendor lookup,
//! randomized MAC detection, and automatic device-type classification (100% offline, zero telemetry).

use std::collections::HashMap;
use std::path::Path;

/// Normalizes a MAC address into uppercase colon-separated form (`AA:BB:CC:DD:EE:FF`).
#[must_use]
pub fn normalize_mac(raw: &str) -> String {
    raw.trim().replace('-', ":").to_ascii_uppercase()
}

/// Extracts the 3-octet OUI prefix (`AA:BB:CC`) used for offline hardware vendor lookup.
#[must_use]
pub fn oui_prefix(mac: &str) -> Option<String> {
    let normalized = normalize_mac(mac);
    let parts: Vec<&str> = normalized.split(':').collect();
    if parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
    {
        Some(format!("{}:{}:{}", parts[0], parts[1], parts[2]))
    } else {
        None
    }
}

/// Returns `true` if the MAC address has the IEEE 802 locally-administered bit set
/// (used by modern iOS, Android, and Windows privacy Wi-Fi MAC randomization).
#[must_use]
pub fn is_locally_administered_mac(mac: &str) -> bool {
    let normalized = normalize_mac(mac);
    let Some(first_hex) = normalized.split(':').next() else {
        return false;
    };
    u8::from_str_radix(first_hex, 16)
        .map(|b| (b & 0x02) != 0 && (b & 0x01) == 0)
        .unwrap_or(false)
}

/// Offline IEEE OUI lookup table (built-in top hardware manufacturers + optional external file).
#[derive(Debug, Default)]
pub struct OuiDatabase {
    extra: HashMap<String, String>,
}

impl OuiDatabase {
    /// Loads optional custom `OUI,Vendor` CSV lines from `path` (if present), falling back to
    /// the built-in curated IEEE OUI table.
    #[must_use]
    pub fn load_optional(path: Option<&Path>) -> Self {
        let mut extra = HashMap::new();
        if let Some(p) = path {
            if let Ok(text) = std::fs::read_to_string(p) {
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    if let Some((prefix, vendor)) = trimmed.split_once(',') {
                        let norm = prefix.trim().replace('-', ":").to_ascii_uppercase();
                        let v = vendor.trim();
                        if norm.len() == 8 && !v.is_empty() {
                            extra.insert(norm, v.to_string());
                        }
                    }
                }
            }
        }
        Self { extra }
    }

    #[must_use]
    pub fn lookup(&self, mac: &str) -> Option<String> {
        let prefix = oui_prefix(mac)?;
        if let Some(v) = self.extra.get(&prefix) {
            return Some(v.clone());
        }
        lookup_vendor(&prefix).or_else(|| {
            if is_locally_administered_mac(mac) {
                Some("Private / Randomized MAC".to_string())
            } else {
                None
            }
        })
    }
}

/// Looks up a hardware vendor from a MAC address or `AA:BB:CC` OUI prefix offline.
#[must_use]
pub fn lookup_vendor(mac_or_prefix: &str) -> Option<String> {
    let norm = normalize_mac(mac_or_prefix);
    let prefix = if norm.len() >= 8 {
        &norm[..8]
    } else {
        return None;
    };

    if let Some((_, vendor)) = BUILTIN_OUI_TABLE.iter().find(|(p, _)| *p == prefix) {
        return Some((*vendor).to_string());
    }
    if norm.len() == 17 && is_locally_administered_mac(&norm) {
        return Some("Private / Randomized MAC".to_string());
    }
    None
}

/// Automatically guesses a friendly device category (`router`, `phone`, `computer`, `tv`,
/// `printer`, `iot`, or `device`) from gateway IP, hostname, and vendor hints.
#[must_use]
pub fn classify_device_kind(
    ip: &str,
    gateway_ip: Option<&str>,
    hostname: Option<&str>,
    vendor: Option<&str>,
) -> String {
    if gateway_ip.is_some_and(|gw| gw == ip) {
        return "router".to_string();
    }

    let host = hostname.unwrap_or_default().to_ascii_lowercase();
    let vend = vendor.unwrap_or_default().to_ascii_lowercase();

    if host.contains("router")
        || host.contains("gateway")
        || host.contains("openwrt")
        || host.contains("fritz")
        || host.contains("unifi")
        || host.contains("deco")
    {
        return "router".to_string();
    }
    if host.contains("iphone")
        || host.contains("ipad")
        || host.contains("android")
        || host.contains("pixel")
        || host.contains("galaxy")
        || host.contains("redmi")
        || host.contains("oneplus")
        || host.contains("phone")
    {
        return "phone".to_string();
    }
    if host.contains("printer")
        || host.contains("laserjet")
        || host.contains("officejet")
        || host.contains("deskjet")
        || host.contains("epson")
        || host.contains("brother")
        || vend.contains("brother")
        || vend.contains("canon")
        || vend.contains("epson")
    {
        return "printer".to_string();
    }
    if host.contains("tv")
        || host.contains("roku")
        || host.contains("chromecast")
        || host.contains("firetv")
        || host.contains("bravia")
        || host.contains("webos")
        || host.contains("appletv")
        || host.contains("playstation")
        || host.contains("xbox")
        || host.contains("nintendo")
        || vend.contains("roku")
        || vend.contains("sonos")
        || vend.contains("nintendo")
    {
        return "tv".to_string();
    }
    if host.contains("esp")
        || host.contains("tuya")
        || host.contains("shelly")
        || host.contains("hue")
        || host.contains("echo")
        || host.contains("nest")
        || host.contains("ring")
        || host.contains("camera")
        || host.contains("cam")
        || host.contains("raspberrypi")
        || vend.contains("espressif")
        || vend.contains("raspberry pi")
        || vend.contains("tuya")
        || vend.contains("philips")
        || vend.contains("amazon")
    {
        return "iot".to_string();
    }
    if host.contains("desktop")
        || host.contains("laptop")
        || host.contains("macbook")
        || host.contains("imac")
        || host.contains("thinkpad")
        || host.contains("workstation")
        || host.contains("pc")
        || host.contains("this pc")
        || vend.contains("intel")
        || vend.contains("dell")
        || vend.contains("lenovo")
        || vend.contains("micro-star")
        || vend.contains("gigabyte")
        || vend.contains("asustek")
        || vend.contains("realtek")
        || vend.contains("microsoft")
        || vend.contains("vmware")
        || vend.contains("virtualbox")
    {
        return "computer".to_string();
    }
    if vend.contains("tp-link")
        || vend.contains("netgear")
        || vend.contains("ubiquiti")
        || vend.contains("cisco")
        || vend.contains("linksys")
        || vend.contains("d-link")
        || vend.contains("mikrotik")
        || vend.contains("zte")
    {
        return "router".to_string();
    }
    if vend.contains("apple")
        || vend.contains("samsung")
        || vend.contains("xiaomi")
        || vend.contains("oneplus")
        || vend.contains("huawei")
        || vend.contains("google")
        || vend.contains("motorola")
        || vend.contains("oppo")
        || vend.contains("vivo")
        || vend.contains("randomized")
    {
        return "phone".to_string();
    }

    "device".to_string()
}

/// Curated offline table of widely-deployed consumer, networking, PC, and IoT IEEE OUI prefixes.
const BUILTIN_OUI_TABLE: &[(&str, &str)] = &[
    // Apple
    ("00:03:93", "Apple"),
    ("00:1C:B3", "Apple"),
    ("00:25:00", "Apple"),
    ("04:0C:CE", "Apple"),
    ("14:10:9F", "Apple"),
    ("28:CF:E9", "Apple"),
    ("3C:07:54", "Apple"),
    ("40:33:1A", "Apple"),
    ("5C:F9:38", "Apple"),
    ("60:F8:1D", "Apple"),
    ("6C:40:08", "Apple"),
    ("78:31:C1", "Apple"),
    ("88:66:A5", "Apple"),
    ("98:01:A7", "Apple"),
    ("A4:83:E7", "Apple"),
    ("AC:BC:32", "Apple"),
    ("BC:52:B7", "Apple"),
    ("C8:2A:14", "Apple"),
    ("D0:03:4B", "Apple"),
    ("DC:A9:04", "Apple"),
    ("E0:AC:CB", "Apple"),
    ("F0:18:98", "Apple"),
    ("F4:5C:89", "Apple"),
    // Samsung
    ("00:12:FB", "Samsung"),
    ("00:1A:8A", "Samsung"),
    ("08:D4:2B", "Samsung"),
    ("10:1D:C0", "Samsung"),
    ("18:3A:2D", "Samsung"),
    ("24:4B:81", "Samsung"),
    ("34:23:BA", "Samsung"),
    ("44:6D:6C", "Samsung"),
    ("50:CC:F8", "Samsung"),
    ("64:B3:10", "Samsung"),
    ("78:47:1D", "Samsung"),
    ("84:25:DB", "Samsung"),
    ("94:35:0A", "Samsung"),
    ("A0:CC:2B", "Samsung"),
    ("B4:3A:28", "Samsung"),
    ("C4:73:1E", "Samsung"),
    ("D0:22:BE", "Samsung"),
    ("E4:7C:F9", "Samsung"),
    ("F4:7B:5E", "Samsung"),
    // Google / Nest
    ("00:1A:11", "Google"),
    ("18:B4:30", "Google Nest"),
    ("3C:5A:B4", "Google"),
    ("54:60:09", "Google"),
    ("64:16:66", "Google Nest"),
    ("94:EB:2C", "Google"),
    ("A4:77:33", "Google"),
    ("D8:6C:63", "Google"),
    ("F4:F5:D8", "Google"),
    // Intel
    ("00:1B:21", "Intel"),
    ("00:21:6A", "Intel"),
    ("18:5E:0F", "Intel"),
    ("34:02:86", "Intel"),
    ("48:51:B7", "Intel"),
    ("5C:E0:C5", "Intel"),
    ("68:05:CA", "Intel"),
    ("7C:7A:91", "Intel"),
    ("80:86:F2", "Intel"),
    ("8C:8D:28", "Intel"),
    ("A0:A8:CD", "Intel"),
    ("B4:B6:76", "Intel"),
    ("C8:5B:76", "Intel"),
    ("D4:3B:04", "Intel"),
    ("E4:B3:18", "Intel"),
    ("F8:94:C2", "Intel"),
    // Realtek / MediaTek / Qualcomm / Broadcom
    ("00:E0:4C", "Realtek"),
    ("52:54:00", "QEMU / KVM"),
    ("00:0A:F5", "Qualcomm"),
    ("00:0C:E7", "MediaTek"),
    ("00:10:18", "Broadcom"),
    ("00:14:22", "Dell"),
    ("18:03:73", "Dell"),
    ("B8:CA:3A", "Dell"),
    ("F8:B1:56", "Dell"),
    // ASUS / ASUSTeK
    ("00:0C:6E", "ASUSTeK"),
    ("04:92:26", "ASUSTeK"),
    ("10:7B:44", "ASUSTeK"),
    ("1C:87:2C", "ASUSTeK"),
    ("2C:FD:A1", "ASUSTeK"),
    ("30:5A:3A", "ASUSTeK"),
    ("40:B0:76", "ASUSTeK"),
    ("50:46:5D", "ASUSTeK"),
    ("60:45:CB", "ASUSTeK"),
    ("70:8B:CD", "ASUSTeK"),
    ("AC:9E:17", "ASUSTeK"),
    ("B0:6E:BF", "ASUSTeK"),
    ("D8:50:E6", "ASUSTeK"),
    ("F0:2F:74", "ASUSTeK"),
    // TP-Link
    ("00:27:19", "TP-Link"),
    ("14:CC:20", "TP-Link"),
    ("18:A6:F7", "TP-Link"),
    ("30:B5:C2", "TP-Link"),
    ("50:C7:BF", "TP-Link"),
    ("54:AF:97", "TP-Link"),
    ("60:E3:27", "TP-Link"),
    ("74:DA:88", "TP-Link"),
    ("98:DA:C4", "TP-Link"),
    ("A0:F3:C1", "TP-Link"),
    ("B0:95:75", "TP-Link"),
    ("C0:25:E9", "TP-Link"),
    ("D8:07:B6", "TP-Link"),
    ("E4:C3:2A", "TP-Link"),
    ("EC:08:6B", "TP-Link"),
    ("F4:F2:6D", "TP-Link"),
    // Netgear / Linksys / Cisco / Ubiquiti / D-Link / MikroTik
    ("00:09:5B", "Netgear"),
    ("20:4E:7F", "Netgear"),
    ("28:C6:8E", "Netgear"),
    ("44:94:FC", "Netgear"),
    ("84:1B:5E", "Netgear"),
    ("A0:40:A0", "Netgear"),
    ("C0:3F:0E", "Netgear"),
    ("E0:46:9A", "Netgear"),
    ("00:14:BF", "Linksys"),
    ("20:AA:4B", "Linksys"),
    ("58:EF:68", "Linksys"),
    ("00:00:0C", "Cisco"),
    ("00:1B:D5", "Cisco"),
    ("04:18:D6", "Ubiquiti"),
    ("18:E8:29", "Ubiquiti"),
    ("24:A4:3C", "Ubiquiti"),
    ("44:D9:E7", "Ubiquiti"),
    ("68:72:51", "Ubiquiti"),
    ("74:83:C2", "Ubiquiti"),
    ("78:8A:20", "Ubiquiti"),
    ("80:2A:A8", "Ubiquiti"),
    ("DC:9F:DB", "Ubiquiti"),
    ("F0:9F:C2", "Ubiquiti"),
    ("00:05:5D", "D-Link"),
    ("1C:7E:E5", "D-Link"),
    ("28:10:7B", "D-Link"),
    ("B8:A3:86", "D-Link"),
    ("00:0C:42", "MikroTik"),
    ("4C:5E:0C", "MikroTik"),
    ("64:D1:54", "MikroTik"),
    ("D4:CA:6D", "MikroTik"),
    // Huawei / ZTE / Xiaomi / OnePlus / OPPO / Motorola
    ("00:18:82", "Huawei"),
    ("00:E0:FC", "Huawei"),
    ("20:F3:A3", "Huawei"),
    ("48:46:FB", "Huawei"),
    ("70:72:3C", "Huawei"),
    ("88:E3:AB", "Huawei"),
    ("C8:D1:5E", "Huawei"),
    ("E0:24:7F", "Huawei"),
    ("00:19:C6", "ZTE"),
    ("20:89:86", "ZTE"),
    ("34:4B:50", "ZTE"),
    ("74:A7:8E", "ZTE"),
    ("0C:1D:AF", "Xiaomi"),
    ("28:6C:07", "Xiaomi"),
    ("34:CE:00", "Xiaomi"),
    ("50:8F:4C", "Xiaomi"),
    ("64:09:80", "Xiaomi"),
    ("78:11:DC", "Xiaomi"),
    ("8C:BE:BE", "Xiaomi"),
    ("98:FA:E3", "Xiaomi"),
    ("C4:0B:CB", "Xiaomi"),
    ("F0:B4:29", "Xiaomi"),
    ("C0:EE:FB", "OnePlus"),
    ("94:65:2D", "OnePlus"),
    ("2C:5B:B8", "OPPO"),
    ("00:0C:E5", "Motorola"),
    ("60:BE:B5", "Motorola"),
    // Microsoft / HP / Lenovo / MSI / Gigabyte / LG / Sony / Nintendo
    ("00:0D:3A", "Microsoft"),
    ("00:15:5D", "Microsoft Hyper-V"),
    ("28:18:78", "Microsoft"),
    ("7C:1E:52", "Microsoft"),
    ("00:17:A4", "HP"),
    ("3C:D9:2B", "HP"),
    ("70:5A:0F", "HP"),
    ("B4:B5:2F", "HP"),
    ("00:09:2D", "Lenovo"),
    ("54:EE:75", "Lenovo"),
    ("98:FA:9B", "Lenovo"),
    ("44:8A:5B", "Micro-Star (MSI)"),
    ("D8:CB:8A", "Micro-Star (MSI)"),
    ("1C:1B:0D", "Gigabyte"),
    ("74:D4:35", "Gigabyte"),
    ("00:1C:62", "LG Electronics"),
    ("34:4D:F7", "LG Electronics"),
    ("A8:23:FE", "LG Electronics"),
    ("00:04:1F", "Sony"),
    ("00:1D:BA", "Sony"),
    ("70:9E:29", "Sony PlayStation"),
    ("A8:E3:EE", "Sony"),
    ("00:1B:EA", "Nintendo"),
    ("7C:BB:8A", "Nintendo"),
    ("98:B6:E9", "Nintendo"),
    // Printers
    ("00:00:48", "Epson"),
    ("00:26:AB", "Epson"),
    ("00:1B:A9", "Brother"),
    ("30:05:5C", "Brother"),
    ("00:00:85", "Canon"),
    ("18:0C:AC", "Canon"),
    // IoT / Smart Home / Streaming / SBC / Virtualization
    ("B8:27:EB", "Raspberry Pi"),
    ("DC:A6:32", "Raspberry Pi"),
    ("E4:5F:01", "Raspberry Pi"),
    ("2C:CF:67", "Raspberry Pi"),
    ("24:0A:C4", "Espressif (ESP32)"),
    ("30:AE:A4", "Espressif (ESP32)"),
    ("5C:CF:7F", "Espressif (ESP8266)"),
    ("84:CC:A8", "Espressif (ESP32)"),
    ("A4:CF:12", "Espressif (ESP32)"),
    ("EC:FA:BC", "Espressif (ESP32)"),
    ("00:FC:8B", "Amazon"),
    ("34:D2:70", "Amazon"),
    ("44:65:0D", "Amazon"),
    ("74:C2:46", "Amazon"),
    ("FC:65:DE", "Amazon"),
    ("B0:A7:37", "Roku"),
    ("D8:31:34", "Roku"),
    ("00:0E:58", "Sonos"),
    ("5C:AA:FD", "Sonos"),
    ("00:17:88", "Philips Hue"),
    ("EC:B5:FA", "Philips Hue"),
    ("00:11:32", "Synology"),
    ("00:08:9B", "QNAP"),
    ("00:0C:29", "VMware"),
    ("00:50:56", "VMware"),
    ("08:00:27", "VirtualBox"),
    ("02:42:AC", "Docker"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_oui_prefix_and_looks_up_vendors_offline() {
        assert_eq!(oui_prefix("a4-83-e7-11-22-33").as_deref(), Some("A4:83:E7"));
        assert_eq!(oui_prefix("invalid"), None);
        assert_eq!(lookup_vendor("a4-83-e7-11-22-33").as_deref(), Some("Apple"));
        assert_eq!(
            lookup_vendor("B8:27:EB:01:02:03").as_deref(),
            Some("Raspberry Pi")
        );
    }

    #[test]
    fn detects_randomized_private_mac_addresses() {
        assert!(is_locally_administered_mac("DA:11:22:33:44:55"));
        assert!(!is_locally_administered_mac("A4:83:E7:11:22:33"));
        assert_eq!(
            lookup_vendor("DA:11:22:33:44:55").as_deref(),
            Some("Private / Randomized MAC")
        );
    }

    #[test]
    fn classifies_common_lan_device_kinds() {
        assert_eq!(
            classify_device_kind("192.168.1.1", Some("192.168.1.1"), None, Some("TP-Link")),
            "router"
        );
        assert_eq!(
            classify_device_kind(
                "192.168.1.22",
                Some("192.168.1.1"),
                Some("iPhone-15"),
                Some("Apple")
            ),
            "phone"
        );
        assert_eq!(
            classify_device_kind(
                "192.168.1.50",
                Some("192.168.1.1"),
                Some("esp32-lamp"),
                Some("Espressif (ESP32)")
            ),
            "iot"
        );
    }
}
