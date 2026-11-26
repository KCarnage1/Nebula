//! Follows the Roblox client log to detect joins, teleports and disconnects,
//! and keeps a history of play sessions.

use crate::{config, paths};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, PartialEq)]
pub enum ActivityEvent {
    Joining { place_id: u64, job_id: String },
    Joined { server_ip: String },
    Teleporting,
    Left,
}

pub struct LogPatterns {
    joining: Regex,
    udmux: Regex,
    joined: Regex,
}

impl Default for LogPatterns {
    fn default() -> Self {
        Self {
            joining: Regex::new(r"! Joining game '([0-9a-fA-F\-]{36})' place (\d+) at ([0-9.]+)").unwrap(),
            udmux: Regex::new(r"UDMUX Address = ([0-9.]+), Port = \d+ \| RCC Server Address = ([0-9.]+)").unwrap(),
            joined: Regex::new(r"serverId: ([0-9.]+)\|\d+").unwrap(),
        }
    }
}

impl LogPatterns {
    pub fn parse(&self, line: &str) -> Option<ActivityEvent> {
        if let Some(c) = self.joining.captures(line) {
            return Some(ActivityEvent::Joining {
                job_id: c[1].to_string(),
                place_id: c[2].parse().ok()?,
            });
        }
        if let Some(c) = self.udmux.captures(line) {
            return Some(ActivityEvent::Joined { server_ip: c[1].to_string() });
        }
        if let Some(c) = self.joined.captures(line) {
            return Some(ActivityEvent::Joined { server_ip: c[1].to_string() });
        }
        if line.contains("[FLog::SingleSurfaceApp] initiateTeleport") {
            return Some(ActivityEvent::Teleporting);
        }
        if line.contains("Time to disconnect replication data") || line.contains("Disconnection Notification") {
            return Some(ActivityEvent::Left);
        }
        None
    }
}

fn newest_log_since(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_name()?.to_str()?.to_string();
            if !name.ends_with(".log") || !name.contains("Player") {
                return None;
            }
            // Creation time: a running client keeps modifying its own log.
            let meta = e.metadata().ok()?;
            let created = meta.created().or_else(|_| meta.modified()).ok()?;
            (created >= since).then_some((created, p))
        })
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// Tails the client log created after `started` and forwards parsed events.
/// Stops when `stop` is set.
pub fn watch(started: SystemTime, stop: Arc<AtomicBool>, sink: impl Fn(ActivityEvent) + Send + 'static) {
    std::thread::Builder::new()
        .name("activity-watcher".into())
        .spawn(move || {
            let dir = paths::get().roblox_logs();
            let since = started - Duration::from_secs(2);
            let mut log_file = None;
            for _ in 0..120 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(p) = newest_log_since(&dir, since) {
                    log_file = Some(p);
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            let Some(path) = log_file else {
                log::warn!("no Roblox log appeared in {}", dir.display());
                return;
            };
            log::info!("following {}", path.display());
            let patterns = LogPatterns::default();
            let Ok(file) = std::fs::File::open(&path) else { return };
            let mut reader = BufReader::new(file);
            let mut line = String::new();
            let mut pos = 0u64;
            while !stop.load(Ordering::Relaxed) {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        std::thread::sleep(Duration::from_millis(250));
                        let _ = reader.seek(SeekFrom::Start(pos));
                    }
                    Ok(n) if line.ends_with('\n') => {
                        pos += n as u64;
                        if let Some(ev) = patterns.parse(&line) {
                            sink(ev);
                        }
                    }
                    Ok(_) => {
                        // Partial line still being written; retry from its start.
                        std::thread::sleep(Duration::from_millis(100));
                        let _ = reader.seek(SeekFrom::Start(pos));
                    }
                    Err(_) => break,
                }
            }
        })
        .expect("spawn activity watcher");
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Session {
    /// Stable identifier; indices shift when old sessions are trimmed.
    #[serde(default)]
    pub id: u64,
    pub place_id: u64,
    pub name: String,
    pub job_id: String,
    pub server_ip: Option<String>,
    pub location: Option<String>,
    pub profile: String,
    pub account: Option<String>,
    pub started: chrono::DateTime<chrono::Local>,
    pub ended: Option<chrono::DateTime<chrono::Local>>,
}

