//! Native Windows Service Control Manager (SCM) lifecycle support so `netpane-daemon`
//! can run silently in the background as `NetpaneService` (`LOCAL SYSTEM`) on boot.

pub const SERVICE_NAME: &str = "NetpaneService";
pub const SERVICE_DISPLAY_NAME: &str = "Netpane Network Monitor & Firewall Service";

#[cfg(windows)]
mod inner {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::NO_ERROR;
    use windows::Win32::System::Services::{
        RegisterServiceCtrlHandlerExW, SetServiceStatus, StartServiceCtrlDispatcherW,
        SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_INTERROGATE,
        SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_START_PENDING,
        SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STATUS_HANDLE, SERVICE_STOPPED,
        SERVICE_STOP_PENDING, SERVICE_TABLE_ENTRYW, SERVICE_WIN32_OWN_PROCESS,
    };

    type ServiceRunner = Box<dyn FnOnce(Arc<AtomicBool>) + Send + 'static>;

    static RUNNER: OnceLock<std::sync::Mutex<Option<ServiceRunner>>> = OnceLock::new();
    static STOP_FLAG: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    static STATUS_HANDLE: OnceLock<isize> = OnceLock::new();

    /// Registers `NetpaneService` with the Windows Service Control Manager and blocks until
    /// Windows sends `STOP` or `SHUTDOWN`.
    pub fn run_windows_service<F>(runner: F) -> Result<(), String>
    where
        F: FnOnce(Arc<AtomicBool>) + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let _ = STOP_FLAG.set(stop);
        let cell = RUNNER.get_or_init(|| std::sync::Mutex::new(None));
        if let Ok(mut guard) = cell.lock() {
            *guard = Some(Box::new(runner));
        }

        let mut wide_name: Vec<u16> = super::SERVICE_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let table = [
            SERVICE_TABLE_ENTRYW {
                lpServiceName: PWSTR(wide_name.as_mut_ptr()),
                lpServiceProc: Some(service_main),
            },
            SERVICE_TABLE_ENTRYW {
                lpServiceName: PWSTR::null(),
                lpServiceProc: None,
            },
        ];

        // SAFETY: `table` is null-terminated as required by `StartServiceCtrlDispatcherW` and
        // `wide_name` stays alive until the dispatcher returns after service stop.
        unsafe {
            StartServiceCtrlDispatcherW(table.as_ptr())
                .map_err(|e| format!("StartServiceCtrlDispatcherW failed: {e}"))
        }
    }

    unsafe extern "system" fn service_main(_argc: u32, _argv: *mut PWSTR) {
        let wide_name: Vec<u16> = super::SERVICE_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let Ok(handle) =
            RegisterServiceCtrlHandlerExW(PCWSTR(wide_name.as_ptr()), Some(control_handler), None)
        else {
            return;
        };
        let _ = STATUS_HANDLE.set(handle.0 as isize);

        report_status(handle, SERVICE_START_PENDING, 0);
        report_status(
            handle,
            SERVICE_RUNNING,
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
        );

        let runner = RUNNER
            .get()
            .and_then(|m| m.lock().ok())
            .and_then(|mut g| g.take());
        let stop = STOP_FLAG
            .get()
            .cloned()
            .unwrap_or_else(|| Arc::new(AtomicBool::new(false)));

        if let Some(f) = runner {
            f(stop);
        }

        report_status(handle, SERVICE_STOPPED, 0);
    }

    unsafe extern "system" fn control_handler(
        control: u32,
        _event_type: u32,
        _event_data: *mut c_void,
        _context: *mut c_void,
    ) -> u32 {
        match control {
            SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
                if let Some(flag) = STOP_FLAG.get() {
                    flag.store(true, Ordering::SeqCst);
                }
                if let Some(&raw) = STATUS_HANDLE.get() {
                    let handle = SERVICE_STATUS_HANDLE(raw as *mut c_void);
                    report_status(handle, SERVICE_STOP_PENDING, 0);
                }
                NO_ERROR.0
            }
            SERVICE_CONTROL_INTERROGATE => NO_ERROR.0,
            _ => NO_ERROR.0,
        }
    }

    unsafe fn report_status(
        handle: SERVICE_STATUS_HANDLE,
        state: SERVICE_STATUS_CURRENT_STATE,
        controls_accepted: u32,
    ) {
        let status = SERVICE_STATUS {
            dwServiceType: SERVICE_WIN32_OWN_PROCESS,
            dwCurrentState: state,
            dwControlsAccepted: controls_accepted,
            dwWin32ExitCode: NO_ERROR.0,
            dwServiceSpecificExitCode: 0,
            dwCheckPoint: 0,
            dwWaitHint: 3000,
        };
        let _ = SetServiceStatus(handle, &status);
    }
}

#[cfg(windows)]
pub use inner::run_windows_service;

#[cfg(not(windows))]
pub fn run_windows_service<F>(_runner: F) -> Result<(), String>
where
    F: FnOnce(std::sync::Arc<std::sync::atomic::AtomicBool>) + Send + 'static,
{
    Err("Windows Service mode is only supported on Windows".to_string())
}
