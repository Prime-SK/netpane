//! Active Windows network detection (`INetworkListManager` + `GetAdaptersAddresses`)
//! so Netpane tags every traffic bucket with the exact Wi-Fi SSID or Ethernet network profile.

use netpane_core_model::NetworkAdapterKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedNetwork {
    pub network_key: String,
    pub display_name: String,
    pub adapter_kind: NetworkAdapterKind,
    pub gateway_mac: Option<String>,
}

/// Detects the primary currently connected Windows network (Wi-Fi SSID or Ethernet profile).
#[cfg(windows)]
#[must_use]
pub fn detect_active_network() -> Option<DetectedNetwork> {
    let adapter_info = detect_primary_adapter();
    let nlm_name = query_nlm_connected_name();

    let (adapter_kind, adapter_friendly, gateway_ip) = adapter_info.unwrap_or((
        NetworkAdapterKind::Other,
        String::new(),
        None,
    ));

    let display_name = nlm_name
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            if !adapter_friendly.trim().is_empty() {
                Some(adapter_friendly.clone())
            } else {
                None
            }
        })?;

    // Build a stable key combining profile name & adapter kind so Wi-Fi and Ethernet
    // can be tracked cleanly and optionally grouped under one shared custom name.
    let kind_slug = match adapter_kind {
        NetworkAdapterKind::Wifi => "wifi",
        NetworkAdapterKind::Ethernet => "ethernet",
        NetworkAdapterKind::Cellular => "cellular",
        NetworkAdapterKind::Other => "other",
    };
    let network_key = format!(
        "{kind_slug}:{}",
        display_name.trim().to_ascii_lowercase()
    );

    Some(DetectedNetwork {
        network_key,
        display_name: display_name.trim().to_string(),
        adapter_kind,
        gateway_mac: gateway_ip,
    })
}

#[cfg(not(windows))]
#[must_use]
pub fn detect_active_network() -> Option<DetectedNetwork> {
    None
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
fn detect_primary_adapter() -> Option<(NetworkAdapterKind, String, Option<String>)> {
    use std::net::{IpAddr, Ipv4Addr};
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
        GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC, SOCKADDR_IN};

    let flags =
        GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_INCLUDE_GATEWAYS;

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

        let mut best: Option<(u32, NetworkAdapterKind, String, Option<String>)> = None;
        let mut ptr = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !ptr.is_null() {
            let a = &*ptr;
            if a.OperStatus == IfOperStatusUp && a.IfType != 24 && !a.FirstGatewayAddress.is_null()
            {
                let friendly = if !a.FriendlyName.is_null() {
                    a.FriendlyName.to_string().unwrap_or_default()
                } else {
                    String::new()
                };
                let kind = match a.IfType {
                    71 => NetworkAdapterKind::Wifi,
                    6 => NetworkAdapterKind::Ethernet,
                    243 | 244 => NetworkAdapterKind::Cellular,
                    _ => NetworkAdapterKind::Other,
                };
                let gw_sa = (*a.FirstGatewayAddress).Address.lpSockaddr;
                let gw_ip = if !gw_sa.is_null() && (*gw_sa).sa_family == AF_INET {
                    let sin = &*(gw_sa.cast::<SOCKADDR_IN>());
                    let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                    Some(IpAddr::V4(Ipv4Addr::new(b[0], b[1], b[2], b[3])).to_string())
                } else {
                    None
                };

                let metric = a.Ipv4Metric;
                let take = best.as_ref().is_none_or(|(m, _, _, _)| metric < *m);
                if take {
                    best = Some((metric, kind, friendly, gw_ip));
                }
            }
            ptr = a.Next;
        }

        best.map(|(_, kind, name, gw)| (kind, name, gw))
    }
}
