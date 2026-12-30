//! Privileged Netpane background service (`netpane-daemon`).
//!
//! Supports both interactive console runs (`netpane-daemon`) and native Windows Background
//! Service execution (`netpane-daemon --service`, installed via `--install-service`).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::{bail, Result};
use netpane_daemon::{
    default_db_path, engine::service_db_path, ipc::run_pipe_server, NetpaneEngine,
};
use netpane_platform_windows::{run_windows_service, SERVICE_DISPLAY_NAME, SERVICE_NAME};
use tracing_subscriber::EnvFilter;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("netpane=info".parse()?))
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let custom_db = parse_db_arg(&args);

    if args.iter().any(|a| a == "--install-service") {
        return install_windows_service();
    }
    if args.iter().any(|a| a == "--uninstall-service") {
        return uninstall_windows_service();
    }
    if args.iter().any(|a| a == "--service") {
        let db_path = custom_db.unwrap_or_else(service_db_path);
        return run_windows_service(move |stop_flag| {
            let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                let Ok(engine) = NetpaneEngine::start_with_mode(db_path, true).await else {
                    tracing::error!("Failed to initialize NetpaneEngine inside Windows Service");
                    return;
                };
                let server_eng = engine.clone();
                let server_handle = tokio::spawn(async move {
                    if let Err(err) = run_pipe_server(server_eng).await {
                        tracing::error!(error = %err, "IPC pipe server exited inside service");
                    }
                });

                while !stop_flag.load(Ordering::Relaxed) {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                server_handle.abort();
                engine.stop().await;
            });
        })
        .map_err(|e| anyhow::anyhow!(e));
    }

    let db_path = custom_db.unwrap_or_else(default_db_path);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(run_interactive(db_path))
}

async fn run_interactive(db_path: PathBuf) -> Result<()> {
    let engine = NetpaneEngine::start(db_path).await?;

    tokio::select! {
        res = run_pipe_server(engine.clone()) => {
            if let Err(err) = res {
                tracing::error!(error = %err, "IPC pipe server exited with error");
            }
        }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("Shutdown signal received; stopping netpane-daemon cleanly");
        }
    }

    engine.stop().await;
    Ok(())
}

fn parse_db_arg(args: &[String]) -> Option<PathBuf> {
    let pos = args.iter().position(|a| a == "--db")?;
    args.get(pos + 1).map(PathBuf::from)
}

fn install_windows_service() -> Result<()> {
    let exe = std::env::current_exe()?;
    let bin_path = format!("\"{}\" --service", exe.display());

    let create_out = Command::new("sc.exe")
        .args([
            "create",
            SERVICE_NAME,
            &format!("binPath= {bin_path}"),
            "start= auto",
            &format!("DisplayName= {SERVICE_DISPLAY_NAME}"),
        ])
        .output()?;

    if !create_out.status.success() {
        let stderr = String::from_utf8_lossy(&create_out.stderr);
        let stdout = String::from_utf8_lossy(&create_out.stdout);
        // Update binary path cleanly if the service is already registered
        if !stdout.contains("1073") && !stderr.contains("1073") {
            bail!("Failed to register {SERVICE_NAME} (run as Administrator): {stdout} {stderr}");
        }
        let _ = Command::new("sc.exe")
            .args(["config", SERVICE_NAME, &format!("binPath= {bin_path}")])
            .output();
    }

    let _ = Command::new("sc.exe")
        .args([
            "description",
            SERVICE_NAME,
            "Monitors live per-app network activity and enforces Windows WFP firewall rules for Netpane.",
        ])
        .output();

    let _ = Command::new("sc.exe")
        .args(["start", SERVICE_NAME])
        .output();

    tracing::info!(
        service = SERVICE_NAME,
        "Installed and started Netpane Windows Service"
    );
    Ok(())
}

fn uninstall_windows_service() -> Result<()> {
    let _ = Command::new("sc.exe").args(["stop", SERVICE_NAME]).output();
    let del_out = Command::new("sc.exe")
        .args(["delete", SERVICE_NAME])
        .output()?;

    if !del_out.status.success() {
        let stdout = String::from_utf8_lossy(&del_out.stdout);
        let stderr = String::from_utf8_lossy(&del_out.stderr);
        bail!("Failed to remove {SERVICE_NAME} (run as Administrator): {stdout} {stderr}");
    }
    tracing::info!(
        service = SERVICE_NAME,
        "Uninstalled Netpane Windows Service"
    );
    Ok(())
}
