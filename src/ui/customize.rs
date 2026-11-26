use super::widgets::*;
use crate::app::{App, ToastKind};
use crate::config::{AccentMode, CrosshairShape, CrosshairStyle, CursorChoice, ThemeMode};
use crate::{mods, paths, theme};
use egui::{Color32, RichText, Ui, Vec2};

fn to_texture(ctx: &egui::Context, name: &str, img: &image::RgbaImage) -> egui::TextureHandle {
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    ctx.load_texture(name, ci, egui::TextureOptions::NEAREST)
}

/// Draws a texture centered over a checkerboard so transparency is visible.
fn preview(ui: &mut Ui, pal: &crate::theme::Palette, tex: &egui::TextureHandle, scale: f32) {
    let size = Vec2::splat(mods::CANVAS as f32 * scale);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let cell = 12.0;
    let (a, b) = if pal.dark { (Color32::from_gray(38), Color32::from_gray(52)) } else { (Color32::from_gray(225), Color32::from_gray(245)) };
    let n = (size.x / cell).ceil() as i32;
    for y in 0..n {
        for x in 0..n {
            let r = egui::Rect::from_min_size(rect.min + Vec2::new(x as f32 * cell, y as f32 * cell), Vec2::splat(cell)).intersect(rect);
            ui.painter().rect_filled(r, 0.0, if (x + y) % 2 == 0 { a } else { b });
        }
    }
    ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0f32, pal.stroke), egui::StrokeKind::Outside);
}

