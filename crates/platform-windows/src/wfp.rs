//! Native user-mode Windows Filtering Platform (WFP) firewall controller.
//!
//! Uses a dedicated dynamic WFP session (`FWPM_SESSION_FLAG_DYNAMIC`) and sublayer so:
//! - Rules never overwrite or corrupt Windows Defender Firewall rules.
//! - Stopping or crashing the daemon causes Windows BFE to auto-clean every filter
//!   immediately, so the machine can never be left with broken internet.
//! - Netpane binaries and local loopback (`127.0.0.1` / `::1`) are always protected.

use std::path::Path;

use netpane_core_model::FirewallMode;
use netpane_platform_traits::{PlatformError, Result};

/// Returns `true` if `exe_path` must never be blocked (protects Netpane itself and non-file pseudo-paths).
#[must_use]
pub fn is_protected_from_blocking(exe_path: &str) -> bool {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "system"
        || lower == "system idle process"
        || lower.starts_with("pid:")
        || lower.starts_with("system service (")
    {
        return true;
    }
    let file_name = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    matches!(file_name, "netpane-daemon.exe" | "netpane-desktop.exe")
}

#[cfg(windows)]
mod inner {
    use super::*;
    use std::ffi::c_void;
    use std::sync::Mutex;
    use windows::core::{GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS, HANDLE};
    use windows::Win32::NetworkManagement::WindowsFilteringPlatform::{
        FwpmEngineClose0, FwpmEngineOpen0, FwpmFilterAdd0, FwpmFilterDeleteById0, FwpmFreeMemory0,
        FwpmGetAppIdFromFileName0, FwpmSubLayerAdd0, FwpmTransactionAbort0, FwpmTransactionBegin0,
        FwpmTransactionCommit0, FWPM_CONDITION_ALE_APP_ID, FWPM_CONDITION_IP_REMOTE_ADDRESS,
        FWPM_DISPLAY_DATA0, FWPM_FILTER0, FWPM_FILTER_CONDITION0, FWPM_LAYER_ALE_AUTH_CONNECT_V4,
        FWPM_LAYER_ALE_AUTH_CONNECT_V6, FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
        FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6, FWPM_SESSION0, FWPM_SESSION_FLAG_DYNAMIC,
        FWPM_SUBLAYER0, FWP_ACTION_BLOCK, FWP_ACTION_PERMIT, FWP_BYTE_BLOB, FWP_BYTE_BLOB_TYPE,
        FWP_CONDITION_VALUE0, FWP_CONDITION_VALUE0_0, FWP_MATCH_EQUAL, FWP_UINT8,
        FWP_V4_ADDR_AND_MASK, FWP_V4_ADDR_MASK, FWP_V6_ADDR_AND_MASK, FWP_V6_ADDR_MASK, FWP_VALUE0,
        FWP_VALUE0_0,
    };
    use windows::Win32::System::Rpc::RPC_C_AUTHN_WINNT;

    // Dedicated Netpane WFP Sublayer GUID (independent of Windows Defender)
    const NETPANE_SUBLAYER_GUID: GUID = GUID::from_u128(0x8e6b4f12_91c3_4d7a_a84f_31b5c0d9e201);

    struct EngineHandle(HANDLE);
    // SAFETY: WFP engine handles from `FwpmEngineOpen0` are thread-safe kernel RPC handles
    // serialized through our `Mutex<Option<WfpSession>>`.
    unsafe impl Send for EngineHandle {}

    struct WfpSession {
        engine: EngineHandle,
        active_filter_ids: Vec<u64>,
    }

    impl Drop for WfpSession {
        fn drop(&mut self) {
            // SAFETY: Closes owned WFP dynamic session handle; BFE cleans up all session filters.
            unsafe {
                let _ = FwpmEngineClose0(self.engine.0);
            }
        }
    }

    pub struct NativeWfpController {
        session: Mutex<Option<WfpSession>>,
    }

