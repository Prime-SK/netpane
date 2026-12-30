//! Local network (Things tab) device discovery and offline IEEE OUI vendor lookup.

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
    if parts.len() == 6 && parts.iter().all(|p| p.len() == 2) {
        Some(format!("{}:{}:{}", parts[0], parts[1], parts[2]))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_oui_prefix_cleanly() {
        assert_eq!(oui_prefix("a4-83-e7-11-22-33").as_deref(), Some("A4:83:E7"));
        assert_eq!(oui_prefix("invalid"), None);
    }
}
