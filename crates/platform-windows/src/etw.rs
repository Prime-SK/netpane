//! Elevated Windows ETW collector subscribing to a private named session (`NetpaneEtwSession`)
//! with `Microsoft-Windows-Kernel-Network` + `Microsoft-Windows-DNS-Client`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::Utc;
use netpane_core_model::{classify_port, is_lan_ip, ProtocolKind};
use netpane_platform_traits::{PlatformError, RawTrafficEvent, Result};
use tokio::sync::mpsc;

use crate::dns::{parse_dns_3008_payload, DnsCache};

/// Parsed network byte-transfer event from `Microsoft-Windows-Kernel-Network`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedKernelNetEvent {
    pub pid: u32,
    pub remote_ip: IpAddr,
    pub remote_port: u16,
    pub protocol: ProtocolKind,
    pub is_lan: bool,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// Pure-Rust parser for `Microsoft-Windows-Kernel-Network` Event IDs:
/// - `10` = TCPv4 Send, `11` = TCPv4 Recv
/// - `26` = TCPv6 Send, `27` = TCPv6 Recv
/// - `42` = UDPv4 Send, `43` = UDPv4 Recv
/// - `58` = UDPv6 Send, `59` = UDPv6 Recv
#[must_use]
pub fn parse_kernel_network_event(event_id: u16, data: &[u8]) -> Option<ParsedKernelNetEvent> {
    let (is_ipv6, is_udp, is_send) = match event_id {
        10 => (false, false, true),
        11 => (false, false, false),
        26 => (true, false, true),
        27 => (true, false, false),
        42 => (false, true, true),
        43 => (false, true, false),
        58 => (true, true, true),
        59 => (true, true, false),
        _ => return None,
    };

    if is_ipv6 {
        // PID (4) + size (4) + daddr (16) + saddr (16) + dport (2) + sport (2) = 44 bytes
        if data.len() < 44 {
            return None;
        }
        let pid = u32::from_le_bytes(data[0..4].try_into().ok()?);
        let size = u64::from(u32::from_le_bytes(data[4..8].try_into().ok()?));
        if size == 0 {
            return None;
        }
        let daddr_bytes: [u8; 16] = data[8..24].try_into().ok()?;
        let dport = u16::from_be_bytes([data[40], data[41]]);
        let v6 = Ipv6Addr::from(daddr_bytes);
        let remote_ip = v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4);
        if remote_ip.is_loopback() || remote_ip.is_unspecified() {
            return None;
        }

        Some(ParsedKernelNetEvent {
            pid,
            remote_ip,
            remote_port: dport,
            protocol: classify_port(is_udp, dport),
            is_lan: is_lan_ip(remote_ip),
            bytes_in: if is_send { 0 } else { size },
            bytes_out: if is_send { size } else { 0 },
        })
    } else {
        // PID (4) + size (4) + daddr (4) + saddr (4) + dport (2) + sport (2) = 20 bytes
        if data.len() < 20 {
            return None;
        }
        let pid = u32::from_le_bytes(data[0..4].try_into().ok()?);
        let size = u64::from(u32::from_le_bytes(data[4..8].try_into().ok()?));
        if size == 0 {
            return None;
        }
        let remote_ip = IpAddr::V4(Ipv4Addr::new(data[8], data[9], data[10], data[11]));
        if remote_ip.is_loopback() || remote_ip.is_unspecified() {
            return None;
        }
        let dport = u16::from_be_bytes([data[16], data[17]]);

        Some(ParsedKernelNetEvent {
            pid,
            remote_ip,
            remote_port: dport,
            protocol: classify_port(is_udp, dport),
            is_lan: is_lan_ip(remote_ip),
            bytes_in: if is_send { 0 } else { size },
            bytes_out: if is_send { size } else { 0 },
        })
    }
}

#[cfg(windows)]
pub mod session {
    use super::*;
    use std::ffi::c_void;
    use std::mem;
    use std::ptr;
    use windows::core::{GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS};
    use windows::Win32::System::Diagnostics::Etw::{
        CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
        CONTROLTRACE_HANDLE, EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD,
        EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_PROPERTIES,
        EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE, PROCESS_TRACE_MODE_EVENT_RECORD,
        PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
    };

    const SESSION_NAME: &str = "NetpaneEtwSession";

