//! Active Windows network detection (`INetworkListManager` + `GetAdaptersAddresses`)
//! so Netpane tags every traffic bucket with the exact Wi-Fi SSID or Ethernet network profile
//! and exposes full adapter details (Description, IP, Gateway, MAC, DNS, Link Speed) for Things.

use netpane_core_model::{ActiveNetworkInfo, NetworkAdapterKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedNetwork {
    pub network_key: String,
    pub display_name: String,
    pub adapter_kind: NetworkAdapterKind,
    pub gateway_mac: Option<String>,
    pub details: ActiveNetworkInfo,
}

/// Detects the primary currently connected Windows network (Wi-Fi SSID or Ethernet profile)
/// along with rich adapter diagnostics (description, IPs, gateway, MAC, DNS, link speed).
#[cfg(windows)]
#[must_use]
pub fn detect_active_network() -> Option<DetectedNetwork> {
    let adapter_info = detect_primary_adapter();
    let nlm_name = query_nlm_connected_name();

    let adapter = adapter_info.unwrap_or_default();

    let display_name = nlm_name.filter(|s| !s.trim().is_empty()).or_else(|| {
        if !adapter.friendly_name.trim().is_empty() {
            Some(adapter.friendly_name.clone())
        } else {
            None
        }
    })?;

    let clean_name = display_name.trim().to_string();
    let kind_slug = match adapter.kind {
        NetworkAdapterKind::Wifi => "wifi",
        NetworkAdapterKind::Ethernet => "ethernet",
        NetworkAdapterKind::Cellular => "cellular",
        NetworkAdapterKind::Other => "other",
    };
    let network_key = format!("{kind_slug}:{}", clean_name.to_ascii_lowercase());

    let details = ActiveNetworkInfo {
        network_name: clean_name.clone(),
        adapter_name: adapter.friendly_name,
        adapter_description: adapter.description,
        adapter_kind: adapter.kind,
        mac_addr: adapter.mac_addr,
        ipv4_addr: adapter.ipv4_addr,
        prefix_len: adapter.prefix_len,
        ipv6_addr: adapter.ipv6_addr,
        gateway_ip: adapter.gateway_ip.clone(),
        dns_servers: adapter.dns_servers,
        link_speed_mbps: adapter.link_speed_mbps,
    };

    Some(DetectedNetwork {
        network_key,
        display_name: clean_name,
        adapter_kind: adapter.kind,
        gateway_mac: adapter.gateway_ip,
        details,
    })
}

#[cfg(not(windows))]
#[must_use]
pub fn detect_active_network() -> Option<DetectedNetwork> {
    None
}

#[cfg(windows)]
#[derive(Debug)]
struct PrimaryAdapterInfo {
    kind: NetworkAdapterKind,
    friendly_name: String,
    description: String,
    mac_addr: Option<String>,
    ipv4_addr: Option<String>,
    prefix_len: Option<u8>,
    ipv6_addr: Option<String>,
    gateway_ip: Option<String>,
    dns_servers: Vec<String>,
    link_speed_mbps: Option<u64>,
}

#[cfg(windows)]
impl Default for PrimaryAdapterInfo {
    fn default() -> Self {
        Self {
            kind: NetworkAdapterKind::Other,
            friendly_name: String::new(),
            description: String::new(),
            mac_addr: None,
            ipv4_addr: None,
            prefix_len: None,
            ipv6_addr: None,
            gateway_ip: None,
            dns_servers: Vec::new(),
            link_speed_mbps: None,
        }
    }
}

#[cfg(windows)]
fn query_nlm_connected_name() -> Option<String> {
    use windows::Win32::Networking::NetworkListManager::{
        INetwork, INetworkListManager, NetworkListManager, NLM_ENUM_NETWORK_CONNECTED,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    // SAFETY: Initializes COM on the current blocking thread, enumerates connected NLM
    // networks using smart COM interfaces that release on Drop, then balances `CoUninitialize`.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> Option<String> {
            let mgr: INetworkListManager =
                CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
            let enum_nets = mgr.GetNetworks(NLM_ENUM_NETWORK_CONNECTED).ok()?;

            let mut fallback_name: Option<String> = None;
            loop {
                let mut arr: [Option<INetwork>; 1] = [None];
                let mut fetched = 0u32;
                if enum_nets.Next(&mut arr, Some(&mut fetched)).is_err() || fetched == 0 {
                    break;
                }
                let Some(net) = arr[0].take() else {
                    break;
                };
                let Ok(bstr_name) = net.GetName() else {
                    continue;
                };
                let name = bstr_name.to_string().trim().to_string();
                if name.is_empty() {
                    continue;
                }
                let has_internet = net
                    .IsConnectedToInternet()
                    .map(|b| b.as_bool())
                    .unwrap_or(false);
                if has_internet {
                    return Some(name);
                }
                if fallback_name.is_none() {
                    fallback_name = Some(name);
                }
            }
            fallback_name
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(windows)]
fn detect_primary_adapter() -> Option<PrimaryAdapterInfo> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
        GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
    };

    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_INCLUDE_GATEWAYS;

    // SAFETY: Standard two-call Win32 buffer sizing for `GetAdaptersAddresses`.
    unsafe {
        let mut size = 16_384u32;
        let mut buf = vec![0u8; size as usize];
        let mut rc = GetAdaptersAddresses(
            u32::from(AF_UNSPEC.0),
            flags,
            None,
            Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
            &mut size,
        );
        if rc == ERROR_BUFFER_OVERFLOW.0 {
            buf.resize(size as usize, 0);
            rc = GetAdaptersAddresses(
                u32::from(AF_UNSPEC.0),
                flags,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut size,
            );
        }
        if rc != 0 {
            return None;
        }

        let mut best: Option<(u32, PrimaryAdapterInfo)> = None;
        let mut ptr = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !ptr.is_null() {
            let a = &*ptr;
            if a.OperStatus == IfOperStatusUp && a.IfType != 24 && !a.FirstGatewayAddress.is_null()
            {
                let friendly_name = if !a.FriendlyName.is_null() {
                    a.FriendlyName.to_string().unwrap_or_default()
                } else {
                    String::new()
                };
                let description = if !a.Description.is_null() {
                    a.Description.to_string().unwrap_or_default()
                } else {
                    String::new()
                };
                let kind = match a.IfType {
                    71 => NetworkAdapterKind::Wifi,
                    6 => NetworkAdapterKind::Ethernet,
                    243 | 244 => NetworkAdapterKind::Cellular,
                    _ => NetworkAdapterKind::Other,
                };
                let mac_addr = if a.PhysicalAddressLength == 6 {
                    let b = &a.PhysicalAddress[..6];
                    Some(format!(
                        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
                        b[0], b[1], b[2], b[3], b[4], b[5]
                    ))
                } else {
                    None
                };

                let mut ipv4_addr = None;
                let mut prefix_len = None;
                let mut ipv6_addr = None;
                let mut uptr = a.FirstUnicastAddress;
                while !uptr.is_null() {
                    let u = &*uptr;
                    let sa = u.Address.lpSockaddr;
                    if !sa.is_null() {
                        if (*sa).sa_family == AF_INET && ipv4_addr.is_none() {
                            let sin = &*(sa.cast::<SOCKADDR_IN>());
                            let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                            let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
                            if !ip.is_loopback() && !ip.is_link_local() {
                                ipv4_addr = Some(ip.to_string());
                                prefix_len = Some(u.OnLinkPrefixLength);
                            }
                        } else if (*sa).sa_family == AF_INET6 && ipv6_addr.is_none() {
                            let sin6 = &*(sa.cast::<SOCKADDR_IN6>());
                            let ip6 = Ipv6Addr::from(sin6.sin6_addr.u.Byte);
                            let s = ip6.to_string();
                            if !ip6.is_loopback() && !s.starts_with("fe80:") {
                                ipv6_addr = Some(s);
                            }
                        }
                    }
                    uptr = u.Next;
                }

                let mut gateway_ip = None;
                let mut gptr = a.FirstGatewayAddress;
                while !gptr.is_null() {
                    let g = &*gptr;
                    let sa = g.Address.lpSockaddr;
                    if !sa.is_null() && (*sa).sa_family == AF_INET {
                        let sin = &*(sa.cast::<SOCKADDR_IN>());
                        let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                        gateway_ip =
                            Some(IpAddr::V4(Ipv4Addr::new(b[0], b[1], b[2], b[3])).to_string());
                        break;
                    }
                    gptr = g.Next;
                }

                let mut dns_servers = Vec::new();
                let mut dptr = a.FirstDnsServerAddress;
                while !dptr.is_null() {
                    let d = &*dptr;
                    let sa = d.Address.lpSockaddr;
                    if !sa.is_null() {
                        if (*sa).sa_family == AF_INET {
                            let sin = &*(sa.cast::<SOCKADDR_IN>());
                            let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                            dns_servers.push(Ipv4Addr::new(b[0], b[1], b[2], b[3]).to_string());
                        } else if (*sa).sa_family == AF_INET6 {
                            let sin6 = &*(sa.cast::<SOCKADDR_IN6>());
                            let s = Ipv6Addr::from(sin6.sin6_addr.u.Byte).to_string();
                            if !s.starts_with("fec0:") {
                                dns_servers.push(s);
                            }
                        }
                    }
                    dptr = d.Next;
                }
                dns_servers.dedup();

                let link_speed_mbps = if a.TransmitLinkSpeed > 0 && a.TransmitLinkSpeed != u64::MAX
                {
                    let mbps = a.TransmitLinkSpeed / 1_000_000;
                    if mbps > 0 {
                        Some(mbps)
                    } else {
                        None
                    }
                } else {
                    None
                };

                let metric = a.Ipv4Metric;
                let take = best.as_ref().is_none_or(|(m, _)| metric < *m);
                if take {
                    best = Some((
                        metric,
                        PrimaryAdapterInfo {
                            kind,
                            friendly_name,
                            description,
                            mac_addr,
                            ipv4_addr,
                            prefix_len,
                            ipv6_addr,
                            gateway_ip,
                            dns_servers,
                            link_speed_mbps,
                        },
                    ));
                }
            }
            ptr = a.Next;
        }

        best.map(|(_, info)| info)
    }
}
