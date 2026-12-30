//! Unprivileged Windows IP Helper fallback collector.
//!
//! Uses `GetExtendedTcpTable` (IPv4/IPv6) + `GetIfTable2` interface counters so Netpane
//! works out of the box even before running `netpane-daemon` as Administrator.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use netpane_core_model::{classify_port, is_lan_ip};
use netpane_platform_traits::RawTrafficEvent;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct ActiveConnection {
    pub pid: u32,
    pub remote_ip: IpAddr,
    pub remote_port: u16,
    pub is_udp: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct InterfaceByteCounters {
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// Spawns a 1-second polling loop reading real Windows active sockets + live NIC throughput.
pub fn spawn_iphelper_fallback(
    tx: mpsc::Sender<RawTrafficEvent>,
    running: Arc<AtomicBool>,
) {
    tokio::spawn(async move {
        let mut prev = read_interface_counters();
        let mut interval = tokio::time::interval(Duration::from_secs(1));

        while running.load(Ordering::Relaxed) {
            interval.tick().await;
            let curr = read_interface_counters();
            let delta_in = curr.bytes_in.saturating_sub(prev.bytes_in);
            let delta_out = curr.bytes_out.saturating_sub(prev.bytes_out);
            prev = curr;

            let conns = read_active_connections();
            if conns.is_empty() || (delta_in == 0 && delta_out == 0) {
                continue;
            }

            let now = Utc::now().timestamp();
            let count = conns.len() as u64;
            let share_in = delta_in / count;
            let share_out = delta_out / count;
            let rem_in = delta_in % count;
            let rem_out = delta_out % count;

            for (idx, conn) in conns.into_iter().enumerate() {
                let b_in = share_in + if idx == 0 { rem_in } else { 0 };
                let b_out = share_out + if idx == 0 { rem_out } else { 0 };
                if b_in == 0 && b_out == 0 {
                    continue;
                }
                let _ = tx
                    .send(RawTrafficEvent {
                        timestamp_secs: now,
                        pid: conn.pid,
                        remote_ip: conn.remote_ip.to_string(),
                        remote_port: conn.remote_port,
                        protocol: classify_port(conn.is_udp, conn.remote_port),
                        is_lan: is_lan_ip(conn.remote_ip),
                        bytes_in: b_in,
                        bytes_out: b_out,
                    })
                    .await;
            }
        }
    });
}

#[cfg(windows)]
#[must_use]
pub fn read_interface_counters() -> InterfaceByteCounters {
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

    let mut totals = InterfaceByteCounters::default();

    // SAFETY: `GetIfTable2` allocates `table` which we release unconditionally via `FreeMibTable`.
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return totals;
        }
        let count = (*table_ptr).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);

        for row in rows {
            // Skip software loopback (24) and virtual filter duplicates where HardwareInterface == 0
            if row.Type == 24 || row.OperStatus != IfOperStatusUp {
                continue;
            }
            if row.InterfaceAndOperStatusFlags._bitfield & 0x01 == 0 {
                continue;
            }
            totals.bytes_in = totals.bytes_in.saturating_add(row.InOctets);
            totals.bytes_out = totals.bytes_out.saturating_add(row.OutOctets);
        }

        FreeMibTable(table_ptr.cast());
    }

    totals
}

#[cfg(not(windows))]
#[must_use]
pub fn read_interface_counters() -> InterfaceByteCounters {
    InterfaceByteCounters::default()
}

#[cfg(windows)]
#[must_use]
pub fn read_active_connections() -> Vec<ActiveConnection> {
    let mut conns = Vec::new();
    collect_tcp_v4(&mut conns);
    collect_tcp_v6(&mut conns);
    conns
}

#[cfg(not(windows))]
#[must_use]
pub fn read_active_connections() -> Vec<ActiveConnection> {
    Vec::new()
}

#[cfg(windows)]
fn collect_tcp_v4(out: &mut Vec<ActiveConnection>) {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    // SAFETY: Standard two-call Win32 pattern: first query byte size, then read into sized Vec<u8>.
    unsafe {
        let mut size = 0u32;
        let rc = GetExtendedTcpTable(
            None,
            &mut size,
            false,
            u32::from(AF_INET.0),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        );
        if (rc != 0 && rc != ERROR_INSUFFICIENT_BUFFER.0) || size == 0 {
            return;
        }
        let mut buf = vec![0u8; size as usize];
        let rc = GetExtendedTcpTable(
            Some(buf.as_mut_ptr().cast()),
            &mut size,
            false,
            u32::from(AF_INET.0),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        );
        if rc != 0 {
            return;
        }
        let table = buf.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
        let entries = (*table).dwNumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).table.as_ptr(), entries);
        for row in rows {
            // MIB_TCP_STATE_ESTAB == 5
            if row.dwState != 5 {
                continue;
            }
            let bytes = row.dwRemoteAddr.to_ne_bytes();
            let ip = IpAddr::V4(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]));
            let port = u16::from_be(row.dwRemotePort as u16);
            if ip.is_unspecified() || ip.is_loopback() || port == 0 {
                continue;
            }
            out.push(ActiveConnection {
                pid: row.dwOwningPid,
                remote_ip: ip,
                remote_port: port,
                is_udp: false,
            });
        }
    }
}

#[cfg(windows)]
fn collect_tcp_v6(out: &mut Vec<ActiveConnection>) {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS,
    };
    use windows::Win32::Networking::WinSock::AF_INET6;

    // SAFETY: Standard two-call Win32 pattern with sized Vec<u8> backing `MIB_TCP6TABLE_OWNER_PID`.
    unsafe {
        let mut size = 0u32;
        let rc = GetExtendedTcpTable(
            None,
            &mut size,
            false,
            u32::from(AF_INET6.0),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        );
        if (rc != 0 && rc != ERROR_INSUFFICIENT_BUFFER.0) || size == 0 {
            return;
        }
        let mut buf = vec![0u8; size as usize];
        let rc = GetExtendedTcpTable(
            Some(buf.as_mut_ptr().cast()),
            &mut size,
            false,
            u32::from(AF_INET6.0),
            TCP_TABLE_OWNER_PID_CONNECTIONS,
            0,
        );
        if rc != 0 {
            return;
        }
        let table = buf.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>();
        let entries = (*table).dwNumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).table.as_ptr(), entries);
        for row in rows {
            if row.dwState != 5 {
                continue;
            }
            let v6 = Ipv6Addr::from(row.ucRemoteAddr);
            let ip = v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4);
            let port = u16::from_be(row.dwRemotePort as u16);
            if ip.is_unspecified() || ip.is_loopback() || port == 0 {
                continue;
            }
            out.push(ActiveConnection {
                pid: row.dwOwningPid,
                remote_ip: ip,
                remote_port: port,
                is_udp: false,
            });
        }
    }
}
