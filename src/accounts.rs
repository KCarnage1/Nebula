//! Saved Roblox accounts and authenticated game launches.

use crate::{config, net, paths, secure};
use anyhow::{bail, Context};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub user_id: u64,
    pub username: String,
    pub display_name: String,
    /// `.ROBLOSECURITY` cookie sealed with [`secure::seal`].
    pub sealed_cookie: String,
    pub added_at: chrono::DateTime<chrono::Utc>,
    pub last_used: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub note: String,
}

impl Account {
    pub fn cookie(&self) -> anyhow::Result<String> {
        secure::open(&self.sealed_cookie).context("could not decrypt saved session (was it created on another PC or Windows user?)")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountStore {
    pub accounts: Vec<Account>,
}

impl AccountStore {
    pub fn path() -> std::path::PathBuf {
        paths::get().file("accounts.json")
    }
    pub fn load() -> Self {
        config::load_json(&Self::path())
    }
    pub fn save(&self) -> anyhow::Result<()> {
        config::save_json(&Self::path(), self)
    }
    pub fn get(&self, id: u64) -> Option<&Account> {
        self.accounts.iter().find(|a| a.user_id == id)
    }
    pub fn upsert(&mut self, acc: Account) {
        if let Some(existing) = self.accounts.iter_mut().find(|a| a.user_id == acc.user_id) {
            let note = std::mem::take(&mut existing.note);
            *existing = acc;
            existing.note = note;
        } else {
            self.accounts.push(acc);
        }
    }

    /// Writes a timestamped copy of the account store to the Backups folder.
    pub fn backup(&self) -> anyhow::Result<std::path::PathBuf> {
        let name = format!("accounts-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let path = paths::get().backups.join(name);
        config::save_json(&path, self)?;
        Ok(path)
    }

    pub fn restore(path: &std::path::Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let store: AccountStore = serde_json::from_str(&text).context("not an account backup")?;
        Ok(store)
    }
}

pub fn list_account_backups() -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(&paths::get().backups)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("accounts-") && n.ends_with(".json"))
        })
        .collect();
    v.sort();
    v.reverse();
    v
}

fn cookie_header(cookie: &str) -> String {
    format!(".ROBLOSECURITY={cookie}")
}

/// Accepts either the raw cookie value or a full `Cookie:` style string.
pub fn normalize_cookie(input: &str) -> String {
    let s = input.trim().trim_matches('"');
    let s = s.strip_prefix(".ROBLOSECURITY=").unwrap_or(s);
    s.split(';').next().unwrap_or("").trim().to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthenticatedUser {
    id: u64,
    name: String,
    display_name: String,
}

/// Validates a cookie against Roblox and returns the account it belongs to.
pub fn verify_cookie(raw: &str) -> anyhow::Result<Account> {
    let cookie = normalize_cookie(raw);
    if cookie.len() < 100 {
        bail!("that doesn't look like a .ROBLOSECURITY cookie");
    }
    let resp = net::client()
        .get("https://users.roblox.com/v1/users/authenticated")
        .header("Cookie", cookie_header(&cookie))
        .send()?;
    if resp.status().as_u16() == 401 {
        bail!("Roblox rejected this session (expired or logged out)");
    }
    let user: AuthenticatedUser = resp.error_for_status()?.json()?;
    Ok(Account {
        user_id: user.id,
        username: user.name,
        display_name: user.display_name,
        sealed_cookie: secure::seal(&cookie)?,
        added_at: chrono::Utc::now(),
        last_used: None,
        note: String::new(),
    })
}

/// Exchanges a session cookie for a one-time authentication ticket.
pub fn auth_ticket(cookie: &str) -> anyhow::Result<String> {
    let send = |csrf: Option<&str>| {
        let mut req = net::client()
            .post("https://auth.roblox.com/v1/authentication-ticket")
            .header("Cookie", cookie_header(cookie))
            .header("Referer", "https://www.roblox.com/")
            .header("Content-Type", "application/json")
            .body("{}");
        if let Some(t) = csrf {
            req = req.header("x-csrf-token", t);
        }
        req.send()
    };
    let first = send(None)?;
    let resp = match first.headers().get("x-csrf-token").and_then(|v| v.to_str().ok()) {
        Some(token) if first.status().as_u16() == 403 => send(Some(&token.to_string()))?,
        _ => first,
    };
    if let Some(ticket) = resp.headers().get("rbx-authentication-ticket") {
        return Ok(ticket.to_str()?.to_string());
    }
    bail!("could not get an authentication ticket (HTTP {})", resp.status())
}

/// Builds a `roblox-player:` launch URI that signs the client in as a specific account.
pub fn player_uri(ticket: &str, place_id: u64, job_id: Option<&str>) -> String {
    let tracker: u64 = rand::random::<u64>() % 9_000_000_000 + 1_000_000_000;
    let mut place_url = format!(
        "https://www.roblox.com/Game/PlaceLauncher.ashx?request=RequestGame&browserTrackerId={tracker}&placeId={place_id}&isPlayTogetherGame=false"
    );
    if let Some(job) = job_id {
        place_url = format!(
            "https://www.roblox.com/Game/PlaceLauncher.ashx?request=RequestGameJob&browserTrackerId={tracker}&placeId={place_id}&gameId={job}&isPlayTogetherGame=false"
        );
    }
    let now = chrono::Utc::now().timestamp_millis();
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{now}+placelauncherurl:{}+browsertrackerid:{tracker}+robloxLocale:en_us+gameLocale:en_us+channel:+LaunchExp:InApp",
        urlencoding::encode(&place_url)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_normalization() {
        assert_eq!(normalize_cookie(" .ROBLOSECURITY=abc; path=/ "), "abc");
        assert_eq!(normalize_cookie("\"xyz\""), "xyz");
    }

    #[test]
    fn uri_contains_job() {
        let u = player_uri("T", 123, Some("job-1"));
        assert!(u.starts_with("roblox-player:1+launchmode:play+gameinfo:T"));
        assert!(u.contains("gameId%3Djob-1"));
    }
}
