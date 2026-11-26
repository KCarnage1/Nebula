//! Discord Rich Presence over the local Discord IPC socket.

use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};

pub struct Presence {
    client_id: String,
    client: Option<DiscordIpcClient>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PresenceInfo {
    pub game: String,
    pub creator: String,
    pub icon_url: Option<String>,
    pub location: Option<String>,
    pub started_unix: i64,
    pub place_id: u64,
    pub job_id: Option<String>,
    pub show_join: bool,
}

pub enum Command {
    Configure(String),
    Set(PresenceInfo),
    Clear,
}

/// Runs presence updates on a dedicated thread so a slow or absent Discord
/// client never stalls the UI.
pub fn spawn_worker() -> crossbeam_channel::Sender<Command> {
    let (tx, rx) = crossbeam_channel::unbounded::<Command>();
    std::thread::Builder::new()
        .name("discord-rpc".into())
        .spawn(move || {
            let mut presence = Presence::new("");
            for cmd in rx {
                match cmd {
                    Command::Configure(id) => {
                        presence.clear();
                        presence = Presence::new(&id);
                    }
                    Command::Set(info) => {
                        if let Err(e) = presence.set(&info) {
                            log::debug!("rich presence: {e:#}");
                        }
                    }
                    Command::Clear => presence.clear(),
                }
            }
        })
        .expect("spawn discord worker");
    tx
}

impl Presence {
    pub fn new(client_id: &str) -> Self {
        Self { client_id: client_id.trim().to_string(), client: None }
    }

    fn ensure(&mut self) -> anyhow::Result<&mut DiscordIpcClient> {
        if self.client_id.is_empty() {
            anyhow::bail!("set a Discord application ID in Settings to enable Rich Presence");
        }
        if self.client.is_none() {
            let mut c = DiscordIpcClient::new(&self.client_id).map_err(|e| anyhow::anyhow!("{e}"))?;
            c.connect().map_err(|e| anyhow::anyhow!("Discord is not running ({e})"))?;
            self.client = Some(c);
        }
        Ok(self.client.as_mut().unwrap())
    }

    pub fn set(&mut self, info: &PresenceInfo) -> anyhow::Result<()> {
        let details = format!("Playing {}", info.game);
        let state = match info.location.as_deref() {
            Some(loc) if !loc.is_empty() => format!("by {} · {loc}", info.creator),
            _ => format!("by {}", info.creator),
        };
        let game_url = format!("https://www.roblox.com/games/{}", info.place_id);
        let join_url = info.job_id.as_deref().map(|j| {
            format!("https://www.roblox.com/games/start?placeId={}&gameInstanceId={j}", info.place_id)
        });

        let mut assets = activity::Assets::new().large_text(&info.game);
        if let Some(icon) = info.icon_url.as_deref() {
            assets = assets.large_image(icon);
        }
        let mut buttons = vec![activity::Button::new("View experience", &game_url)];
        if info.show_join {
            if let Some(url) = join_url.as_deref() {
                buttons.push(activity::Button::new("Join server", url));
            }
        }
        let act = activity::Activity::new()
            .details(&details)
            .state(&state)
            .assets(assets)
            .timestamps(activity::Timestamps::new().start(info.started_unix))
            .buttons(buttons);

        let result = self.ensure()?.set_activity(act).map_err(|e| anyhow::anyhow!("{e}"));
        if result.is_err() {
            self.client = None; // reconnect next time
        }
        result
    }

    pub fn clear(&mut self) {
        if let Some(c) = self.client.as_mut() {
            if c.clear_activity().is_err() {
                self.client = None;
            }
        }
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        if let Some(mut c) = self.client.take() {
            let _ = c.close();
        }
    }
}
