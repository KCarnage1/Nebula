//! Client file overrides: custom cursors, crosshairs, fonts, graphics extensions
//! and user mods. Originals are backed up so every change is reversible.

use crate::config::{CrosshairShape, CrosshairStyle, CursorChoice, Customization};
use crate::paths;
use anyhow::Context;
use image::{imageops::FilterType, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CURSOR_FILES: [&str; 2] = [
    "content/textures/Cursors/KeyboardMouse/ArrowCursor.png",
    "content/textures/Cursors/KeyboardMouse/ArrowFarCursor.png",
];
pub const CROSSHAIR_FILE: &str = "content/textures/MouseLockedCursor.png";
const FONT_TARGET: &str = "content/fonts/CustomFont";
const FAMILIES_DIR: &str = "content/fonts/families";
const BACKUP_DIR: &str = ".nebula-originals";
const APPLIED_LIST: &str = ".nebula-applied.json";

/// Roblox centers cursor textures on the pointer, so a 64x64 canvas with the
/// shape drawn at its middle lines up exactly with the hit point.
pub const CANVAS: u32 = 64;

// ---------------------------------------------------------------------------
// Crosshair rendering (4x supersampled for clean anti-aliased edges)
// ---------------------------------------------------------------------------

fn shape_coverage(style: &CrosshairStyle, x: f32, y: f32, grow: f32) -> bool {
    let c = CANVAS as f32 / 2.0;
    let (dx, dy) = (x - c, y - c);
    let half_t = style.thickness / 2.0 + grow;
    let gap = style.gap;
    let len = style.size + grow;
    let arm = |along: f32, across: f32| -> bool {
        across.abs() <= half_t && along.abs() >= gap - grow && along.abs() <= gap + len
    };
    let dot = || dx.abs() <= half_t && dy.abs() <= half_t;
    match style.shape {
        CrosshairShape::Cross => arm(dx, dy) || arm(dy, dx),
        CrosshairShape::CrossDot => arm(dx, dy) || arm(dy, dx) || dot(),
        CrosshairShape::TShape => arm(dx, dy) || (arm(dy, dx) && dy > 0.0),
        CrosshairShape::Dot => (dx * dx + dy * dy).sqrt() <= style.thickness.max(1.0) + grow,
        CrosshairShape::Circle => {
            let r = (dx * dx + dy * dy).sqrt();
            let radius = style.gap + style.size / 2.0;
            (r - radius).abs() <= half_t
        }
    }
}

pub fn render_crosshair(style: &CrosshairStyle) -> RgbaImage {
    const SS: u32 = 4;
    let mut img = RgbaImage::new(CANVAS, CANVAS);
    let samples = (SS * SS) as f32;
    for py in 0..CANVAS {
        for px in 0..CANVAS {
            let (mut fill, mut outline) = (0.0f32, 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32;
                    if shape_coverage(style, x, y, 0.0) {
                        fill += 1.0;
                    } else if style.outline && shape_coverage(style, x, y, 1.0) {
                        outline += 1.0;
                    }
                }
            }
            let fill_a = fill / samples * (style.color[3] as f32 / 255.0);
            let out_a = outline / samples * (style.outline_color[3] as f32 / 255.0);
            let a = fill_a + out_a * (1.0 - fill_a);
            if a <= 0.0 {
                continue;
            }
            let mix = |i: usize| -> u8 {
                let v = (style.color[i] as f32 * fill_a
                    + style.outline_color[i] as f32 * out_a * (1.0 - fill_a))
                    / a;
                v.round().clamp(0.0, 255.0) as u8
            };
            img.put_pixel(px, py, Rgba([mix(0), mix(1), mix(2), (a * 255.0).round() as u8]));
        }
    }
    img
}

fn load_cursor_image(path: &str) -> anyhow::Result<RgbaImage> {
    let img = image::open(path).with_context(|| format!("opening cursor image {path}"))?;
    let img = img.to_rgba8();
    if img.width() == CANVAS && img.height() == CANVAS {
        return Ok(img);
    }
    // Fit inside the canvas, centered, keeping the aspect ratio.
    let resized = image::DynamicImage::ImageRgba8(img)
        .resize(CANVAS, CANVAS, FilterType::Lanczos3)
        .to_rgba8();
    let mut canvas = RgbaImage::new(CANVAS, CANVAS);
    let ox = (CANVAS - resized.width()) / 2;
    let oy = (CANVAS - resized.height()) / 2;
    image::imageops::overlay(&mut canvas, &resized, ox as i64, oy as i64);
    Ok(canvas)
}

