//! End-to-end launch pipeline, run on a background thread.

use crate::accounts::{self, Account};
use crate::activity::{self, ActivityEvent};
use crate::bootstrapper::{self, Progress};
use crate::config::Profile;
use crate::{fflags, maintenance, mods, paths, platform};
use crossbeam_channel::Sender;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone)]
pub enum LaunchTarget {
    /// Open the Roblox app home screen.
    App,
    /// A `roblox:` or `roblox-player:` URI (from the website or a shortcut).
    Uri(String),
    /// A specific experience, optionally a specific server.
    Place { place_id: u64, job_id: Option<String> },
}

#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub target: LaunchTarget,
    pub profile: Profile,
    pub account: Option<Account>,
    pub channel: String,
    pub auto_update: bool,
    pub keep_old_versions: usize,
    pub crash_window: Duration,
}

#[derive(Debug, Clone)]
pub enum LaunchEvent {
    Progress(Progress),
    Failed(String),
    Started { instance: u64, profile: String, account: Option<String>, version: String },
    Activity { instance: u64, event: ActivityEvent },
    /// The client stayed up past the crash window.
    Healthy { profile: Profile },
    Exited { instance: u64, profile: String, code: Option<i32>, runtime: Duration },
}

fn build_args(target: &LaunchTarget, account: Option<&Account>) -> anyhow::Result<Vec<String>> {
    Ok(match target {
        LaunchTarget::App => vec!["--app".into()],
        LaunchTarget::Uri(u) if u.starts_with("roblox-player:") => vec![u.clone()],
        LaunchTarget::Uri(u) => vec!["--app".into(), "--deeplink".into(), u.clone()],
        LaunchTarget::Place { place_id, job_id } => match account {
            Some(acc) => {
                let ticket = accounts::auth_ticket(&acc.cookie()?)?;
                vec![accounts::player_uri(&ticket, *place_id, job_id.as_deref())]
            }
            None => {
                let mut link = format!("roblox://experiences/start?placeId={place_id}");
                if let Some(j) = job_id {
                    link.push_str("&gameInstanceId=");
                    link.push_str(j);
                }
                vec!["--app".into(), "--deeplink".into(), link]
            }
        },
    })
}

fn resolve_version(req: &LaunchRequest) -> anyhow::Result<String> {
    let installed = bootstrapper::installed_versions();
    if !req.auto_update {
        if let Some(v) = installed.first() {
            return Ok(v.clone());
        }
    }
    match bootstrapper::latest_version(&req.channel) {
        Ok(v) => Ok(v.client_version_upload),
        Err(e) => match installed.first() {
            Some(v) => {
                log::warn!("offline or channel unavailable ({e:#}); using installed {v}");
                Ok(v.clone())
            }
            None => Err(e),
        },
    }
}

pub fn spawn(req: LaunchRequest, tx: Sender<LaunchEvent>, wake: impl Fn() + Send + Sync + Clone + 'static) {
    std::thread::Builder::new()
        .name("launch".into())
        .spawn(move || {
            let send = |e: LaunchEvent| {
                let _ = tx.send(e);
                wake();
            };
            if let Err(e) = run(&req, &tx, &wake) {
                log::error!("launch failed: {e:#}");
                send(LaunchEvent::Failed(format!("{e:#}")));
            }
        })
        .expect("spawn launch thread");
}

fn run(req: &LaunchRequest, tx: &Sender<LaunchEvent>, wake: &(impl Fn() + Send + Sync + Clone + 'static)) -> anyhow::Result<()> {
    let progress = |p: Progress| {
        let _ = tx.send(LaunchEvent::Progress(p));
        wake();
    };
    progress(Progress { stage: "Checking for Roblox updates".into(), fraction: 0.0 });
    let guid = resolve_version(req)?;
    let dir = if bootstrapper::is_installed(&guid) {
        bootstrapper::version_dir(&guid)
    } else {
        bootstrapper::install(&guid, &req.channel, &progress)?
    };
    let freed = bootstrapper::prune_versions(&guid, req.keep_old_versions);
    if freed > 0 {
        log::info!("removed old Roblox versions ({})", paths::human_bytes(freed));
    }

    progress(Progress { stage: "Applying FastFlags".into(), fraction: 1.0 });
    let flags = fflags::compile(&req.profile);
    fflags::write_client_settings(&dir, &flags)?;
    if let Err(e) = fflags::apply_framerate_cap(
        &paths::get().global_basic_settings(),
        &paths::get().file("framerate-original.json"),
        req.profile.performance.fps_cap,
    ) {
        log::warn!("could not set frame rate cap: {e:#}");
    }

    progress(Progress { stage: "Applying mods".into(), fraction: 1.0 });
    let generated = mods::generate(&req.profile.customization, &dir)?;
    let count = mods::apply_overlay(&dir, &mods::sources_for(&req.profile.customization, generated))?;
    log::info!("{count} file override(s) applied, {} flag(s) written", flags.len());

    progress(Progress { stage: "Starting Roblox".into(), fraction: 1.0 });
    let args = build_args(&req.target, req.account.as_ref())?;

    let exe = dir.join(bootstrapper::PLAYER_EXE);
    if !cfg!(windows) {
        anyhow::bail!("Roblox is prepared in {} but can only be started on Windows", dir.display());
    }
    let started_at = SystemTime::now();
    let mut child = std::process::Command::new(&exe).args(&args).current_dir(&dir).spawn()?;
    maintenance::begin_launch(&req.profile.name, &guid);
    let perf = &req.profile.performance;
    if let Err(e) = platform::tune_process(&child, perf.cpu_priority, perf.cpu_core_limit) {
        log::warn!("could not apply CPU priority/affinity: {e}");
    }

    let instance = child.id() as u64;
    let _ = tx.send(LaunchEvent::Started {
        instance,
        profile: req.profile.name.clone(),
        account: req.account.as_ref().map(|a| a.username.clone()),
        version: guid.clone(),
    });
    wake();

    let stop = Arc::new(AtomicBool::new(false));
    {
        let tx = tx.clone();
        let wake = wake.clone();
        activity::watch(started_at, stop.clone(), move |event| {
            let _ = tx.send(LaunchEvent::Activity { instance, event });
            wake();
        });
    }

    let begin = Instant::now();
    let mut healthy = false;
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code();
        }
        if !healthy && begin.elapsed() >= req.crash_window {
            healthy = true;
            let _ = tx.send(LaunchEvent::Healthy { profile: req.profile.clone() });
            wake();
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    stop.store(true, Ordering::Relaxed);
    let _ = tx.send(LaunchEvent::Exited {
        instance,
        profile: req.profile.name.clone(),
        code,
        runtime: begin.elapsed(),
    });
    wake();
    Ok(())
}

/// Reinstalls the current client version from scratch.
pub fn repair(channel: &str, progress: &(dyn Fn(Progress) + Sync)) -> anyhow::Result<()> {
    let guid = bootstrapper::latest_version(channel)?.client_version_upload;
    let dir = bootstrapper::version_dir(&guid);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    bootstrapper::install(&guid, channel, progress)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deeplink_args_for_server_join() {
        let args = build_args(&LaunchTarget::Place { place_id: 42, job_id: Some("abc".into()) }, None).unwrap();
        assert_eq!(args, vec!["--app", "--deeplink", "roblox://experiences/start?placeId=42&gameInstanceId=abc"]);
        let args = build_args(&LaunchTarget::Uri("roblox-player:1+x".into()), None).unwrap();
        assert_eq!(args, vec!["roblox-player:1+x"]);
    }
}
