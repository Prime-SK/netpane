//! Native Windows Local Network (Things tab) device scanner using Win32 IP Helper
//! (`GetAdaptersAddresses`, `GetIpNetTable`, `SendARP`) and offline IEEE OUI vendor lookup.

use std::collections::HashMap;
use std::net::Ipv4Addr;

use chrono::Utc;
use netpane_core_model::LanDevice;
use netpane_lan_scanner::{classify_device_kind, lookup_vendor};

#[derive(Debug, Clone, Default)]
pub struct LanScanResult {
    pub gateway_ip: Option<String>,
    pub gateway_mac: Option<String>,
    pub local_ip: Option<String>,
    pub devices: Vec<LanDevice>,
}

/// Scans the active local subnet.
///
/// When `active_sweep` is `false`, reads the instant Windows ARP neighbor cache + local adapter.
/// When `active_sweep` is `true`, sends a bounded parallel Layer-2 `SendARP` probe across the
/// local `/24` subnet (max 254 hosts) first so idle phones/TVs/IoT devices appear immediately.
#[cfg(windows)]
#[must_use]
pub fn scan_local_network(active_sweep: bool) -> LanScanResult {
    let now = Utc::now();
    let iface = detect_active_ipv4_interface();

    if active_sweep {
        if let Some(ref info) = iface {
            sweep_subnet_arp(info.local_ip, info.prefix_len, info.gateway_ip);
        }
    }

    let mut by_mac: HashMap<String, LanDevice> = HashMap::new();
    let gateway_ip_str = iface
        .as_ref()
        .and_then(|i| i.gateway_ip.map(|ip| ip.to_string()));
    let mut gateway_mac: Option<String> = None;

    // 1. Include this PC's own active network adapter
    if let Some(ref info) = iface {
        if let Some(ref local_mac) = info.local_mac {
            let host_name = std::env::var("COMPUTERNAME")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .map(|n| format!("{n} (This PC)"))
                .or_else(|| Some("This PC".to_string()));
            let vendor = lookup_vendor(local_mac).or_else(|| {
                let d = info.description.trim();
                if d.is_empty() {
                    None
                } else {
                    Some(d.to_string())
                }
            });
            by_mac.insert(
                local_mac.clone(),
                LanDevice {
                    mac_addr: local_mac.clone(),
                    ip_addr: info.local_ip.to_string(),
                    hostname: host_name,
                    vendor,
                    custom_name: None,
                    device_kind: Some("computer".to_string()),
                    first_seen_at: now,
                    last_seen_at: now,
                    is_online: true,
                },
            );
        }
    }

    // 2. Read live Windows IPv4 ARP table
    let arp_entries = read_windows_arp_table(iface.as_ref().map(|i| i.if_index));
    for (ip, mac) in arp_entries {
        if is_ignored_lan_ip(ip) || is_ignored_mac(&mac) {
            continue;
        }
        let ip_str = ip.to_string();
        if gateway_ip_str.as_deref() == Some(ip_str.as_str()) {
            gateway_mac = Some(mac.clone());
        }

        let vendor = lookup_vendor(&mac);
        let hostname = if active_sweep {
            reverse_resolve_local_name(ip)
        } else {
            None
        };
        let kind = classify_device_kind(
            &ip_str,
            gateway_ip_str.as_deref(),
            hostname.as_deref(),
            vendor.as_deref(),
        );

        by_mac.entry(mac.clone()).or_insert_with(|| LanDevice {
            mac_addr: mac,
            ip_addr: ip_str,
            hostname,
            vendor,
            custom_name: None,
            device_kind: Some(kind),
            first_seen_at: now,
            last_seen_at: now,
            is_online: true,
        });
    }

    // If gateway MAC wasn't already in ARP cache, issue a single fast SendARP for the gateway
    if gateway_mac.is_none() {
        if let Some(ref info) = iface {
            if let Some(gw_ip) = info.gateway_ip {
                if let Some(mac) = send_arp_single(gw_ip, info.local_ip) {
                    if !is_ignored_mac(&mac) {
                        gateway_mac = Some(mac.clone());
                        let vendor = lookup_vendor(&mac);
                        by_mac.entry(mac.clone()).or_insert_with(|| LanDevice {
                            mac_addr: mac,
                            ip_addr: gw_ip.to_string(),
                            hostname: None,
                            vendor,
                            custom_name: None,
                            device_kind: Some("router".to_string()),
                            first_seen_at: now,
                            last_seen_at: now,
                            is_online: true,
                        });
                    }
                }
            }
        }
    }

    let mut devices: Vec<LanDevice> = by_mac.into_values().collect();
    devices.sort_by(|a, b| a.ip_addr.cmp(&b.ip_addr));

    LanScanResult {
        gateway_ip: gateway_ip_str,
        gateway_mac,
        local_ip: iface.map(|i| i.local_ip.to_string()),
        devices,
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn scan_local_network(_active_sweep: bool) -> LanScanResult {
    LanScanResult::default()
}

#[cfg(windows)]
#[derive(Debug, Clone)]
struct ActiveIpv4Interface {
    if_index: u32,
    local_ip: Ipv4Addr,
    prefix_len: u8,
    local_mac: Option<String>,
    description: String,
    gateway_ip: Option<Ipv4Addr>,
}

#[cfg(windows)]
fn detect_active_ipv4_interface() -> Option<ActiveIpv4Interface> {
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
        GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_INCLUDE_GATEWAYS;

    // SAFETY: Standard two-call Win32 buffer sizing for `GetAdaptersAddresses`.
    unsafe {
        let mut size = 16_384u32;
        let mut buf = vec![0u8; size as usize];
        let mut rc = GetAdaptersAddresses(
            u32::from(AF_INET.0),
            flags,
            None,
            Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
            &mut size,
        );
        if rc == ERROR_BUFFER_OVERFLOW.0 {
            buf.resize(size as usize, 0);
            rc = GetAdaptersAddresses(
                u32::from(AF_INET.0),
                flags,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut size,
            );
        }
        if rc != 0 {
            return None;
        }

        let mut best: Option<(u32, ActiveIpv4Interface)> = None;
        let mut ptr = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !ptr.is_null() {
            let a = &*ptr;
            if a.OperStatus == IfOperStatusUp && a.IfType != 24 && !a.FirstGatewayAddress.is_null()
            {
                let mut local_ip = None;
                let mut prefix_len = 24u8;
                let mut uptr = a.FirstUnicastAddress;
                while !uptr.is_null() {
                    let u = &*uptr;
                    let sa = u.Address.lpSockaddr;
                    if !sa.is_null() && (*sa).sa_family == AF_INET {
                        let sin = &*(sa.cast::<SOCKADDR_IN>());
                        let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                        let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
                        if !ip.is_loopback() && !ip.is_link_local() {
                            local_ip = Some(ip);
                            prefix_len = u.OnLinkPrefixLength;
                            break;
                        }
                    }
                    uptr = u.Next;
                }

                let gw_sa = (*a.FirstGatewayAddress).Address.lpSockaddr;
                let gateway_ip = if !gw_sa.is_null() && (*gw_sa).sa_family == AF_INET {
                    let sin = &*(gw_sa.cast::<SOCKADDR_IN>());
                    let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                    Some(Ipv4Addr::new(b[0], b[1], b[2], b[3]))
                } else {
                    None
                };

                let local_mac = if a.PhysicalAddressLength == 6 {
                    Some(format_mac(&a.PhysicalAddress[..6]))
                } else {
                    None
                };

                let description = if !a.Description.is_null() {
                    a.Description.to_string().unwrap_or_default()
                } else {
                    String::new()
                };

                if let Some(ip) = local_ip {
                    let metric = a.Ipv4Metric;
                    let take = best.as_ref().is_none_or(|(m, _)| metric < *m);
                    if take {
                        best = Some((
                            metric,
                            ActiveIpv4Interface {
                                if_index: a.Anonymous1.Anonymous.IfIndex,
                                local_ip: ip,
                                prefix_len,
                                local_mac,
                                description,
                                gateway_ip,
                            },
                        ));
                    }
                }
            }
            ptr = a.Next;
        }
        best.map(|(_, info)| info)
    }
}

#[cfg(windows)]
fn read_windows_arp_table(preferred_if: Option<u32>) -> Vec<(Ipv4Addr, String)> {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetIpNetTable, MIB_IPNETROW_LH, MIB_IPNETTABLE,
    };

    // SAFETY: Standard two-call Win32 `GetIpNetTable` buffer allocation and bounded slice read.
    unsafe {
        let mut size = 0u32;
        let rc = GetIpNetTable(None, &mut size, false);
        if rc != ERROR_INSUFFICIENT_BUFFER.0 && rc != 0 {
            return Vec::new();
        }
        if size < std::mem::size_of::<MIB_IPNETTABLE>() as u32 {
            return Vec::new();
        }

        let mut buf = vec![0u8; size as usize];
        let table_ptr = buf.as_mut_ptr().cast::<MIB_IPNETTABLE>();
        if GetIpNetTable(Some(table_ptr), &mut size, true) != 0 {
            return Vec::new();
        }

        let count = (*table_ptr).dwNumEntries as usize;
        let header_offset = std::mem::offset_of!(MIB_IPNETTABLE, table);
        let max_rows =
            (buf.len().saturating_sub(header_offset)) / std::mem::size_of::<MIB_IPNETROW_LH>();
        let safe_count = count.min(max_rows);
        let rows = std::slice::from_raw_parts((*table_ptr).table.as_ptr(), safe_count);

        let mut out = Vec::new();
        for row in rows {
            if let Some(if_idx) = preferred_if {
                if row.dwIndex != if_idx {
                    continue;
                }
            }
            // MIB_IPNET_TYPE: 3 = Dynamic, 4 = Static (ignore 1 = Other / 2 = Invalid)
            let row_type = row.Anonymous.dwType;
            if row_type != 3 && row_type != 4 {
                continue;
            }
            if row.dwPhysAddrLen != 6 {
                continue;
            }
            let b = row.dwAddr.to_ne_bytes();
            let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
            let mac = format_mac(&row.bPhysAddr[..6]);
            out.push((ip, mac));
        }
        out
    }
}

#[cfg(windows)]
fn send_arp_single(dest_ip: Ipv4Addr, src_ip: Ipv4Addr) -> Option<String> {
    use windows::Win32::NetworkManagement::IpHelper::SendARP;

    let dest = u32::from_ne_bytes(dest_ip.octets());
    let src = u32::from_ne_bytes(src_ip.octets());
    let mut mac = [0u8; 6];
    let mut len = 6u32;

    // SAFETY: `mac` is a 6-byte stack buffer matching `len = 6`; Win32 `SendARP` writes at most `len` bytes.
    let rc = unsafe { SendARP(dest, src, mac.as_mut_ptr().cast(), &mut len) };
    if rc == 0 && len == 6 {
        Some(format_mac(&mac))
    } else {
        None
    }
}

/// Issues a fast, polite parallel Layer-2 `SendARP` sweep over at most a `/24` local block
/// around `local_ip` so idle devices respond and populate the OS ARP table cleanly.
#[cfg(windows)]
fn sweep_subnet_arp(local_ip: Ipv4Addr, prefix_len: u8, gateway_ip: Option<Ipv4Addr>) {
    let effective_prefix = prefix_len.clamp(24, 30);
    let mask: u32 = !0u32 << (32 - effective_prefix);
    let net_base = u32::from(local_ip) & mask;
    let host_count = (1u32 << (32 - effective_prefix)).saturating_sub(2).min(254);

    let mut targets: Vec<Ipv4Addr> = Vec::with_capacity(host_count as usize + 1);
    if let Some(gw) = gateway_ip {
        targets.push(gw);
    }
    for host in 1..=host_count {
        let candidate = Ipv4Addr::from(net_base | host);
        if candidate != local_ip && Some(candidate) != gateway_ip {
            targets.push(candidate);
        }
    }

    let chunk_size = targets.len().div_ceil(16).max(1);
    std::thread::scope(|scope| {
        for chunk in targets.chunks(chunk_size) {
            scope.spawn(move || {
                for &target in chunk {
                    let _ = send_arp_single(target, local_ip);
                }
            });
        }
    });
}

#[cfg(windows)]
fn reverse_resolve_local_name(ip: Ipv4Addr) -> Option<String> {
    use windows::Win32::Networking::WinSock::{
        getnameinfo, socklen_t, AF_INET, NI_NAMEREQD, SOCKADDR, SOCKADDR_IN,
    };

    let mut sin = SOCKADDR_IN {
        sin_family: AF_INET,
        ..Default::default()
    };
    sin.sin_addr.S_un.S_addr = u32::from_ne_bytes(ip.octets());

    let mut host_buf = [0u8; 256];
    // SAFETY: `sin` is an initialized `SOCKADDR_IN` passed with its exact struct size; `host_buf`
    // is a writable 256-byte buffer null-terminated by `getnameinfo` on success.
    let rc = unsafe {
        getnameinfo(
            (&raw const sin).cast::<SOCKADDR>(),
            socklen_t(std::mem::size_of::<SOCKADDR_IN>() as i32),
            Some(&mut host_buf),
            None,
            NI_NAMEREQD as i32,
        )
    };
    if rc != 0 {
        return None;
    }
    let nul = host_buf
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(host_buf.len());
    let name = String::from_utf8_lossy(&host_buf[..nul]).trim().to_string();
    if name.is_empty() || name == ip.to_string() {
        None
    } else {
        Some(name)
    }
}

fn format_mac(bytes: &[u8]) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5]
    )
}

fn is_ignored_lan_ip(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_link_local()
        || o[3] == 255
        || o[3] == 0
}

fn is_ignored_mac(mac: &str) -> bool {
    mac == "00:00:00:00:00:00"
        || mac == "FF:FF:FF:FF:FF:FF"
        || mac.starts_with("01:00:5E")
        || mac.starts_with("33:33:")
}
