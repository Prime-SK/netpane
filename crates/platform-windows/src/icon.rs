//! Extracts native Windows application icons (`.exe`) as compact 32x32 RGBA PNG bytes.

use std::path::Path;

#[cfg(windows)]
#[must_use]
pub fn extract_exe_icon_png(exe_path: &str) -> Option<Vec<u8>> {
    use std::ffi::c_void;
    use std::mem;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    if exe_path.starts_with("pid:") || !Path::new(exe_path).is_file() {
        return None;
    }

    let wide_path: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: Every acquired HICON, HBITMAP, and screen HDC is cleaned up unconditionally
    // before returning so no Win32 GDI handles leak across long daemon lifetimes.
    unsafe {
        let mut sfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wide_path.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut sfi),
            mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        );
        if res == 0 || sfi.hIcon.is_invalid() {
            return None;
        }

        let mut icon_info = ICONINFO::default();
        let got_info = GetIconInfo(sfi.hIcon, &mut icon_info).is_ok();
        let _ = DestroyIcon(sfi.hIcon);
        if !got_info {
            return None;
        }

        let result = (|| -> Option<Vec<u8>> {
            let hbm_color = icon_info.hbmColor;
            if hbm_color.is_invalid() {
                return None;
            }

            let mut bmp = BITMAP::default();
            if GetObjectW(
                hbm_color.into(),
                mem::size_of::<BITMAP>() as i32,
                Some((&mut bmp as *mut BITMAP).cast::<c_void>()),
            ) == 0
            {
                return None;
            }

            let w = bmp.bmWidth;
            let h = bmp.bmHeight.abs();
            if w <= 0 || h <= 0 || w > 128 || h > 128 {
                return None;
            }

            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
            let hdc = GetDC(None);
            if hdc.is_invalid() {
                return None;
            }
            let lines = GetDIBits(
                hdc,
                hbm_color,
                0,
                h as u32,
                Some(pixels.as_mut_ptr().cast::<c_void>()),
                &mut bi,
                DIB_RGB_COLORS,
            );
            let _ = ReleaseDC(None, hdc);
            if lines == 0 {
                return None;
            }

            // Convert BGRA -> RGBA and ensure legacy non-alpha icons remain visible
            let mut has_alpha = false;
            for chunk in pixels.as_chunks_mut::<4>().0 {
                chunk.swap(0, 2);
                if chunk[3] != 0 {
                    has_alpha = true;
                }
            }
            if !has_alpha {
                for chunk in pixels.as_chunks_mut::<4>().0 {
                    if chunk[0] != 0 || chunk[1] != 0 || chunk[2] != 0 {
                        chunk[3] = 255;
                    }
                }
            }

            encode_rgba_png(w as u32, h as u32, &pixels)
        })();

        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor.into());
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask.into());
        }

        result
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn extract_exe_icon_png(_exe_path: &str) -> Option<Vec<u8>> {
    None
}

fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}
