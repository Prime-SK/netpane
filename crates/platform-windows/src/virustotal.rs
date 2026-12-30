//! Optional, strictly manual VirusTotal SHA-256 hash lookup using Windows native `WinHTTP`.
//!
//! Never runs automatically, never uploads executables — only sends the local file's SHA-256
//! digest when the user clicks "Check on VirusTotal" with their own API key.

use netpane_core_model::VirusTotalReport;

/// Queries `https://www.virustotal.com/api/v3/files/{sha256}` using the user's API key.
#[cfg(windows)]
#[must_use]
pub fn lookup_virustotal_hash(sha256: &str, api_key: &str) -> VirusTotalReport {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE,
    };

    let clean_hash = sha256.trim().to_ascii_lowercase();
    let permalink = format!("https://www.virustotal.com/gui/file/{clean_hash}");
    let clean_key = api_key.trim();

    if clean_hash.len() != 64 || !clean_hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return VirusTotalReport {
            sha256: clean_hash,
            found: false,
            malicious: 0,
            suspicious: 0,
            harmless: 0,
            undetected: 0,
            permalink,
            message: Some("App SHA-256 digest unavailable".to_string()),
        };
    }

    if clean_key.is_empty() {
        return VirusTotalReport {
            sha256: clean_hash,
            found: false,
            malicious: 0,
            suspicious: 0,
            harmless: 0,
            undetected: 0,
            permalink,
            message: Some("Add your free VirusTotal API key in Settings".to_string()),
        };
    }

    let agent: Vec<u16> = "Netpane/1.0\0".encode_utf16().collect();
    let host: Vec<u16> = "www.virustotal.com\0".encode_utf16().collect();
    let verb: Vec<u16> = "GET\0".encode_utf16().collect();
    let path: Vec<u16> = format!("/api/v3/files/{clean_hash}\0")
        .encode_utf16()
        .collect();
    let headers: Vec<u16> = format!("x-apikey: {clean_key}\r\nAccept: application/json\r\n")
        .encode_utf16()
        .collect();

    // SAFETY: Each WinHTTP handle is validated non-null before use and closed via `WinHttpCloseHandle`
    // in reverse creation order before returning.
    let http_res: Result<(u32, Vec<u8>), String> = unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return error_report(clean_hash, permalink, "WinHTTP session failed");
        }

        let conn = WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0);
        if conn.is_null() {
            let _ = WinHttpCloseHandle(session);
            return error_report(clean_hash, permalink, "Could not connect to VirusTotal");
        }

        let req = WinHttpOpenRequest(
            conn,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if req.is_null() {
            let _ = WinHttpCloseHandle(conn);
            let _ = WinHttpCloseHandle(session);
            return error_report(clean_hash, permalink, "Could not open HTTPS request");
        }

        let result = (|| -> Result<(u32, Vec<u8>), String> {
            WinHttpSendRequest(req, Some(&headers), None, 0, 0, 0)
                .map_err(|_| "Network request to VirusTotal failed".to_string())?;
            WinHttpReceiveResponse(req, std::ptr::null_mut())
                .map_err(|_| "No response received from VirusTotal".to_string())?;

            let mut status_code = 0u32;
            let mut status_len = std::mem::size_of::<u32>() as u32;
            let mut idx = 0u32;
            let _ = WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status_code as *mut u32).cast::<c_void>()),
                &mut status_len,
                &mut idx,
            );

            let mut body = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let mut read = 0u32;
                if WinHttpReadData(
                    req,
                    chunk.as_mut_ptr().cast::<c_void>(),
                    chunk.len() as u32,
                    &mut read,
                )
                .is_err()
                    || read == 0
                {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > 256 * 1024 {
                    break;
                }
            }
            Ok((status_code, body))
        })();

        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
        result
    };

    match http_res {
        Err(msg) => error_report(clean_hash, permalink, &msg),
        Ok((404, _)) => VirusTotalReport {
            sha256: clean_hash,
            found: false,
            malicious: 0,
            suspicious: 0,
            harmless: 0,
            undetected: 0,
            permalink,
            message: Some("Hash not found in VirusTotal database".to_string()),
        },
        Ok((401 | 403, _)) => error_report(clean_hash, permalink, "Invalid VirusTotal API key"),
        Ok((429, _)) => error_report(clean_hash, permalink, "VirusTotal API rate limit reached"),
        Ok((code, body)) if (200..300).contains(&code) => {
            parse_vt_response(clean_hash, permalink, &body)
        }
        Ok((code, _)) => error_report(
            clean_hash,
            permalink,
            &format!("VirusTotal returned HTTP {code}"),
        ),
    }
}

#[cfg(not(windows))]
#[must_use]
pub fn lookup_virustotal_hash(sha256: &str, _api_key: &str) -> VirusTotalReport {
    let clean = sha256.trim().to_ascii_lowercase();
    let permalink = format!("https://www.virustotal.com/gui/file/{clean}");
    error_report(
        clean,
        permalink,
        "VirusTotal WinHTTP lookup is Windows-only",
    )
}

fn error_report(sha256: String, permalink: String, msg: &str) -> VirusTotalReport {
    VirusTotalReport {
        sha256,
        found: false,
        malicious: 0,
        suspicious: 0,
        harmless: 0,
        undetected: 0,
        permalink,
        message: Some(msg.to_string()),
    }
}

fn parse_vt_response(sha256: String, permalink: String, body: &[u8]) -> VirusTotalReport {
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return error_report(sha256, permalink, "Unexpected JSON from VirusTotal");
    };
    let stats = &json["data"]["attributes"]["last_analysis_stats"];
    let malicious = stats["malicious"].as_u64().unwrap_or(0) as u32;
    let suspicious = stats["suspicious"].as_u64().unwrap_or(0) as u32;
    let harmless = stats["harmless"].as_u64().unwrap_or(0) as u32;
    let undetected = stats["undetected"].as_u64().unwrap_or(0) as u32;
    VirusTotalReport {
        sha256,
        found: true,
        malicious,
        suspicious,
        harmless,
        undetected,
        permalink,
        message: None,
    }
}
