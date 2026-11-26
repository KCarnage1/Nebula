//! FastFlag catalog, validation and `ClientAppSettings.json` generation.
//!
//! Since 29 Sep 2025 the Roblox client only honors a fixed allowlist of locally
//! overridden flags; every other entry in `ClientAppSettings.json` is ignored.
//! Each catalog entry records whether it is known to be on that allowlist so the
//! UI can be honest about what will actually take effect.

use crate::config::{GraphicsApi, Performance, Profile};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allow {
    /// Listed on Roblox's local-override allowlist.
    Yes,
    /// Not on the allowlist; Roblox ignores it in current builds.
    No,
    /// Status unconfirmed; may or may not take effect.
    Unknown,
}

impl Allow {
    pub fn label(self) -> &'static str {
        match self {
            Allow::Yes => "Allowlisted",
            Allow::No => "Ignored by Roblox",
            Allow::Unknown => "Unverified",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
}

#[derive(Debug, Clone, Copy)]
pub struct FlagDef {
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub kind: Kind,
    pub allow: Allow,
}

const fn def(
    name: &'static str,
    category: &'static str,
    description: &'static str,
    kind: Kind,
    allow: Allow,
) -> FlagDef {
    FlagDef { name, category, description, kind, allow }
}

const fn int(min: i64, max: i64) -> Kind {
    Kind::Int { min, max }
}

pub const CATALOG: &[FlagDef] = &[
    // Rendering
    def("FFlagDebugGraphicsPreferVulkan", "Rendering", "Prefer the Vulkan renderer.", Kind::Bool, Allow::Yes),
    def("FFlagDebugGraphicsPreferOpenGL", "Rendering", "Prefer the OpenGL renderer.", Kind::Bool, Allow::Yes),
    def("FFlagDebugGraphicsPreferD3D11", "Rendering", "Prefer Direct3D 11 (already the Windows default).", Kind::Bool, Allow::Unknown),
    def("FIntDebugForceMSAASamples", "Rendering", "Force MSAA sample count (1, 2 or 4).", int(0, 8), Allow::Yes),
    def("DFIntDebugFRMQualityLevelOverride", "Rendering", "Override the automatic graphics quality level (1-21).", int(0, 21), Allow::Yes),
    def("DFFlagDebugPauseVoxelizer", "Lighting", "Freeze the voxel lighting engine (big CPU win, flatter lighting).", Kind::Bool, Allow::Yes),
    def("FFlagDebugSkyGray", "Lighting", "Replace the skybox with flat gray.", Kind::Bool, Allow::Yes),
    // Textures
    def("DFFlagTextureQualityOverrideEnabled", "Textures", "Enable the manual texture quality override.", Kind::Bool, Allow::Yes),
    def("DFIntTextureQualityOverride", "Textures", "Texture quality 0 (lowest) to 3 (max). 3 can exhaust 4 GB GPUs.", int(0, 3), Allow::Yes),
    // Level of detail
    def("DFIntCSGLevelOfDetailSwitchingDistance", "Level of detail", "Base LoD switching distance for CSG parts.", int(0, 1000), Allow::Yes),
    def("DFIntCSGLevelOfDetailSwitchingDistanceL12", "Level of detail", "LoD distance between levels 1 and 2.", int(0, 1000), Allow::Yes),
    def("DFIntCSGLevelOfDetailSwitchingDistanceL23", "Level of detail", "LoD distance between levels 2 and 3.", int(0, 1000), Allow::Yes),
    def("DFIntCSGLevelOfDetailSwitchingDistanceL34", "Level of detail", "LoD distance between levels 3 and 4.", int(0, 1000), Allow::Yes),
    def("FIntFRMMaxGrassDistance", "Level of detail", "Maximum terrain grass draw distance (0 hides grass).", int(0, 1000), Allow::Yes),
    def("FIntFRMMinGrassDistance", "Level of detail", "Distance at which grass starts to render.", int(0, 1000), Allow::Yes),
    def("FIntGrassMovementReducedMotionFactor", "Level of detail", "Grass sway amount (0 stops grass animation).", int(0, 100), Allow::Yes),
    // Frame rate (legacy: no longer allowlisted, the unlocker uses GlobalBasicSettings instead)
    def("DFIntTaskSchedulerTargetFps", "Frame rate", "Legacy FPS cap flag. Removed from the allowlist; the FPS unlocker uses the in-game setting instead.", int(1, 1000), Allow::No),
    def("FFlagTaskSchedulerLimitTargetFpsTo2402", "Frame rate", "Legacy 240 FPS limiter toggle.", Kind::Bool, Allow::No),
    // Hardware
    def("FIntRuntimeMaxNumOfThreads", "Hardware", "Upper bound on engine worker threads.", int(1, 256), Allow::No),
    def("FIntTaskSchedulerThreadMin", "Hardware", "Minimum task scheduler threads.", int(1, 256), Allow::No),
    def("DFIntDebugDynamicRenderKiloPixels", "Hardware", "Dynamic resolution render budget in kilopixels.", int(100, 20000), Allow::No),
    // Interface
    def("FFlagHandleAltEnterFullscreenManually", "Interface", "Use exclusive fullscreen on Alt+Enter when false.", Kind::Bool, Allow::Unknown),
];

pub fn lookup(name: &str) -> Option<&'static FlagDef> {
    CATALOG.iter().find(|d| d.name == name)
}

