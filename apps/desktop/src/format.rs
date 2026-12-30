use chrono::{Local, TimeZone};

/// Formats a byte count into a clean human-readable string (`B`, `KB`, `MB`, `GB`, `TB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a UNIX epoch timestamp (seconds) as a concise local wall-clock label (`10:39:00 PM`).
pub fn format_clock(ts_secs: i64) -> String {
    match Local.timestamp_opt(ts_secs, 0).single() {
        Some(dt) => dt
            .format("%I:%M:%S %p")
            .to_string()
            .trim_start_matches('0')
            .to_string(),
        None => "--:--".to_string(),
    }
}

/// Formats a UNIX epoch timestamp as hour:minute (`10:39 PM`) for multi-hour views.
pub fn format_hour_min(ts_secs: i64) -> String {
    match Local.timestamp_opt(ts_secs, 0).single() {
        Some(dt) => dt
            .format("%I:%M %p")
            .to_string()
            .trim_start_matches('0')
            .to_string(),
        None => "--:--".to_string(),
    }
}

/// Formats a UNIX epoch timestamp as short calendar date (`12/30`) for multi-day views.
pub fn format_short_date(ts_secs: i64) -> String {
    match Local.timestamp_opt(ts_secs, 0).single() {
        Some(dt) => dt.format("%-m/%-d").to_string(),
        None => "--/--".to_string(),
    }
}

/// Formats a UNIX epoch timestamp as short month + year (`Dec 2026`) for multi-month views.
pub fn format_month_year(ts_secs: i64) -> String {
    match Local.timestamp_opt(ts_secs, 0).single() {
        Some(dt) => dt.format("%b %Y").to_string(),
        None => "---".to_string(),
    }
}
