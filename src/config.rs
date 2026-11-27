//! Persistent launcher state: global settings and per-game session profiles.

use crate::paths;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AccentMode {
    Preset(usize),
    Custom([u8; 3]),
    /// Dominant vibrant color sampled from the desktop wallpaper.
    Wallpaper,
}

impl Default for AccentMode {
    fn default() -> Self {
        AccentMode::Preset(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UpdateChannel {
    #[default]
    Stable,
    Preview,
    Nightly,
}

impl UpdateChannel {
    pub const ALL: [UpdateChannel; 3] = [Self::Stable, Self::Preview, Self::Nightly];
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Preview => "Preview",
            Self::Nightly => "Nightly",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub accent: AccentMode,
    /// `None` follows the per-monitor DPI reported by the OS.
    pub ui_scale: Option<f32>,
    pub reduce_motion: bool,

    pub roblox_channel: String,
    pub launcher_channel: UpdateChannel,
    pub update_repo: String,
    pub auto_update_roblox: bool,
    pub check_launcher_updates: bool,

    pub active_profile: String,
    pub active_account: Option<u64>,
    pub multi_instance: bool,
    pub minimize_on_launch: bool,
    pub register_protocol: bool,

    pub discord_rpc: bool,
    pub discord_client_id: String,
    pub rpc_show_server_location: bool,
    pub rpc_show_join_button: bool,
    pub lookup_server_location: bool,

    pub crash_rollback: bool,
    pub crash_window_secs: u64,
    pub keep_old_versions: usize,

    pub recent_places: Vec<u64>,
    pub favorite_places: Vec<u64>,
    pub matchmaker: MatchmakerPrefs,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            accent: AccentMode::default(),
            ui_scale: None,
            reduce_motion: false,
            roblox_channel: "LIVE".into(),
            launcher_channel: UpdateChannel::Stable,
            update_repo: "KCarnage1/nebula".into(),
            auto_update_roblox: true,
            check_launcher_updates: true,
            active_profile: "Default".into(),
            active_account: None,
            multi_instance: false,
            minimize_on_launch: true,
            register_protocol: false,
            discord_rpc: true,
            discord_client_id: String::new(),
            rpc_show_server_location: true,
            rpc_show_join_button: true,
            lookup_server_location: true,
            crash_rollback: true,
            crash_window_secs: 20,
            keep_old_versions: 1,
            recent_places: Vec::new(),
            favorite_places: Vec::new(),
            matchmaker: MatchmakerPrefs::default(),
        }
    }
}

impl Settings {
    /// A client that survives this long counts as a good launch (minimum 5 s).
    pub fn crash_window(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.crash_window_secs.max(5))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchmakerPrefs {
    pub pages: usize,
    pub min_free_slots: u32,
    pub avoid_empty: bool,
    pub ping_weight: f32,
    pub fps_weight: f32,
    pub fill_weight: f32,
}

impl Default for MatchmakerPrefs {
    fn default() -> Self {
        Self {
            pages: 3,
            min_free_slots: 1,
            avoid_empty: true,
            ping_weight: 1.0,
            fps_weight: 0.4,
            fill_weight: 0.3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GraphicsApi {
    #[default]
    Automatic,
    D3D11,
    Vulkan,
    OpenGL,
}

impl GraphicsApi {
    pub const ALL: [GraphicsApi; 4] = [Self::Automatic, Self::D3D11, Self::Vulkan, Self::OpenGL];
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::D3D11 => "Direct3D 11",
            Self::Vulkan => "Vulkan",
            Self::OpenGL => "OpenGL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CpuPriority {
    Low,
    #[default]
    Normal,
    AboveNormal,
    High,
}

impl CpuPriority {
    pub const ALL: [CpuPriority; 4] = [Self::Low, Self::Normal, Self::AboveNormal, Self::High];
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Normal => "Normal",
            Self::AboveNormal => "Above normal",
            Self::High => "High",
        }
    }
}

/// `fps_cap` value meaning "no cap".
pub const UNCAPPED_FPS: u32 = 9999;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Performance {
    /// Target frame rate. `0` leaves Roblox's own setting untouched.
    pub fps_cap: u32,
    pub graphics_api: GraphicsApi,
    /// 0 = untouched, otherwise 1/2/4 samples.
    pub msaa: u8,
    pub texture_quality: Option<u8>,
    pub quality_level_override: Option<u8>,
    pub lod_distance: Option<u32>,
    pub grass_distance: Option<u32>,
    pub disable_voxel_lighting: bool,
    pub gray_sky: bool,

    pub cpu_priority: CpuPriority,
    /// Number of logical processors Roblox may use. `0` means all of them.
    pub cpu_core_limit: u32,
    pub thread_limit: Option<u32>,
    pub dynamic_resolution: Option<u32>,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            fps_cap: 0,
            graphics_api: GraphicsApi::Automatic,
            msaa: 0,
            texture_quality: None,
            quality_level_override: None,
            lod_distance: None,
            grass_distance: None,
            disable_voxel_lighting: false,
            gray_sky: false,
            cpu_priority: CpuPriority::Normal,
            cpu_core_limit: 0,
            thread_limit: None,
            dynamic_resolution: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CrosshairShape {
    #[default]
    Cross,
    Dot,
    Circle,
    CrossDot,
    TShape,
}

impl CrosshairShape {
    pub const ALL: [CrosshairShape; 5] = [
        Self::Cross,
        Self::Dot,
        Self::Circle,
        Self::CrossDot,
        Self::TShape,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Cross => "Cross",
            Self::Dot => "Dot",
            Self::Circle => "Circle",
            Self::CrossDot => "Cross + dot",
            Self::TShape => "T-shape",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CrosshairStyle {
    pub shape: CrosshairShape,
    pub size: f32,
    pub thickness: f32,
    pub gap: f32,
    pub color: [u8; 4],
    pub outline: bool,
    pub outline_color: [u8; 4],
}

impl Default for CrosshairStyle {
    fn default() -> Self {
        Self {
            shape: CrosshairShape::Cross,
            size: 9.0,
            thickness: 2.0,
            gap: 3.0,
            color: [0, 255, 170, 255],
            outline: true,
            outline_color: [0, 0, 0, 200],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum CursorChoice {
    #[default]
    Default,
    /// A generated cursor drawn with the crosshair renderer.
    Generated(CrosshairStyle),
    /// A user-provided image, rescaled to 64x64.
    Image(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Customization {
    pub cursor: CursorChoice,
    /// Replaces the shift-lock / first-person crosshair texture.
    pub crosshair: Option<CrosshairStyle>,
    pub font_path: Option<String>,
    /// Names of enabled folders inside the Extensions directory.
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub performance: Performance,
    pub customization: Customization,
    /// Raw flag overrides layered on top of the generated ones.
    pub custom_flags: BTreeMap<String, serde_json::Value>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Default".into(),
            description: "Balanced settings for everyday play".into(),
            performance: Performance::default(),
            customization: Customization::default(),
            custom_flags: BTreeMap::new(),
        }
    }
}

impl Profile {
    pub fn competitive() -> Self {
        Self {
            name: "Competitive".into(),
            description: "Max frame rate, low latency, minimal visual noise".into(),
            performance: Performance {
                fps_cap: 240,
                graphics_api: GraphicsApi::D3D11,
                msaa: 0,
                texture_quality: Some(1),
                grass_distance: Some(0),
                disable_voxel_lighting: true,
                gray_sky: true,
                cpu_priority: CpuPriority::AboveNormal,
                ..Default::default()
            },
            customization: Customization {
                crosshair: Some(CrosshairStyle::default()),
                ..Default::default()
            },
            custom_flags: BTreeMap::new(),
        }
    }

    pub fn quality() -> Self {
        Self {
            name: "Showcase".into(),
            description: "Highest visual fidelity for exploring and screenshots".into(),
            performance: Performance {
                fps_cap: 144,
                msaa: 4,
                texture_quality: Some(3),
                quality_level_override: Some(21),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            log::warn!("{} is invalid ({e}); using defaults", path.display());
            let _ = std::fs::copy(path, path.with_extension("json.corrupt"));
            T::default()
        }),
        Err(_) => T::default(),
    }
}

/// Writes JSON atomically (temp file + rename) so a crash never leaves a torn file.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> anyhow::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileStore {
    pub profiles: Vec<Profile>,
}

impl Default for ProfileStore {
    fn default() -> Self {
        Self {
            profiles: vec![Profile::default(), Profile::competitive(), Profile::quality()],
        }
    }
}

pub fn settings_path() -> std::path::PathBuf {
    paths::get().file("settings.json")
}
pub fn profiles_path() -> std::path::PathBuf {
    paths::get().file("profiles.json")
}
