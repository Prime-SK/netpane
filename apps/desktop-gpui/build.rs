fn main() {
    #[cfg(target_os = "windows")]
    {
        let icon_path = std::path::Path::new("../desktop/src-tauri/icons/icon.ico");
        if icon_path.exists() {
            println!("cargo:rerun-if-changed={}", icon_path.display());
            let mut res = winresource::WindowsResource::new();
            res.set_icon(icon_path.to_string_lossy().as_ref());
            res.set("ProductName", "Netpane");
            res.set(
                "FileDescription",
                "Netpane — Visual Network Monitor & Firewall",
            );
            if let Err(err) = res.compile() {
                println!("cargo:warning=Failed to embed Windows icon resource: {err}");
            }
        }
    }
}