    // Microsoft-Windows-Kernel-Network {7dd42a49-5329-4832-8dfd-43d979153a88}
    const KERNEL_NETWORK_GUID: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
    // Microsoft-Windows-DNS-Client {1c95126e-7eea-49a9-a3fe-a378b03ddb4d}
    const DNS_CLIENT_GUID: GUID = GUID::from_u128(0x1c95126e_7eea_49a9_a3fe_a378b03ddb4d);

    struct CallbackContext {
        tx: mpsc::Sender<RawTrafficEvent>,
        dns: Arc<DnsCache>,
        running: Arc<AtomicBool>,
    }

    unsafe extern "system" fn event_callback(record: *mut EVENT_RECORD) {
        if record.is_null() {
            return;
        }
        let rec = &*record;
        if rec.UserContext.is_null() || rec.UserData.is_null() || rec.UserDataLength == 0 {
            return;
        }
        let ctx = &*(rec.UserContext.cast::<CallbackContext>());
        if !ctx.running.load(Ordering::Relaxed) {
            return;
        }

        let payload = std::slice::from_raw_parts(
            rec.UserData.cast::<u8>(),
            usize::from(rec.UserDataLength),
        );
        let provider = rec.EventHeader.ProviderId;
        let event_id = rec.EventHeader.EventDescriptor.Id;

        if provider == KERNEL_NETWORK_GUID {
            if let Some(parsed) = parse_kernel_network_event(event_id, payload) {
                let _ = ctx.tx.try_send(RawTrafficEvent {
                    timestamp_secs: Utc::now().timestamp(),
                    pid: parsed.pid,
                    remote_ip: parsed.remote_ip.to_string(),
                    remote_port: parsed.remote_port,
                    protocol: parsed.protocol,
                    is_lan: parsed.is_lan,
                    bytes_in: parsed.bytes_in,
                    bytes_out: parsed.bytes_out,
                });
            }
        } else if provider == DNS_CLIENT_GUID && event_id == 3008 {
            if let Some((query_name, ips)) = parse_dns_3008_payload(payload) {
                for ip in ips {
                    ctx.dns.insert(ip, query_name.clone());
                }
            }
        }
    }

