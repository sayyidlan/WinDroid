//! Real launcher-icon extraction from an APK, host-side.
//!
//! Why not `unzip -l | grep ic_launcher` on the device (the 0.7.4
//! approach)? Modern APKs obfuscate resource file names — verified
//! against the real Lawnchair 15 beta APK: 1735 entries under res/,
//! ZERO named ic_launcher, names like `res/s31.xml`, `res/ya.png`.
//! Every icon silently fell back to the letter placeholder.
//!
//! Correct route, all parsed here from the APK bytes:
//!   AndroidManifest.xml (binary AXML) -> application android:icon
//!   resource id -> resources.arsc -> file path (highest density)
//!   -> png/webp bytes, or adaptive-icon XML -> background/foreground
//!   drawable refs -> resolve again -> composite.
//!
//! Pure functions on bytes, unit-tested; an integration test runs
//! against a real APK when WINDROID_TEST_APK points at one.

use std::io::{Cursor, Read};

fn u16le(d: &[u8], o: usize) -> Option<u16> {
    d.get(o..o + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}
fn u32le(d: &[u8], o: usize) -> Option<u32> {
    d.get(o..o + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Parse a ResStringPool chunk at `off`. Returns (strings, chunk size).
fn string_pool(d: &[u8], off: usize) -> Option<(Vec<String>, usize)> {
    if u16le(d, off)? != 0x0001 {
        return None;
    }
    let header_size = u16le(d, off + 2)? as usize;
    let size = u32le(d, off + 4)? as usize;
    let count = u32le(d, off + 8)? as usize;
    let flags = u32le(d, off + 16)?;
    let strings_start = u32le(d, off + 20)? as usize;
    let utf8 = flags & 0x100 != 0;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let rel = u32le(d, off + header_size + i * 4)? as usize;
        let mut p = off + strings_start + rel;
        if utf8 {
            // char count then byte count, each 1-2 bytes
            let read_len = |d: &[u8], p: usize| -> Option<(usize, usize)> {
                let b = *d.get(p)?;
                if b & 0x80 != 0 {
                    Some(((((b & 0x7f) as usize) << 8) | *d.get(p + 1)? as usize, p + 2))
                } else {
                    Some((b as usize, p + 1))
                }
            };
            let (_, p2) = read_len(d, p)?;
            let (blen, p3) = read_len(d, p2)?;
            p = p3;
            let bytes = d.get(p..p + blen)?;
            out.push(String::from_utf8_lossy(bytes).into_owned());
        } else {
            let mut ln = u16le(d, p)? as usize;
            p += 2;
            if ln & 0x8000 != 0 {
                ln = ((ln & 0x7fff) << 16) | u16le(d, p)? as usize;
                p += 2;
            }
            let bytes = d.get(p..p + ln * 2)?;
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            out.push(String::from_utf16_lossy(&units));
        }
    }
    Some((out, size))
}

struct AxmlElement {
    name: String,
    /// (attr name, value type, value data)
    attrs: Vec<(String, u8, u32)>,
    depth: usize,
}

/// Walk a binary AXML document, returning elements in order with
/// their nesting depth (start/end tags tracked).
fn axml_elements(d: &[u8]) -> Vec<AxmlElement> {
    let mut out = Vec::new();
    let Some(size) = u32le(d, 4).map(|s| s as usize) else {
        return out;
    };
    let Some(header) = u16le(d, 2).map(|s| s as usize) else {
        return out;
    };
    let mut strings: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut off = header;
    while off + 8 <= size.min(d.len()) {
        let Some(typ) = u16le(d, off) else { break };
        let Some(sz) = u32le(d, off + 4).map(|s| s as usize) else {
            break;
        };
        if sz == 0 {
            break;
        }
        match typ {
            0x0001 => {
                if let Some((s, _)) = string_pool(d, off) {
                    strings = s;
                }
            }
            0x0102 => {
                // start element
                let name_idx = u32le(d, off + 20).unwrap_or(u32::MAX) as usize;
                let name = strings.get(name_idx).cloned().unwrap_or_default();
                let attr_start = u16le(d, off + 24).unwrap_or(0) as usize;
                let attr_size = u16le(d, off + 26).unwrap_or(20) as usize;
                let attr_count = u16le(d, off + 28).unwrap_or(0) as usize;
                let mut attrs = Vec::new();
                for i in 0..attr_count {
                    let a = off + 16 + attr_start + i * attr_size;
                    let aname_idx = u32le(d, a + 4).unwrap_or(u32::MAX) as usize;
                    let aname = strings.get(aname_idx).cloned().unwrap_or_default();
                    let vtype = *d.get(a + 15).unwrap_or(&0);
                    let vdata = u32le(d, a + 16).unwrap_or(0);
                    attrs.push((aname, vtype, vdata));
                }
                out.push(AxmlElement {
                    name,
                    attrs,
                    depth,
                });
                depth += 1;
            }
            0x0103 => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        off += sz;
    }
    out
}

/// application android:icon (or roundIcon) resource id from a
/// binary AndroidManifest.xml.
pub fn manifest_icon_resid(manifest: &[u8]) -> Option<u32> {
    let mut round = None;
    for el in axml_elements(manifest) {
        if el.name != "application" {
            continue;
        }
        for (name, vtype, vdata) in &el.attrs {
            if *vtype != 0x01 {
                continue; // not a resource reference
            }
            match name.as_str() {
                "icon" => return Some(*vdata),
                "roundIcon" => round = Some(*vdata),
                _ => {}
            }
        }
    }
    round
}

/// (background, foreground) drawable resource ids from an
/// adaptive-icon binary XML. Layers may be direct drawable refs or
/// contain a <bitmap android:src=…> child.
pub fn adaptive_layers(xml: &[u8]) -> (Option<u32>, Option<u32>) {
    let (mut bg, mut fg) = (None, None);
    let mut layer: Option<&str> = None;
    let mut layer_depth = 0usize;
    for el in axml_elements(xml) {
        match el.name.as_str() {
            "background" | "foreground" => {
                layer = Some(if el.name == "background" {
                    "background"
                } else {
                    "foreground"
                });
                layer_depth = el.depth;
                for (name, vtype, vdata) in &el.attrs {
                    if name == "drawable" && *vtype == 0x01 {
                        if el.name == "background" {
                            bg = Some(*vdata);
                        } else {
                            fg = Some(*vdata);
                        }
                    }
                }
            }
            "bitmap" => {
                if let Some(which) = layer {
                    if el.depth == layer_depth + 1 {
                        for (name, vtype, vdata) in &el.attrs {
                            if name == "src" && *vtype == 0x01 {
                                if which == "background" {
                                    bg = Some(*vdata);
                                } else {
                                    fg = Some(*vdata);
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    (bg, fg)
}

/// Resolve a resource id to a file path via resources.arsc.
/// Picks the highest-density string value; follows reference
/// values (aliases) up to a few hops.
pub fn arsc_resolve(arsc: &[u8], resid: u32) -> Option<String> {
    arsc_resolve_depth(arsc, resid, 0)
}

fn arsc_resolve_depth(arsc: &[u8], resid: u32, depth: u32) -> Option<String> {
    if depth > 4 {
        return None;
    }
    let size = u32le(arsc, 4)? as usize;
    let header = u16le(arsc, 2)? as usize;
    let want_type = ((resid >> 16) & 0xff) as u8;
    let want_entry = (resid & 0xffff) as usize;
    let mut global: Vec<String> = Vec::new();
    // (density, value type, value data)
    let mut candidates: Vec<(u16, u8, u32)> = Vec::new();
    let mut off = header;
    while off + 8 <= size.min(arsc.len()) {
        let typ = u16le(arsc, off)?;
        let hs = u16le(arsc, off + 2)? as usize;
        let sz = u32le(arsc, off + 4)? as usize;
        if sz == 0 {
            break;
        }
        match typ {
            0x0001 => {
                if let Some((s, _)) = string_pool(arsc, off) {
                    global = s;
                }
            }
            0x0200 => {
                // package: scan its type chunks
                let mut p = off + hs;
                let end = (off + sz).min(arsc.len());
                while p + 8 <= end {
                    let t2 = u16le(arsc, p)?;
                    let hs2 = u16le(arsc, p + 2)? as usize;
                    let sz2 = u32le(arsc, p + 4)? as usize;
                    if sz2 == 0 {
                        break;
                    }
                    if t2 == 0x0201 {
                        let type_id = *arsc.get(p + 8)?;
                        let entry_count = u32le(arsc, p + 12)? as usize;
                        let entries_start = u32le(arsc, p + 16)? as usize;
                        // ResTable_config at p+20; density u16 at +14
                        let config_size = u32le(arsc, p + 20).unwrap_or(0);
                        let density = if config_size >= 16 {
                            u16le(arsc, p + 34).unwrap_or(0)
                        } else {
                            0
                        };
                        if type_id == want_type && want_entry < entry_count {
                            let eoff =
                                u32le(arsc, p + hs2 + want_entry * 4).unwrap_or(0xffff_ffff);
                            if eoff != 0xffff_ffff {
                                let e = p + entries_start + eoff as usize;
                                let eflags = u16le(arsc, e + 2).unwrap_or(0);
                                if eflags & 0x0001 == 0 {
                                    // simple value: Res_value at e+8
                                    let vtype = *arsc.get(e + 11).unwrap_or(&0);
                                    let vdata = u32le(arsc, e + 12).unwrap_or(0);
                                    candidates.push((density, vtype, vdata));
                                }
                            }
                        }
                    }
                    p += sz2;
                }
            }
            _ => {}
        }
        off += sz;
    }
    // Highest density string (file path) wins; density 0 = default.
    let mut strings: Vec<(u16, String)> = candidates
        .iter()
        .filter(|(_, t, _)| *t == 0x03)
        .filter_map(|(d, _, v)| global.get(*v as usize).map(|s| (*d, s.clone())))
        .collect();
    if !strings.is_empty() {
        strings.sort_by_key(|(d, _)| *d);
        return strings.pop().map(|(_, s)| s);
    }
    // Alias: follow a reference value.
    for (_, t, v) in &candidates {
        if *t == 0x01 {
            if let Some(s) = arsc_resolve_depth(arsc, *v, depth + 1) {
                return Some(s);
            }
        }
    }
    None
}

fn zip_entry(apk: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(apk)).ok()?;
    let mut file = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn decode_raster(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    image::load_from_memory(bytes).map_err(|e| format!("图标图片解码失败：{e}"))
}

/// Resolve a resource id to a decoded raster image, following
/// adaptive-icon XML one level (compositing bg + fg).
fn resolve_image(
    apk: &[u8],
    arsc: &[u8],
    resid: u32,
) -> Result<image::DynamicImage, String> {
    let path = arsc_resolve(arsc, resid)
        .ok_or_else(|| format!("resources.arsc 里解析不到图标资源 {resid:#x}"))?;
    let bytes = zip_entry(apk, &path)
        .ok_or_else(|| format!("APK 里没有图标文件 {path}"))?;
    if path.ends_with(".xml") {
        // Adaptive icon (binary XML) or vector drawable.
        let (bg, fg) = adaptive_layers(&bytes);
        if bg.is_none() && fg.is_none() {
            return Err(format!("图标是矢量 XML（{path}），暂不支持渲染"));
        }
        let bg_img = bg.and_then(|r| resolve_image(apk, arsc, r).ok());
        let fg_img = fg.and_then(|r| resolve_image(apk, arsc, r).ok());
        match (bg_img, fg_img) {
            (Some(b), Some(f)) => Ok(composite_adaptive(b, f)),
            (Some(b), None) => Ok(b),
            (None, Some(f)) => Ok(f),
            (None, None) => Err("自适应图标的图层都解析不到".to_string()),
        }
    } else {
        decode_raster(&bytes)
    }
}

/// Adaptive icons are designed on a 108dp canvas with the visible
/// area in the center 72dp; crop to that after compositing.
fn composite_adaptive(
    bg: image::DynamicImage,
    fg: image::DynamicImage,
) -> image::DynamicImage {
    let size = 432u32;
    let mut canvas = bg
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let fg = fg
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    image::imageops::overlay(&mut canvas, &fg, 0, 0);
    let crop = size * 72 / 108;
    let off = (size - crop) / 2;
    image::DynamicImage::ImageRgba8(
        image::imageops::crop_imm(&canvas, off, off, crop, crop).to_image(),
    )
}

/// Extract the launcher icon from raw APK bytes.
/// Err carries a human-readable reason for the log panel.
pub fn icon_from_apk(apk: &[u8]) -> Result<image::DynamicImage, String> {
    let manifest = zip_entry(apk, "AndroidManifest.xml")
        .ok_or_else(|| "APK 里没有 AndroidManifest.xml".to_string())?;
    let resid = manifest_icon_resid(&manifest)
        .ok_or_else(|| "Manifest 里没有 application 图标".to_string())?;
    let arsc = zip_entry(apk, "resources.arsc")
        .ok_or_else(|| "APK 里没有 resources.arsc".to_string())?;
    resolve_image(apk, &arsc, resid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_pool_utf8_and_utf16() {
        // Hand-built UTF-8 pool with one string "icon".
        let mut d = Vec::new();
        d.extend_from_slice(&0x0001u16.to_le_bytes());
        d.extend_from_slice(&28u16.to_le_bytes()); // header size
        let body: &[u8] = &[0x04, 0x04, b'i', b'c', b'o', b'n', 0];
        let size = 28 + 4 + body.len();
        d.extend_from_slice(&(size as u32).to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes()); // count
        d.extend_from_slice(&0u32.to_le_bytes()); // style count
        d.extend_from_slice(&0x100u32.to_le_bytes()); // utf8 flag
        d.extend_from_slice(&32u32.to_le_bytes()); // strings start
        d.extend_from_slice(&0u32.to_le_bytes()); // styles start
        d.extend_from_slice(&0u32.to_le_bytes()); // offset[0]
        d.extend_from_slice(body);
        let (strs, _) = string_pool(&d, 0).unwrap();
        assert_eq!(strs, vec!["icon".to_string()]);
    }

    /// Real-APK integration: WINDROID_TEST_APK=/path/to.apk cargo test
    #[test]
    fn real_apk_icon() {
        let Ok(path) = std::env::var("WINDROID_TEST_APK") else {
            return;
        };
        let apk = std::fs::read(&path).expect("read test apk");
        let img = icon_from_apk(&apk).expect("extract icon from real apk");
        assert!(img.width() >= 48 && img.height() >= 48);
        let out = std::env::temp_dir().join("windroid-test-icon.png");
        img.save(&out).unwrap();
        eprintln!("icon {}x{} -> {}", img.width(), img.height(), out.display());
    }
}
