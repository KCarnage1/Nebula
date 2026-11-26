//! Filesystem locations used by the launcher and by the Roblox client.

use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct Paths {
    /// Root of all launcher data (`%LOCALAPPDATA%\Nebula` on Windows).
    pub root: PathBuf,
    /// Installed Roblox client versions, one folder per version GUID.
    pub versions: PathBuf,
    /// User-supplied file overrides, mirrored onto the client folder at launch.
    pub mods: PathBuf,
    /// Files generated from profile settings (cursor, crosshair, fonts).
    pub generated: PathBuf,
    /// Graphics extension packs (ReShade / RiShade style folders).
    pub extensions: PathBuf,
    /// Snapshots of configuration used for crash-safe rollback.
    pub backups: PathBuf,
    /// Temporary package downloads.
    pub downloads: PathBuf,
    /// Launcher log files.
    pub logs: PathBuf,
    /// Roblox's own data folder (`%LOCALAPPDATA%\Roblox`).
    pub roblox_data: PathBuf,
}

static PATHS: OnceLock<Paths> = OnceLock::new();

pub fn get() -> &'static Paths {
    PATHS.get_or_init(Paths::detect)
}

impl Paths {
    fn detect() -> Self {
        let local = local_app_data();
        let root = std::env::var_os("NEBULA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| local.join("Nebula"));
        let p = Paths {
            versions: root.join("Versions"),
            mods: root.join("Mods"),
            generated: root.join("Generated"),
            extensions: root.join("Extensions"),
            backups: root.join("Backups"),
            downloads: root.join("Downloads"),
            logs: root.join("Logs"),
            roblox_data: local.join("Roblox"),
            root,
        };
        for dir in [
            &p.root,
            &p.versions,
            &p.mods,
            &p.generated,
            &p.extensions,
            &p.backups,
            &p.downloads,
            &p.logs,
        ] {
            let _ = std::fs::create_dir_all(dir);
        }
        p
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn roblox_logs(&self) -> PathBuf {
        self.roblox_data.join("logs")
    }

    pub fn global_basic_settings(&self) -> PathBuf {
        self.roblox_data.join("GlobalBasicSettings_13.xml")
    }

    pub fn roblox_temp(&self) -> PathBuf {
        std::env::temp_dir().join("Roblox")
    }
}

fn local_app_data() -> PathBuf {
    if let Some(v) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(v);
    }
    directories::BaseDirs::new()
        .map(|b| b.data_local_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir())
}

/// Recursively sums the size of a directory. Missing paths count as zero.
pub fn dir_size(path: &std::path::Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

pub fn human_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// Files in `dir` whose names start with `prefix` and end with `.json`, newest
/// first (names embed a sortable timestamp).
pub fn list_prefixed(dir: &std::path::Path, prefix: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".json"))
        })
        .collect();
    v.sort_by(|a, b| b.cmp(a));
    v
}

/// Copies a directory tree, overwriting files at the destination.
pub fn copy_dir(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
