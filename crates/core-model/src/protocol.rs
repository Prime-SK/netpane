use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// High-level traffic protocol category with human-friendly descriptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolKind {
    Https,
    Http,
    Dns,
    Mdns,
    Ssdp,
    NetBios,
    Dhcp,
    Stun,
    Ntp,
    Quic,
    Ssh,
    Rdp,
    Smb,
    Other,
}

impl ProtocolKind {
    /// Human-readable label shown in the Usage -> Traffic Type column.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Https => "Hypertext Transfer Protocol over SSL/TLS (HTTPS)",
            Self::Http => "Hypertext Transfer Protocol (HTTP)",
            Self::Dns => "Domain Name System (DNS)",
            Self::Mdns => "Multicast DNS (mDNS)",
            Self::Ssdp => "Simple Service Discovery Protocol (SSDP / UPnP)",
            Self::NetBios => "NetBIOS Name Service",
            Self::Dhcp => "Bootstrap / DHCP Protocol",
            Self::Stun => "Session Traversal Utilities for NAT (STUN)",
            Self::Ntp => "Network Time Protocol (NTP)",
            Self::Quic => "QUIC / HTTP3 Encrypted Transport",
            Self::Ssh => "Secure Shell (SSH)",
            Self::Rdp => "Remote Desktop Protocol (RDP)",
            Self::Smb => "Server Message Block (SMB / File Sharing)",
            Self::Other => "Other",
        }
    }

    /// Short compact badge label for tight spaces in the Graph panel.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Https => "HTTPS",
            Self::Http => "HTTP",
            Self::Dns => "DNS",
            Self::Mdns => "mDNS",
            Self::Ssdp => "SSDP",
            Self::NetBios => "NetBIOS",
            Self::Dhcp => "DHCP",
            Self::Stun => "STUN",
            Self::Ntp => "NTP",
            Self::Quic => "QUIC",
            Self::Ssh => "SSH",
            Self::Rdp => "RDP",
            Self::Smb => "SMB",
            Self::Other => "Other",
        }
    }
}

/// Classifies a transport layer (TCP/UDP) port pair into a human-friendly protocol kind.
#[must_use]
pub const fn classify_port(is_udp: bool, remote_port: u16) -> ProtocolKind {
    match (is_udp, remote_port) {
        (false, 443) => ProtocolKind::Https,
        (true, 443) => ProtocolKind::Quic,
        (false, 80 | 8080) => ProtocolKind::Http,
        (_, 53 | 853) => ProtocolKind::Dns,
        (true, 5353) => ProtocolKind::Mdns,
        (true, 1900) => ProtocolKind::Ssdp,
        (_, 137..=139) => ProtocolKind::NetBios,
        (true, 67 | 68) => ProtocolKind::Dhcp,
        (true, 3478 | 19302) => ProtocolKind::Stun,
        (true, 123) => ProtocolKind::Ntp,
        (false, 22) => ProtocolKind::Ssh,
        (_, 3389) => ProtocolKind::Rdp,
        (false, 445) => ProtocolKind::Smb,
        _ => ProtocolKind::Other,
    }
}

/// Returns `true` if `ip` belongs to local / LAN address space rather than public WAN.
#[must_use]
pub const fn is_lan_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_lan_v4(v4),
        IpAddr::V6(v6) => is_lan_v6(v6),
    }
}

const fn is_lan_v4(ip: Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_unspecified()
}

const fn is_lan_v6(ip: Ipv6Addr) -> bool {
    let seg0 = ip.segments()[0];
    let is_unique_local = (seg0 & 0xfe00) == 0xfc00;
    let is_link_local = (seg0 & 0xffc0) == 0xfe80;
    ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() || is_unique_local || is_link_local
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_lan_and_wan_addresses() {
        assert!(is_lan_ip(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 42))));
        assert!(is_lan_ip(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))));
        assert!(is_lan_ip(IpAddr::V4(Ipv4Addr::new(224, 0, 0, 251))));
        assert!(!is_lan_ip(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))));
        assert!(!is_lan_ip(IpAddr::V4(Ipv4Addr::new(142, 250, 190, 46))));
    }

    #[test]
    fn classifies_common_ports() {
        assert_eq!(classify_port(false, 443), ProtocolKind::Https);
        assert_eq!(classify_port(true, 443), ProtocolKind::Quic);
        assert_eq!(classify_port(true, 5353), ProtocolKind::Mdns);
        assert_eq!(classify_port(true, 1900), ProtocolKind::Ssdp);
        assert_eq!(classify_port(false, 54321), ProtocolKind::Other);
    }
}
