use super::icon;
use super::widgets::*;
use crate::app::{App, Msg, ServerSort};
use crate::launcher::LaunchTarget;
use crate::roblox_api::{self, Server};
use egui::{Align, Color32, Layout, RichText, Ui, Vec2};
use egui_extras::{Column, TableBuilder};

pub fn load(app: &mut App, ctx: &egui::Context, place_id: u64) {
    app.servers.place = Some(place_id);
    app.servers.loading = true;
    app.servers.error = None;
    app.servers.list.clear();
    app.request_game(ctx, place_id);
    let pages = app.settings.matchmaker.pages;
    app.bg(ctx, move || Msg::Servers(place_id, roblox_api::public_servers(place_id, pages).map_err(|e| format!("{e:#}"))));
}

fn ping_color(pal: &crate::theme::Palette, ping: Option<u32>) -> Color32 {
    match ping {
        Some(p) if p < 80 => pal.good,
        Some(p) if p < 160 => pal.warn,
        Some(_) => pal.bad,
        None => pal.text_weak,
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let ctx = ui.ctx().clone();
    page_header(ui, &pal, "Server browser", "Find low-latency servers and join them directly.");

    card(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut app.servers.input)
                    .hint_text("Place ID or game link")
                    .desired_width(ui.available_width() - 120.0)
                    .margin(egui::Margin::symmetric(10, 7)),
            );
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let parsed = roblox_api::parse_place(&app.servers.input);
            if (primary_button(ui, &pal, "Search", Vec2::new(100.0, 32.0)).clicked() || enter) && parsed.is_some() {
                load(app, &ctx, parsed.unwrap());
            }
        });
    });
    ui.add_space(12.0);

    let Some(place) = app.servers.place else {
        info_banner(ui, &pal, pal.accent, icon::INFO, "Server ping is the average reported by players already on each server, so it reflects that server's region. The matchmaker ranks by ping first, then server FPS and how full the lobby is.");
        return;
    };

    // Game header
    if let Some(g) = app.games.get(&place).cloned() {
        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                if let Some(url) = &g.icon_url {
                    ui.add(egui::Image::new(url).fit_to_exact_size(Vec2::splat(64.0)).corner_radius(12));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(&g.name).size(20.0).strong().color(pal.text));
                    ui.label(RichText::new(format!("by {}", g.creator)).color(pal.text_weak));
                    ui.label(
                        RichText::new(format!(
                            "{} playing · {} visits · {} max per server",
                            compact(g.playing),
                            compact(g.visits),
                            g.max_players
                        ))
                        .size(12.5)
                        .color(pal.text_weak),
                    );
                });
            });
        });
        ui.add_space(12.0);
    }

    // Matchmaker
    card(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                section(ui, &pal, "Matchmaker", "Picks the best server using your preferences.");
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let best = app.servers.list.iter().find(|s| s.score.is_finite()).cloned();
                ui.add_enabled_ui(best.is_some(), |ui| {
                    if primary_button(ui, &pal, &format!("{}  Join best server", icon::LIGHTNING), Vec2::new(180.0, 36.0)).clicked() {
                        if let Some(s) = &best {
                            app.launch(&ctx, LaunchTarget::Place { place_id: place, job_id: Some(s.id.clone()) });
                        }
                    }
                });
                if ghost_button(ui, &pal, &format!("{}  Refresh", icon::ARROWS_CLOCKWISE)).clicked() {
                    load(app, &ctx, place);
                }
            });
        });
        let mm = &mut app.settings.matchmaker;
        let mut changed = false;
        egui::Grid::new("mm").num_columns(4).spacing([18.0, 8.0]).show(ui, |ui| {
            ui.label("Ping weight");
            changed |= ui.add(egui::Slider::new(&mut mm.ping_weight, 0.0..=2.0)).changed();
            ui.label("Server FPS weight");
            changed |= ui.add(egui::Slider::new(&mut mm.fps_weight, 0.0..=2.0)).changed();
            ui.end_row();
            ui.label("Lobby fill weight");
            changed |= ui.add(egui::Slider::new(&mut mm.fill_weight, 0.0..=2.0)).changed();
            ui.label("Min. free slots");
            changed |= ui.add(egui::Slider::new(&mut mm.min_free_slots, 1..=10)).changed();
            ui.end_row();
            ui.label("Pages to scan");
            changed |= ui.add(egui::Slider::new(&mut mm.pages, 1..=10).suffix(" × 100")).changed();
            ui.label("Skip empty servers");
            changed |= toggle(ui, &pal, &mut mm.avoid_empty).changed();
            ui.end_row();
        });
        if changed {
            roblox_api::score_servers(&mut app.servers.list, &app.settings.matchmaker);
            app.mark_dirty();
        }
    });
    ui.add_space(12.0);

    if app.servers.loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Scanning servers…").color(pal.text_weak));
        });
        return;
    }
    if let Some(e) = &app.servers.error {
        info_banner(ui, &pal, pal.bad, icon::X_CIRCLE, e);
        return;
    }

    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} servers", app.servers.list.len())).strong().color(pal.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            segmented(
                ui,
                &pal,
                &mut app.servers.sort,
                &[(ServerSort::Best, "Best"), (ServerSort::Ping, "Ping"), (ServerSort::Players, "Players"), (ServerSort::Fps, "FPS")],
            );
        });
    });
    ui.add_space(6.0);

    let mut rows: Vec<&Server> = app.servers.list.iter().collect();
    match app.servers.sort {
        ServerSort::Best => {}
        ServerSort::Ping => rows.sort_by_key(|s| s.ping.unwrap_or(u32::MAX)),
        ServerSort::Players => rows.sort_by(|a, b| b.playing.cmp(&a.playing)),
        ServerSort::Fps => rows.sort_by(|a, b| b.fps.partial_cmp(&a.fps).unwrap_or(std::cmp::Ordering::Equal)),
    }
    let mut join = None;
    card(ui, &pal, |ui| {
        TableBuilder::new(ui)
            .striped(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(40.0))
            .column(Column::exact(110.0))
            .column(Column::exact(80.0))
            .column(Column::remainder().at_least(160.0))
            .column(Column::exact(70.0))
            .column(Column::exact(80.0))
            .header(26.0, |mut h| {
                for t in ["#", "Ping", "FPS", "Players", "Score", ""] {
                    h.col(|ui| {
                        ui.label(RichText::new(t).size(12.5).color(pal.text_weak));
                    });
                }
            })
            .body(|body| {
                body.rows(36.0, rows.len().min(300), |mut row| {
                    let i = row.index();
                    let s = rows[i];
                    row.col(|ui| {
                        ui.label(RichText::new(format!("{}", i + 1)).color(pal.text_weak));
                    });
                    row.col(|ui| {
                        let c = ping_color(&pal, s.ping);
                        ui.label(RichText::new("●").color(c).size(12.0));
                        ui.label(RichText::new(s.ping.map(|p| format!("{p} ms")).unwrap_or_else(|| "n/a".into())).color(pal.text));
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(format!("{:.0}", s.fps)).color(pal.text));
                    });
                    row.col(|ui| {
                        let frac = s.fill();
                        meter(ui, &pal, frac, pal.accent, 100.0);
                        ui.label(RichText::new(format!("{}/{}", s.playing, s.max_players)).color(pal.text));
                    });
                    row.col(|ui| {
                        let txt = if s.score.is_finite() { format!("{:.2}", s.score) } else { "skip".into() };
                        ui.label(RichText::new(txt).color(pal.text_weak));
                    });
                    row.col(|ui| {
                        if ui.add(egui::Button::new(RichText::new("Join").color(pal.on_accent)).fill(pal.accent).corner_radius(8)).clicked() {
                            join = Some(s.id.clone());
                        }
                    });
                });
            });
    });
    if let Some(job) = join {
        app.launch(&ctx, LaunchTarget::Place { place_id: place, job_id: Some(job) });
    }
}
