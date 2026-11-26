//! Downloads, verifies and installs Roblox client versions from the official CDN.

use crate::net;
use crate::paths;
use anyhow::{bail, Context};
use md5::{Digest, Md5};
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const CDN: &str = "https://setup.rbxcdn.com";
const INSTALLED_MARKER: &str = ".nebula-installed";
pub const PLAYER_EXE: &str = "RobloxPlayerBeta.exe";

/// Where each package is extracted, relative to the version folder.
const PACKAGE_MAP: &[(&str, &str)] = &[
    ("RobloxApp.zip", ""),
    ("redist.zip", ""),
    ("WebView2.zip", ""),
    ("shaders.zip", "shaders/"),
    ("ssl.zip", "ssl/"),
    ("content-avatar.zip", "content/avatar/"),
    ("content-configs.zip", "content/configs/"),
    ("content-fonts.zip", "content/fonts/"),
    ("content-sky.zip", "content/sky/"),
    ("content-sounds.zip", "content/sounds/"),
    ("content-textures2.zip", "content/textures/"),
    ("content-models.zip", "content/models/"),
    ("content-platform-fonts.zip", "PlatformContent/pc/fonts/"),
    ("content-platform-dictionaries.zip", "PlatformContent/pc/shared_compression_dictionaries/"),
    ("content-terrain.zip", "PlatformContent/pc/terrain/"),
    ("content-textures3.zip", "PlatformContent/pc/textures/"),
    ("extracontent-luapackages.zip", "ExtraContent/LuaPackages/"),
    ("extracontent-translations.zip", "ExtraContent/translations/"),
    ("extracontent-models.zip", "ExtraContent/models/"),
    ("extracontent-textures.zip", "ExtraContent/textures/"),
    ("extracontent-places.zip", "ExtraContent/places/"),
];

const APP_SETTINGS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Settings>
	<ContentFolder>content</ContentFolder>
	<BaseUrl>http://www.roblox.com</BaseUrl>
</Settings>
"#;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientVersion {
    pub client_version_upload: String,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    pub md5: String,
    pub packed_size: u64,
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub stage: String,
    pub fraction: f32,
}

fn channel_base(channel: &str) -> String {
    if channel.eq_ignore_ascii_case("LIVE") || channel.is_empty() {
        CDN.to_string()
    } else {
        format!("{CDN}/channel/{}", channel.to_ascii_lowercase())
    }
}

pub fn latest_version(channel: &str) -> anyhow::Result<ClientVersion> {
    let channel = if channel.is_empty() { "LIVE" } else { channel };
    let url = format!(
        "https://clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer/channel/{}",
        urlencoding::encode(channel)
    );
    net::get_json(&url).with_context(|| format!("could not resolve Roblox version for channel {channel}"))
}

pub fn parse_manifest(text: &str) -> anyhow::Result<Vec<Package>> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next() != Some("v0") {
        bail!("unsupported package manifest version");
    }
    let rest: Vec<&str> = lines.collect();
    if rest.len() % 4 != 0 {
        bail!("truncated package manifest");
    }
    Ok(rest
        .chunks(4)
        .map(|c| Package {
            name: c[0].to_string(),
            md5: c[1].to_ascii_lowercase(),
            packed_size: c[2].parse().unwrap_or(0),
        })
        .collect())
}

pub fn version_dir(guid: &str) -> PathBuf {
    paths::get().versions.join(guid)
}

pub fn is_installed(guid: &str) -> bool {
    let dir = version_dir(guid);
    dir.join(INSTALLED_MARKER).exists() && dir.join(PLAYER_EXE).exists()
}

/// Installed versions, newest first by install time.
pub fn installed_versions() -> Vec<String> {
    let mut out: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(&paths::get().versions)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let marker = e.path().join(INSTALLED_MARKER);
            let t = std::fs::metadata(&marker).and_then(|m| m.modified()).ok()?;
            Some((t, name))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, n)| n).collect()
}

/// Rejects `..`, absolute paths and drive prefixes, and normalizes `\` separators.
fn safe_relative(name: &str) -> Option<PathBuf> {
    let normalized = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(c) => out.push(c),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn extract_zip(archive: &Path, dest: &Path) -> anyhow::Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(rel) = safe_relative(entry.name()) else {
            log::warn!("skipping unsafe zip entry {}", entry.name());
            continue;
        };
        let target = dest.join(rel);
        if entry.is_dir() || entry.name().ends_with('/') || entry.name().ends_with('\\') {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

fn download_verified(url: &str, dest: &Path, expected_md5: &str, counter: &AtomicU64) -> anyhow::Result<()> {
    if dest.exists() && file_md5(dest).map(|h| h == expected_md5).unwrap_or(false) {
        counter.fetch_add(std::fs::metadata(dest)?.len(), Ordering::Relaxed);
        return Ok(());
    }
    let mut last_err = None;
    for attempt in 1..=3 {
        match try_download(url, dest, expected_md5, counter) {
            Ok(()) => return Ok(()),
            Err(e) => {
                log::warn!("download attempt {attempt} for {url} failed: {e:#}");
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(500 * attempt));
            }
        }
    }
    Err(last_err.unwrap())
}

fn try_download(url: &str, dest: &Path, expected_md5: &str, counter: &AtomicU64) -> anyhow::Result<()> {
    let mut resp = net::client().get(url).send()?.error_for_status()?;
    let tmp = dest.with_extension("part");
    let mut out = std::fs::File::create(&tmp)?;
    let mut hasher = Md5::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])?;
        written += n as u64;
        counter.fetch_add(n as u64, Ordering::Relaxed);
    }
    drop(out);
    let got = hex::encode(hasher.finalize());
    if got != expected_md5 {
        counter.fetch_sub(written, Ordering::Relaxed);
        let _ = std::fs::remove_file(&tmp);
        bail!("checksum mismatch for {url} (expected {expected_md5}, got {got})");
    }
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

