//! Windows process metadata resolver (executable path, Toolhelp32 name fallback for
//! protected SYSTEM processes, FileDescription display name, CompanyName publisher,
//! cached SHA-256 digest, and native Windows `.exe` icon PNG).

use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

use async_trait::async_trait;
use netpane_core_model::SignatureStatus;
use netpane_platform_traits::{PlatformError, ProcessInspector, ProcessMetadata, Result};
use sha2::{Digest, Sha256};

use crate::icon::extract_exe_icon_png;
use crate::security::verify_authenticode;

#[derive(Debug, Default)]
pub struct WindowsProcessInspector {
    pid_cache: RwLock<HashMap<u32, ProcessMetadata>>,
    hash_cache: RwLock<HashMap<String, String>>,
    icon_cache: RwLock<HashMap<String, Option<Vec<u8>>>>,
    sig_cache: RwLock<HashMap<String, SignatureStatus>>,
}

impl WindowsProcessInspector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Synchronously resolves PID metadata with an in-memory cache so high-rate ETW ticks
    /// avoid repeated Win32 syscalls and disk reads.
    #[must_use]
    pub fn resolve_pid_cached(&self, pid: u32) -> ProcessMetadata {
        if let Ok(cache) = self.pid_cache.read() {
            if let Some(meta) = cache.get(&pid) {
                return meta.clone();
            }
        }

        let meta = self.resolve_pid_uncached(pid);
        if let Ok(mut cache) = self.pid_cache.write() {
            if cache.len() > 4_096 {
                cache.clear();
            }
            cache.insert(pid, meta.clone());
        }
        meta
    }

    fn resolve_pid_uncached(&self, pid: u32) -> ProcessMetadata {
        if pid == 0 {
            return ProcessMetadata {
                pid,
                exe_path: "System Idle Process".to_string(),
                display_name: "System Idle Process".to_string(),
                publisher: Some("Microsoft Windows".to_string()),
                sha256: None,
                signature_status: SignatureStatus::Verified,
                icon_png: None,
            };
        }
        if pid == 4 {
            return ProcessMetadata {
                pid,
                exe_path: "System".to_string(),
                display_name: "NT Kernel & System".to_string(),
                publisher: Some("Microsoft Windows".to_string()),
                sha256: None,
                signature_status: SignatureStatus::Verified,
                icon_png: None,
            };
        }

        let exe_path = query_exe_path(pid)
            .or_else(|| query_toolhelp_process_name(pid))
            .unwrap_or_else(|| format!("System Service ({pid})"));

        let fallback_name = Path::new(&exe_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&exe_path)
            .to_string();

        let (file_desc, company) = query_version_strings(&exe_path);
        let display_name = file_desc
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| friendly_fallback_name(&fallback_name));
        let publisher = company.filter(|s| !s.trim().is_empty());
        let sha256 = self.hash_file_cached(&exe_path);
        let signature_status = self.signature_cached(&exe_path);
        let icon_png = self.icon_cached(&exe_path);

        ProcessMetadata {
            pid,
            exe_path,
            display_name,
            publisher,
            sha256,
            signature_status,
            icon_png,
        }
    }

    fn signature_cached(&self, exe_path: &str) -> SignatureStatus {
        if !Path::new(exe_path).is_file() {
            return SignatureStatus::Unknown;
        }
        if let Ok(cache) = self.sig_cache.read() {
            if let Some(status) = cache.get(exe_path) {
                return *status;
            }
        }
        let status = verify_authenticode(exe_path);
        if let Ok(mut cache) = self.sig_cache.write() {
            if cache.len() > 2_048 {
                cache.clear();
            }
            cache.insert(exe_path.to_string(), status);
        }
        status
    }

    fn hash_file_cached(&self, exe_path: &str) -> Option<String> {
        if !Path::new(exe_path).is_file() {
            return None;
        }
        if let Ok(cache) = self.hash_cache.read() {
            if let Some(digest) = cache.get(exe_path) {
                return Some(digest.clone());
            }
        }
        let digest = compute_sha256_capped(exe_path)?;
        if let Ok(mut cache) = self.hash_cache.write() {
            if cache.len() > 2_048 {
                cache.clear();
            }
            cache.insert(exe_path.to_string(), digest.clone());
        }
        Some(digest)
    }

    fn icon_cached(&self, exe_path: &str) -> Option<Vec<u8>> {
        if !Path::new(exe_path).is_file() {
            return None;
        }
        if let Ok(cache) = self.icon_cache.read() {
            if let Some(icon) = cache.get(exe_path) {
                return icon.clone();
            }
        }
        let icon = extract_exe_icon_png(exe_path);
        if let Ok(mut cache) = self.icon_cache.write() {
            if cache.len() > 2_048 {
                cache.clear();
            }
            cache.insert(exe_path.to_string(), icon.clone());
        }
        icon
    }
}