pub fn categories() -> Vec<&'static str> {
    let mut out: Vec<&str> = Vec::new();
    for d in CATALOG {
        if !out.contains(&d.category) {
            out.push(d.category);
        }
    }
    out
}

const PREFIXES: [&str; 8] = ["FFlag", "DFFlag", "FInt", "DFInt", "FString", "DFString", "FLog", "DFLog"];

/// Checks that a flag name and value make sense together. Returns a user-facing error.
pub fn validate(name: &str, value: &Value) -> Result<(), String> {
    let prefix = PREFIXES
        .iter()
        .find(|p| name.starts_with(**p))
        .ok_or_else(|| format!("'{name}' must start with one of: {}", PREFIXES.join(", ")))?;
    if name.len() <= prefix.len() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("'{name}' is not a valid flag name"));
    }
    let is_flag = prefix.ends_with("Flag");
    let is_int = prefix.ends_with("Int") || prefix.ends_with("Log");
    if is_flag {
        let ok = match value {
            Value::Bool(_) => true,
            Value::String(s) => s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false"),
            _ => false,
        };
        if !ok {
            return Err(format!("{name} expects true or false"));
        }
    } else if is_int && value_as_i64(value).is_none() {
        return Err(format!("{name} expects an integer"));
    }
    if let (Some(FlagDef { kind: Kind::Int { min, max }, .. }), Some(n)) =
        (lookup(name), value_as_i64(value))
    {
        if n < *min || n > *max {
            return Err(format!("{name} must be between {min} and {max}"));
        }
    }
    Ok(())
}

fn value_as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// Parses a value typed by the user into the JSON type matching the flag prefix.
pub fn parse_value(name: &str, raw: &str) -> Value {
    let raw = raw.trim();
    if name.starts_with("FFlag") || name.starts_with("DFFlag") {
        match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "on" | "yes" => return Value::Bool(true),
            "false" | "0" | "off" | "no" => return Value::Bool(false),
            _ => {}
        }
    }
    if name.contains("Int") || name.contains("Log") {
        if let Ok(n) = raw.parse::<i64>() {
            return json!(n);
        }
    }
    Value::String(raw.to_string())
}