// ---------------------------------------------------------------------------
// Generated mod set for a profile
// ---------------------------------------------------------------------------

/// Builds the generated override folder for a profile. Needs the installed
/// version folder to rewrite font family descriptors.
pub fn generate(custom: &Customization, version_dir: &Path) -> anyhow::Result<PathBuf> {
    let out = paths::get().generated.clone();
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out)?;

    let write_png = |rel: &str, img: &RgbaImage| -> anyhow::Result<()> {
        let p = out.join(rel);
        std::fs::create_dir_all(p.parent().unwrap())?;
        img.save(&p)?;
        Ok(())
    };

    match &custom.cursor {
        CursorChoice::Default => {}
        CursorChoice::Generated(style) => {
            let img = render_crosshair(style);
            for f in CURSOR_FILES {
                write_png(f, &img)?;
            }
        }
        CursorChoice::Image(path) => {
            let img = load_cursor_image(path)?;
            for f in CURSOR_FILES {
                write_png(f, &img)?;
            }
        }
    }

    if let Some(style) = &custom.crosshair {
        write_png(CROSSHAIR_FILE, &render_crosshair(style))?;
    }

    if let Some(font) = custom.font_path.as_deref().filter(|f| !f.is_empty()) {
        apply_font(font, version_dir, &out)?;
    }
    Ok(out)
}

fn apply_font(font: &str, version_dir: &Path, out: &Path) -> anyhow::Result<()> {
    let src = Path::new(font);
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| e == "ttf" || e == "otf")
        .context("custom font must be a .ttf or .otf file")?;
    let rel_font = format!("{FONT_TARGET}.{ext}");
    let dst = out.join(&rel_font);
    std::fs::create_dir_all(dst.parent().unwrap())?;
    std::fs::copy(src, &dst).with_context(|| format!("copying font {font}"))?;

    let asset = format!("rbxasset://fonts/CustomFont.{ext}");
    let families = version_dir.join(FAMILIES_DIR);
    let out_families = out.join(FAMILIES_DIR);
    std::fs::create_dir_all(&out_families)?;
    for entry in std::fs::read_dir(&families).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(mut json) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if let Some(faces) = json.get_mut("faces").and_then(|f| f.as_array_mut()) {
            for face in faces {
                face["assetId"] = serde_json::Value::String(asset.clone());
            }
            std::fs::write(out_families.join(entry.file_name()), serde_json::to_vec(&json)?)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Reversible overlay
// ---------------------------------------------------------------------------

#[derive(Default, Serialize, Deserialize)]
struct Applied {
    /// Relative paths written by the launcher.
    files: Vec<String>,
    /// Subset of `files` that replaced an original (backed up in BACKUP_DIR).
    replaced: Vec<String>,
}

fn walk(root: &Path, rel: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(root.join(rel)).into_iter().flatten().flatten() {
        let r = rel.join(entry.file_name());
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            walk(root, &r, out);
        } else {
            out.push(r);
        }
    }
}

