use chrono::Utc;
use netpane_core_model::{
    FirewallAction, FirewallAppRow, FirewallMode, FirewallProfile, QuotaPeriod, QuotaStatus,
    SignatureStatus, UsageQuota,
};
use rusqlite::params;

use crate::{png_to_data_url, Result, Storage};

impl Storage {
    /// Lists all firewall profiles (Home, Public Wi-Fi, Work, plus custom profiles).
    pub fn list_firewall_profiles(&self) -> Result<Vec<FirewallProfile>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, mode, is_active FROM firewall_profiles ORDER BY id ASC")?;
        let rows = stmt
            .query_map([], |row| {
                let mode_raw: String = row.get(2)?;
                let mode: FirewallMode = serde_json::from_str(&format!("\"{mode_raw}\""))
                    .unwrap_or(FirewallMode::ClickToBlock);
                Ok(FirewallProfile {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    mode,
                    is_active: row.get::<_, i32>(3)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Returns the currently active firewall profile (or falls back to the first profile).
    pub fn active_firewall_profile(&self) -> Result<FirewallProfile> {
        let profiles = self.list_firewall_profiles()?;
        if let Some(active) = profiles.iter().find(|p| p.is_active) {
            return Ok(active.clone());
        }
        if let Some(first) = profiles.into_iter().next() {
            return Ok(first);
        }
        let id = self.create_firewall_profile("Home", FirewallMode::ClickToBlock)?;
        self.conn.execute(
            "UPDATE firewall_profiles SET is_active = 1 WHERE id = ?1",
            params![id],
        )?;
        Ok(FirewallProfile {
            id,
            name: "Home".to_string(),
            mode: FirewallMode::ClickToBlock,
            is_active: true,
        })
    }

    /// Creates a new custom firewall profile and returns its ID.
    pub fn create_firewall_profile(&self, name: &str, mode: FirewallMode) -> Result<i64> {
        let mode_str = serde_json::to_string(&mode)?;
        let trimmed = name.trim();
        let final_name = if trimmed.is_empty() {
            "Custom Profile"
        } else {
            trimmed
        };
        self.conn.execute(
            "INSERT INTO firewall_profiles (name, mode, is_active) VALUES (?1, ?2, 0)",
            params![final_name, mode_str.trim_matches('"')],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Switches the active firewall profile atomically.
    pub fn set_active_profile(&mut self, profile_id: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE firewall_profiles SET is_active = 0", [])?;
        tx.execute(
            "UPDATE firewall_profiles SET is_active = 1 WHERE id = ?1",
            params![profile_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Updates the firewall mode (`click_to_block`, `ask_to_connect`, `lockdown`) of a profile.
    pub fn set_profile_mode(&self, profile_id: i64, mode: FirewallMode) -> Result<()> {
        let mode_str = serde_json::to_string(&mode)?;
        self.conn.execute(
            "UPDATE firewall_profiles SET mode = ?1 WHERE id = ?2",
            params![mode_str.trim_matches('"'), profile_id],
        )?;
        Ok(())
    }

    /// Persists an allow or block rule for an app in the given profile.
    pub fn set_app_firewall_rule(
        &self,
        profile_id: i64,
        app_id: i64,
        action: FirewallAction,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        let action_str = serde_json::to_string(&action)?;
        self.conn.execute(
            "INSERT INTO firewall_rules (profile_id, app_id, action, direction, created_at)
             VALUES (?1, ?2, ?3, 'both', ?4)
             ON CONFLICT(profile_id, app_id, direction) DO UPDATE SET
               action = excluded.action,
               created_at = excluded.created_at",
            params![profile_id, app_id, action_str.trim_matches('"'), now],
        )?;
        Ok(())
    }

    /// Returns executable paths of all currently blocked apps in `profile_id`.
    pub fn list_blocked_exe_paths(&self, profile_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.exe_path
             FROM firewall_rules r
             JOIN apps a ON a.id = r.app_id
             WHERE r.profile_id = ?1 AND r.action = 'block'
             ORDER BY a.exe_path ASC",
        )?;
        let paths = stmt
            .query_map(params![profile_id], |row| row.get(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;
        Ok(paths)
    }

    /// Returns executable paths of all explicitly allowed apps in `profile_id`
    /// (used by Ask-to-Connect WFP mode to permit known apps while blocking unknowns).
    pub fn list_allowed_exe_paths(&self, profile_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.exe_path
             FROM firewall_rules r
             JOIN apps a ON a.id = r.app_id
             WHERE r.profile_id = ?1 AND r.action = 'allow'
             ORDER BY a.exe_path ASC",
        )?;
        let paths = stmt
            .query_map(params![profile_id], |row| row.get(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;
        Ok(paths)
    }

    /// Returns `true` if `app_id` already has an explicit allow or block rule in `profile_id`.
    pub fn app_has_firewall_rule(&self, profile_id: i64, app_id: i64) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM firewall_rules WHERE profile_id = ?1 AND app_id = ?2",
            params![profile_id, app_id],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    /// Grandfathers every previously seen application without a rule in `profile_id` as `allow`
    /// so enabling Ask-to-Connect does not spam prompts for everyday apps already on the PC.
    pub fn grandfather_existing_apps_as_allowed(&self, profile_id: i64) -> Result<usize> {
        let now = Utc::now().timestamp();
        let inserted = self.conn.execute(
            "INSERT OR IGNORE INTO firewall_rules (profile_id, app_id, action, direction, created_at)
             SELECT ?1, a.id, 'allow', 'both', ?2
             FROM apps a
             WHERE NOT EXISTS (
                 SELECT 1 FROM firewall_rules r
                 WHERE r.profile_id = ?1 AND r.app_id = a.id
             )",
            params![profile_id, now],
        )?;
        Ok(inserted)
    }

    /// Returns all tracked apps joined with firewall rules, recent 5-minute activity,
    /// total usage, Authenticode trust status, native icons, and top recent hosts.
    pub fn list_firewall_apps(&self, profile_id: i64, now_ts: i64) -> Result<Vec<FirewallAppRow>> {
        let active_cutoff = now_ts - 300; // active within the last 5 minutes
        let mut stmt = self.conn.prepare(
            "SELECT a.id,
                    a.exe_path,
                    a.display_name,
                    a.publisher,
                    a.signature_status,
                    a.icon_png,
                    COALESCE((SELECT r.action FROM firewall_rules r
                              WHERE r.profile_id = ?1 AND r.app_id = a.id
                              LIMIT 1), 'allow') AS fw_action,
                    a.last_seen_at,
                    COALESCE((SELECT SUM(t.bytes_in) FROM traffic_1h t WHERE t.app_id = a.id), 0),
                    COALESCE((SELECT SUM(t.bytes_out) FROM traffic_1h t WHERE t.app_id = a.id), 0)
             FROM apps a
             ORDER BY (a.last_seen_at >= ?2) DESC,
                      (COALESCE((SELECT SUM(t.bytes_in + t.bytes_out) FROM traffic_1h t WHERE t.app_id = a.id), 0)) DESC,
                      a.display_name ASC
             LIMIT 250",
        )?;

        let mut rows = stmt
            .query_map(params![profile_id, active_cutoff], |row| {
                let sig_raw: String = row.get(4)?;
                let signature_status: SignatureStatus =
                    serde_json::from_str(&format!("\"{sig_raw}\""))
                        .unwrap_or(SignatureStatus::Unknown);
                let icon_blob: Option<Vec<u8>> = row.get(5)?;
                let action_raw: String = row.get(6)?;
                let last_seen: i64 = row.get(7)?;

                Ok(FirewallAppRow {
                    app_id: row.get(0)?,
                    exe_path: row.get(1)?,
                    display_name: row.get(2)?,
                    publisher: row.get(3)?,
                    signature_status,
                    icon_data_url: png_to_data_url(icon_blob.as_deref()),
                    is_blocked: action_raw == "block",
                    is_active: last_seen >= active_cutoff,
                    bytes_in: row.get::<_, i64>(8)?.max(0) as u64,
                    bytes_out: row.get::<_, i64>(9)?.max(0) as u64,
                    recent_hosts: Vec::new(),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        // Populate top 6 recent hosts per app cleanly
        let mut host_stmt = self.conn.prepare(
            "SELECT CASE WHEN LENGTH(h.hostname) > 0 THEN h.hostname ELSE h.ip_addr END AS label
             FROM traffic_1h t
             JOIN hosts h ON h.id = t.host_id
             WHERE t.app_id = ?1
             GROUP BY label
             ORDER BY SUM(t.bytes_in + t.bytes_out) DESC
             LIMIT 6",
        )?;

        for app in &mut rows {
            let hosts = host_stmt
                .query_map(params![app.app_id], |r| r.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            app.recent_hosts = hosts;
        }

        Ok(rows)
    }

    /// Clears all stored alerts.
    pub fn clear_alerts(&self) -> Result<()> {
        self.conn.execute("DELETE FROM alerts", [])?;
        Ok(())
    }

    /// Saves or updates the primary ISP bandwidth data quota.
    pub fn save_quota(&self, quota: &UsageQuota) -> Result<i64> {
        let period_str = serde_json::to_string(&quota.period)?;
        let period_clean = period_str.trim_matches('"');
        if quota.id > 0 {
            self.conn.execute(
                "UPDATE usage_quotas
                 SET name = ?1, limit_bytes = ?2, period = ?3, reset_day = ?4, warn_percent = ?5, enabled = ?6
                 WHERE id = ?7",
                params![
                    quota.name,
                    quota.limit_bytes as i64,
                    period_clean,
                    i64::from(quota.reset_day),
                    i64::from(quota.warn_percent),
                    i32::from(quota.enabled),
                    quota.id
                ],
            )?;
            Ok(quota.id)
        } else {
            self.conn.execute("DELETE FROM usage_quotas", [])?;
            self.conn.execute(
                "INSERT INTO usage_quotas (name, limit_bytes, period, reset_day, warn_percent, enabled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    quota.name,
                    quota.limit_bytes as i64,
                    period_clean,
                    i64::from(quota.reset_day),
                    i64::from(quota.warn_percent),
                    i32::from(quota.enabled)
                ],
            )?;
            Ok(self.conn.last_insert_rowid())
        }
    }

    /// Returns the configured bandwidth quota and total WAN bytes consumed in its current period.
    pub fn get_quota_status(&self, now_ts: i64) -> Result<QuotaStatus> {
        let quota: Option<UsageQuota> = self
            .conn
            .query_row(
                "SELECT id, name, limit_bytes, period, reset_day, warn_percent, enabled
                 FROM usage_quotas ORDER BY id ASC LIMIT 1",
                [],
                |row| {
                    let period_raw: String = row.get(3)?;
                    let period: QuotaPeriod = serde_json::from_str(&format!("\"{period_raw}\""))
                        .unwrap_or(QuotaPeriod::Monthly);
                    Ok(UsageQuota {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        limit_bytes: row.get::<_, i64>(2)?.max(0) as u64,
                        period,
                        reset_day: row.get::<_, i64>(4)?.clamp(1, 28) as u32,
                        warn_percent: row.get::<_, i64>(5)?.clamp(1, 100) as u32,
                        enabled: row.get::<_, i32>(6)? != 0,
                    })
                },
            )
            .ok();

        let Some(q) = quota else {
            return Ok(QuotaStatus {
                quota: None,
                used_bytes: 0,
                percent_used: 0,
            });
        };

        let window_secs = match q.period {
            QuotaPeriod::Daily => 86_400,
            QuotaPeriod::Weekly => 7 * 86_400,
            QuotaPeriod::Monthly => 30 * 86_400,
        };
        let start_ts = now_ts - window_secs;

        let used_bytes: u64 = self.conn.query_row(
            "SELECT COALESCE(SUM(bytes_in + bytes_out), 0)
             FROM traffic_1h
             WHERE bucket_ts >= ?1 AND is_lan = 0",
            params![start_ts],
            |row| Ok(row.get::<_, i64>(0)?.max(0) as u64),
        )?;

        let percent_used = used_bytes
            .saturating_mul(100)
            .checked_div(q.limit_bytes)
            .unwrap_or(0)
            .min(999) as u32;

        Ok(QuotaStatus {
            quota: Some(q),
            used_bytes,
            percent_used,
        })
    }
}
