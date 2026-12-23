fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" {
        // `DEC-10` (2026-12-21): a **release** build fails
        // rather than ship without its resources. The icon and the version
        // fields (`winres` writes FileVersion and ProductVersion from
        // `CARGO_PKG_VERSION`) are part of what the Store package and the
        // release workflow's version check rely on, and a failed resource
        // compile used to be one warning in a log nobody reads, with the MSIX
        // built anyway. A development build keeps going with the warning, so a
        // machine without the resource compiler can still build and test.
        let release = std::env::var("PROFILE").as_deref() == Ok("release");
        let icon = "assets/icons/agamemlock.ico";

        // assets/icons/agamemlock.ico is committed, like the PNGs beside it,
        // and embedded as the executable's icon.
        if !std::path::Path::new(icon).exists() {
            assert!(
                !release,
                "{icon} is missing: a release build needs its icon"
            );
            println!("cargo:warning={icon} is missing: built without an icon");
            return;
        }
        let mut res = winres::WindowsResource::new();
        res.set_icon(icon);
        res.set("ProductName", "AgamemLock");
        res.set("FileDescription", "AgamemLock \u{2014} Encrypted Notes");
        res.set(
            "LegalCopyright",
            "Copyright \u{a9} 2026 Roman Ivat. GPL-3.0-only",
        );
        if let Err(e) = res.compile() {
            assert!(
                !release,
                "winres compile failed: {e}. A release build must carry its icon and version"
            );
            println!("cargo:warning=winres compile failed: {e}");
        }
    }
}
