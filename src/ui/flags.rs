use super::icon;
use super::widgets::*;
use crate::app::{App, ToastKind};
use crate::fflags::{self, Allow, Kind};
use egui::{Align, Layout, RichText, Ui, Vec2};
use serde_json::{json, Value};

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    page_header(
        ui,
        &pal,
        "FastFlags",
        &format!("Engine overrides for profile '{}'. Performance and Customize settings add flags here automatically.", app.settings.active_profile),
    );
    info_banner(
        ui,
        &pal,
        pal.warn,
        icon::WARNING,
        "Since September 2025 Roblox only honors allowlisted flags. Entries marked 'Ignored by Roblox' are still written, but current clients skip them. They may still work on older clients or custom channels.",
    );
    ui.add_space(12.0);

    // Compiled preview
    let compiled = app.compiled_flags().clone();
    card(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            let honored = compiled.keys().filter(|k| fflags::lookup(k).map(|d| d.allow == Allow::Yes).unwrap_or(false)).count();
            ui.vertical(|ui| {
                section(ui, &pal, "Active flag set", "");
                ui.label(
                    RichText::new(format!("{} flags will be written · {} confirmed allowlisted", compiled.len(), honored))
                        .color(pal.text_weak),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, &pal, &format!("{}  Copy JSON", icon::COPY)).clicked() {
                    let text = serde_json::to_string_pretty(&compiled).unwrap_or_default();
                    ui.ctx().copy_text(text);
                    app.toast(ToastKind::Success, "Flag JSON copied");
                }
                if ghost_button(ui, &pal, &format!("{}  Import JSON", icon::DOWNLOAD_SIMPLE)).clicked() {
                    app.flags.show_import = !app.flags.show_import;
                }
                if danger_button(ui, &pal, "Clear overrides").clicked() && !app.profile().custom_flags.is_empty() {
                    app.profile_mut().custom_flags.clear();
                    app.toast(ToastKind::Info, "Custom overrides cleared");
                }
            });
        });
        if app.flags.show_import {
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::multiline(&mut app.flags.import_text)
                    .code_editor()
                    .hint_text("{\n  \"FIntDebugForceMSAASamples\": 4\n}")
                    .desired_rows(6)
                    .desired_width(f32::INFINITY),
            );
            if primary_button(ui, &pal, "Merge into profile", Vec2::new(170.0, 32.0)).clicked() {
                match fflags::import_json(&app.flags.import_text) {
                    Ok((ok, errors)) => {
                        let n = ok.len();
                        app.profile_mut().custom_flags.extend(ok);
                        app.flags.import_text.clear();
                        app.flags.show_import = false;
                        if errors.is_empty() {
                            app.toast(ToastKind::Success, format!("Imported {n} flags"));
                        } else {
                            app.toast(ToastKind::Warning, format!("Imported {n} flags, skipped {}: {}", errors.len(), errors.join("; ")));
                        }
                    }
                    Err(e) => app.toast(ToastKind::Error, e),
                }
            }
        }
    });
    ui.add_space(12.0);

    custom_editor(app, ui);
    ui.add_space(12.0);
    catalog(app, ui);
}