pub fn display_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Translates the high-level performance options into concrete flags.
pub fn flags_from_performance(p: &Performance) -> BTreeMap<String, Value> {
    let mut f = BTreeMap::new();
    let mut set = |k: &str, v: Value| {
        f.insert(k.to_string(), v);
    };
    match p.graphics_api {
        GraphicsApi::Automatic => {}
        GraphicsApi::D3D11 => set("FFlagDebugGraphicsPreferD3D11", json!(true)),
        GraphicsApi::Vulkan => set("FFlagDebugGraphicsPreferVulkan", json!(true)),
        GraphicsApi::OpenGL => set("FFlagDebugGraphicsPreferOpenGL", json!(true)),
    }
    if p.msaa > 0 {
        set("FIntDebugForceMSAASamples", json!(p.msaa));
    }
    if let Some(q) = p.texture_quality {
        set("DFFlagTextureQualityOverrideEnabled", json!(true));
        set("DFIntTextureQualityOverride", json!(q));
    }
    if let Some(q) = p.quality_level_override {
        set("DFIntDebugFRMQualityLevelOverride", json!(q));
    }
    if let Some(d) = p.lod_distance {
        for k in [
            "DFIntCSGLevelOfDetailSwitchingDistance",
            "DFIntCSGLevelOfDetailSwitchingDistanceL12",
            "DFIntCSGLevelOfDetailSwitchingDistanceL23",
            "DFIntCSGLevelOfDetailSwitchingDistanceL34",
        ] {
            set(k, json!(d));
        }
    }
    if let Some(g) = p.grass_distance {
        set("FIntFRMMaxGrassDistance", json!(g));
        set("FIntFRMMinGrassDistance", json!(g.min(100)));
        if g == 0 {
            set("FIntGrassMovementReducedMotionFactor", json!(0));
        }
    }
    if p.disable_voxel_lighting {
        set("DFFlagDebugPauseVoxelizer", json!(true));
    }
    if p.gray_sky {
        set("FFlagDebugSkyGray", json!(true));
    }
    if p.fps_cap > 0 {
        // Harmless on current clients (ignored), still honored by older or custom channels.
        set("DFIntTaskSchedulerTargetFps", json!(p.fps_cap));
    }
    if let Some(t) = p.thread_limit {
        set("FIntRuntimeMaxNumOfThreads", json!(t));
        set("FIntTaskSchedulerThreadMin", json!(t.min(4)));
    }
    if let Some(k) = p.dynamic_resolution {
        set("DFIntDebugDynamicRenderKiloPixels", json!(k));
    }
    f
}

/// Final flag set for a profile: generated flags, then the user's raw overrides.
pub fn compile(profile: &Profile) -> BTreeMap<String, Value> {
    let mut flags = flags_from_performance(&profile.performance);
    for (k, v) in &profile.custom_flags {
        flags.insert(k.clone(), v.clone());
    }
    flags
}

pub fn write_client_settings(version_dir: &Path, flags: &BTreeMap<String, Value>) -> anyhow::Result<()> {
    let dir = version_dir.join("ClientSettings");
    std::fs::create_dir_all(&dir)?;
    let map: Map<String, Value> = flags.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    std::fs::write(dir.join("ClientAppSettings.json"), serde_json::to_vec_pretty(&Value::Object(map))?)?;
    Ok(())
}

/// Parses a pasted JSON object of flags, reporting invalid entries separately.
pub fn import_json(text: &str) -> Result<(BTreeMap<String, Value>, Vec<String>), String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("Invalid JSON: {e}"))?;
    let obj = value.as_object().ok_or("Expected a JSON object like {\"FlagName\": value}")?;
    let mut ok = BTreeMap::new();
    let mut errors = Vec::new();
    for (k, v) in obj {
        match validate(k, v) {
            Ok(()) => {
                ok.insert(k.clone(), v.clone());
            }
            Err(e) => errors.push(e),
        }
    }
    Ok((ok, errors))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct OriginalCap {
    value: i64,
}