    /// Starts our private Windows ETW session on a dedicated OS thread.
    /// Returns `PlatformError::AccessDenied` when running without Administrator privileges.
    pub fn spawn_etw_session(
        tx: mpsc::Sender<RawTrafficEvent>,
        dns: Arc<DnsCache>,
        running: Arc<AtomicBool>,
    ) -> Result<()> {
        let wide_name: Vec<u16> = SESSION_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let props_size = mem::size_of::<EVENT_TRACE_PROPERTIES>();
        let name_bytes = wide_name.len() * mem::size_of::<u16>();
        let total_size = props_size + name_bytes + 64;
        let mut props_buf = vec![0u8; total_size];

        // SAFETY: `props_buf` is zero-initialized and sized for EVENT_TRACE_PROPERTIES plus trailing session name.
        let session_handle: CONTROLTRACE_HANDLE = unsafe {
            let props = props_buf.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>();
            (*props).Wnode.BufferSize = total_size as u32;
            (*props).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            (*props).Wnode.ClientContext = 1;
            (*props).BufferSize = 64;
            (*props).MinimumBuffers = 4;
            (*props).MaximumBuffers = 64;
            (*props).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
            (*props).LoggerNameOffset = props_size as u32;

            let name_dst = props_buf.as_mut_ptr().add(props_size).cast::<u16>();
            ptr::copy_nonoverlapping(wide_name.as_ptr(), name_dst, wide_name.len());

            let mut handle = CONTROLTRACE_HANDLE::default();
            let mut status = StartTraceW(&mut handle, PCWSTR(wide_name.as_ptr()), props);

            if status == ERROR_ALREADY_EXISTS {
                let _ = ControlTraceW(
                    CONTROLTRACE_HANDLE::default(),
                    PCWSTR(wide_name.as_ptr()),
                    props,
                    EVENT_TRACE_CONTROL_STOP,
                );
                // Re-initialize props after ControlTraceW mutates it
                ptr::write_bytes(props_buf.as_mut_ptr(), 0, total_size);
                (*props).Wnode.BufferSize = total_size as u32;
                (*props).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
                (*props).Wnode.ClientContext = 1;
                (*props).BufferSize = 64;
                (*props).MinimumBuffers = 4;
                (*props).MaximumBuffers = 64;
                (*props).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
                (*props).LoggerNameOffset = props_size as u32;
                ptr::copy_nonoverlapping(wide_name.as_ptr(), name_dst, wide_name.len());
                status = StartTraceW(&mut handle, PCWSTR(wide_name.as_ptr()), props);
            }

            if status == ERROR_ACCESS_DENIED {
                return Err(PlatformError::AccessDenied(
                    "Administrator privileges required for Windows ETW session".to_string(),
                ));
            }
            if status != ERROR_SUCCESS {
                return Err(PlatformError::OsError(format!(
                    "StartTraceW failed with Win32 error {}",
                    status.0
                )));
            }

            let net_status = EnableTraceEx2(
                handle,
                &KERNEL_NETWORK_GUID,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                4, // TRACE_LEVEL_INFORMATION
                0xFFFF_FFFF_FFFF_FFFF,
                0,
                0,
                None,
            );
            if net_status != ERROR_SUCCESS {
                let _ = ControlTraceW(handle, PCWSTR::null(), props, EVENT_TRACE_CONTROL_STOP);
                return Err(PlatformError::OsError(format!(
                    "EnableTraceEx2(Kernel-Network) failed with Win32 error {}",
                    net_status.0
                )));
            }

            // DNS Client provider is best-effort (adds live hostname resolution)
            let _ = EnableTraceEx2(
                handle,
                &DNS_CLIENT_GUID,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                4,
                0xFFFF_FFFF_FFFF_FFFF,
                0,
                0,
                None,
            );

            handle
        };

        std::thread::Builder::new()
            .name("netpane-etw-consumer".to_string())
            .spawn(move || {
                let ctx = Box::new(CallbackContext {
                    tx,
                    dns,
                    running: running.clone(),
                });
                let ctx_ptr = Box::into_raw(ctx);
                let mut wide_logger = wide_name.clone();

                // SAFETY: `ctx_ptr` remains valid for the entire blocking duration of `ProcessTrace`,
                // and is reclaimed cleanly via `Box::from_raw` only after `ProcessTrace` returns.
                unsafe {
                    let mut logfile: EVENT_TRACE_LOGFILEW = mem::zeroed();
                    logfile.LoggerName = PWSTR(wide_logger.as_mut_ptr());
                    logfile.Anonymous1.ProcessTraceMode =
                        PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
                    logfile.Anonymous2.EventRecordCallback = Some(event_callback);
                    logfile.Context = ctx_ptr.cast::<c_void>();

                    let trace_handle: PROCESSTRACE_HANDLE = OpenTraceW(&mut logfile);
                    if trace_handle.Value != u64::MAX {
                        let handles = [trace_handle];
                        let _ = ProcessTrace(&handles, None, None);
                        let _ = CloseTrace(trace_handle);
                    }

                    let props = props_buf.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>();
                    let _ = ControlTraceW(
                        session_handle,
                        PCWSTR::null(),
                        props,
                        EVENT_TRACE_CONTROL_STOP,
                    );
                    drop(Box::from_raw(ctx_ptr));
                }
            })
            .map_err(|e| PlatformError::OsError(format!("Failed to spawn ETW thread: {e}")))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tcp_v4_send_and_recv_events() {
        // PID=1234, size=4096, daddr=142.250.190.46, saddr=192.168.1.24, dport=443, sport=51234
        let mut buf = Vec::new();
        buf.extend_from_slice(&1234u32.to_le_bytes());
        buf.extend_from_slice(&4096u32.to_le_bytes());
        buf.extend_from_slice(&[142, 250, 190, 46]);
        buf.extend_from_slice(&[192, 168, 1, 24]);
        buf.extend_from_slice(&443u16.to_be_bytes());
        buf.extend_from_slice(&51234u16.to_be_bytes());

        let recv = parse_kernel_network_event(11, &buf);
        assert_eq!(
            recv,
            Some(ParsedKernelNetEvent {
                pid: 1234,
                remote_ip: IpAddr::V4(Ipv4Addr::new(142, 250, 190, 46)),
                remote_port: 443,
                protocol: ProtocolKind::Https,
                is_lan: false,
                bytes_in: 4096,
                bytes_out: 0,
            })
        );

        let send = parse_kernel_network_event(10, &buf);
        assert_eq!(send.as_ref().map(|e| e.bytes_out), Some(4096));
        assert_eq!(send.as_ref().map(|e| e.bytes_in), Some(0));
    }
}