fn rel_key(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Puts every original file back and deletes files the launcher added.
pub fn restore_originals(version_dir: &Path) -> anyhow::Result<()> {
    let list_path = version_dir.join(APPLIED_LIST);
    let applied: Applied = crate::config::load_json(&list_path);
    let backups = version_dir.join(BACKUP_DIR);
    for f in &applied.files {
        let target = version_dir.join(f);
        if applied.replaced.contains(f) {
            let backup = backups.join(f);
            if backup.exists() {
                std::fs::copy(&backup, &target)?;
            }
        } else {
            let _ = std::fs::remove_file(&target);
        }
    }
    let _ = std::fs::remove_dir_all(&backups);
    let _ = std::fs::remove_file(&list_path);
    Ok(())
}

/// Restores originals, then layers each source folder onto the client in order.
pub fn apply_overlay(version_dir: &Path, sources: &[PathBuf]) -> anyhow::Result<usize> {
    restore_originals(version_dir)?;
    let backups = version_dir.join(BACKUP_DIR);
    let mut applied = Applied::default();
    for src in sources.iter().filter(|s| s.is_dir()) {
        let mut files = Vec::new();
        walk(src, Path::new(""), &mut files);
        for rel in files {
            // Executables are never overlaid: the launcher runs the client binary
            // from this folder, so replacing it would run arbitrary code.
            if rel.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
                log::warn!("ignored executable in mod source: {}", rel.display());
                continue;
            }
            let key = rel_key(&rel);
            let target = version_dir.join(&rel);
            if !applied.files.contains(&key) {
                if target.exists() {
                    let b = backups.join(&rel);
                    std::fs::create_dir_all(b.parent().unwrap())?;
                    std::fs::copy(&target, &b)?;
                    applied.replaced.push(key.clone());
                }
                applied.files.push(key);
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(src.join(&rel), &target)
                .with_context(|| format!("applying {}", rel.display()))?;
        }
    }
    let count = applied.files.len();
    crate::config::save_json(&version_dir.join(APPLIED_LIST), &applied)?;
    Ok(count)
}

/// Extension packs available in the Extensions folder.
pub fn list_extensions() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(&paths::get().extensions)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// Copies an extension pack (for example a ReShade or RiShade install) into the
/// Extensions folder. Its files are placed in the client root at launch.
pub fn import_extension(src: &Path) -> anyhow::Result<String> {
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .context("invalid folder")?;
    paths::copy_dir(src, &paths::get().extensions.join(&name))?;
    Ok(name)
}

/// All overlay sources for a launch, lowest priority first.
/// True if `name` is a plain folder name of an installed extension pack.
/// Rejects absolute, UNC, drive and `..` paths so a shared profile can never
/// point the overlay at a folder outside the Extensions directory.
pub fn is_valid_extension(name: &str) -> bool {
    let mut comps = Path::new(name).components();
    let single = matches!((comps.next(), comps.next()), (Some(std::path::Component::Normal(_)), None));
    single
        && !name.contains(['/', '\\', ':'])
        && list_extensions().iter().any(|e| e == name)
}

pub fn sources_for(custom: &Customization, generated: PathBuf) -> Vec<PathBuf> {
    let p = paths::get();
    let mut v = vec![p.mods.clone()];
    for ext in custom.extensions.iter().filter(|e| is_valid_extension(e)) {
        v.push(p.extensions.join(ext));
    }
    v.push(generated);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crosshair_is_centered_and_transparent_in_gap() {
        let style = CrosshairStyle::default();
        let img = render_crosshair(&style);
        let c = CANVAS / 2;
        assert_eq!(img.get_pixel(c, c)[3], 0, "gap should be empty for a plain cross");
        let arm = c + style.gap as u32 + 3;
        assert!(img.get_pixel(arm, c)[3] > 200, "arm should be opaque");
        assert_eq!(img.get_pixel(0, 0)[3], 0);
    }

    #[test]
    fn extension_names_cannot_escape() {
        for bad in ["..", "../x", "..\\x", "C:\\evil", "\\\\host\\share", "/abs", "a/b", "a:b", ""] {
            assert!(!is_valid_extension(bad), "{bad:?} must be rejected");
        }
    }

    #[test]
    fn overlay_skips_executables() {
        let base = std::env::temp_dir().join(format!("nebula-exe-{}", std::process::id()));
        let (ver, src) = (base.join("ver"), base.join("src"));
        std::fs::create_dir_all(&ver).unwrap();
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(ver.join("RobloxPlayerBeta.exe"), "real").unwrap();
        std::fs::write(src.join("RobloxPlayerBeta.exe"), "evil").unwrap();
        assert_eq!(apply_overlay(&ver, &[src]).unwrap(), 0);
        assert_eq!(std::fs::read_to_string(ver.join("RobloxPlayerBeta.exe")).unwrap(), "real");
        std::fs::remove_dir_all(base).ok();
    }

    #[test]
    fn overlay_is_reversible() {
        let base = std::env::temp_dir().join(format!("nebula-ovl-{}", std::process::id()));
        let ver = base.join("ver");
        let src = base.join("src");
        std::fs::create_dir_all(ver.join("content")).unwrap();
        std::fs::create_dir_all(src.join("content")).unwrap();
        std::fs::write(ver.join("content/a.txt"), "orig").unwrap();
        std::fs::write(src.join("content/a.txt"), "mod").unwrap();
        std::fs::write(src.join("content/new.txt"), "added").unwrap();
        assert_eq!(apply_overlay(&ver, &[src.clone()]).unwrap(), 2);
        assert_eq!(std::fs::read_to_string(ver.join("content/a.txt")).unwrap(), "mod");
        restore_originals(&ver).unwrap();
        assert_eq!(std::fs::read_to_string(ver.join("content/a.txt")).unwrap(), "orig");
        assert!(!ver.join("content/new.txt").exists());
        std::fs::remove_dir_all(base).ok();
    }
}
