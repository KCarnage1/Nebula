//! Cache cleaning, configuration snapshots and crash-safe rollback.

use crate::config::{self, Profile, ProfileStore};
use crate::paths;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct CacheTarget {
    pub label: &'static str,
    pub description: &'static str,
    pub path: PathBuf,
    pub size: u64,
}

pub fn cache_targets() -> Vec<CacheTarget> {
    let p = paths::get();
    let mut v = vec![
        CacheTarget {
            label: "Roblox logs",
            description: "Client log files. Activity tracking only needs the current one.",
            path: p.roblox_logs(),
            size: 0,
        },
        CacheTarget {
            label: "Roblox temp & HTTP cache",
            description: "Downloaded assets cached by the client. Rebuilt automatically.",
            path: p.roblox_temp(),
            size: 0,
        },
        CacheTarget {
            label: "Launcher downloads",
            description: "Leftover package downloads from interrupted installs.",
            path: p.downloads.clone(),
            size: 0,
        },
        CacheTarget {
            label: "Launcher logs",
            description: "Diagnostic logs written by this launcher.",
            path: p.logs.clone(),
            size: 0,
        },
    ];
    for t in &mut v {
        t.size = paths::dir_size(&t.path);
    }
    v
}

/// Deletes the contents of a folder, skipping files that are locked (in use).
pub fn clean(path: &std::path::Path) -> (u64, usize) {
    let (mut freed, mut skipped) = (0u64, 0usize);
    for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
        let p = entry.path();
        let size = paths::dir_size(&p);
        let res = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        match res {
            Ok(()) => freed += size,
            Err(_) => skipped += 1,
        }
    }
    let _ = std::fs::create_dir_all(path);
    (freed, skipped)
}

// ---------------------------------------------------------------------------
// Snapshots
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub created: Option<chrono::DateTime<chrono::Local>>,
    pub reason: String,
    pub profiles: Vec<Profile>,
}

#[derive(Debug, Clone)]
pub struct SnapshotEntry {
    pub path: PathBuf,
    pub snapshot: Snapshot,
}

pub fn take_snapshot(store: &ProfileStore, reason: &str) -> anyhow::Result<PathBuf> {
    let now = chrono::Local::now();
    let path = paths::get().backups.join(format!("snapshot-{}.json", now.format("%Y%m%d-%H%M%S%.3f")));
    config::save_json(
        &path,
        &Snapshot { created: Some(now), reason: reason.to_string(), profiles: store.profiles.clone() },
    )?;
    prune_snapshots(25);
    Ok(path)
}

pub fn list_snapshots() -> Vec<SnapshotEntry> {
    let mut v: Vec<SnapshotEntry> = std::fs::read_dir(&paths::get().backups)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("snapshot-")))
        .map(|path| SnapshotEntry { snapshot: config::load_json(&path), path })
        .collect();
    v.sort_by(|a, b| b.path.cmp(&a.path));
    v
}

fn prune_snapshots(keep: usize) {
    for old in list_snapshots().into_iter().skip(keep) {
        let _ = std::fs::remove_file(old.path);
    }
}

// ---------------------------------------------------------------------------
// Crash-safe boot
// ---------------------------------------------------------------------------

fn last_good_path() -> PathBuf {
    paths::get().backups.join("last-known-good.json")
}
fn pending_path() -> PathBuf {
    paths::get().file("launch.pending")
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PendingLaunch {
    pub profile: String,
    pub started: Option<chrono::DateTime<chrono::Local>>,
    pub version: String,
}

/// Records that a launch is in progress. If the launcher or game dies before
/// [`mark_healthy`] runs, the next start can roll back to the last good config.
pub fn begin_launch(profile: &str, version: &str) {
    let p = PendingLaunch { profile: profile.into(), started: Some(chrono::Local::now()), version: version.into() };
    let _ = config::save_json(&pending_path(), &p);
}

/// Records `launched` (the exact profile that just started cleanly) as known good.
pub fn mark_healthy(launched: &Profile) {
    let mut profiles = last_known_good().map(|s| s.profiles).unwrap_or_default();
    match profiles.iter_mut().find(|p| p.name == launched.name) {
        Some(p) => *p = launched.clone(),
        None => profiles.push(launched.clone()),
    }
    let snap = Snapshot { created: Some(chrono::Local::now()), reason: "last known good".into(), profiles };
    let _ = config::save_json(&last_good_path(), &snap);
    let _ = std::fs::remove_file(pending_path());
}

pub fn clear_pending() {
    let _ = std::fs::remove_file(pending_path());
}

pub fn pending_launch() -> Option<PendingLaunch> {
    pending_path().exists().then(|| config::load_json(&pending_path()))
}

pub fn last_known_good() -> Option<Snapshot> {
    last_good_path().exists().then(|| config::load_json(&last_good_path()))
}

/// Restores `profile_name` from the last known good snapshot. Returns true if changed.
pub fn rollback_profile(store: &mut ProfileStore, profile_name: &str) -> bool {
    let Some(good) = last_known_good() else { return false };
    let Some(good_profile) = good.profiles.into_iter().find(|p| p.name == profile_name) else {
        return false;
    };
    match store.profiles.iter_mut().find(|p| p.name == profile_name) {
        Some(p) if *p != good_profile => {
            *p = good_profile;
            true
        }
        _ => false,
    }
}
