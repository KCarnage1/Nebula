use super::widgets::*;
use crate::app::{App, Page, ToastKind};
use crate::launcher::LaunchTarget;
use crate::{maintenance, roblox_api};
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke, Ui, Vec2};

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let ctx = ui.ctx().clone();

    if let Some(pending) = app.crash_notice.clone() {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(pal.warn.r(), pal.warn.g(), pal.warn.b(), 26))
            .stroke(Stroke::new(1.0f32, pal.warn))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("⚠  The last launch didn't finish starting").strong().color(pal.text));
                ui.label(
                    RichText::new(format!(
                        "Profile '{}' may have settings that stop Roblox from starting. Roll back to the last configuration that worked?",
                        pending.profile
                    ))
                    .color(pal.text_weak),
                );
                ui.horizontal(|ui| {
                    if primary_button(ui, &pal, "Roll back", Vec2::new(110.0, 32.0)).clicked() {
                        if maintenance::rollback_profile(&mut app.profiles, &pending.profile) {
                            app.mark_dirty();
                            app.toast(ToastKind::Success, "Restored last known good settings");
                        } else {
                            app.toast(ToastKind::Info, "No earlier working configuration differs from the current one");
                        }
                        maintenance::clear_pending();
                        app.crash_notice = None;
                    }
                    if ghost_button(ui, &pal, "Keep current").clicked() {
                        maintenance::clear_pending();
                        app.crash_notice = None;
                    }
                });
            });
        ui.add_space(12.0);
    }

    hero(app, ui);
    ui.add_space(14.0);

    // Quick join
    card(ui, &pal, |ui| {
        section(ui, &pal, "Quick join", "Paste a place ID or any roblox.com game link.");
        ui.horizontal(|ui| {
            let input = ui.add(
                egui::TextEdit::singleline(&mut app.quick_place)
                    .hint_text("e.g. 606849621 or https://www.roblox.com/games/…")
                    .desired_width(ui.available_width() - 250.0)
                    .margin(Margin::symmetric(10, 7)),
            );
            let parsed = roblox_api::parse_place(&app.quick_place);
            let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_enabled_ui(parsed.is_some(), |ui| {
                if primary_button(ui, &pal, "Join", Vec2::new(90.0, 32.0)).clicked() || (enter && parsed.is_some()) {
                    app.launch(&ctx, LaunchTarget::Place { place_id: parsed.unwrap(), job_id: None });
                }
                if ghost_button(ui, &pal, "Find servers").clicked() {
                    app.servers.input = app.quick_place.clone();
                    super::servers::load(app, &ctx, parsed.unwrap());
                    app.page = Page::Servers;
                }
            });
        });
    });
    ui.add_space(14.0);

    running(app, ui);

    let favorites = app.settings.favorite_places.clone();
    if !favorites.is_empty() {
        section(ui, &pal, "Favorites", "");
        game_grid(app, ui, &favorites);
        ui.add_space(10.0);
    }
    let recent: Vec<u64> =
        app.settings.recent_places.iter().filter(|p| !favorites.contains(p)).copied().collect();
    section(ui, &pal, "Jump back in", "");
    if recent.is_empty() {
        ui.label(RichText::new("Experiences you play show up here.").color(pal.text_weak));
    } else {
        game_grid(app, ui, &recent);
    }
}

fn hero(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let ctx = ui.ctx().clone();
    let resp = egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0f32, pal.stroke))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(24))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Ready when you are").size(13.0).color(pal.accent));
                    ui.label(RichText::new("Launch Roblox").size(30.0).strong().color(pal.text));
                    let p = app.profile();
                    ui.label(
                        RichText::new(format!("{} · {}", p.name, p.description)).color(pal.text_weak),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        // Profile picker
                        let names: Vec<String> = app.profiles.profiles.iter().map(|p| p.name.clone()).collect();
                        let mut selected = app.settings.active_profile.clone();
                        egui::ComboBox::from_id_salt("home-profile")
                            .selected_text(format!("📁  {selected}"))
                            .width(170.0)
                            .show_ui(ui, |ui| {
                                for (i, n) in names.iter().enumerate() {
                                    ui.selectable_value(&mut selected, n.clone(), format!("{n}   Ctrl+{}", i + 1));
                                }
                            });
                        if selected != app.settings.active_profile {
                            app.switch_profile(&selected);
                        }
                        // Account picker
                        let current = app
                            .settings
                            .active_account
                            .and_then(|id| app.accounts.get(id))
                            .map(|a| a.display_name.clone())
                            .unwrap_or_else(|| "Roblox app login".into());
                        let mut acc = app.settings.active_account;
                        egui::ComboBox::from_id_salt("home-account")
                            .selected_text(format!("👤  {current}"))
                            .width(190.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut acc, None, "Roblox app login");
                                for a in &app.accounts.accounts {
                                    ui.selectable_value(&mut acc, Some(a.user_id), format!("{} (@{})", a.display_name, a.username));
                                }
                            });
                        if acc != app.settings.active_account {
                            app.settings.active_account = acc;
                            app.mark_dirty();
                        }
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let busy = app.launching.is_some();
                    let label = if busy { "Launching…" } else { "▶  Play" };
                    ui.add_enabled_ui(!busy, |ui| {
                        if primary_button(ui, &pal, label, Vec2::new(170.0, 56.0))
                            .on_hover_text("Ctrl+Enter")
                            .clicked()
                        {
                            app.launch(&ctx, LaunchTarget::App);
                        }
                    });
                });
            });
        })
        .response;
    // Accent glow along the top edge of the hero card.
    let r = resp.rect;
    let glow = egui::Rect::from_min_max(r.left_top() + Vec2::new(24.0, 0.0), egui::pos2(r.right() - 24.0, r.top() + 2.0));
    ui.painter().rect_filled(glow, 1.0, pal.accent);
}

