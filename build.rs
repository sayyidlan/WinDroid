/// Decode raw base64 (src/assets_data/appicon.b64). The .ico binary
/// cannot be pushed to GitHub as text, so the repo carries it encoded;
/// build.rs materializes it into OUT_DIR for winres.
fn b64_decode(s: &str) -> Vec<u8> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut nbits) = (0u32, 0);
    for &c in s.as_bytes() {
        if c == b'=' {
            break;
        }
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v as u32;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            out.push((acc >> nbits) as u8);
        }
    }
    out
}

fn icon_path() -> String {
    if std::path::Path::new("assets/appicon.ico").is_file() {
        return "assets/appicon.ico".to_string();
    }
    let out_dir = std::env::var("OUT_DIR").unwrap_or_else(|_| ".".into());
    let path = std::path::Path::new(&out_dir).join("appicon.ico");
    let b64 = std::fs::read_to_string("src/assets_data/appicon.b64").unwrap_or_default();
    let _ = std::fs::write(&path, b64_decode(&b64));
    path.to_string_lossy().into_owned()
}

fn main() {
    // Embed the DroidNest icon + version info into the Windows exe.
    // Best-effort: if windres is unavailable the build still succeeds,
    // the exe just keeps the default icon.
    // NOTE: build scripts run on the host, so cfg(windows) would be wrong
    // when cross-compiling — check the target OS from cargo instead.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        let mut res = winres::WindowsResource::new();
        res.set_icon(&icon_path());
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
    println!("cargo:rerun-if-changed=src/assets_data/appicon.b64");
}
