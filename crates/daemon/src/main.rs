//! Privileged Netpane background service (`netpane-daemon`).
//!
//! Runs continuously in the background, owns the SQLite WAL time-series store,
//! runs elevated Windows ETW capture (or Standard fallback), and serves the unprivileged
//! desktop UI over `\\.\pipe\netpane-daemon-v1`.

use anyhow::Result;
use netpane_daemon::{default_db_path, ipc::run_pipe_server, NetpaneEngine};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("netpane=info".parse()?))
        .init();

    let db_path = default_db_path();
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
