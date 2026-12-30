use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

use base64::Engine as _;
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use netpane_core_model::{IpcRequest, IpcResponse};
use netpane_daemon::{default_db_path, ipc::try_pipe_request, NetpaneEngine};
use tokio::runtime::Runtime;
use tokio::sync::RwLock;

/// Shared Tokio runtime for running async Named Pipe IPC and embedded NetpaneEngine tasks
/// cleanly off the GPUI UI thread.
fn tokio_runtime() -> Option<&'static Runtime> {
    static RT: OnceLock<Option<Runtime>> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("netpane-ipc")
            .build()
            .ok()
    })
    .as_ref()
}

/// Zero-WebView2 backend client shared across all native GPUI views.
///
/// Automatically connects to an elevated `netpane-daemon.exe` over Windows Named Pipe
/// when running, or launches an embedded local `NetpaneEngine` directly in-process.
#[derive(Debug, Default, Clone)]
pub struct BackendClient {
    embedded: Arc<RwLock<Option<Arc<NetpaneEngine>>>>,
}

impl BackendClient {
    pub fn new() -> Self {
        Self::default()
    }

    /// Blocking dispatch safe to call on GPUI's background executor threads.
    pub fn dispatch_blocking(&self, req: IpcRequest) -> Result<IpcResponse, String> {
        let rt = tokio_runtime().ok_or_else(|| "Tokio runtime unavailable".to_string())?;
        rt.block_on(self.dispatch_async(req))
    }

    async fn dispatch_async(&self, req: IpcRequest) -> Result<IpcResponse, String> {
        if let Some(resp) = try_pipe_request(&req).await {
            if self.embedded.read().await.is_some() {
                let mut guard = self.embedded.write().await;
                if let Some(old) = guard.take() {
                    old.stop().await;
                }
            }
            return Ok(resp);
        }

        {
            let guard = self.embedded.read().await;
            if let Some(engine) = guard.as_ref().cloned() {
                drop(guard);
                return tokio::task::spawn_blocking(move || engine.handle_request(req, false))
                    .await
                    .map_err(|e| format!("Engine task failed: {e}"));
            }
        }

        let mut write_guard = self.embedded.write().await;
        if write_guard.is_none() {
            let db_path = default_db_path();
            match NetpaneEngine::start(db_path).await {
                Ok(engine) => {
                    *write_guard = Some(engine);
                }
                Err(err) => {
                    return Err(format!("Failed to start Netpane monitoring engine: {err}"));
                }
            }
        }

        if let Some(engine) = write_guard.as_ref().cloned() {
            drop(write_guard);
            tokio::task::spawn_blocking(move || engine.handle_request(req, false))
                .await
                .map_err(|e| format!("Engine task failed: {e}"))
        } else {
            Err("Netpane monitoring engine unavailable".to_string())
        }
    }
}

/// Decodes PNG bytes into tight RGBA8 pixel data (supports RGB, RGBA, Grayscale).
pub fn decode_png_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];

    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &[r, g, b] in raw.as_chunks::<3>().0 {
                out.extend_from_slice(&[r, g, b, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &[g, a] in raw.as_chunks::<2>().0 {
                out.extend_from_slice(&[g, g, g, a]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => return None,
    };

    Some((info.width, info.height, rgba))
}

/// Converts PNG bytes into a GPUI `Arc<RenderImage>` (DirectX 11 expects BGRA channel order).
pub fn png_to_render_image(png_bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let (w, h, mut bgra) = decode_png_rgba(png_bytes)?;
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = RgbaImage::from_raw(w, h, bgra)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

/// Embedded full-color Netpane brand logo decoded once into a reusable GPU `RenderImage`.
pub fn brand_logo_image() -> Option<Arc<RenderImage>> {
    static LOGO: OnceLock<Option<Arc<RenderImage>>> = OnceLock::new();
    LOGO.get_or_init(|| {
        static PNG_BYTES: &[u8] = include_bytes!("../../desktop/src-tauri/icons/32x32.png");
        png_to_render_image(PNG_BYTES)
    })
    .clone()
}

/// Decodes each app's PNG icon data URL once into a reusable DirectX `Arc<RenderImage>`
/// so 1-second polling never re-allocates icon bitmaps.
#[derive(Debug, Default)]
pub struct IconCache {
    images: HashMap<i64, Arc<RenderImage>>,
    by_url: HashMap<String, Arc<RenderImage>>,
}

impl IconCache {
    pub fn get(&self, app_id: i64) -> Option<Arc<RenderImage>> {
        self.images.get(&app_id).cloned()
    }

    pub fn get_url(&self, data_url: &str) -> Option<Arc<RenderImage>> {
        self.by_url.get(data_url).cloned()
    }

    pub fn ingest(&mut self, app_id: i64, data_url: Option<&str>) {
        if self.images.contains_key(&app_id) || self.images.len() >= 512 {
            return;
        }
        let Some(url) = data_url else {
            return;
        };
        if let Some(existing) = self.by_url.get(url) {
            self.images.insert(app_id, Arc::clone(existing));
            return;
        }
        if let Some(img) = decode_data_url(url) {
            if self.by_url.len() < 512 {
                self.by_url.insert(url.to_string(), Arc::clone(&img));
            }
            self.images.insert(app_id, img);
        }
    }

    pub fn ingest_url(&mut self, data_url: Option<&str>) {
        let Some(url) = data_url else {
            return;
        };
        if self.by_url.contains_key(url) || self.by_url.len() >= 512 {
            return;
        }
        if let Some(img) = decode_data_url(url) {
            self.by_url.insert(url.to_string(), img);
        }
    }
}

fn decode_data_url(url: &str) -> Option<Arc<RenderImage>> {
    let b64 = url.strip_prefix("data:image/png;base64,")?;
    let png_bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    png_to_render_image(&png_bytes)
}
