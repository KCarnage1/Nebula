use super::widgets::*;
use crate::app::{App, ToastKind};
use crate::config::{CursorChoice, GraphicsApi, Profile};
use egui::{Align, Layout, RichText, Ui, Vec2};

fn summary(p: &Profile) -> Vec<String> {
    let perf = &p.performance;
    let mut v = Vec::new();
    match perf.fps_cap {
        0 => {}
        crate::config::UNCAPPED_FPS => v.push("Uncapped FPS".into()),
        n => v.push(format!("{n} FPS")),
    }
    if perf.graphics_api != GraphicsApi::Automatic {
        v.push(perf.graphics_api.label().into());
    }
    if perf.msaa > 1 {
        v.push(format!("{}× MSAA", perf.msaa));
    }
    if let Some(q) = perf.texture_quality {
        v.push(format!("Textures {q}"));
    }
    if perf.cpu_core_limit > 0 {
        v.push(format!("{} cores", perf.cpu_core_limit));
    }
    if p.customization.crosshair.is_some() {
        v.push("Crosshair".into());
    }
    if p.customization.cursor != CursorChoice::Default {
        v.push("Cursor".into());
    }
    if p.customization.font_path.is_some() {
        v.push("Font".into());
    }
    if !p.custom_flags.is_empty() {
        v.push(format!("{} overrides", p.custom_flags.len()));
    }
    v
}

#[derive(Clone, Copy)]
enum Action {
    Activate,
    Rename,
    RenameCommit,
    Duplicate,
    Export,
    Delete,
}

fn unique_name(app: &App, base: &str) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while app.profiles.profiles.iter().any(|p| p.name == name) {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    page_header(ui, &pal, "Session profiles", "Each profile has its own flags, performance and customization. Switch with Ctrl+1–9 and launch with Ctrl+Enter.");

    card(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut app.new_profile_name).hint_text("New profile name").desired_width(240.0));
            if primary_button(ui, &pal, "Create", Vec2::new(90.0, 30.0)).clicked() {
                let base = if app.new_profile_name.trim().is_empty() { "Profile" } else { app.new_profile_name.trim() };
                let name = unique_name(app, base);
                app.profiles.profiles.push(Profile { name: name.clone(), description: String::new(), ..Default::default() });
                app.new_profile_name.clear();
                app.switch_profile(&name);
            }
        });
    });
    ui.add_space(12.0);

    let active = app.settings.active_profile.clone();
    let mut action: Option<(usize, Action)> = None;
    let count = app.profiles.profiles.len();
    let mut desc_changed = false;
    for (i, p) in app.profiles.profiles.iter_mut().enumerate() {
        let is_active = p.name == active;
        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        match &mut app.rename_buffer {
                            Some((idx, buf)) if *idx == i => {
                                let r = ui.add(egui::TextEdit::singleline(buf).desired_width(200.0));
                                if r.lost_focus() || ui.small_button(super::icon::CHECK).clicked() {
                                    action = Some((i, Action::RenameCommit));
                                }
                            }
                            _ => {
                                ui.label(RichText::new(&p.name).strong().size(17.0).color(pal.text));
                            }
                        }
                        if i < 9 {
                            badge(ui, &pal, &format!("Ctrl+{}", i + 1), pal.text_weak);
                        }
                        if is_active {
                            badge(ui, &pal, "Active", pal.good);
                        }
                    });
                    desc_changed |= ui
                        .add(egui::TextEdit::singleline(&mut p.description).hint_text("Description").desired_width(360.0).frame(false))
                        .changed();
                    ui.horizontal_wrapped(|ui| {
                        let chips = summary(p);
                        if chips.is_empty() {
                            ui.label(RichText::new("Roblox defaults").size(12.0).color(pal.text_weak));
                        }
                        for c in chips {
                            badge(ui, &pal, &c, pal.accent);
                        }
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if count > 1 && danger_button(ui, &pal, "Delete").clicked() {
                        action = Some((i, Action::Delete));
                    }
                    if ghost_button(ui, &pal, "Export").on_hover_text("Copy as JSON").clicked() {
                        action = Some((i, Action::Export));
                    }
                    if ghost_button(ui, &pal, "Duplicate").clicked() {
                        action = Some((i, Action::Duplicate));
                    }
                    if ghost_button(ui, &pal, "Rename").clicked() {
                        action = Some((i, Action::Rename));
                    }
                    if !is_active && primary_button(ui, &pal, "Activate", Vec2::new(90.0, 30.0)).clicked() {
                        action = Some((i, Action::Activate));
                    }
                });
            });
        });
        ui.add_space(8.0);
    }

    if desc_changed {
        app.mark_dirty();
    }
    if let Some((i, what)) = action {
        if !matches!(what, Action::Rename | Action::Export) {
            app.mark_dirty();
        }
        match what {
            Action::Activate => {
                let n = app.profiles.profiles[i].name.clone();
                app.switch_profile(&n);
            }
            Action::Rename => app.rename_buffer = Some((i, app.profiles.profiles[i].name.clone())),
            Action::RenameCommit => {
                if let Some((_, buf)) = app.rename_buffer.take() {
                    let new = buf.trim().to_string();
                    let old = app.profiles.profiles[i].name.clone();
                    if !new.is_empty() && new != old {
                        let new = unique_name(app, &new);
                        app.profiles.profiles[i].name = new.clone();
                        if app.settings.active_profile == old {
                            app.settings.active_profile = new;
                        }
                    }
                }
            }
            Action::Duplicate => {
                let mut copy = app.profiles.profiles[i].clone();
                copy.name = unique_name(app, &format!("{} copy", copy.name));
                app.profiles.profiles.insert(i + 1, copy);
            }
            Action::Export => {
                let json = serde_json::to_string_pretty(&app.profiles.profiles[i]).unwrap_or_default();
                ui.ctx().copy_text(json);
                app.toast(ToastKind::Success, "Profile copied to clipboard");
            }
            Action::Delete => {
                let removed = app.profiles.profiles.remove(i);
                if app.settings.active_profile == removed.name {
                    app.settings.active_profile = app.profiles.profiles[0].name.clone();
                }
                app.toast(ToastKind::Info, format!("Deleted profile '{}'", removed.name));
            }
        }
    }

    ui.add_space(4.0);
    card(ui, &pal, |ui| {
        section(ui, &pal, "Import a profile", "Paste profile JSON that was shared with you.");
        ui.add(egui::TextEdit::multiline(&mut app.profile_import).code_editor().desired_rows(4).desired_width(f32::INFINITY));
        if ghost_button(ui, &pal, "Import").clicked() {
            match serde_json::from_str::<Profile>(&app.profile_import) {
                Ok(mut p) => {
                    p.name = unique_name(app, if p.name.is_empty() { "Imported" } else { &p.name });
                    // Paths from someone else's PC won't exist here.
                    p.customization.font_path = None;
                    // Extension entries must name a pack installed on this PC.
                    p.customization.extensions.retain(|e| crate::mods::is_valid_extension(e));
                    if matches!(p.customization.cursor, CursorChoice::Image(_)) {
                        p.customization.cursor = CursorChoice::Default;
                    }
                    let name = p.name.clone();
                    app.profiles.profiles.push(p);
                    app.profile_import.clear();
                    app.mark_dirty();
                    app.toast(ToastKind::Success, format!("Imported '{name}'"));
                }
                Err(e) => app.toast(ToastKind::Error, format!("Not a valid profile: {e}")),
            }
        }
    });
}