fn read_framerate_cap(settings_file: &Path) -> Option<i64> {
    let text = std::fs::read_to_string(settings_file).ok()?;
    let re = regex::Regex::new(r#"<int name="FramerateCap">(-?\d+)</int>"#).ok()?;
    re.captures(&text)?[1].parse().ok()
}

/// Applies the profile's FPS cap. The user's own value is remembered in
/// `state_file` the first time it is overridden and restored when `fps` is 0.
pub fn apply_framerate_cap(settings_file: &Path, state_file: &Path, fps: u32) -> anyhow::Result<()> {
    if fps > 0 {
        if !state_file.exists() {
            if let Some(value) = read_framerate_cap(settings_file) {
                std::fs::write(state_file, serde_json::to_vec(&OriginalCap { value })?)?;
            }
        }
        return write_framerate_cap(settings_file, fps as i64);
    }
    if let Ok(text) = std::fs::read_to_string(state_file) {
        let original: OriginalCap = serde_json::from_str(&text)?;
        write_framerate_cap(settings_file, original.value)?;
        std::fs::remove_file(state_file)?;
    }
    Ok(())
}

/// Sets the in-game "Maximum Frame Rate" in GlobalBasicSettings_13.xml.
/// This is the supported way to raise the cap now that the FPS flag is ignored.
fn write_framerate_cap(settings_file: &Path, fps: i64) -> anyhow::Result<()> {
    let text = match std::fs::read_to_string(settings_file) {
        Ok(t) => t,
        Err(_) => {
            log::info!("GlobalBasicSettings not found yet; Roblox creates it on first run");
            return Ok(());
        }
    };
    let re = regex::Regex::new(r#"<int name="FramerateCap">-?\d+</int>"#)?;
    let replacement = format!(r#"<int name="FramerateCap">{fps}</int>"#);
    let updated = if re.is_match(&text) {
        re.replace(&text, replacement.as_str()).into_owned()
    } else if let Some(idx) = text.find("<Properties>") {
        let at = idx + "<Properties>".len();
        format!("{}\n\t\t\t{}{}", &text[..at], replacement, &text[at..])
    } else {
        anyhow::bail!("unrecognized GlobalBasicSettings format");
    };
    if updated != text {
        std::fs::write(settings_file, updated)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_types() {
        assert!(validate("FFlagDebugSkyGray", &json!(true)).is_ok());
        assert!(validate("FFlagDebugSkyGray", &json!(3)).is_err());
        assert!(validate("DFIntTextureQualityOverride", &json!(2)).is_ok());
        assert!(validate("DFIntTextureQualityOverride", &json!(9)).is_err());
        assert!(validate("NotAFlag", &json!(1)).is_err());
        assert!(validate("FStringSomething", &json!("hello")).is_ok());
    }

    #[test]
    fn parses_by_prefix() {
        assert_eq!(parse_value("FFlagX", "on"), json!(true));
        assert_eq!(parse_value("DFIntX", "42"), json!(42));
        assert_eq!(parse_value("FStringX", "abc"), json!("abc"));
    }

    #[test]
    fn framerate_cap_rewrite() {
        let dir = std::env::temp_dir().join(format!("nebula-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("gbs.xml");
        std::fs::write(&f, "<roblox><Item><Properties><int name=\"FramerateCap\">60</int></Properties></Item></roblox>").unwrap();
        let state = dir.join("orig.json");
        apply_framerate_cap(&f, &state, 240).unwrap();
        assert!(std::fs::read_to_string(&f).unwrap().contains(">240<"));
        apply_framerate_cap(&f, &state, 144).unwrap();
        apply_framerate_cap(&f, &state, 0).unwrap();
        assert!(std::fs::read_to_string(&f).unwrap().contains(">60<"), "original cap restored");
        assert!(!state.exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn compile_layers_custom_flags() {
        let mut p = Profile::competitive();
        p.custom_flags.insert("FFlagDebugSkyGray".into(), json!(false));
        let f = compile(&p);
        assert_eq!(f["FFlagDebugSkyGray"], json!(false));
        assert_eq!(f["FIntFRMMaxGrassDistance"], json!(0));
    }
}
