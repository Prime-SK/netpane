//! Thread-safe DNS hostname cache fed by Windows ETW (`Microsoft-Windows-DNS-Client` Event 3008)
//! and periodic local Windows DNS resolver cache snapshots.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::RwLock;

#[derive(Debug, Default)]
pub struct DnsCache {
    entries: RwLock<HashMap<IpAddr, String>>,
}

impl DnsCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, ip: IpAddr, hostname: String) {
        let cleaned = hostname.trim().trim_end_matches('.').to_ascii_lowercase();
        if cleaned.is_empty() {
            return;
        }
        if let Ok(mut map) = self.entries.write() {
            // Cap size cleanly so long-running daemon stays bounded in RAM
            if map.len() > 25_000 {
                map.clear();
            }
            map.insert(ip, cleaned);
        }
    }

    #[must_use]
    pub fn lookup(&self, ip: IpAddr) -> Option<String> {
        self.entries
            .read()
            .ok()
            .and_then(|map| map.get(&ip).cloned())
    }

    /// Refreshes local hostname mappings from the Windows OS DNS resolver cache without
    /// generating any network traffic (runs silently with `CREATE_NO_WINDOW`).
    #[cfg(windows)]
    pub fn refresh_from_windows_cache(&self) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let output = std::process::Command::new("ipconfig")
            .arg("/displaydns")
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for (ip, host) in parse_ipconfig_displaydns(&text) {
                    self.insert(ip, host);
                }
            }
        }
    }

    #[cfg(not(windows))]
    pub fn refresh_from_windows_cache(&self) {}
}

/// Parses `Microsoft-Windows-DNS-Client` Event ID `3008` binary `UserData`.
///
/// Layout:
/// - `QueryName`: null-terminated UTF-16LE string
/// - `QueryType`: u32 LE
/// - `QueryOptions`: u64 LE
/// - `QueryStatus`: u32 LE (0 == success)
/// - `QueryResults`: null-terminated UTF-16LE string (`;` separated answers)
#[must_use]
pub fn parse_dns_3008_payload(data: &[u8]) -> Option<(String, Vec<IpAddr>)> {
    let (query_name, offset) = read_utf16_nul(data, 0)?;
    if query_name.is_empty() {
        return None;
    }

    // QueryType (4) + QueryOptions (8) + QueryStatus (4) = 16 bytes
    if offset + 16 > data.len() {
        return None;
    }
    let status_bytes: [u8; 4] = data[offset + 12..offset + 16].try_into().ok()?;
    let status = u32::from_le_bytes(status_bytes);
    if status != 0 {
        return None;
    }

    let (results_str, _) = read_utf16_nul(data, offset + 16)?;
    let mut ips = Vec::new();
    for token in results_str.split(';') {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.starts_with("type:") {
            continue;
        }
        if let Some(ip) = parse_etw_ip_token(trimmed) {
            ips.push(ip);
        }
    }

    if ips.is_empty() {
        None
    } else {
        Some((query_name, ips))
    }
}

fn read_utf16_nul(data: &[u8], start: usize) -> Option<(String, usize)> {
    let mut units = Vec::new();
    let mut pos = start;
    while pos + 2 <= data.len() {
        let unit = u16::from_le_bytes([data[pos], data[pos + 1]]);
        pos += 2;
        if unit == 0 {
            return Some((String::from_utf16_lossy(&units), pos));
        }
        units.push(unit);
    }
    None
}

fn parse_etw_ip_token(token: &str) -> Option<IpAddr> {
    if let Some(stripped) = token.strip_prefix("::ffff:") {
        if let Ok(v4) = stripped.parse::<Ipv4Addr>() {
            return Some(IpAddr::V4(v4));
        }
    }
    if let Ok(v4) = token.parse::<Ipv4Addr>() {
        return Some(IpAddr::V4(v4));
    }
    if let Ok(v6) = token.parse::<Ipv6Addr>() {
        return Some(v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4));
    }
    None
}

/// Parses `ipconfig /displaydns` output into `(IpAddr, hostname)` pairs.
#[must_use]
pub fn parse_ipconfig_displaydns(output: &str) -> Vec<(IpAddr, String)> {
    let mut pairs = Vec::new();
    let mut current_name: Option<String> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if let Some((_, val)) = line.split_once(':') {
            let val = val.trim();
            if line.starts_with("Record Name") {
                current_name = Some(val.to_string());
            } else if (line.starts_with("A (Host) Record") || line.starts_with("AAAA Record"))
                && current_name.is_some()
            {
                if let Ok(ip) = val.parse::<IpAddr>() {
                    if let Some(name) = &current_name {
                        pairs.push((ip, name.clone()));
                    }
                }
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_utf16_nul(buf: &mut Vec<u8>, s: &str) {
        for u in s.encode_utf16() {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        buf.extend_from_slice(&0u16.to_le_bytes());
    }

    #[test]
    fn parses_dns_3008_userdata_payload() {
        let mut payload = Vec::new();
        push_utf16_nul(&mut payload, "api.github.com");
        payload.extend_from_slice(&1u32.to_le_bytes()); // QueryType A
        payload.extend_from_slice(&0u64.to_le_bytes()); // QueryOptions
        payload.extend_from_slice(&0u32.to_le_bytes()); // QueryStatus = 0
        push_utf16_nul(&mut payload, "type: 5 github.com;::ffff:140.82.121.6;");

        let parsed = parse_dns_3008_payload(&payload);
        assert_eq!(
            parsed,
            Some((
                "api.github.com".to_string(),
                vec![IpAddr::V4(Ipv4Addr::new(140, 82, 121, 6))]
            ))
        );
    }

    #[test]
    fn parses_ipconfig_displaydns_blocks() {
        let sample = r#"
    storage.googleapis.com
    ----------------------------------------
    Record Name . . . . . : storage.googleapis.com
    Record Type . . . . . : 1
    A (Host) Record . . . : 142.250.190.46
"#;
        let parsed = parse_ipconfig_displaydns(sample);
        assert_eq!(
            parsed,
            vec![(
                IpAddr::V4(Ipv4Addr::new(142, 250, 190, 46)),
                "storage.googleapis.com".to_string()
            )]
        );
    }
}