impl Session {
    pub fn duration(&self) -> chrono::Duration {
        self.ended.unwrap_or_else(chrono::Local::now) - self.started
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionLog {
    pub sessions: Vec<Session>,
    /// Bumped on every change so cached statistics know when to recompute.
    #[serde(skip)]
    pub revision: u64,
}

impl SessionLog {
    const MAX: usize = 2000;
    pub fn path() -> PathBuf {
        paths::get().file("sessions.json")
    }
    pub fn load() -> Self {
        let mut log: Self = config::load_json(&Self::path());
        // Sessions still open here were cut off by a launcher crash; no client is attached anymore.
        for s in log.sessions.iter_mut().filter(|s| s.ended.is_none()) {
            s.ended = Some(s.started);
        }
        log
    }

    /// Appends a session and returns its stable id.
    pub fn push(&mut self, mut s: Session) -> u64 {
        s.id = self.sessions.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let id = s.id;
        self.sessions.push(s);
        self.revision += 1;
        id
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().rev().find(|s| s.id == id)
    }
    pub fn save(&mut self) {
        self.revision += 1;
        if self.sessions.len() > Self::MAX {
            let drop = self.sessions.len() - Self::MAX;
            self.sessions.drain(..drop);
        }
        if let Err(e) = config::save_json(&Self::path(), self) {
            log::warn!("could not save session log: {e}");
        }
    }

    /// Aggregates play time in a single pass over the history.
    pub fn stats(&self) -> Stats {
        let today = chrono::Local::now().date_naive();
        let mut by_day: std::collections::HashMap<chrono::NaiveDate, f64> = Default::default();
        let mut by_game: std::collections::HashMap<&str, f64> = Default::default();
        for s in &self.sessions {
            let mins = s.duration().num_seconds() as f64 / 60.0;
            *by_day.entry(s.started.date_naive()).or_default() += mins;
            *by_game.entry(s.name.as_str()).or_default() += mins / 60.0;
        }
        let day = |i: i64| {
            let d = today - chrono::Duration::days(i);
            (d, by_day.get(&d).copied().unwrap_or(0.0))
        };
        let last_14: Vec<_> = (0..14).rev().map(day).collect();
        let week = (0..7).map(|i| day(i).1).sum();
        // Today counts once you play; until then the streak runs through yesterday.
        let start = if day(0).1 > 0.0 { 0 } else { 1 };
        let streak = (start..).take_while(|i| day(*i).1 > 0.0).count();
        let mut top: Vec<(String, f64)> = by_game.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        top.sort_by(|a, b| b.1.total_cmp(&a.1));
        top.truncate(6);
        Stats {
            revision: self.revision,
            computed: std::time::Instant::now(),
            day: today,
            last_14,
            week_minutes: week,
            streak,
            top,
            total_sessions: self.sessions.len(),
        }
    }
}

/// Precomputed play-time numbers for the Activity page.
pub struct Stats {
    pub revision: u64,
    computed: std::time::Instant,
    day: chrono::NaiveDate,
    pub last_14: Vec<(chrono::NaiveDate, f64)>,
    pub week_minutes: f64,
    pub streak: usize,
    pub top: Vec<(String, f64)>,
    pub total_sessions: usize,
}

impl Stats {
    pub fn is_outdated(&self, live_session: bool) -> bool {
        self.day != chrono::Local::now().date_naive()
            || (live_session && self.computed.elapsed() > std::time::Duration::from_secs(5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_log_lines() {
        let p = LogPatterns::default();
        let join = "2026-01-01T00:00:00.000Z,1.0,abc,6 [FLog::Output] ! Joining game 'e1f2a3b4-1111-2222-3333-444455556666' place 606849621 at 10.0.0.1";
        assert_eq!(
            p.parse(join),
            Some(ActivityEvent::Joining {
                place_id: 606849621,
                job_id: "e1f2a3b4-1111-2222-3333-444455556666".into()
            })
        );
        let udmux = "[FLog::Network] UDMUX Address = 128.116.1.2, Port = 55555 | RCC Server Address = 10.1.1.1, Port = 1234";
        assert_eq!(p.parse(udmux), Some(ActivityEvent::Joined { server_ip: "128.116.1.2".into() }));
        assert_eq!(p.parse("[FLog::Network] Time to disconnect replication data: 0.1"), Some(ActivityEvent::Left));
        assert_eq!(p.parse("random"), None);
    }
}