fn custom_editor(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    card(ui, &pal, |ui| {
        section(ui, &pal, "Custom overrides", "Raw flags layered on top of everything else in this profile.");
        let entries: Vec<(String, Value)> = app.profile().custom_flags.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut remove = None;
        let mut update: Option<(String, Value)> = None;
        if entries.is_empty() {
            ui.label(RichText::new("No custom overrides yet.").color(pal.text_weak));
        }
        egui::Grid::new("custom-flags").num_columns(4).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
            for (name, value) in &entries {
                ui.label(RichText::new(name).monospace().color(pal.text));
                let mut text = match &app.flags.editing {
                    Some((n, t)) if n == name => t.clone(),
                    _ => fflags::display_value(value),
                };
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(140.0));
                if r.changed() {
                    // Only valid values replace the saved one; the text box keeps what is typed.
                    let parsed = fflags::parse_value(name, &text);
                    match fflags::validate(name, &parsed) {
                        Ok(()) => {
                            update = Some((name.clone(), parsed));
                            app.flags.error = None;
                        }
                        Err(e) => app.flags.error = Some(e),
                    }
                    app.flags.editing = Some((name.clone(), text));
                }
                if r.lost_focus() {
                    app.flags.editing = None;
                }
                match fflags::lookup(name) {
                    Some(d) => allow_badge(ui, &pal, d.allow),
                    None => badge(ui, &pal, "Custom", pal.text_weak),
                };
                if ui.small_button(icon::TRASH).on_hover_text("Remove").clicked() {
                    remove = Some(name.clone());
                }
                ui.end_row();
            }
        });
        if let Some((k, v)) = update {
            app.profile_mut().custom_flags.insert(k, v);
        }
        if let Some(k) = remove {
            app.profile_mut().custom_flags.remove(&k);
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut app.flags.new_name).hint_text("FlagName").desired_width(300.0).font(egui::TextStyle::Monospace));
            ui.add(egui::TextEdit::singleline(&mut app.flags.new_value).hint_text("value").desired_width(120.0));
            if primary_button(ui, &pal, "Add", Vec2::new(70.0, 30.0)).clicked() {
                let name = app.flags.new_name.trim().to_string();
                let value = fflags::parse_value(&name, &app.flags.new_value);
                match fflags::validate(&name, &value) {
                    Ok(()) => {
                        app.profile_mut().custom_flags.insert(name, value);
                        app.flags.new_name.clear();
                        app.flags.new_value.clear();
                        app.flags.error = None;
                    }
                    Err(e) => app.flags.error = Some(e),
                }
            }
        });
        if let Some(e) = &app.flags.error {
            ui.label(RichText::new(e).color(pal.bad).size(12.5));
        }
    });
}

fn catalog(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    card(ui, &pal, |ui| {
        section(ui, &pal, "Flag catalog", "Known flags with descriptions. Set a value to add it as an override.");
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut app.flags.search).hint_text(format!("{}  Search flags", icon::MAGNIFYING_GLASS)).desired_width(220.0));
            if ui.selectable_label(app.flags.category.is_none(), "All").clicked() {
                app.flags.category = None;
            }
            for c in fflags::categories() {
                if ui.selectable_label(app.flags.category == Some(c), c).clicked() {
                    app.flags.category = Some(c);
                }
            }
            ui.separator();
            toggle(ui, &pal, &mut app.flags.allowlisted_only);
            ui.label(RichText::new("Allowlisted only").size(13.0).color(pal.text_weak));
        });
        ui.add_space(8.0);

        let q = app.flags.search.to_ascii_lowercase();
        let compiled = app.compiled_flags().clone();
        let mut set: Option<(String, Option<Value>)> = None;
        for d in fflags::CATALOG {
            if app.flags.category.is_some_and(|c| c != d.category)
                || (app.flags.allowlisted_only && d.allow != Allow::Yes)
                || (!q.is_empty() && !d.name.to_ascii_lowercase().contains(&q) && !d.description.to_ascii_lowercase().contains(&q))
            {
                continue;
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(d.name).monospace().color(pal.text));
                        allow_badge(ui, &pal, d.allow);
                    });
                    ui.label(RichText::new(d.description).size(12.5).color(pal.text_weak));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let overridden = app.profile().custom_flags.contains_key(d.name);
                    let current = compiled.get(d.name).cloned();
                    if overridden && ui.small_button("Reset").clicked() {
                        set = Some((d.name.to_string(), None));
                    }
                    match d.kind {
                        Kind::Bool => {
                            let mut on = current.as_ref().and_then(Value::as_bool).unwrap_or(false);
                            if toggle(ui, &pal, &mut on).changed() {
                                set = Some((d.name.to_string(), Some(json!(on))));
                            }
                        }
                        Kind::Int { min, max } => {
                            let mut n = current.as_ref().and_then(Value::as_i64).unwrap_or(min);
                            let r = ui.add(egui::DragValue::new(&mut n).range(min..=max));
                            if r.changed() {
                                set = Some((d.name.to_string(), Some(json!(n))));
                            }
                        }
                    }
                    if current.is_some() && !overridden {
                        ui.label(RichText::new("from settings").size(12.0).color(pal.text_weak));
                    }
                });
            });
        }
        if let Some((name, value)) = set {
            let p = app.profile_mut();
            match value {
                Some(v) => {
                    p.custom_flags.insert(name, v);
                }
                None => {
                    p.custom_flags.remove(&name);
                }
            }
        }
    });
}
