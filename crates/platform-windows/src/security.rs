//! Offline Windows Authenticode signature verifier (`WinVerifyTrust`) and
//! system networking integrity snapshotter (`hosts` file, active DNS servers, and Windows Proxy).

use std::path::Path;

use netpane_core_model::SignatureStatus;
use netpane_detector::SystemIntegritySnapshot;
use sha2::{Digest, Sha256};

/// Verifies a Windows executable's Authenticode digital signature offline (no revocation
/// network fetches so it never stalls monitoring).
#[cfg(windows)]
#[must_use]
pub fn verify_authenticode(exe_path: &str) -> SignatureStatus {
    use std::ffi::c_void;
    use std::mem;
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Security::WinTrust::{
        WinVerifyTrust, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_DATA_PROVIDER_FLAGS,
        WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE,
        WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    };

    if !Path::new(exe_path).is_file() {
        return SignatureStatus::Unknown;
    }

    // WINTRUST_ACTION_GENERIC_VERIFY_V2 {00AAC56B-CD44-11d0-8CC2-00C04FC295EE}
    let mut action_guid = GUID::from_u128(0x00aac56b_cd44_11d0_8cc2_00c04fc295ee);
    let wide_path: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: Stack-allocated `WINTRUST_FILE_INFO` and `WINTRUST_DATA` stay alive across both
    // `WTD_STATEACTION_VERIFY` and `WTD_STATEACTION_CLOSE` calls so state handles are freed cleanly.
    unsafe {
        let mut file_info = WINTRUST_FILE_INFO {
            cbStruct: mem::size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(wide_path.as_ptr()),
            ..Default::default()
        };

        let mut data = WINTRUST_DATA {
            cbStruct: mem::size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 {
                pFile: &mut file_info,
            },
            dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: WINTRUST_DATA_PROVIDER_FLAGS(WTD_CACHE_ONLY_URL_RETRIEVAL.0),
            ..Default::default()
        };

        let status = WinVerifyTrust(
            HWND::default(),
            &mut action_guid,
            (&mut data as *mut WINTRUST_DATA).cast::<c_void>(),
        );

        // Close state handle unconditionally
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        let _ = WinVerifyTrust(
            HWND::default(),
            &mut action_guid,
            (&mut data as *mut WINTRUST_DATA).cast::<c_void>(),
        );

        const TRUST_E_NOSIGNATURE: i32 = 0x800B_0100_u32 as i32;
        match status {
            0 => SignatureStatus::Verified,
            TRUST_E_NOSIGNATURE => SignatureStatus::Unsigned,
            _ => SignatureStatus::Invalid,
        }
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn verify_authenticode(_exe_path: &str) -> SignatureStatus {
    SignatureStatus::Unknown
}

/// Captures a lightweight snapshot of the OS `hosts` file hash, active DNS servers,
/// and Windows Internet Proxy registry settings for anomaly monitoring.
#[must_use]
pub fn snapshot_system_integrity() -> SystemIntegritySnapshot {
    let hosts_sha256 = hash_hosts_file();
    let dns_servers = read_active_dns_servers();
    let (proxy_enabled, proxy_server) = read_windows_proxy_settings();

    SystemIntegritySnapshot {
        hosts_sha256,
        dns_servers,
        proxy_enabled,
        proxy_server,
    }
}

fn hash_hosts_file() -> Option<String> {
    let path = r"C:\Windows\System32\drivers\etc\hosts";
    let bytes = std::fs::read(path).ok()?;
    let digest = Sha256::digest(&bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Some(hex)
}

#[cfg(windows)]
fn read_active_dns_servers() -> Vec<String> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_FRIENDLY_NAME,
        GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
    };

    let flags = GAA_FLAG_SKIP_UNICAST
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_FRIENDLY_NAME;

    // SAFETY: Standard two-call Win32 buffer allocation; pointers walk linked lists inside `buf`.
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
            return Vec::new();
        }

        let mut servers = Vec::new();
        let mut adapter = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !adapter.is_null() {
            let a = &*adapter;
            if a.OperStatus == IfOperStatusUp {
                let mut dns_ptr = a.FirstDnsServerAddress;
                while !dns_ptr.is_null() {
                    let sa = (*dns_ptr).Address.lpSockaddr;
                    if !sa.is_null() {
                        let family = (*sa).sa_family;
                        if family == AF_INET {
                            let sin = &*(sa.cast::<SOCKADDR_IN>());
                            let bytes = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                            let ip =
                                IpAddr::V4(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]));
                            servers.push(ip.to_string());
                        } else if family == AF_INET6 {
                            let sin6 = &*(sa.cast::<SOCKADDR_IN6>());
                            let ip = IpAddr::V6(Ipv6Addr::from(sin6.sin6_addr.u.Byte));
                            // Skip legacy Windows FEC0 site-local placeholder DNS addresses
                            if !ip.to_string().starts_with("fec0:") {
                                servers.push(ip.to_string());
                            }
                        }
                    }
                    dns_ptr = (*dns_ptr).Next;
                }
            }
            adapter = a.Next;
        }
        servers.sort();
        servers.dedup();
        servers
    }
}

#[cfg(not(windows))]
fn read_active_dns_servers() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
fn read_windows_proxy_settings() -> (bool, Option<String>) {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };

    let subkey: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let val_enable: Vec<u16> = "ProxyEnable"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let val_server: Vec<u16> = "ProxyServer"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: Stack buffers have explicit byte sizes passed to `RegGetValueW`.
    unsafe {
        let mut enabled_dw = 0u32;
        let mut enabled_len = std::mem::size_of::<u32>() as u32;
        let ok_enable = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(val_enable.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut enabled_dw as *mut u32).cast::<c_void>()),
            Some(&mut enabled_len),
        )
        .is_ok();
        let proxy_enabled = ok_enable && enabled_dw != 0;

        let mut server_buf = [0u16; 512];
        let mut server_len = (server_buf.len() * 2) as u32;
        let ok_server = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(val_server.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(server_buf.as_mut_ptr().cast::<c_void>()),
            Some(&mut server_len),
        )
        .is_ok();
        let proxy_server = if ok_server && server_len >= 2 {
            let units = (server_len as usize) / 2;
            let trimmed = server_buf[..units.min(server_buf.len())]
                .split(|&c| c == 0)
                .next()
                .unwrap_or(&[]);
            let s = String::from_utf16_lossy(trimmed).trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        } else {
            None
        };

        (proxy_enabled, proxy_server)
    }
}

#[cfg(not(windows))]
fn read_windows_proxy_settings() -> (bool, Option<String>) {
    (false, None)
}
