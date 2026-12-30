use chrono::Utc;
use netpane_core_model::{NetworkAdapterKind, NetworkRecord};
use rusqlite::params;

use crate::{Result, Storage};

impl Storage {
    /// Registers or refreshes a detected Windows network (Wi-Fi SSID / Ethernet profile)
    /// and returns `(network_id, effective_name)`.
    pub fn upsert_network(
        &self,
        network_key: &str,
        display_name: &str,
        adapter_kind: NetworkAdapterKind,
        gateway_mac: Option<&str>,
    ) -> Result<(i64, String)> {
        let now = Utc::now().timestamp();
        let kind_str = serde_json::to_string(&adapter_kind)?;
        let kind_clean = kind_str.trim_matches('"');

        self.conn.execute(
            "INSERT INTO networks (network_key, display_name, adapter_kind, gateway_mac, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT(network_key) DO UPDATE SET
               display_name = excluded.display_name,
               adapter_kind = excluded.adapter_kind,
               gateway_mac = COALESCE(excluded.gateway_mac, networks.gateway_mac),
               last_seen_at = excluded.last_seen_at",
            params![network_key, display_name, kind_clean, gateway_mac, now],
        )?;

        let (id, effective): (i64, String) = self.conn.query_row(
            "SELECT id, COALESCE(NULLIF(TRIM(group_name), ''), display_name)
             FROM networks WHERE network_key = ?1",
            params![network_key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;

        Ok((id, effective))
    }

    /// Sets or clears a shared custom group name for a network (e.g., grouping both
    /// "HomeWiFi_5G" and "Ethernet" under `"Home Network"`).
    pub fn set_network_group(&self, network_id: i64, group_name: Option<&str>) -> Result<()> {
        let cleaned = group_name
            .map(str::trim)
            .filter(|s| !s.is_empty());
        self.conn.execute(
            "UPDATE networks SET group_name = ?1 WHERE id = ?2",
            params![cleaned, network_id],
        )?;
        Ok(())
    }

    /// Lists all tracked networks with total lifetime traffic bytes and active status.
    pub fn list_networks(&self, current_network_id: i64) -> Result<Vec<NetworkRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.id,
                    n.network_key,
                    n.display_name,
                    n.group_name,
                    COALESCE(NULLIF(TRIM(n.group_name), ''), n.display_name) AS effective_name,
                    n.adapter_kind,
                    n.gateway_mac,
                    COALESCE((SELECT SUM(t.bytes_in + t.bytes_out) FROM traffic_1h t WHERE t.network_id = n.id), 0) AS total_bytes
             FROM networks n
             WHERE n.id != 0
                OR EXISTS (SELECT 1 FROM traffic_1h t WHERE t.network_id = 0)
             ORDER BY (n.id = ?1) DESC, total_bytes DESC, n.last_seen_at DESC",
        )?;

        let rows = stmt
            .query_map(params![current_network_id], |row| {
                let id: i64 = row.get(0)?;
                let kind_raw: String = row.get(5)?;
                let adapter_kind: NetworkAdapterKind =
                    serde_json::from_str(&format!("\"{kind_raw}\""))
                        .unwrap_or(NetworkAdapterKind::Other);
                Ok(NetworkRecord {
                    id,
                    network_key: row.get(1)?,
                    display_name: row.get(2)?,
                    group_name: row.get(3)?,
                    effective_name: row.get(4)?,
                    adapter_kind,
                    gateway_mac: row.get(6)?,
                    is_current: id == current_network_id && id != 0,
                    total_bytes: row.get::<_, i64>(7)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(rows)
    }
}