fn crosshair_editor(ui: &mut Ui, style: &mut CrosshairStyle, id: &str) -> bool {
    let mut changed = false;
    egui::Grid::new(id).num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
        ui.label("Shape");
        egui::ComboBox::from_id_salt((id, "shape")).selected_text(style.shape.label()).show_ui(ui, |ui| {
            for s in CrosshairShape::ALL {
                changed |= ui.selectable_value(&mut style.shape, s, s.label()).changed();
            }
        });
        ui.end_row();
        ui.label("Size");
        changed |= ui.add(egui::Slider::new(&mut style.size, 1.0..=24.0)).changed();
        ui.end_row();
        ui.label("Thickness");
        changed |= ui.add(egui::Slider::new(&mut style.thickness, 1.0..=8.0)).changed();
        ui.end_row();
        ui.label("Gap");
        changed |= ui.add(egui::Slider::new(&mut style.gap, 0.0..=12.0)).changed();
        ui.end_row();
        ui.label("Color");
        changed |= ui.color_edit_button_srgba_unmultiplied(&mut style.color).changed();
        ui.end_row();
        ui.label("Outline");
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut style.outline, "").changed();
            if style.outline {
                changed |= ui.color_edit_button_srgba_unmultiplied(&mut style.outline_color).changed();
            }
        });
        ui.end_row();
    });
    changed
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let ctx = ui.ctx().clone();
    page_header(ui, &pal, "Customize", "The launcher's look, plus in-game cursors, crosshairs, fonts and graphics extensions.");

    // ---------------- Launcher appearance
    card(ui, &pal, |ui| {
        section(ui, &pal, "Launcher appearance", "");
        let mut theme_changed = false;
        setting_row(ui, &pal, "Theme", "System follows your Windows app theme.", |ui| {
            theme_changed |= segmented(ui, &pal, &mut app.settings.theme, &[(ThemeMode::System, "System"), (ThemeMode::Dark, "Dark"), (ThemeMode::Light, "Light")]);
        });
        setting_row(ui, &pal, "Accent", "", |ui| {
            if let AccentMode::Custom(c) = &mut app.settings.accent {
                theme_changed |= ui.color_edit_button_srgb(c).changed();
            } else if ui.small_button("Custom…").clicked() {
                let c = pal.accent;
                app.settings.accent = AccentMode::Custom([c.r(), c.g(), c.b()]);
                theme_changed = true;
            }
            for (i, (name, rgb)) in theme::ACCENTS.iter().enumerate().rev() {
                let sel = app.settings.accent == AccentMode::Preset(i);
                if color_swatch(ui, &pal, *rgb, sel).on_hover_text(*name).clicked() {
                    app.settings.accent = AccentMode::Preset(i);
                    theme_changed = true;
                }
            }
        });
        setting_row(ui, &pal, "Dynamic accent from wallpaper", "Samples the most vibrant colors from your desktop wallpaper.", |ui| {
            let mut on = app.settings.accent == AccentMode::Wallpaper;
            if toggle(ui, &pal, &mut on).changed() {
                if on {
                    app.wallpaper_palette = theme::wallpaper_palette();
                    if app.wallpaper_palette.is_none() {
                        app.toast(ToastKind::Info, "Couldn't read the wallpaper; using the Windows accent color instead");
                    }
                    app.settings.accent = AccentMode::Wallpaper;
                } else {
                    app.settings.accent = AccentMode::Preset(0);
                }
                theme_changed = true;
            }
        });
        if let Some(palette) = app.wallpaper_palette.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Wallpaper palette").size(12.5).color(pal.text_weak));
                for c in palette {
                    if color_swatch(ui, &pal, c, false).on_hover_text("Use as accent").clicked() {
                        app.settings.accent = AccentMode::Custom(c);
                        theme_changed = true;
                    }
                }
                if ui.small_button("⟳").on_hover_text("Re-sample wallpaper").clicked() {
                    app.wallpaper_palette = theme::wallpaper_palette();
                    theme_changed = true;
                }
            });
            ui.add_space(6.0);
        }
        setting_row(ui, &pal, "Interface scale", "Auto follows each monitor's DPI (per-monitor aware).", |ui| {
            let mut auto = app.settings.ui_scale.is_none();
            if let Some(s) = app.settings.ui_scale.as_mut() {
                if ui.add(egui::Slider::new(s, 0.75..=1.75).step_by(0.05)).changed() {
                    app.mark_dirty();
                }
            }
            ui.label("Auto");
            if toggle(ui, &pal, &mut auto).changed() {
                app.settings.ui_scale = if auto { None } else { Some(1.0) };
                app.mark_dirty();
            }
        });
        if toggle_row(ui, &pal, "Reduce motion", "Turns off UI animations.", &mut app.settings.reduce_motion) {
            app.mark_dirty();
        }
        if theme_changed {
            app.mark_dirty();
            app.refresh_theme(&ctx);
        }
    });
    ui.add_space(12.0);

    // ---------------- Crosshair
    let mut custom = app.profile().customization.clone();
    card(ui, &pal, |ui| {
        section(ui, &pal, "Crosshair", "Replaces the shift-lock / first-person crosshair texture.");
        let mut on = custom.crosshair.is_some();
        if toggle_row(ui, &pal, "Custom crosshair", "", &mut on) {
            custom.crosshair = on.then(CrosshairStyle::default);
        }
        if let Some(style) = custom.crosshair.as_mut() {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    crosshair_editor(ui, style, "xhair");
                });
                ui.add_space(24.0);
                let stale = app.crosshair_tex.as_ref().map(|(s, _)| s != style).unwrap_or(true);
                if stale {
                    let tex = to_texture(&ctx, "crosshair-preview", &mods::render_crosshair(style));
                    app.crosshair_tex = Some((style.clone(), tex));
                }
                if let Some((_, tex)) = &app.crosshair_tex {
                    ui.vertical(|ui| {
                        preview(ui, &pal, tex, 3.0);
                        ui.label(RichText::new("Preview at 3×").size(11.5).color(pal.text_weak));
                    });
                }
            });
        }
    });
    ui.add_space(12.0);

    // ---------------- Cursor
    card(ui, &pal, |ui| {
        section(ui, &pal, "Mouse cursor", "Replaces the in-game arrow cursor.");
        let mut kind = match &custom.cursor {
            CursorChoice::Default => 0,
            CursorChoice::Generated(_) => 1,
            CursorChoice::Image(_) => 2,
        };
        if segmented(ui, &pal, &mut kind, &[(0, "Default"), (1, "Designed"), (2, "Image file")]) {
            custom.cursor = match kind {
                1 => CursorChoice::Generated(CrosshairStyle { shape: CrosshairShape::Dot, thickness: 3.0, ..Default::default() }),
                2 => CursorChoice::Image(String::new()),
                _ => CursorChoice::Default,
            };
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| match &mut custom.cursor {
                CursorChoice::Default => {
                    ui.label(RichText::new("Roblox's standard cursor.").color(pal.text_weak));
                }
                CursorChoice::Generated(style) => {
                    crosshair_editor(ui, style, "cursor");
                }
                CursorChoice::Image(path) => {
                    ui.horizontal(|ui| {
                        if ghost_button(ui, &pal, "Choose PNG…").clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "bmp"]).pick_file() {
                                *path = p.display().to_string();
                            }
                        }
                        ui.label(RichText::new(if path.is_empty() { "No file selected" } else { path.as_str() }).color(pal.text_weak));
                    });
                    ui.label(RichText::new("Images are fitted to 64×64 and centered on the pointer.").size(12.0).color(pal.text_weak));
                }
            });
            ui.add_space(24.0);
            let stale = app.cursor_tex.as_ref().map(|(c, _)| *c != custom.cursor).unwrap_or(true);
            if stale {
                let img = match &custom.cursor {
                    CursorChoice::Generated(s) => Some(mods::render_crosshair(s)),
                    CursorChoice::Image(p) if !p.is_empty() => {
                        image::open(p).ok().map(|i| i.thumbnail(mods::CANVAS, mods::CANVAS).to_rgba8())
                    }
                    _ => None,
                };
                app.cursor_tex = img.map(|i| (custom.cursor.clone(), to_texture(&ctx, "cursor-preview", &i)));
            }
            if let Some((_, tex)) = &app.cursor_tex {
                preview(ui, &pal, tex, 2.0);
            }
        });
    });
    ui.add_space(12.0);

    // ---------------- Font
    card(ui, &pal, |ui| {
        section(ui, &pal, "In-game font", "Swaps Roblox's interface typeface for any .ttf or .otf file.");
        ui.horizontal(|ui| {
            if ghost_button(ui, &pal, "Choose font…").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Font", &["ttf", "otf"]).pick_file() {
                    custom.font_path = Some(p.display().to_string());
                }
            }
            if custom.font_path.is_some() && danger_button(ui, &pal, "Use default").clicked() {
                custom.font_path = None;
            }
        });
        if let Some(path) = custom.font_path.clone() {
            ui.label(RichText::new(&path).size(12.5).color(pal.text_weak));
            if app.preview_font.as_deref() != Some(path.as_str()) {
                load_preview_font(&ctx, &path);
                app.preview_font = Some(path);
            }
            ui.label(
                RichText::new("The quick brown fox jumps over the lazy dog 0123456789")
                    .size(22.0)
                    .family(egui::FontFamily::Name("preview".into()))
                    .color(pal.text),
            );
        }
    });
    ui.add_space(12.0);

    // ---------------- Graphics extensions
    card(ui, &pal, |ui| {
        section(ui, &pal, "Graphics extensions", "Shader packs such as ReShade or RiShade. Enabled packs are copied into the client folder at launch.");
        info_banner(ui, &pal, pal.warn, "⚠", "Roblox's anti-tamper only loads extensions it trusts, such as official signed ReShade builds. Unsupported DLLs are blocked or can stop the client from starting. Crash-safe rollback will turn the pack off again if that happens.");
        ui.add_space(6.0);
        let available = mods::list_extensions();
        if available.is_empty() {
            ui.label(RichText::new("No extension packs imported yet.").color(pal.text_weak));
        }
        for name in &available {
            let mut on = custom.extensions.contains(name);
            if toggle_row(ui, &pal, name, "", &mut on) {
                if on {
                    custom.extensions.push(name.clone());
                } else {
                    custom.extensions.retain(|e| e != name);
                }
            }
        }
        ui.horizontal(|ui| {
            if ghost_button(ui, &pal, "Import pack folder…").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    match mods::import_extension(&dir) {
                        Ok(n) => app.toast(ToastKind::Success, format!("Imported extension '{n}'")),
                        Err(e) => app.toast(ToastKind::Error, format!("Import failed: {e:#}")),
                    }
                }
            }
            if ghost_button(ui, &pal, "Open Extensions folder").clicked() {
                let _ = open::that(&paths::get().extensions);
            }
        });
    });
    ui.add_space(12.0);

    card(ui, &pal, |ui| {
        section(ui, &pal, "Your mods", "Files in the Mods folder mirror the client folder layout and replace matching files at launch. Originals are backed up and restored automatically.");
        if ghost_button(ui, &pal, "Open Mods folder").clicked() {
            let _ = open::that(&paths::get().mods);
        }
    });

    if custom != app.profile().customization {
        app.profile_mut().customization = custom;
    }
}

fn load_preview_font(ctx: &egui::Context, path: &str) {
    let Ok(bytes) = std::fs::read(path) else { return };
    // egui panics on fonts it cannot parse, so validate first.
    if ab_glyph::FontRef::try_from_slice(&bytes).is_err() {
        log::warn!("{path} is not a readable font");
        return;
    }
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("preview".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
    let mut family = vec!["preview".to_string()];
    family.extend(fonts.families[&egui::FontFamily::Proportional].iter().cloned());
    fonts.families.insert(egui::FontFamily::Name("preview".into()), family);
    ctx.set_fonts(fonts);
}
