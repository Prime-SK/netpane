//! Local security & anomaly alert engine (zero cloud dependencies).

use std::collections::HashSet;

use chrono::Utc;
use netpane_core_model::{AlertEvent, AlertKind, AlertSeverity};

/// Detects when a previously unseen application makes its first network connection.
#[derive(Debug, Default)]
pub struct FirstAccessDetector {
    known_exe_paths: HashSet<String>,
}

impl FirstAccessDetector {
    #[must_use]
    pub fn with_known(paths: impl IntoIterator<Item = String>) -> Self {
        Self {
            known_exe_paths: paths.into_iter().collect(),
        }
    }

    /// Returns a `FirstNetworkAccess` alert the first time `exe_path` connects.
    pub fn observe_app(
        &mut self,
        app_id: i64,
        exe_path: &str,
        display_name: &str,
    ) -> Option<AlertEvent> {
        if self.known_exe_paths.insert(exe_path.to_lowercase()) {
            Some(AlertEvent {
                id: 0,
                created_at: Utc::now(),
                severity: AlertSeverity::Info,
                kind: AlertKind::FirstNetworkAccess,
                title: format!("{display_name} accessed the network for the first time"),
                detail: format!("Executable: {exe_path}"),
                app_id: Some(app_id),
                host_id: None,
                is_read: false,
            })
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alerts_only_on_first_seen_app() {
        let mut detector = FirstAccessDetector::default();
        let first = detector.observe_app(1, r"C:\App\tool.exe", "Tool");
        let second = detector.observe_app(1, r"c:\app\tool.exe", "Tool");
        assert!(first.is_some());
        assert!(second.is_none());
    }
}
