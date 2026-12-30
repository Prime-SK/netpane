//! Lightweight Windows CPU % and RAM % sampler (`GetSystemTimes` + `GlobalMemoryStatusEx`)
//! for the optional Graph toolbar hardware activity overlay.

use std::sync::Mutex;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HardwareSnapshot {
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
}

#[derive(Debug, Default)]
pub struct WindowsHardwareMonitor {
    prev_cpu: Mutex<Option<(u64, u64, u64)>>,
}

impl WindowsHardwareMonitor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn sample(&self) -> HardwareSnapshot {
        let (ram_percent, ram_used_mb, ram_total_mb) = sample_memory();
        let cpu_percent = self.sample_cpu();
        HardwareSnapshot {
            cpu_percent,
            ram_percent,
            ram_used_mb,
            ram_total_mb,
        }
    }

    #[cfg(windows)]
    fn sample_cpu(&self) -> u8 {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::GetSystemTimes;

        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();

        // SAFETY: Stack-allocated `FILETIME` structs are valid writable targets for `GetSystemTimes`.
        let ok =
            unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() };
        if !ok {
            return 0;
        }

        let cur_idle = filetime_to_u64(idle);
        let cur_kernel = filetime_to_u64(kernel);
        let cur_user = filetime_to_u64(user);

        let Ok(mut guard) = self.prev_cpu.lock() else {
            return 0;
        };
        let prev = guard.replace((cur_idle, cur_kernel, cur_user));
        let Some((prev_idle, prev_kernel, prev_user)) = prev else {
            return 0;
        };

        let d_idle = cur_idle.saturating_sub(prev_idle);
        let d_kernel = cur_kernel.saturating_sub(prev_kernel);
        let d_user = cur_user.saturating_sub(prev_user);
        let total = d_kernel.saturating_add(d_user);
        if total == 0 {
            return 0;
        }
        let busy = total.saturating_sub(d_idle);
        ((busy.saturating_mul(100)) / total).min(100) as u8
    }

    #[cfg(not(windows))]
    fn sample_cpu(&self) -> u8 {
        0
    }
}

#[cfg(windows)]
fn filetime_to_u64(ft: windows::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

#[cfg(windows)]
fn sample_memory() -> (u8, u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };

    // SAFETY: `status.dwLength` is initialized to the exact size of `MEMORYSTATUSEX`.
    let ok = unsafe { GlobalMemoryStatusEx(&mut status).is_ok() };
    if !ok {
        return (0, 0, 0);
    }

    let total_mb = status.ullTotalPhys / (1024 * 1024);
    let avail_mb = status.ullAvailPhys / (1024 * 1024);
    let used_mb = total_mb.saturating_sub(avail_mb);
    let pct = status.dwMemoryLoad.min(100) as u8;
    (pct, used_mb, total_mb)
}

#[cfg(not(windows))]
fn sample_memory() -> (u8, u64, u64) {
    (0, 0, 0)
}
