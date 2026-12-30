//! Windows Named Pipe IPC server & client (`\\.\pipe\netpane-daemon-v1`).
//!
//! Uses simple length-prefixed UTF-8 JSON framing (`u32` little-endian length + body),
//! keeping IPC bounded, local-only, and zero-TCP-port.

use std::sync::Arc;

use netpane_core_model::{IpcRequest, IpcResponse};

use crate::engine::NetpaneEngine;

const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

#[cfg(windows)]
pub async fn run_pipe_server(engine: Arc<NetpaneEngine>) -> anyhow::Result<()> {
    use netpane_core_model::ipc::WINDOWS_IPC_PIPE;
    use netpane_platform_windows::pipe::create_ipc_named_pipe;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    tracing::info!(
        pipe = WINDOWS_IPC_PIPE,
        "Listening on Windows Named Pipe (DACL enabled)"
    );

    let mut server = create_ipc_named_pipe(WINDOWS_IPC_PIPE, true)?;

    loop {
        server.connect().await?;
        let connected = server;
        server = create_ipc_named_pipe(WINDOWS_IPC_PIPE, false)?;

        let eng = Arc::clone(&engine);
        tokio::spawn(async move {
            let mut pipe = connected;
            loop {
                let mut len_buf = [0u8; 4];
                if pipe.read_exact(&mut len_buf).await.is_err() {
                    break;
                }
                let frame_len = u32::from_le_bytes(len_buf) as usize;
                if frame_len == 0 || frame_len > MAX_FRAME_BYTES {
                    break;
                }
                let mut payload = vec![0u8; frame_len];
                if pipe.read_exact(&mut payload).await.is_err() {
                    break;
                }

                let response = match serde_json::from_slice::<IpcRequest>(&payload) {
                    Ok(req) => {
                        let eng_bg = Arc::clone(&eng);
                        tokio::task::spawn_blocking(move || eng_bg.handle_request(req, true))
                            .await
                            .unwrap_or_else(|e| IpcResponse::Error {
                                message: format!("IPC task failed: {e}"),
                            })
                    }
                    Err(err) => IpcResponse::Error {
                        message: format!("Invalid IPC request: {err}"),
                    },
                };

                let Ok(resp_bytes) = serde_json::to_vec(&response) else {
                    break;
                };
                let resp_len = (resp_bytes.len() as u32).to_le_bytes();
                if pipe.write_all(&resp_len).await.is_err()
                    || pipe.write_all(&resp_bytes).await.is_err()
                    || pipe.flush().await.is_err()
                {
                    break;
                }
            }
        });
    }
}

#[cfg(not(windows))]
pub async fn run_pipe_server(_engine: Arc<NetpaneEngine>) -> anyhow::Result<()> {
    anyhow::bail!("Named Pipe server is only supported on Windows")
}

/// Attempts a single request/response round-trip to an already-running `netpane-daemon`.
/// Returns `None` if no external daemon is listening on the pipe.
#[cfg(windows)]
pub async fn try_pipe_request(req: &IpcRequest) -> Option<IpcResponse> {
    use netpane_core_model::ipc::WINDOWS_IPC_PIPE;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::ClientOptions;

    let mut client = ClientOptions::new().open(WINDOWS_IPC_PIPE).ok()?;
    let payload = serde_json::to_vec(req).ok()?;
    let len_bytes = (payload.len() as u32).to_le_bytes();

    let timeout = match req {
        IpcRequest::ScanLanNow | IpcRequest::CheckVirusTotal { .. } => Duration::from_secs(15),
        _ => Duration::from_millis(1200),
    };

    tokio::time::timeout(timeout, async {
        client.write_all(&len_bytes).await.ok()?;
        client.write_all(&payload).await.ok()?;
        client.flush().await.ok()?;

        let mut resp_len_buf = [0u8; 4];
        client.read_exact(&mut resp_len_buf).await.ok()?;
        let resp_len = u32::from_le_bytes(resp_len_buf) as usize;
        if resp_len == 0 || resp_len > MAX_FRAME_BYTES {
            return None;
        }
        let mut resp_buf = vec![0u8; resp_len];
        client.read_exact(&mut resp_buf).await.ok()?;
        serde_json::from_slice::<IpcResponse>(&resp_buf).ok()
    })
    .await
    .ok()
    .flatten()
}

#[cfg(not(windows))]
pub async fn try_pipe_request(_req: &IpcRequest) -> Option<IpcResponse> {
    None
}