fn running(app: &mut App, ui: &mut Ui) {
    if app.instances.is_empty() {
        return;
    }
    let pal = app.pal;
    section(ui, &pal, "Playing now", "");
    for inst in &app.instances {
        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                let game = inst.place_id.and_then(|p| app.games.get(&p));
                if let Some(url) = game.and_then(|g| g.icon_url.as_ref()) {
                    ui.add(egui::Image::new(url).fit_to_exact_size(Vec2::splat(52.0)).corner_radius(10));
                }
                ui.vertical(|ui| {
                    let name = game.map(|g| g.name.as_str()).unwrap_or(if inst.place_id.is_some() { "Loading…" } else { "In the Roblox app" });
                    ui.label(RichText::new(name).strong().size(16.0).color(pal.text));
                    let mut parts = vec![format!("Profile {}", inst.profile)];
                    if let Some(a) = &inst.account {
                        parts.push(format!("@{a}"));
                    }
                    if let Some(l) = &inst.location {
                        parts.push(format!("📍 {l}"));
                    } else if let Some(ip) = &inst.server_ip {
                        parts.push(ip.clone());
                    }
                    ui.label(RichText::new(parts.join("  ·  ")).size(12.5).color(pal.text_weak));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let d = chrono::Duration::from_std(inst.started.elapsed()).unwrap_or_default();
                    badge(ui, &pal, &format_duration(d), pal.good);
                });
            });
        });
        ui.add_space(8.0);
    }
    ui.add_space(6.0);
}

fn game_grid(app: &mut App, ui: &mut Ui, places: &[u64]) {
    let pal = app.pal;
    let ctx = ui.ctx().clone();
    let tile_w = 150.0;
    let mut launch = None;
    let mut toggle_fav = None;
    let mut browse = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
        for &place in places {
            let game = app.games.get(&place);
            egui::Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(1.0f32, pal.stroke))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(tile_w);
                    ui.vertical(|ui| {
                        match game.and_then(|g| g.icon_url.as_ref()) {
                            Some(url) => {
                                ui.add(egui::Image::new(url).fit_to_exact_size(Vec2::splat(tile_w)).corner_radius(10));
                            }
                            None => {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(tile_w), egui::Sense::hover());
                                ui.painter().rect_filled(r, 10.0, pal.card_hover);
                                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "🎮", egui::FontId::proportional(34.0), pal.text_weak);
                            }
                        }
                        let name = game.map(|g| g.name.clone()).unwrap_or_else(|| format!("Place {place}"));
                        ui.add(egui::Label::new(RichText::new(name).strong().color(pal.text)).truncate());
                        if let Some(g) = game {
                            ui.label(RichText::new(format!("{} playing", compact(g.playing))).size(12.0).color(pal.text_weak));
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .add(egui::Button::new(RichText::new("▶ Play").color(pal.on_accent)).fill(pal.accent).corner_radius(8))
                                .clicked()
                            {
                                launch = Some(place);
                            }
                            let fav = app.settings.favorite_places.contains(&place);
                            if ui.add(egui::Button::new(if fav { "★" } else { "☆" }).frame(false)).on_hover_text("Favorite").clicked() {
                                toggle_fav = Some(place);
                            }
                            if ui.add(egui::Button::new("🌐").frame(false)).on_hover_text("Browse servers").clicked() {
                                browse = Some(place);
                            }
                        });
                    });
                });
        }
    });
    if let Some(p) = launch {
        app.launch(&ctx, LaunchTarget::Place { place_id: p, job_id: None });
    }
    if let Some(p) = toggle_fav {
        let favs = &mut app.settings.favorite_places;
        if let Some(i) = favs.iter().position(|x| *x == p) {
            favs.remove(i);
        } else {
            favs.push(p);
        }
        app.mark_dirty();
    }
    if let Some(p) = browse {
        app.servers.input = p.to_string();
        super::servers::load(app, &ctx, p);
        app.page = Page::Servers;
    }
}

pub fn compact(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}B", n as f64 / 1e9),
    }
}