fn friendly_fallback_name(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "svchost.exe" => "Host Process for Windows Services".to_string(),
        "msmpeng.exe" => "Microsoft Defender Antimalware Service".to_string(),
        "mpdefendercoreservice.exe" => "Microsoft Defender Core Service".to_string(),
        "lsass.exe" => "Local Security Authority Process".to_string(),
        "services.exe" => "Windows Services Controller".to_string(),
        _ => name.to_string(),
    }
}

#[async_trait]
impl ProcessInspector for WindowsProcessInspector {
    async fn inspect_pid(&self, pid: u32) -> Result<ProcessMetadata> {
        Ok(self.resolve_pid_cached(pid))
    }
}

fn compute_sha256_capped(path: &str) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > 150 * 1024 * 1024 {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32_768];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let bytes = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Some(hex)
}

#[cfg(windows)]
fn query_exe_path(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: OpenProcess returns an owned Win32 HANDLE closed unconditionally before returning.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        if handle.is_invalid() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if ok && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn query_exe_path(_pid: u32) -> Option<String> {
    None
}

/// Resolves executable filename for protected Windows services / SYSTEM PIDs where
/// `OpenProcess` fails with `ACCESS_DENIED`.
#[cfg(windows)]
fn query_toolhelp_process_name(target_pid: u32) -> Option<String> {
    use std::mem;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: Snapshot handle is closed unconditionally before returning; `PROCESSENTRY32W`
    // has its `dwSize` initialized before calling Toolhelp32 iteration APIs.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        if snap.is_invalid() {
            return None;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID == target_pid {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    if !name.is_empty() {
                        // Prefer full System32 path if the file exists there so icons/version work
                        let sys32 = format!(r"C:\Windows\System32\{name}");
                        if Path::new(&sys32).is_file() {
                            found = Some(sys32);
                        } else {
                            found = Some(name);
                        }
                    }
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

#[cfg(not(windows))]
fn query_toolhelp_process_name(_target_pid: u32) -> Option<String> {
    None
}

#[cfg(windows)]
fn query_version_strings(exe_path: &str) -> (Option<String>, Option<String>) {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW};

    if !Path::new(exe_path).is_file() {
        return (None, None);
    }

    let wide_path: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: All Win32 version API buffers are properly sized, null-terminated UTF-16 strings.
    unsafe {
        let mut unused_handle = 0u32;
        let size = GetFileVersionInfoSizeW(PCWSTR(wide_path.as_ptr()), Some(&mut unused_handle));
        if size == 0 {
            return (None, None);
        }

        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(
            PCWSTR(wide_path.as_ptr()),
            Some(0),
            size,
            data.as_mut_ptr().cast::<c_void>(),
        )
        .is_err()
        {
            return (None, None);
        }

        let (lang, codepage) = query_translation(&data).unwrap_or((0x0409, 0x04B0));
        let desc = query_string_field(&data, lang, codepage, "FileDescription")
            .or_else(|| query_string_field(&data, 0x0409, 0x04B0, "FileDescription"));
        let company = query_string_field(&data, lang, codepage, "CompanyName")
            .or_else(|| query_string_field(&data, 0x0409, 0x04B0, "CompanyName"));

        (desc, company)
    }
}

#[cfg(windows)]
unsafe fn query_translation(data: &[u8]) -> Option<(u16, u16)> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::VerQueryValueW;

    let sub_block: Vec<u16> = r"\VarFileInfo\Translation"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    if VerQueryValueW(
        data.as_ptr().cast::<c_void>(),
        PCWSTR(sub_block.as_ptr()),
        &mut ptr,
        &mut len,
    )
    .as_bool()
        && !ptr.is_null()
        && len >= 4
    {
        let words = std::slice::from_raw_parts(ptr.cast::<u16>(), 2);
        return Some((words[0], words[1]));
    }
    None
}

#[cfg(windows)]
unsafe fn query_string_field(data: &[u8], lang: u16, codepage: u16, field: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::VerQueryValueW;

    let path = format!(r"\StringFileInfo\{lang:04x}{codepage:04x}\{field}");
    let sub_block: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    if VerQueryValueW(
        data.as_ptr().cast::<c_void>(),
        PCWSTR(sub_block.as_ptr()),
        &mut ptr,
        &mut len,
    )
    .as_bool()
        && !ptr.is_null()
        && len > 0
    {
        let slice = std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize);
        let trimmed = slice.split(|&c| c == 0).next().unwrap_or(&[]);
        let val = String::from_utf16_lossy(trimmed).trim().to_string();
        if !val.is_empty() {
            return Some(val);
        }
    }
    None
}

#[cfg(not(windows))]
fn query_version_strings(_exe_path: &str) -> (Option<String>, Option<String>) {
    (None, None)
}

/// Checks whether the current process holds Administrator privileges on Windows.
#[cfg(windows)]
#[must_use]
pub fn is_process_elevated() -> bool {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    // SAFETY: Queries elevation token for current process and closes token handle before returning.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast::<c_void>()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn is_process_elevated() -> bool {
    false
}

#[allow(dead_code)]
pub(crate) fn _to_os_err(msg: impl Into<String>) -> PlatformError {
    PlatformError::OsError(msg.into())
}
