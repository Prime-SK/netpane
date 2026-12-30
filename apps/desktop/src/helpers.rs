/// Copies plain text to the Windows clipboard via `arboard`.
#[allow(dead_code)]
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    cb.set_text(text.to_string())
        .map_err(|e| format!("Clipboard write failed: {e}"))
}

/// Reads plain text from the Windows clipboard via `arboard`.
pub fn read_from_clipboard() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    cb.get_text().ok()
}

/// Opens a native Windows Save File dialog via `rfd` and writes exported text content.
#[allow(dead_code)]
pub fn save_export_file_sync(
    default_filename: &str,
    ext: &str,
    filter_label: &str,
    content: &str,
) -> Result<Option<String>, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter(filter_label, &[ext])
        .set_file_name(default_filename)
        .save_file()
    else {
        return Ok(None);
    };

    std::fs::write(&path, content.as_bytes())
        .map_err(|e| format!("Failed to write export file: {e}"))?;
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| default_filename.to_string());
    Ok(Some(name))
}
