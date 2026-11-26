#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod accounts;
mod activity;
mod app;
mod bootstrapper;
mod config;
mod discord;
mod fflags;
mod launcher;
mod logger;
mod maintenance;
mod mods;
mod net;
mod paths;
mod platform;
mod roblox_api;
mod secure;
mod theme;
mod ui;
mod updater;

use launcher::LaunchTarget;

const USAGE: &str = "Usage: nebula [roblox-player:… | roblox://… | --place <id> [--job <id>] | --play]";

/// Parses the command line. Roblox URIs arrive here when Nebula is the
/// registered handler for links on roblox.com.
fn parse_args(args: &[String]) -> Result<Option<LaunchTarget>, String> {
    let mut place = None;
    let mut job = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            _ if a.starts_with("roblox-player:") || a.starts_with("roblox:") => {
                return Ok(Some(LaunchTarget::Uri(a.to_string())));
            }
            "--play" => return Ok(Some(LaunchTarget::App)),
            "--place" | "--job" => {
                let v = args.get(i + 1).ok_or_else(|| format!("{a} needs a value"))?;
                if a == "--place" {
                    place = Some(v.parse::<u64>().map_err(|_| format!("invalid place id '{v}'"))?);
                } else {
                    job = Some(v.clone());
                }
                i += 1;
            }
            "-h" | "--help" => return Err(USAGE.into()),
            _ => return Err(format!("unknown argument '{a}'\n{USAGE}")),
        }
        i += 1;
    }
    Ok(place.map(|place_id| LaunchTarget::Place { place_id, job_id: job }))
}

fn main() -> eframe::Result<()> {
    logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let target = match parse_args(&args) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    log::info!("Nebula v{} starting", env!("CARGO_PKG_VERSION"));

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Nebula Launcher")
        .with_app_id("nebula-launcher")
        .with_inner_size([1200.0, 780.0])
        .with_min_inner_size([960.0, 620.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native("Nebula Launcher", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, target)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn args() {
        assert!(matches!(parse_args(&s(&["roblox-player:1+launchmode:play"])), Ok(Some(LaunchTarget::Uri(_)))));
        assert!(matches!(parse_args(&s(&["--place", "5", "--job", "x"])), Ok(Some(LaunchTarget::Place { place_id: 5, job_id: Some(_) }))));
        assert!(matches!(parse_args(&s(&[])), Ok(None)));
        assert!(parse_args(&s(&["--place"])).is_err());
        assert!(parse_args(&s(&["--bogus"])).is_err());
    }
}
