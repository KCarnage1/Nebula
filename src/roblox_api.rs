//! Public Roblox web APIs: experience details, thumbnails and server lists.

use crate::config::MatchmakerPrefs;
use crate::net;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GameInfo {
    pub place_id: u64,
    pub universe_id: u64,
    pub name: String,
    pub creator: String,
    pub playing: u64,
    pub visits: u64,
    pub max_players: u32,
    pub icon_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UniverseLookup {
    universe_id: Option<u64>,
}

#[derive(Deserialize)]
struct DataList<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GameDetail {
    #[serde(default)]
    id: u64,
    name: String,
    creator: Creator,
    #[serde(default)]
    playing: u64,
    #[serde(default)]
    visits: u64,
    #[serde(default)]
    max_players: u32,
}

#[derive(Deserialize)]
struct Creator {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Thumb {
    target_id: u64,
    image_url: Option<String>,
}

/// Extracts a place ID from a raw number or any roblox.com game URL.
pub fn parse_place(input: &str) -> Option<u64> {
    let s = input.trim();
    if let Ok(n) = s.parse() {
        return Some(n);
    }
    let re = regex::Regex::new(r"(?:/games/|placeId=)(\d+)").ok()?;
    re.captures(s)?.get(1)?.as_str().parse().ok()
}

/// Looks up several experiences at once: one universe lookup per place, then a
/// single batched details request and a single batched icon request.
pub fn game_infos(place_ids: &[u64]) -> anyhow::Result<Vec<GameInfo>> {
    let universes: Vec<(u64, u64)> = place_ids
        .iter()
        .filter_map(|&place| {
            let u: UniverseLookup =
                net::get_json(&format!("https://apis.roblox.com/universes/v1/places/{place}/universe")).ok()?;
            Some((place, u.universe_id?))
        })
        .collect();
    if universes.is_empty() {
        anyhow::bail!("none of the places could be resolved");
    }
    let ids: Vec<u64> = universes.iter().map(|u| u.1).collect();
    let joined = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let details: DataList<GameDetail> = net::get_json(&format!("https://games.roblox.com/v1/games?universeIds={joined}"))?;
    let icons = game_icons(&ids).unwrap_or_else(|_| vec![None; ids.len()]);
    Ok(universes
        .iter()
        .zip(icons)
        .filter_map(|(&(place_id, universe_id), icon_url)| {
            let d = details.data.iter().find(|d| d.id == universe_id)?;
            Some(GameInfo {
                place_id,
                universe_id,
                name: d.name.clone(),
                creator: d.creator.name.clone(),
                playing: d.playing,
                visits: d.visits,
                max_players: d.max_players,
                icon_url,
            })
        })
        .collect())
}

pub fn game_icons(universe_ids: &[u64]) -> anyhow::Result<Vec<Option<String>>> {
    let ids = universe_ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let t: DataList<Thumb> = net::get_json(&format!(
        "https://thumbnails.roblox.com/v1/games/icons?universeIds={ids}&size=150x150&format=Png&isCircular=false"
    ))?;
    Ok(universe_ids
        .iter()
        .map(|id| t.data.iter().find(|x| x.target_id == *id).and_then(|x| x.image_url.clone()))
        .collect())
}

pub fn avatar_headshots(user_ids: &[u64]) -> anyhow::Result<Vec<(u64, String)>> {
    if user_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids = user_ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let t: DataList<Thumb> = net::get_json(&format!(
        "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={ids}&size=150x150&format=Png&isCircular=true"
    ))?;
    Ok(t.data.into_iter().filter_map(|x| Some((x.target_id, x.image_url?))).collect())
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    #[serde(default)]
    pub max_players: u32,
    #[serde(default)]
    pub playing: u32,
    #[serde(default)]
    pub fps: f32,
    /// Average ping reported by players already on this server, in ms.
    #[serde(default)]
    pub ping: Option<u32>,
    #[serde(skip)]
    pub score: f32,
}

impl Server {
    /// Fraction of slots taken (0..=1).
    pub fn fill(&self) -> f32 {
        if self.max_players > 0 { self.playing as f32 / self.max_players as f32 } else { 0.0 }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerPage {
    data: Vec<Server>,
    next_page_cursor: Option<String>,
}

/// Fetches up to `pages` pages (100 servers each) of public servers.
pub fn public_servers(place_id: u64, pages: usize) -> anyhow::Result<Vec<Server>> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..pages.max(1) {
        let mut url = format!(
            "https://games.roblox.com/v1/games/{place_id}/servers/Public?sortOrder=Desc&excludeFullGames=true&limit=100"
        );
        if let Some(c) = &cursor {
            url.push_str("&cursor=");
            url.push_str(&urlencoding::encode(c));
        }
        let page: ServerPage = match net::get_json(&url) {
            Ok(p) => p,
            Err(e) if !out.is_empty() => {
                log::warn!("stopping server scan early: {e:#}");
                break;
            }
            Err(e) => return Err(e),
        };
        out.extend(page.data);
        cursor = page.next_page_cursor;
        if cursor.is_none() {
            break;
        }
    }
    Ok(out)
}

/// Scores servers for the matchmaker. Higher is better.
///
/// Ping dominates; a healthy server tick rate and a comfortably populated (but not
/// full) lobby are secondary. Servers that break hard requirements score -inf.
pub fn score_servers(servers: &mut [Server], prefs: &MatchmakerPrefs) {
    for s in servers.iter_mut() {
        let free = s.max_players.saturating_sub(s.playing);
        if free < prefs.min_free_slots || (prefs.avoid_empty && s.playing == 0) {
            s.score = f32::NEG_INFINITY;
            continue;
        }
        let ping = s.ping.unwrap_or(250) as f32;
        let ping_score = (1.0 - (ping / 300.0)).clamp(0.0, 1.0);
        let fps_score = (s.fps / 60.0).clamp(0.0, 1.0);
        let fill = s.fill();
        // Peaks around 70% full: active lobby with room to spare.
        let fill_score = 1.0 - ((fill - 0.7).abs() / 0.7).min(1.0);
        s.score = ping_score * prefs.ping_weight + fps_score * prefs.fps_weight + fill_score * prefs.fill_weight;
    }
    servers.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct IpLocation {
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub country: String,
}

impl IpLocation {
    pub fn label(&self) -> String {
        [&self.city, &self.region, &self.country]
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Approximate datacenter location of a Roblox game server IP.
pub fn server_location(ip: &str) -> anyhow::Result<IpLocation> {
    if ip.parse::<std::net::Ipv4Addr>().is_err() {
        anyhow::bail!("invalid server address");
    }
    net::get_json(&format!("https://ipinfo.io/{ip}/json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_place_inputs() {
        assert_eq!(parse_place("606849621"), Some(606849621));
        assert_eq!(parse_place("https://www.roblox.com/games/606849621/Jailbreak"), Some(606849621));
        assert_eq!(parse_place("roblox://placeId=123"), Some(123));
        assert_eq!(parse_place("nope"), None);
    }

    #[test]
    fn matchmaker_prefers_low_ping() {
        let mk = |id: &str, ping, playing| Server {
            id: id.into(),
            max_players: 20,
            playing,
            fps: 60.0,
            ping: Some(ping),
            score: 0.0,
        };
        let mut v = vec![mk("far", 220, 14), mk("near", 35, 14), mk("empty", 10, 0), mk("full", 10, 20)];
        score_servers(&mut v, &MatchmakerPrefs::default());
        assert_eq!(v[0].id, "near");
        assert!(v.iter().find(|s| s.id == "empty").unwrap().score.is_infinite());
        assert!(v.iter().find(|s| s.id == "full").unwrap().score.is_infinite());
    }
}