    impl std::fmt::Debug for NativeWfpController {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("NativeWfpController").finish()
        }
    }

    impl Default for NativeWfpController {
        fn default() -> Self {
            Self::new()
        }
    }

    impl NativeWfpController {
        #[must_use]
        pub fn new() -> Self {
            Self {
                session: Mutex::new(None),
            }
        }

        /// Reconciles active Windows Filtering Platform rules to match
        /// `(enabled, mode, blocked_exe_paths, allowed_exe_paths)`.
        /// Returns `Ok(true)` if WFP rules are actively enforced, or `Ok(false)` if running without
        /// Administrator rights (graceful Standard Mode).
        pub fn sync_state(
            &self,
            enabled: bool,
            mode: FirewallMode,
            blocked_exe_paths: &[String],
            allowed_exe_paths: &[String],
        ) -> Result<bool> {
            let mut guard = self
                .session
                .lock()
                .map_err(|_| PlatformError::OsError("WFP mutex poisoned".to_string()))?;

            if guard.is_none() {
                match open_dynamic_session() {
                    Ok(sess) => *guard = Some(sess),
                    Err(PlatformError::AccessDenied(_)) => return Ok(false),
                    Err(e) => return Err(e),
                }
            }

            let Some(sess) = guard.as_mut() else {
                return Ok(false);
            };

            // SAFETY: All WFP handles, transaction boundaries, and allocated blobs are strictly
            // scoped and cleaned up before returning.
            unsafe {
                let tx_rc = FwpmTransactionBegin0(sess.engine.0, 0);
                if tx_rc != ERROR_SUCCESS.0 {
                    return Err(PlatformError::OsError(format!(
                        "FwpmTransactionBegin0 failed: {tx_rc}"
                    )));
                }

                // Clear previous Netpane filters inside the transaction
                for fid in sess.active_filter_ids.drain(..) {
                    let _ = FwpmFilterDeleteById0(sess.engine.0, fid);
                }

                let mut new_ids = Vec::new();
                let apply_result: Result<()> = (|| {
                    if !enabled {
                        return Ok(());
                    }

                    if mode == FirewallMode::Lockdown {
                        add_loopback_permit_filters(sess.engine.0, &mut new_ids)?;
                        add_lockdown_block_filters(sess.engine.0, &mut new_ids)?;
                    } else if mode == FirewallMode::AskToConnect {
                        add_loopback_permit_filters(sess.engine.0, &mut new_ids)?;
                        add_core_windows_permit_filters(sess.engine.0, &mut new_ids)?;
                        for exe_path in allowed_exe_paths {
                            if Path::new(exe_path).is_file() {
                                add_app_action_filters(
                                    sess.engine.0,
                                    exe_path,
                                    FWP_ACTION_PERMIT,
                                    12,
                                    "Netpane Allow",
                                    &mut new_ids,
                                )?;
                            }
                        }
                        for exe_path in blocked_exe_paths {
                            if is_protected_from_blocking(exe_path)
                                || !Path::new(exe_path).is_file()
                            {
                                continue;
                            }
                            add_app_action_filters(
                                sess.engine.0,
                                exe_path,
                                FWP_ACTION_BLOCK,
                                10,
                                "Netpane Block",
                                &mut new_ids,
                            )?;
                        }
                        // Default catch-all block for unrecognized new apps until user clicks Allow
                        add_lockdown_block_filters(sess.engine.0, &mut new_ids)?;
                    } else {
                        for exe_path in blocked_exe_paths {
                            if is_protected_from_blocking(exe_path)
                                || !Path::new(exe_path).is_file()
                            {
                                continue;
                            }
                            add_app_action_filters(
                                sess.engine.0,
                                exe_path,
                                FWP_ACTION_BLOCK,
                                10,
                                "Netpane Block",
                                &mut new_ids,
                            )?;
                        }
                    }
                    Ok(())
                })();

                match apply_result {
                    Ok(()) => {
                        let commit_rc = FwpmTransactionCommit0(sess.engine.0);
                        if commit_rc != ERROR_SUCCESS.0 {
                            let _ = FwpmTransactionAbort0(sess.engine.0);
                            return Err(PlatformError::OsError(format!(
                                "FwpmTransactionCommit0 failed: {commit_rc}"
                            )));
                        }
                        sess.active_filter_ids = new_ids;
                        tracing::info!(
                            enabled,
                            ?mode,
                            filter_count = sess.active_filter_ids.len(),
                            "Reconciled Windows WFP firewall filters"
                        );
                        Ok(true)
                    }
                    Err(err) => {
                        let _ = FwpmTransactionAbort0(sess.engine.0);
                        Err(err)
                    }
                }
            }
        }
    }

    fn open_dynamic_session() -> Result<WfpSession> {
        let mut sess_name: Vec<u16> = "Netpane Dynamic Firewall Session"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut sublayer_name: Vec<u16> = "Netpane Firewall Sublayer"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut sublayer_desc: Vec<u16> =
            "User-controlled per-app firewall rules managed by Netpane"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

        // SAFETY: Buffers remain valid for the duration of `FwpmEngineOpen0` and `FwpmSubLayerAdd0`.
        unsafe {
            let session_cfg = FWPM_SESSION0 {
                flags: FWPM_SESSION_FLAG_DYNAMIC,
                displayData: FWPM_DISPLAY_DATA0 {
                    name: PWSTR(sess_name.as_mut_ptr()),
                    description: PWSTR::null(),
                },
                ..Default::default()
            };

            let mut engine = HANDLE::default();
            let rc = FwpmEngineOpen0(
                PCWSTR::null(),
                RPC_C_AUTHN_WINNT,
                None,
                Some(&session_cfg),
                &mut engine,
            );
            if rc == ERROR_ACCESS_DENIED.0 {
                return Err(PlatformError::AccessDenied(
                    "Administrator rights required to manage Windows WFP firewall".to_string(),
                ));
            }
            if rc != ERROR_SUCCESS.0 {
                return Err(PlatformError::OsError(format!(
                    "FwpmEngineOpen0 failed with Win32 error {rc}"
                )));
            }

            let sublayer = FWPM_SUBLAYER0 {
                subLayerKey: NETPANE_SUBLAYER_GUID,
                displayData: FWPM_DISPLAY_DATA0 {
                    name: PWSTR(sublayer_name.as_mut_ptr()),
                    description: PWSTR(sublayer_desc.as_mut_ptr()),
                },
                weight: 0x7FFF,
                ..Default::default()
            };

            // Add dynamic sublayer (ignore already-exists error 0x80320009 if re-opened)
            let _ = FwpmSubLayerAdd0(engine, &sublayer, None);

            Ok(WfpSession {
                engine: EngineHandle(engine),
                active_filter_ids: Vec::new(),
            })
        }
    }

    unsafe fn add_core_windows_permit_filters(
        engine: HANDLE,
        out_ids: &mut Vec<u64>,
    ) -> Result<()> {
        let mut core_paths: Vec<String> = vec![
            r"C:\Windows\System32\svchost.exe".to_string(),
            r"C:\Windows\System32\lsass.exe".to_string(),
            r"C:\Windows\System32\services.exe".to_string(),
        ];
        if let Ok(self_exe) = std::env::current_exe() {
            if let Some(s) = self_exe.to_str() {
                core_paths.push(s.to_string());
            }
        }
        for path in core_paths {
            if Path::new(&path).is_file() {
                add_app_action_filters(
                    engine,
                    &path,
                    FWP_ACTION_PERMIT,
                    14,
                    "Netpane Core Allow",
                    out_ids,
                )?;
            }
        }
        Ok(())
    }

    unsafe fn add_app_action_filters(
        engine: HANDLE,
        exe_path: &str,
        action: windows::Win32::NetworkManagement::WindowsFilteringPlatform::FWP_ACTION_TYPE,
        weight: u8,
        prefix: &str,
        out_ids: &mut Vec<u64>,
    ) -> Result<()> {
        let wide_path: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut app_id_ptr: *mut FWP_BYTE_BLOB = std::ptr::null_mut();

        let rc = FwpmGetAppIdFromFileName0(PCWSTR(wide_path.as_ptr()), &mut app_id_ptr);
        if rc != ERROR_SUCCESS.0 || app_id_ptr.is_null() {
            tracing::warn!(
                exe_path,
                rc,
                "Skipping WFP app rule: FwpmGetAppIdFromFileName0 failed"
            );
            return Ok(());
        }

        let mut filter_name: Vec<u16> = format!("{prefix}: {exe_path}")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let layers = [
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
        ];

        for layer in layers {
            let condition = FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_ALE_APP_ID,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_BYTE_BLOB_TYPE,
                    Anonymous: FWP_CONDITION_VALUE0_0 {
                        byteBlob: app_id_ptr,
                    },
                },
            };

            let mut filter = FWPM_FILTER0 {
                displayData: FWPM_DISPLAY_DATA0 {
                    name: PWSTR(filter_name.as_mut_ptr()),
                    description: PWSTR::null(),
                },
                layerKey: layer,
                subLayerKey: NETPANE_SUBLAYER_GUID,
                weight: FWP_VALUE0 {
                    r#type: FWP_UINT8,
                    Anonymous: FWP_VALUE0_0 { uint8: weight },
                },
                numFilterConditions: 1,
                filterCondition: &condition as *const FWPM_FILTER_CONDITION0 as *mut _,
                ..Default::default()
            };
            filter.action.r#type = action;

            let mut fid = 0u64;
            let add_rc = FwpmFilterAdd0(engine, &filter, None, Some(&mut fid));
            if add_rc == ERROR_SUCCESS.0 {
                out_ids.push(fid);
            }
        }

        let mut raw_ptr = app_id_ptr.cast::<c_void>();
        FwpmFreeMemory0(&mut raw_ptr);
        Ok(())
    }

    unsafe fn add_loopback_permit_filters(engine: HANDLE, out_ids: &mut Vec<u64>) -> Result<()> {
        let mut name: Vec<u16> = "Netpane Allow Local Loopback"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        // 127.0.0.0 / 255.0.0.0 in host byte order for WFP FWP_V4_ADDR_AND_MASK
        let mut v4_mask = FWP_V4_ADDR_AND_MASK {
            addr: 0x7F00_0000,
            mask: 0xFF00_0000,
        };
        let cond_v4 = FWPM_FILTER_CONDITION0 {
            fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
            matchType: FWP_MATCH_EQUAL,
            conditionValue: FWP_CONDITION_VALUE0 {
                r#type: FWP_V4_ADDR_MASK,
                Anonymous: FWP_CONDITION_VALUE0_0 {
                    v4AddrMask: &mut v4_mask,
                },
            },
        };

        for layer in [
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
        ] {
            let mut filter = FWPM_FILTER0 {
                displayData: FWPM_DISPLAY_DATA0 {
                    name: PWSTR(name.as_mut_ptr()),
                    description: PWSTR::null(),
                },
                layerKey: layer,
                subLayerKey: NETPANE_SUBLAYER_GUID,
                weight: FWP_VALUE0 {
                    r#type: FWP_UINT8,
                    Anonymous: FWP_VALUE0_0 { uint8: 15 },
                },
                numFilterConditions: 1,
                filterCondition: &cond_v4 as *const FWPM_FILTER_CONDITION0 as *mut _,
                ..Default::default()
            };
            filter.action.r#type = FWP_ACTION_PERMIT;
            let mut fid = 0u64;
            if FwpmFilterAdd0(engine, &filter, None, Some(&mut fid)) == ERROR_SUCCESS.0 {
                out_ids.push(fid);
            }
        }

        // ::1 / 128 for IPv6 loopback
        let mut v6_mask = FWP_V6_ADDR_AND_MASK {
            addr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
            prefixLength: 128,
        };
        let cond_v6 = FWPM_FILTER_CONDITION0 {
            fieldKey: FWPM_CONDITION_IP_REMOTE_ADDRESS,
            matchType: FWP_MATCH_EQUAL,
            conditionValue: FWP_CONDITION_VALUE0 {
                r#type: FWP_V6_ADDR_MASK,
                Anonymous: FWP_CONDITION_VALUE0_0 {
                    v6AddrMask: &mut v6_mask,
                },
            },
        };

        for layer in [
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
        ] {
            let mut filter = FWPM_FILTER0 {
                displayData: FWPM_DISPLAY_DATA0 {
                    name: PWSTR(name.as_mut_ptr()),
                    description: PWSTR::null(),
                },
                layerKey: layer,
                subLayerKey: NETPANE_SUBLAYER_GUID,
                weight: FWP_VALUE0 {
                    r#type: FWP_UINT8,
                    Anonymous: FWP_VALUE0_0 { uint8: 15 },
                },
                numFilterConditions: 1,
                filterCondition: &cond_v6 as *const FWPM_FILTER_CONDITION0 as *mut _,
                ..Default::default()
            };
            filter.action.r#type = FWP_ACTION_PERMIT;
            let mut fid = 0u64;
            if FwpmFilterAdd0(engine, &filter, None, Some(&mut fid)) == ERROR_SUCCESS.0 {
                out_ids.push(fid);
            }
        }

        Ok(())
    }

    unsafe fn add_lockdown_block_filters(engine: HANDLE, out_ids: &mut Vec<u64>) -> Result<()> {
        let mut name: Vec<u16> = "Netpane Lockdown Block All"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let layers = [
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
        ];

        for layer in layers {
            let mut filter = FWPM_FILTER0 {
                displayData: FWPM_DISPLAY_DATA0 {
                    name: PWSTR(name.as_mut_ptr()),
                    description: PWSTR::null(),
                },
                layerKey: layer,
                subLayerKey: NETPANE_SUBLAYER_GUID,
                weight: FWP_VALUE0 {
                    r#type: FWP_UINT8,
                    Anonymous: FWP_VALUE0_0 { uint8: 5 },
                },
                ..Default::default()
            };
            filter.action.r#type = FWP_ACTION_BLOCK;
            let mut fid = 0u64;
            if FwpmFilterAdd0(engine, &filter, None, Some(&mut fid)) == ERROR_SUCCESS.0 {
                out_ids.push(fid);
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
pub use inner::NativeWfpController;

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct NativeWfpController;

#[cfg(not(windows))]
impl NativeWfpController {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    pub fn sync_state(
        &self,
        _enabled: bool,
        _mode: FirewallMode,
        _blocked_exe_paths: &[String],
        _allowed_exe_paths: &[String],
    ) -> Result<bool> {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_netpane_and_kernel_pseudo_paths_from_blocking() {
        assert!(is_protected_from_blocking(
            r"D:\Projects\netpane\target\debug\netpane-daemon.exe"
        ));
        assert!(is_protected_from_blocking(
            r"C:\Program Files\Netpane\netpane-desktop.exe"
        ));
        assert!(is_protected_from_blocking("System"));
        assert!(is_protected_from_blocking("System Service (5288)"));
        assert!(!is_protected_from_blocking(
            r"C:\Program Files\Brave\brave.exe"
        ));
    }
}
