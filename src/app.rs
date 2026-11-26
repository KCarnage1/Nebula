//! Application state, background message handling and top-level layout.

use crate::accounts::{Account, AccountStore};
use crate::activity::{ActivityEvent, Session, SessionLog};
use crate::bootstrapper::Progress;
use crate::config::{self, Profile, ProfileStore, Settings};
use crate::discord::{self, PresenceInfo};
use crate::launcher::{self, LaunchEvent, LaunchRequest, LaunchTarget};
use crate::maintenance::{self, CacheTarget, PendingLaunch};
use crate::roblox_api::{self, GameInfo, Server};
use crate::theme::{self, Palette};
use crate::{platform, updater};
use crossbeam_channel::{Receiver, Sender};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Servers,
    Flags,
    Performance,
    Customize,
    Accounts,
    Profiles,
    Activity,
    Maintenance,
    Settings,
}

impl Page {
    pub const ALL: [Page; 10] = [
        Page::Home,
        Page::Servers,
        Page::Flags,
        Page::Performance,
        Page::Customize,
        Page::Accounts,
        Page::Profiles,
        Page::Activity,
        Page::Maintenance,
        Page::Settings,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Servers => "Servers",
            Page::Flags => "FastFlags",
            Page::Performance => "Performance",
            Page::Customize => "Customize",
            Page::Accounts => "Accounts",
            Page::Profiles => "Profiles",
            Page::Activity => "Activity",
            Page::Maintenance => "Maintenance",
            Page::Settings => "Settings",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Page::Home => "🏠",
            Page::Servers => "🌐",
            Page::Flags => "🚩",
            Page::Performance => "⚡",
            Page::Customize => "🎨",
            Page::Accounts => "👤",
            Page::Profiles => "📁",
            Page::Activity => "📊",
            Page::Maintenance => "🔧",
            Page::Settings => "⚙",
        }
    }
}