pub fn file_md5(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Md5::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Downloads and installs `guid`. Packages are fetched in parallel and verified by MD5.
pub fn install(guid: &str, channel: &str, progress: &(dyn Fn(Progress) + Sync)) -> anyhow::Result<PathBuf> {
    let base = channel_base(channel);
    progress(Progress { stage: "Fetching package manifest".into(), fraction: 0.0 });
    let manifest_text = net::client()
        .get(format!("{base}/{guid}-rbxPkgManifest.txt"))
        .send()?
        .error_for_status()?
        .text()?;
    let packages: Vec<Package> = parse_manifest(&manifest_text)?
        .into_iter()
        .filter(|p| p.name.ends_with(".zip"))
        .filter(|p| {
            let known = PACKAGE_MAP.iter().any(|(n, _)| *n == p.name);
            if !known {
                log::info!("skipping unmapped package {}", p.name);
            }
            known
        })
        .collect();
    if packages.is_empty() {
        bail!("manifest for {guid} contains no installable packages");
    }

    let total: u64 = packages.iter().map(|p| p.packed_size).sum::<u64>().max(1);
    let done = AtomicU64::new(0);
    let dl_dir = paths::get().downloads.clone();
    let errors = std::sync::Mutex::new(Vec::<String>::new());
    let workers = 4.min(packages.len());
    let next = std::sync::atomic::AtomicUsize::new(0);

    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(pkg) = packages.get(i) else { break };
                let dest = dl_dir.join(format!("{}-{}", pkg.md5, pkg.name));
                let url = format!("{base}/{guid}-{}", pkg.name);
                if let Err(e) = download_verified(&url, &dest, &pkg.md5, &done) {
                    errors.lock().unwrap().push(format!("{}: {e:#}", pkg.name));
                }
            });
        }
        loop {
            let d = done.load(Ordering::Relaxed);
            progress(Progress {
                stage: format!(
                    "Downloading Roblox ({} / {})",
                    paths::human_bytes(d),
                    paths::human_bytes(total)
                ),
                fraction: (d as f32 / total as f32).min(1.0) * 0.85,
            });
            if next.load(Ordering::Relaxed) >= packages.len() + workers {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    });

    let errors = errors.into_inner().unwrap();
    if !errors.is_empty() {
        bail!("failed to download {} package(s): {}", errors.len(), errors.join("; "));
    }

    let dir = version_dir(guid);
    let staging = dir.with_extension("staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    for (i, pkg) in packages.iter().enumerate() {
        progress(Progress {
            stage: format!("Extracting {}", pkg.name),
            fraction: 0.85 + 0.15 * (i as f32 / packages.len() as f32),
        });
        let sub = PACKAGE_MAP.iter().find(|(n, _)| *n == pkg.name).map(|(_, d)| *d).unwrap_or("");
        let archive = dl_dir.join(format!("{}-{}", pkg.md5, pkg.name));
        extract_zip(&archive, &staging.join(sub)).with_context(|| format!("extracting {}", pkg.name))?;
    }
    std::fs::write(staging.join("AppSettings.xml"), APP_SETTINGS_XML)?;
    if !staging.join(PLAYER_EXE).exists() {
        bail!("installation is missing {PLAYER_EXE}");
    }
    std::fs::write(staging.join(INSTALLED_MARKER), &manifest_text)?;

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&staging, &dir)?;
    for pkg in &packages {
        let _ = std::fs::remove_file(dl_dir.join(format!("{}-{}", pkg.md5, pkg.name)));
    }
    progress(Progress { stage: "Roblox installed".into(), fraction: 1.0 });
    Ok(dir)
}

/// Removes old versions, always keeping `current` plus `keep` previous installs for rollback.
pub fn prune_versions(current: &str, keep: usize) -> u64 {
    let mut freed = 0;
    for (i, v) in installed_versions().into_iter().filter(|v| v != current).enumerate() {
        if i >= keep {
            let dir = version_dir(&v);
            freed += paths::dir_size(&dir);
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                log::warn!("could not remove {}: {e}", dir.display());
            }
        }
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parsing() {
        let m = "v0\nRobloxApp.zip\nABCDEF\n100\n200\nshaders.zip\n123456\n10\n20\n";
        let p = parse_manifest(m).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].md5, "abcdef");
        assert_eq!(p[1].packed_size, 10);
    }

    #[test]
    fn zip_slip_rejected() {
        assert!(safe_relative("..\\..\\evil.dll").is_none());
        assert!(safe_relative("/etc/passwd").is_none());
        assert_eq!(safe_relative("a\\b.txt").unwrap(), PathBuf::from("a/b.txt"));
    }
}
