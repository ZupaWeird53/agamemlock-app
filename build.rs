fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" {
        // assets/icons/agamemlock.ico (committed, the owner's own artwork, like
        // the PNGs beside it) is embedded as the executable's icon. If it is
        // missing the build still succeeds — only the icon is absent.
        if std::path::Path::new("assets/icons/agamemlock.ico").exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/icons/agamemlock.ico");
            res.set("ProductName", "AgamemLock");
            res.set("FileDescription", "AgamemLock \u{2014} Encrypted Notes");
            res.set("LegalCopyright", "");
            if let Err(e) = res.compile() {
                eprintln!("cargo:warning=winres compile failed: {e}");
            }
        }
    }
}
