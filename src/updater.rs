//! Launcher self-update from GitHub releases, with stable / preview / nightly channels.
//!
//! Channel rules:
//! - Stable: newest non-prerelease release.
//! - Preview: newest release of any kind except nightlies.
//! - Nightly: newest release whose tag contains "nightly", falling back to Preview.

use crate::config::UpdateChannel;
use crate::net;
use anyhow::{bail, Context};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub name: Option<String>,
    pub prerelease: bool,
    pub draft: bool,
    pub body: Option<String>,
    pub html_url: String,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

pub fn current_version() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("valid package version")
}

fn tag_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.trim_start_matches(['v', 'V'])).ok()
}

fn is_nightly(r: &Release) -> bool {
    r.tag_name.to_ascii_lowercase().contains("nightly")
}

pub fn pick(releases: &[Release], channel: UpdateChannel) -> Option<&Release> {
    let live = releases.iter().filter(|r| !r.draft);
    match channel {
        UpdateChannel::Stable => live.filter(|r| !r.prerelease && !is_nightly(r)).next(),
        UpdateChannel::Preview => live.filter(|r| !is_nightly(r)).next(),
        UpdateChannel::Nightly => live
            .clone()
            .find(|r| is_nightly(r))
            .or_else(|| pick(releases, UpdateChannel::Preview)),
    }
}

/// Returns a release newer than the running build on the chosen channel, if any.
pub fn check(repo: &str, channel: UpdateChannel) -> anyhow::Result<Option<Release>> {
    let repo = repo.trim();
    if repo.is_empty() || repo.split('/').count() != 2 {
        bail!("set an update repository as owner/name in Settings");
    }
    let releases: Vec<Release> = net::get_json(&format!("https://api.github.com/repos/{repo}/releases?per_page=30"))?;
    let Some(r) = pick(&releases, channel) else { return Ok(None) };
    let newer = match tag_version(&r.tag_name) {
        Some(v) => v > current_version(),
        // Nightly tags aren't semver; CI sets NEBULA_BUILD_TAG so the running build's tag is known.
        None => is_nightly(r) && option_env!("NEBULA_BUILD_TAG") != Some(r.tag_name.as_str()),
    };
    Ok(newer.then(|| r.clone()))
}

/// Downloads the release's executable and swaps it in for the running binary.
pub fn install(release: &Release) -> anyhow::Result<()> {
    let want = if cfg!(windows) { ".exe" } else { "" };
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.ends_with(want) && a.name.to_ascii_lowercase().contains("nebula"))
        .context("release has no launcher executable attached")?;
    let bytes = net::client().get(&asset.browser_download_url).send()?.error_for_status()?.bytes()?;
    if bytes.len() as u64 != asset.size {
        bail!("download size mismatch");
    }
    let tmp = std::env::temp_dir().join(format!("nebula-update-{}", release.tag_name));
    std::fs::write(&tmp, &bytes)?;
    self_replace::self_replace(&tmp)?;
    let _ = std::fs::remove_file(&tmp);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, pre: bool) -> Release {
        Release {
            tag_name: tag.into(),
            name: None,
            prerelease: pre,
            draft: false,
            body: None,
            html_url: String::new(),
            assets: vec![],
        }
    }

    #[test]
    fn channel_selection() {
        let list = vec![rel("nightly-20261126", true), rel("v1.2.0-beta.1", true), rel("v1.1.0", false)];
        assert_eq!(pick(&list, UpdateChannel::Stable).unwrap().tag_name, "v1.1.0");
        assert_eq!(pick(&list, UpdateChannel::Preview).unwrap().tag_name, "v1.2.0-beta.1");
        assert_eq!(pick(&list, UpdateChannel::Nightly).unwrap().tag_name, "nightly-20261126");
    }
}