/// Results from background work, delivered to the UI thread.
pub enum Msg {
    GameInfo(u64, Result<GameInfo, String>),
    Servers(u64, Result<Vec<Server>, String>),
    AccountVerified(Result<Account, String>),
    Headshots(Vec<(u64, String)>),
    Location(u64, String),
    CacheScan(Vec<CacheTarget>),
    Toast(ToastKind, String),
    RepairProgress(Progress),
    RepairDone(Result<(), String>),
    UpdateCheck(Result<Option<updater::Release>, String>),
    UpdateInstalled(Result<(), String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

pub struct Toast {
    pub kind: ToastKind,
    pub text: String,
    pub born: Instant,
}

pub struct Instance {
    pub id: u64,
    pub profile: String,
    pub account: Option<String>,
    pub started: Instant,
    pub started_unix: i64,
    pub place_id: Option<u64>,
    pub job_id: Option<String>,
    pub server_ip: Option<String>,
    pub location: Option<String>,
    /// Id of the open session for this instance.
    pub session: Option<u64>,
}

#[derive(Default)]
pub struct ServersState {
    pub input: String,
    pub place: Option<u64>,
    pub list: Vec<Server>,
    pub loading: bool,
    pub error: Option<String>,
    pub sort: ServerSort,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum ServerSort {
    #[default]
    Best,
    Ping,
    Players,
    Fps,
}

#[derive(Default)]
pub struct FlagsState {
    pub search: String,
    pub category: Option<&'static str>,
    pub allowlisted_only: bool,
    pub new_name: String,
    pub new_value: String,
    pub error: Option<String>,
    pub import_text: String,
    pub show_import: bool,
    /// Flag being edited inline and its in-progress text.
    pub editing: Option<(String, String)>,
}

#[derive(Default)]
pub struct MaintState {
    pub targets: Option<Vec<CacheTarget>>,
    pub selected: HashSet<String>,
    pub repairing: Option<Progress>,
    pub checking_update: bool,
    pub update: Option<updater::Release>,
    pub update_error: Option<String>,
    pub installing_update: bool,
}

pub struct App {
    pub settings: Settings,
    pub profiles: ProfileStore,
    pub accounts: AccountStore,
    pub sessions: SessionLog,

    pub page: Page,
    pub pal: Palette,
    pub wallpaper_palette: Option<Vec<[u8; 3]>>,
    pub refresh_rate: Option<u32>,
    hwnd: Option<isize>,
    applied_dark: Option<bool>,

    pub tx: Sender<Msg>,
    rx: Receiver<Msg>,
    launch_tx: Sender<LaunchEvent>,
    launch_rx: Receiver<LaunchEvent>,
    presence: Sender<discord::Command>,

    pub launching: Option<Progress>,
    pub instances: Vec<Instance>,
    pub toasts: Vec<Toast>,
    pub crash_notice: Option<PendingLaunch>,

    pub quick_place: String,
    pub games: HashMap<u64, GameInfo>,
    pending_games: HashSet<u64>,
    pub headshots: HashMap<u64, String>,

    pub servers: ServersState,
    pub flags: FlagsState,
    pub maint: MaintState,
    pub cookie_input: String,
    pub verifying_account: bool,
    pub confirm_remove_account: Option<u64>,
    pub new_profile_name: String,
    pub rename_buffer: Option<(usize, String)>,
    pub profile_import: String,
    pub crosshair_tex: Option<(config::CrosshairStyle, egui::TextureHandle)>,
    pub cursor_tex: Option<(config::CursorChoice, egui::TextureHandle)>,
    pub preview_font: Option<String>,

    dirty: bool,
    last_change: Instant,
    startup_target: Option<LaunchTarget>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, startup_target: Option<LaunchTarget>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        crate::ui::install_fonts(&cc.egui_ctx);

        let settings: Settings = config::load_json(&config::settings_path());
        let mut profiles: ProfileStore = config::load_json(&config::profiles_path());
        if profiles.profiles.is_empty() {
            profiles = ProfileStore::default();
        }
        let accounts = AccountStore::load();
        let sessions = SessionLog::load();

        let (tx, rx) = crossbeam_channel::unbounded();
        let (launch_tx, launch_rx) = crossbeam_channel::unbounded();
        let presence = discord::spawn_worker();
        presence.send(discord::Command::Configure(settings.discord_client_id.clone())).ok();

        if let Err(e) = platform::set_multi_instance(settings.multi_instance) {
            log::warn!("multi-instance unavailable: {e}");
        }

        let wallpaper_palette = theme::wallpaper_palette();
        let pal = theme::palette(&settings, wallpaper_palette.as_ref().and_then(|p| p.first().copied()));
        theme::apply(&cc.egui_ctx, &pal);

        let hwnd = window_handle(cc);
        // A pending marker means the previous launch never confirmed a healthy start.
        let crash_notice = maintenance::pending_launch();

        let mut app = Self {
            settings,
            profiles,
            accounts,
            sessions,
            page: Page::Home,
            pal,
            wallpaper_palette,
            refresh_rate: platform::refresh_rate(),
            hwnd,
            applied_dark: None,
            tx,
            rx,
            launch_tx,
            launch_rx,
            presence,
            launching: None,
            instances: Vec::new(),
            toasts: Vec::new(),
            crash_notice,
            quick_place: String::new(),
            games: HashMap::new(),
            pending_games: HashSet::new(),
            headshots: HashMap::new(),
            servers: ServersState::default(),
            flags: FlagsState::default(),
            maint: MaintState::default(),
            cookie_input: String::new(),
            verifying_account: false,
            confirm_remove_account: None,
            new_profile_name: String::new(),
            rename_buffer: None,
            profile_import: String::new(),
            crosshair_tex: None,
            cursor_tex: None,
            preview_font: None,
            dirty: false,
            last_change: Instant::now(),
            startup_target,
        };
        app.ensure_active_profile();
        let recent: Vec<u64> = app.settings.recent_places.iter().chain(&app.settings.favorite_places).copied().collect();
        for p in recent {
            app.request_game(&cc.egui_ctx, p);
        }
        app.fetch_headshots(&cc.egui_ctx);
        if app.settings.check_launcher_updates && !app.settings.update_repo.is_empty() {
            app.check_updates(&cc.egui_ctx);
        }
        app
    }

    // -----------------------------------------------------------------------
    // State helpers
    // -----------------------------------------------------------------------

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.last_change = Instant::now();
    }

    fn save_now(&mut self) {
        let results = [
            config::save_json(&config::settings_path(), &self.settings),
            config::save_json(&config::profiles_path(), &self.profiles),
        ];
        for r in results {
            if let Err(e) = r {
                self.toast(ToastKind::Error, format!("Could not save settings: {e}"));
            }
        }
        self.dirty = false;
    }

    fn ensure_active_profile(&mut self) {
        if !self.profiles.profiles.iter().any(|p| p.name == self.settings.active_profile) {
            self.settings.active_profile = self.profiles.profiles[0].name.clone();
        }
    }

    pub fn active_profile_index(&self) -> usize {
        self.profiles.profiles.iter().position(|p| p.name == self.settings.active_profile).unwrap_or(0)
    }

    pub fn profile(&self) -> &Profile {
        &self.profiles.profiles[self.active_profile_index()]
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        let i = self.active_profile_index();
        self.mark_dirty();
        &mut self.profiles.profiles[i]
    }

    pub fn switch_profile(&mut self, name: &str) {
        if self.settings.active_profile != name {
            self.settings.active_profile = name.to_string();
            self.mark_dirty();
            self.toast(ToastKind::Info, format!("Profile: {name}"));
        }
    }

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        let text = text.into();
        match kind {
            ToastKind::Error => log::error!("{text}"),
            ToastKind::Warning => log::warn!("{text}"),
            _ => log::info!("{text}"),
        }
        self.toasts.push(Toast { kind, text, born: Instant::now() });
    }

