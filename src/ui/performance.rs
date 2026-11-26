use super::icon;
use super::widgets::*;
use crate::app::App;
use crate::config::{CpuPriority, GraphicsApi};
use crate::fflags::Allow;
use crate::platform;
use egui::{RichText, Ui};

use crate::config::UNCAPPED_FPS as UNCAPPED;

/// Toggle + slider for an optional numeric setting.
fn optional_slider(ui: &mut Ui, pal: &crate::theme::Palette, value: &mut Option<u32>, default: u32, range: std::ops::RangeInclusive<u32>, suffix: &str) -> bool {
    let mut on = value.is_some();
    let mut changed = false;
    ui.horizontal(|ui| {
        if let Some(v) = value.as_mut() {
            changed |= ui.add(egui::Slider::new(v, range).suffix(suffix)).changed();
        }
        if toggle(ui, pal, &mut on).changed() {
            *value = on.then_some(default);
            changed = true;
        }
    });
    changed
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    page_header(ui, &pal, "Performance", &format!("Frame rate, rendering and CPU settings for profile '{}'.", app.settings.active_profile));
    let refresh = app.refresh_rate;
    let cores = platform::logical_processors();
    let mut perf = app.profile().performance.clone();

    // FPS unlocker
    card(ui, &pal, |ui| {
        section(ui, &pal, "FPS unlocker", "Raises Roblox's frame cap through the in-game Maximum Frame Rate setting, which current clients still honor.");
        let mut enabled = perf.fps_cap > 0;
        if toggle_row(ui, &pal, "Custom frame rate cap", "Off leaves Roblox's own setting untouched.", &mut enabled) {
            perf.fps_cap = if enabled { refresh.unwrap_or(144).max(60) } else { 0 };
        }
        if perf.fps_cap > 0 {
            ui.horizontal_wrapped(|ui| {
                let mut presets: Vec<(u32, String)> =
                    [60, 120, 144, 165, 240, 360].iter().map(|v| (*v, format!("{v}"))).collect();
                if let Some(hz) = refresh {
                    if !presets.iter().any(|(v, _)| *v == hz) {
                        presets.push((hz, format!("{hz}")));
                    }
                }
                presets.sort();
                for (v, label) in presets {
                    let label = if Some(v) == refresh { format!("{label} · monitor") } else { label };
                    if ui.selectable_label(perf.fps_cap == v, label).clicked() {
                        perf.fps_cap = v;
                    }
                }
                if ui.selectable_label(perf.fps_cap == UNCAPPED, "Uncapped").clicked() {
                    perf.fps_cap = UNCAPPED;
                }
            });
            if perf.fps_cap != UNCAPPED {
                ui.add(egui::Slider::new(&mut perf.fps_cap, 30..=1000).suffix(" FPS").logarithmic(true));
            }
            if let Some(hz) = refresh {
                if perf.fps_cap > hz * 2 && perf.fps_cap != UNCAPPED {
                    ui.label(RichText::new(format!("Your monitor refreshes at {hz} Hz; frames above that cost power and heat for little gain.")).size(12.5).color(pal.text_weak));
                }
            }
        }
    });
    ui.add_space(12.0);

    // Graphics
    card(ui, &pal, |ui| {
        section(ui, &pal, "Rendering", "");
        let api_tag = (perf.graphics_api == GraphicsApi::D3D11).then_some(Allow::Unknown);
        setting_row_tagged(ui, &pal, "Graphics API", "Vulkan or OpenGL can help on some GPUs; D3D11 is the Windows default.", api_tag, |ui| {
            egui::ComboBox::from_id_salt("api").selected_text(perf.graphics_api.label()).show_ui(ui, |ui| {
                for api in GraphicsApi::ALL {
                    ui.selectable_value(&mut perf.graphics_api, api, api.label());
                }
            });
        });
        setting_row(ui, &pal, "Anti-aliasing (MSAA)", "Smooths jagged edges. Higher costs GPU time.", |ui| {
            segmented(ui, &pal, &mut perf.msaa, &[(0, "Auto"), (1, "Off"), (2, "2×"), (4, "4×")]);
        });
        setting_row(ui, &pal, "Texture quality", "3 can exhaust GPUs with 4 GB of VRAM or less.", |ui| {
            let mut v = perf.texture_quality.map(|q| q as i32).unwrap_or(-1);
            if segmented(ui, &pal, &mut v, &[(-1, "Auto"), (0, "Low"), (1, "Med"), (2, "High"), (3, "Max")]) {
                perf.texture_quality = (v >= 0).then_some(v as u8);
            }
        });
        setting_row(ui, &pal, "Graphics quality override", "Pins the automatic quality level (1 = lowest, 21 = highest).", |ui| {
            let mut opt = perf.quality_level_override.map(u32::from);
            if optional_slider(ui, &pal, &mut opt, 10, 1..=21, "") {
                perf.quality_level_override = opt.map(|v| v as u8);
            }
        });
        setting_row(ui, &pal, "Level-of-detail distance", "Lower values swap to simpler meshes sooner, for higher FPS.", |ui| {
            optional_slider(ui, &pal, &mut perf.lod_distance, 250, 0..=1000, " studs");
        });
        setting_row(ui, &pal, "Grass distance", "0 removes terrain grass entirely.", |ui| {
            optional_slider(ui, &pal, &mut perf.grass_distance, 0, 0..=1000, " studs");
        });
        toggle_row(ui, &pal, "Pause voxel lighting", "Large CPU saving; lighting becomes flatter.", &mut perf.disable_voxel_lighting);
        toggle_row(ui, &pal, "Gray sky", "Replaces the skybox with flat gray.", &mut perf.gray_sky);
    });
    ui.add_space(12.0);

    // Hardware
    card(ui, &pal, |ui| {
        section(ui, &pal, "Hardware", "Applied to the Roblox process the moment it starts.");
        setting_row(ui, &pal, "CPU priority", "Higher priority keeps frame times stable when other apps are busy.", |ui| {
            egui::ComboBox::from_id_salt("prio").selected_text(perf.cpu_priority.label()).show_ui(ui, |ui| {
                for p in CpuPriority::ALL {
                    ui.selectable_value(&mut perf.cpu_priority, p, p.label());
                }
            });
        });
        setting_row(
            ui,
            &pal,
            "Logical processor limit",
            &format!("Pins Roblox to the first N of your {cores} logical processors. 0 uses all of them."),
            |ui| {
                ui.add(egui::Slider::new(&mut perf.cpu_core_limit, 0..=cores));
            },
        );
        setting_row_tagged(ui, &pal, "Engine thread limit", "Caps worker threads.", Some(Allow::No), |ui| {
            optional_slider(ui, &pal, &mut perf.thread_limit, cores.min(8), 1..=cores.max(2), "");
        });
        setting_row_tagged(ui, &pal, "Dynamic resolution budget", "Render resolution budget in kilopixels; lower is faster.", Some(Allow::No), |ui| {
            optional_slider(ui, &pal, &mut perf.dynamic_resolution, 2000, 200..=10000, " kpx");
        });
        if perf.cpu_priority == CpuPriority::High {
            info_banner(ui, &pal, pal.warn, icon::WARNING, "High priority can make other apps (voice chat, streaming) stutter while Roblox runs.");
        }
    });

    if perf != app.profile().performance {
        app.profile_mut().performance = perf;
    }
}
