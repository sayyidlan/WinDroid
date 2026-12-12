fn main() {
    // Embed the DroidNest icon + version info into the Windows exe.
    // Best-effort: if windres is unavailable the build still succeeds,
    // the exe just keeps the default icon.
    // NOTE: build scripts run on the host, so cfg(windows) would be wrong
    // when cross-compiling — check the target OS from cargo instead.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/appicon.ico");
        res.set("ProductName", "DroidNest");
        res.set("FileDescription", "DroidNest - Android with Play Store and root");
        res.set("CompanyName", "DroidNest");
        // Cross-compile: point winres at the mingw windres/ar.
        if std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() == "gnu" {
            res.set_windres_path("x86_64-w64-mingw32-windres");
            res.set_ar_path("x86_64-w64-mingw32-ar");
        }
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres failed, exe will have default icon: {e}");
        }
        // Nothing references the resource object, so the linker would
        // skip the archive member (and --gc-sections would strip it).
        // Pass the object file directly to force inclusion.
        if let Ok(out_dir) = std::env::var("OUT_DIR") {
            let obj = std::path::Path::new(&out_dir).join("resource.o");
            if obj.is_file() {
                println!("cargo:rustc-link-arg={}", obj.display());
            }
        }
        println!("cargo:rustc-link-arg=-Wl,--no-gc-sections");
    }
    println!("cargo:rerun-if-changed=assets/appicon.ico");
}