    /// Runs `job` on a worker thread and delivers its message to the UI.
    pub fn bg(&self, ctx: &egui::Context, job: impl FnOnce() -> Msg + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    pub fn refresh_theme(&mut self, ctx: &egui::Context) {
        let wp = self.wallpaper_palette.as_ref().and_then(|p| p.first().copied());
        self.pal = theme::palette(&self.settings, wp);
        theme::apply(ctx, &self.pal);
        self.applied_dark = None;
    }

    pub fn request_game(&mut self, ctx: &egui::Context, place_id: u64) {
        if self.games.contains_key(&place_id) || !self.pending_games.insert(place_id) {
            return;
        }
        self.bg(ctx, move || Msg::GameInfo(place_id, roblox_api::game_info(place_id).map_err(|e| format!("{e:#}"))));
    }

    pub fn fetch_headshots(&self, ctx: &egui::Context) {
        let ids: Vec<u64> = self.accounts.accounts.iter().map(|a| a.user_id).collect();
        if ids.is_empty() {
            return;
        }
        self.bg(ctx, move || Msg::Headshots(roblox_api::avatar_headshots(&ids).unwrap_or_default()));
    }

    pub fn check_updates(&mut self, ctx: &egui::Context) {
        self.maint.checking_update = true;
        let repo = self.settings.update_repo.clone();
        let ch = self.settings.launcher_channel;
        self.bg(ctx, move || Msg::UpdateCheck(updater::check(&repo, ch).map_err(|e| format!("{e:#}"))));
    }

    pub fn remember_place(&mut self, place_id: u64) {
        self.settings.recent_places.retain(|p| *p != place_id);
        self.settings.recent_places.insert(0, place_id);
        self.settings.recent_places.truncate(12);
        self.mark_dirty();
    }

    // -----------------------------------------------------------------------
    // Launching
    // -----------------------------------------------------------------------

    pub fn launch(&mut self, ctx: &egui::Context, target: LaunchTarget) {
        if self.launching.is_some() {
            self.toast(ToastKind::Warning, "A launch is already in progress");
            return;
        }
        if !self.settings.multi_instance && !self.instances.is_empty() {
            self.toast(ToastKind::Info, "Roblox is already running. Enable multi-instance in Settings to run more clients.");
        }
        if let LaunchTarget::Place { place_id, .. } = &target {
            self.remember_place(*place_id);
            self.request_game(ctx, *place_id);
        }
        let account = self.settings.active_account.and_then(|id| self.accounts.get(id).cloned());
        if let (Some(acc), LaunchTarget::App) = (&account, &target) {
            self.toast(ToastKind::Info, format!("{} will be used when you join a game from Nebula", acc.username));
        }
        if let Err(e) = maintenance::take_snapshot(&self.profiles, "before launch") {
            log::warn!("snapshot failed: {e}");
        }
        if let Some(id) = self.settings.active_account {
            if let Some(a) = self.accounts.accounts.iter_mut().find(|a| a.user_id == id) {
                a.last_used = Some(chrono::Utc::now());
            }
            let _ = self.accounts.save();
        }
        let req = LaunchRequest {
            target,
            profile: self.profile().clone(),
            account,
            channel: self.settings.roblox_channel.clone(),
            auto_update: self.settings.auto_update_roblox,
            keep_old_versions: self.settings.keep_old_versions,
            crash_window: Duration::from_secs(self.settings.crash_window_secs.max(5)),
        };
        self.launching = Some(Progress { stage: "Preparing".into(), fraction: 0.0 });
        let ctx2 = ctx.clone();
        launcher::spawn(req, self.launch_tx.clone(), move || ctx2.request_repaint());
    }

    fn handle_launch_event(&mut self, ctx: &egui::Context, ev: LaunchEvent) {
        match ev {
            LaunchEvent::Progress(p) => self.launching = Some(p),
            LaunchEvent::Failed(e) => {
                self.launching = None;
                self.toast(ToastKind::Error, e);
            }
            LaunchEvent::Started { instance, profile, account, version } => {
                self.launching = None;
                self.toast(ToastKind::Success, format!("Roblox started ({version})"));
                self.instances.push(Instance {
                    id: instance,
                    profile,
                    account,
                    started: Instant::now(),
                    started_unix: chrono::Utc::now().timestamp(),
                    place_id: None,
                    job_id: None,
                    server_ip: None,
                    location: None,
                    session: None,
                });
                if self.settings.minimize_on_launch {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
            LaunchEvent::Activity { instance, event } => self.handle_activity(ctx, instance, event),
            LaunchEvent::Healthy { profile } => {
                maintenance::mark_healthy(&profile);
                self.crash_notice = None;
            }
            LaunchEvent::Exited { instance, profile, code, runtime } => {
                self.end_session(instance);
                self.instances.retain(|i| i.id != instance);
                let window = Duration::from_secs(self.settings.crash_window_secs.max(5));
                let crashed = runtime < window && code != Some(0);
                maintenance::clear_pending();
                if crashed {
                    if self.settings.crash_rollback && maintenance::rollback_profile(&mut self.profiles, &profile) {
                        self.mark_dirty();
                        self.toast(
                            ToastKind::Warning,
                            format!("Roblox closed during startup (code {code:?}). Restored the last working settings for '{profile}'."),
                        );
                    } else {
                        self.toast(ToastKind::Warning, format!("Roblox closed during startup (code {code:?})."));
                    }
                }
                self.update_presence();
            }
        }
    }

    fn end_session(&mut self, instance: u64) {
        let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance) else { return };
        if let Some(id) = inst.session.take() {
            if let Some(s) = self.sessions.get_mut(id) {
                s.ended.get_or_insert_with(chrono::Local::now);
            }
            self.sessions.save();
        }
    }

    fn handle_activity(&mut self, ctx: &egui::Context, instance: u64, event: ActivityEvent) {
        match event {
            ActivityEvent::Joining { place_id, job_id } => {
                self.end_session(instance);
                self.request_game(ctx, place_id);
                self.remember_place(place_id);
                let name = self.games.get(&place_id).map(|g| g.name.clone()).unwrap_or_default();
                let (profile, account) = self
                    .instances
                    .iter()
                    .find(|i| i.id == instance)
                    .map(|i| (i.profile.clone(), i.account.clone()))
                    .unwrap_or_default();
                let idx = self.sessions.push(Session {
                    id: 0,
                    place_id,
                    name,
                    job_id: job_id.clone(),
                    server_ip: None,
                    location: None,
                    profile,
                    account,
                    started: chrono::Local::now(),
                    ended: None,
                });
                self.sessions.save();
                if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance) {
                    inst.place_id = Some(place_id);
                    inst.job_id = Some(job_id);
                    inst.server_ip = None;
                    inst.location = None;
                    inst.session = Some(idx);
                    inst.started_unix = chrono::Utc::now().timestamp();
                }
            }
            ActivityEvent::Joined { server_ip } => {
                if self.settings.lookup_server_location {
                    let ip = server_ip.clone();
                    self.bg(ctx, move || match roblox_api::server_location(&ip) {
                        Ok(loc) => Msg::Location(instance, loc.label()),
                        Err(e) => Msg::Toast(ToastKind::Info, format!("Server location unavailable: {e}")),
                    });
                }
                if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance) {
                    inst.server_ip = Some(server_ip.clone());
                    if let Some(s) = inst.session.and_then(|i| self.sessions.get_mut(i)) {
                        s.server_ip = Some(server_ip);
                    }
                }
            }
            ActivityEvent::Teleporting => {}
            ActivityEvent::Left => {
                self.end_session(instance);
                if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance) {
                    inst.place_id = None;
                    inst.job_id = None;
                }
            }
        }
        self.update_presence();
    }

    /// Shows the most recently joined game across running clients.
    fn update_presence(&self) {
        let cmd = if !self.settings.discord_rpc {
            discord::Command::Clear
        } else if let Some(inst) = self.instances.iter().rev().find(|i| i.place_id.is_some()) {
            let place_id = inst.place_id.unwrap();
            let game = self.games.get(&place_id);
            discord::Command::Set(PresenceInfo {
                game: game.map(|g| g.name.clone()).unwrap_or_else(|| "Roblox".into()),
                creator: game.map(|g| g.creator.clone()).unwrap_or_else(|| "Roblox".into()),
                icon_url: game.and_then(|g| g.icon_url.clone()),
                location: if self.settings.rpc_show_server_location { inst.location.clone() } else { None },
                started_unix: inst.started_unix,
                place_id,
                job_id: inst.job_id.clone(),
                show_join: self.settings.rpc_show_join_button,
            })
        } else {
            discord::Command::Clear
        };
        let _ = self.presence.send(cmd);
    }

    pub fn reconfigure_presence(&self) {
        let _ = self.presence.send(discord::Command::Configure(self.settings.discord_client_id.clone()));
        self.update_presence();
    }

    fn handle_msg(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::GameInfo(place, res) => {
                self.pending_games.remove(&place);
                match res {
                    Ok(info) => {
                        for s in self.sessions.sessions.iter_mut().filter(|s| s.place_id == place && s.name.is_empty()) {
                            s.name = info.name.clone();
                        }
                        self.games.insert(place, info);
                        self.update_presence();
                    }
                    Err(e) => log::warn!("game info for {place}: {e}"),
                }
            }
            Msg::Servers(place, res) => {
                if self.servers.place != Some(place) {
                    return;
                }
                self.servers.loading = false;
                match res {
                    Ok(mut list) => {
                        roblox_api::score_servers(&mut list, &self.settings.matchmaker);
                        self.servers.error = None;
                        self.servers.list = list;
                    }
                    Err(e) => self.servers.error = Some(e),
                }
            }
            Msg::AccountVerified(res) => {
                self.verifying_account = false;
                match res {
                    Ok(acc) => {
                        let name = acc.username.clone();
                        let id = acc.user_id;
                        self.accounts.upsert(acc);
                        if self.settings.active_account.is_none() {
                            self.settings.active_account = Some(id);
                            self.mark_dirty();
                        }
                        match self.accounts.save() {
                            Ok(()) => self.toast(ToastKind::Success, format!("Saved account {name}")),
                            Err(e) => self.toast(ToastKind::Error, format!("Could not save account: {e}")),
                        }
                        self.cookie_input.clear();
                        self.fetch_headshots(ctx);
                    }
                    Err(e) => self.toast(ToastKind::Error, e),
                }
            }
            Msg::Headshots(list) => self.headshots.extend(list),
            Msg::Location(instance, label) => {
                if let Some(inst) = self.instances.iter_mut().find(|i| i.id == instance) {
                    inst.location = Some(label.clone());
                    if let Some(s) = inst.session.and_then(|i| self.sessions.get_mut(i)) {
                        s.location = Some(label);
                    }
                }
                self.update_presence();
            }
            Msg::CacheScan(t) => self.maint.targets = Some(t),
            Msg::Toast(kind, text) => self.toast(kind, text),
            Msg::RepairProgress(p) => self.maint.repairing = Some(p),
            Msg::RepairDone(res) => {
                self.maint.repairing = None;
                match res {
                    Ok(()) => self.toast(ToastKind::Success, "Roblox was reinstalled successfully"),
                    Err(e) => self.toast(ToastKind::Error, format!("Repair failed: {e}")),
                }
            }
            Msg::UpdateCheck(res) => {
                self.maint.checking_update = false;
                match res {
                    Ok(Some(r)) => {
                        self.toast(ToastKind::Info, format!("Launcher update available: {}", r.tag_name));
                        self.maint.update = Some(r);
                        self.maint.update_error = None;
                    }
                    Ok(None) => {
                        self.maint.update = None;
                        self.maint.update_error = None;
                    }
                    Err(e) => self.maint.update_error = Some(e),
                }
            }
            Msg::UpdateInstalled(res) => {
                self.maint.installing_update = false;
                match res {
                    Ok(()) => self.toast(ToastKind::Success, "Update installed. Restart Nebula to finish."),
                    Err(e) => self.toast(ToastKind::Error, format!("Update failed: {e}")),
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (switch_to, play) = ctx.input(|i| {
            let mut switch_to = None;
            if i.modifiers.command {
                let keys = [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                    egui::Key::Num9,
                ];
                for (n, k) in keys.iter().enumerate() {
                    if i.key_pressed(*k) {
                        switch_to = Some(n);
                    }
                }
            }
            (switch_to, i.modifiers.command && i.key_pressed(egui::Key::Enter))
        });
        if let Some(n) = switch_to {
            if let Some(name) = self.profiles.profiles.get(n).map(|p| p.name.clone()) {
                self.switch_profile(&name);
            }
        }
        if play {
            self.launch(ctx, LaunchTarget::App);
        }
    }
}

fn window_handle(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(ev) = self.launch_rx.try_recv() {
            self.handle_launch_event(ctx, ev);
        }
        while let Ok(msg) = self.rx.try_recv() {
            self.handle_msg(ctx, msg);
        }
        if let Some(target) = self.startup_target.take() {
            self.launch(ctx, target);
        }
        if let Some(hwnd) = self.hwnd {
            if self.applied_dark != Some(self.pal.dark) {
                let c = self.pal.panel;
                platform::style_title_bar(hwnd, self.pal.dark, [c.r(), c.g(), c.b()]);
                self.applied_dark = Some(self.pal.dark);
            }
        }
        ctx.set_zoom_factor(self.settings.ui_scale.unwrap_or(1.0));
        let animation_time = if self.settings.reduce_motion { 0.0 } else { 1.0 / 12.0 };
        ctx.style_mut(|s| s.animation_time = animation_time);
        self.handle_shortcuts(ctx);

        crate::ui::draw(self, ctx);

        if self.dirty && self.last_change.elapsed() > Duration::from_millis(600) {
            self.save_now();
        } else if self.dirty {
            ctx.request_repaint_after(Duration::from_millis(650));
        }
        if !self.instances.is_empty() || !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for inst in self.instances.iter().map(|i| i.id).collect::<Vec<_>>() {
            self.end_session(inst);
        }
        self.save_now();
        let _ = self.presence.send(discord::Command::Clear);
    }
}
