use chrono::{TimeZone, Utc};
use netpane_core_model::LanDevice;
use rusqlite::params;

use crate::{Result, Storage};

impl Storage {
    /// Persists a fresh LAN scan snapshot into `lan_devices`, marking unseen devices offline
    /// while preserving any user-edited `custom_name` and custom `device_kind`.
    pub fn upsert_lan_scan(&mut self, devices: &[LanDevice]) -> Result<()> {
        let now_ts = Utc::now().timestamp();
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE lan_devices SET is_online = 0", [])?;

        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO lan_devices
                    (mac_addr, ip_addr, hostname, vendor, custom_name, device_kind, first_seen_at, last_seen_at, is_online)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1)
                 ON CONFLICT(mac_addr) DO UPDATE SET
                    ip_addr = excluded.ip_addr,
                    hostname = COALESCE(excluded.hostname, lan_devices.hostname),
                    vendor = COALESCE(excluded.vendor, lan_devices.vendor),
                    device_kind = COALESCE(lan_devices.device_kind, excluded.device_kind),
                    last_seen_at = excluded.last_seen_at,
                    is_online = 1",
            )?;

            for dev in devices {
                let mac = dev.mac_addr.trim().to_ascii_uppercase();
                if mac.is_empty() {
                    continue;
                }
                let first_ts = dev.first_seen_at.timestamp().min(now_ts);
                let last_ts = dev.last_seen_at.timestamp().max(now_ts);
                stmt.execute(params![
                    mac,
                    dev.ip_addr,
                    dev.hostname,
                    dev.vendor,
                    dev.custom_name,
                    dev.device_kind,
                    first_ts,
                    last_ts,
                ])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    /// Returns all known local network devices (online devices first, then most recently seen).
    pub fn list_lan_devices(&self) -> Result<Vec<LanDevice>> {
        let mut stmt = self.conn.prepare(
            "SELECT mac_addr, ip_addr, hostname, vendor, custom_name, device_kind,
                    first_seen_at, last_seen_at, is_online
             FROM lan_devices
             ORDER BY is_online DESC, last_seen_at DESC, ip_addr ASC",
        )?;

        let rows = stmt
            .query_map([], |row| {
                let first_ts: i64 = row.get(6)?;
                let last_ts: i64 = row.get(7)?;
                Ok(LanDevice {
                    mac_addr: row.get(0)?,
                    ip_addr: row.get(1)?,
                    hostname: row.get(2)?,
                    vendor: row.get(3)?,
                    custom_name: row.get(4)?,
                    device_kind: row.get(5)?,
                    first_seen_at: Utc
                        .timestamp_opt(first_ts, 0)
                        .single()
                        .unwrap_or_else(Utc::now),
                    last_seen_at: Utc
                        .timestamp_opt(last_ts, 0)
                        .single()
                        .unwrap_or_else(Utc::now),
                    is_online: row.get::<_, i32>(8)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Saves a user-defined friendly name and/or device category for a discovered LAN device.
    pub fn update_lan_device_label(
        &self,
        mac_addr: &str,
        custom_name: Option<&str>,
        device_kind: Option<&str>,
    ) -> Result<()> {
        let mac = mac_addr.trim().to_ascii_uppercase();
        let cleaned_name = custom_name.map(str::trim).filter(|s| !s.is_empty());
        let cleaned_kind = device_kind.map(str::trim).filter(|s| !s.is_empty());
        self.conn.execute(
            "UPDATE lan_devices
             SET custom_name = ?1,
                 device_kind = COALESCE(?2, device_kind)
             WHERE mac_addr = ?3",
            params![cleaned_name, cleaned_kind, mac],
        )?;
        Ok(())
    }

    /// Lists all previously recorded MAC addresses so startup scans do not spam alerts.
    pub fn list_known_lan_macs(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT mac_addr FROM lan_devices")?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
