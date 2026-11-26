use super::widgets::*;
use crate::app::App;
use crate::theme::Palette;
use egui::{Color32, CornerRadius, RichText, Sense, Stroke, Ui, Vec2};

fn nice_max(v: f64) -> f64 {
    if v <= 0.0 {
        return 60.0;
    }
    let steps = [15.0, 30.0, 60.0, 90.0, 120.0, 180.0, 240.0, 360.0, 480.0, 720.0, 960.0, 1440.0];
    steps.iter().copied().find(|s| *s >= v).unwrap_or(v.ceil())
}

fn minutes_label(m: f64) -> String {
    if m >= 60.0 {
        let h = (m / 60.0).floor();
        let r = (m - h * 60.0).round();
        if r == 0.0 { format!("{h:.0}h") } else { format!("{h:.0}h {r:.0}m") }
    } else {
        format!("{m:.0}m")
    }
}

/// Vertical bar chart of minutes played per day, with hover tooltips.
fn daily_chart(ui: &mut Ui, pal: &Palette, data: &[(chrono::NaiveDate, f64)]) {
    let height = 210.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let axis_w = 44.0;
    let label_h = 22.0;
    let plot = egui::Rect::from_min_max(rect.min + Vec2::new(axis_w, 8.0), rect.max - Vec2::new(0.0, label_h));
    let max = nice_max(data.iter().map(|d| d.1).fold(0.0, f64::max));

    // Recessive grid: three lines plus the baseline.
    let grid = if pal.dark { Color32::from_rgb(34, 38, 50) } else { Color32::from_rgb(232, 234, 240) };
    for i in 0..=3 {
        let frac = i as f32 / 3.0;
        let y = plot.bottom() - plot.height() * frac;
        painter.line_segment([egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)], Stroke::new(1.0f32, grid));
        painter.text(
            egui::pos2(plot.left() - 8.0, y),
            egui::Align2::RIGHT_CENTER,
            minutes_label(max * frac as f64),
            egui::FontId::proportional(11.0),
            pal.text_weak,
        );
    }

    let n = data.len().max(1) as f32;
    let slot = plot.width() / n;
    let bar_w = (slot - 2.0).clamp(4.0, 28.0);
    let hover = resp.hover_pos();
    let mut tip = None;
    for (i, (day, mins)) in data.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let h = (plot.height() * (*mins / max) as f32).max(if *mins > 0.0 { 3.0 } else { 0.0 });
        let bar = egui::Rect::from_min_max(egui::pos2(cx - bar_w / 2.0, plot.bottom() - h), egui::pos2(cx + bar_w / 2.0, plot.bottom()));
        let column = egui::Rect::from_min_max(egui::pos2(cx - slot / 2.0, plot.top()), egui::pos2(cx + slot / 2.0, plot.bottom()));
        let hovered = hover.is_some_and(|p| column.contains(p));
        if hovered {
            painter.rect_filled(column, 6.0, pal.accent_soft);
            tip = Some((*day, *mins));
        }
        if h > 0.0 {
            let r = 4u8.min((bar_w / 2.0) as u8);
            painter.rect_filled(bar, CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, pal.accent);
        }
        // Label every day for short ranges, otherwise every other day.
        if data.len() <= 14 || i % 2 == 0 {
            painter.text(
                egui::pos2(cx, plot.bottom() + 6.0),
                egui::Align2::CENTER_TOP,
                day.format("%a").to_string().chars().next().unwrap_or(' ').to_string() + &day.format(" %d").to_string(),
                egui::FontId::proportional(10.5),
                pal.text_weak,
            );
        }
    }
    if let Some((day, mins)) = tip {
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(RichText::new(day.format("%A, %b %d").to_string()).strong());
            ui.label(if mins > 0.0 { format!("{} played", minutes_label(mins)) } else { "No play time".into() });
        });
    }
}

/// Horizontal bars for the most-played experiences, direct-labeled.
fn top_games(ui: &mut Ui, pal: &Palette, games: &[(String, f64)]) {
    let max = games.iter().map(|g| g.1).fold(0.0, f64::max).max(0.01);
    for (name, hours) in games {
        ui.horizontal(|ui| {
            let name = if name.is_empty() { "Unknown experience" } else { name };
            ui.add_sized(Vec2::new(190.0, 20.0), egui::Label::new(RichText::new(name).color(pal.text)).truncate());
            let w = (ui.available_width() - 80.0).max(40.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 14.0), Sense::hover());
            let mut bar = rect;
            bar.set_width((rect.width() * (*hours / max) as f32).max(4.0));
            ui.painter().rect_filled(bar, CornerRadius { nw: 0, sw: 0, ne: 4, se: 4 }, pal.accent);
            resp.on_hover_text(format!("{name}: {:.1} hours", hours));
            ui.label(RichText::new(minutes_label(hours * 60.0)).size(12.5).color(pal.text_weak));
        });
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    page_header(ui, &pal, "Activity", "Your play sessions, tracked from the Roblox client log.");

    let week = app.sessions.minutes_per_day(7).iter().map(|d| d.1).sum::<f64>();
    let total_sessions = app.sessions.sessions.len();
    let top = app.sessions.top_games(6);
    let streak = {
        let days = app.sessions.minutes_per_day(365);
        let mut it = days.iter().rev().peekable();
        // Today counts once you play; until then the streak runs through yesterday.
        if it.peek().is_some_and(|d| d.1 == 0.0) {
            it.next();
        }
        it.take_while(|d| d.1 > 0.0).count()
    };

    let gap = 12.0;
    let w = ((ui.available_width() - gap * 3.0) / 4.0 - 34.0).max(110.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        stat_tile(ui, &pal, "This week", &minutes_label(week), "time in game", w);
        stat_tile(ui, &pal, "Sessions", &total_sessions.to_string(), "all time", w);
        stat_tile(ui, &pal, "Daily streak", &format!("{streak} day{}", if streak == 1 { "" } else { "s" }), "consecutive days played", w);
        let fav = top.first().map(|t| t.0.clone()).unwrap_or_else(|| "n/a".into());
        stat_tile(ui, &pal, "Most played", &truncate(&fav, 14), "by total time", w);
    });
    ui.add_space(12.0);

    card(ui, &pal, |ui| {
        section(ui, &pal, "Play time, last 14 days", "");
        daily_chart(ui, &pal, &app.sessions.minutes_per_day(14));
    });
    ui.add_space(12.0);

    if !top.is_empty() {
        card(ui, &pal, |ui| {
            section(ui, &pal, "Most played", "Total time per experience.");
            top_games(ui, &pal, &top);
        });
        ui.add_space(12.0);
    }

    // Discord
    card(ui, &pal, |ui| {
        section(ui, &pal, "Discord Rich Presence", "Shows the experience you're playing on your Discord profile.");
        let mut changed = false;
        changed |= toggle_row(ui, &pal, "Enable Rich Presence", "", &mut app.settings.discord_rpc);
        setting_row(ui, &pal, "Discord application ID", "Create an application at discord.com/developers and paste its ID. Its name is what Discord shows as the activity.", |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut app.settings.discord_client_id).desired_width(200.0).hint_text("123456789012345678"));
            if r.lost_focus() {
                app.reconfigure_presence();
            }
            changed |= r.changed();
        });
        changed |= toggle_row(ui, &pal, "Show server location", "Adds the region of the server you're on.", &mut app.settings.rpc_show_server_location);
        changed |= toggle_row(ui, &pal, "Show 'Join server' button", "Lets friends join your exact server.", &mut app.settings.rpc_show_join_button);
        changed |= toggle_row(ui, &pal, "Look up server location", "Resolves the game server's IP to a city via ipinfo.io.", &mut app.settings.lookup_server_location);
        if changed {
            app.mark_dirty();
            app.reconfigure_presence();
        }
    });
    ui.add_space(12.0);

    // History (also the table view of the chart data)
    card(ui, &pal, |ui| {
        section(ui, &pal, "Session history", "");
        if app.sessions.sessions.is_empty() {
            ui.label(RichText::new("Sessions appear here after you join a game through Nebula.").color(pal.text_weak));
            return;
        }
        egui::Grid::new("history").num_columns(5).striped(true).spacing([16.0, 6.0]).show(ui, |ui| {
            for h in ["Started", "Experience", "Duration", "Server", "Profile"] {
                ui.label(RichText::new(h).size(12.5).color(pal.text_weak));
            }
            ui.end_row();
            for s in app.sessions.sessions.iter().rev().take(60) {
                ui.label(RichText::new(s.started.format("%b %d %H:%M").to_string()).color(pal.text_weak));
                let link = ui.link(RichText::new(if s.name.is_empty() { format!("Place {}", s.place_id) } else { s.name.clone() }).color(pal.text));
                if link.on_hover_text("Open on roblox.com").clicked() {
                    let _ = open::that(format!("https://www.roblox.com/games/{}", s.place_id));
                }
                let dur = format_duration(s.duration());
                ui.label(if s.ended.is_none() { format!("{dur} (live)") } else { dur });
                ui.label(RichText::new(s.location.clone().or_else(|| s.server_ip.clone()).unwrap_or_else(|| "n/a".into())).color(pal.text_weak));
                ui.label(RichText::new(&s.profile).color(pal.text_weak));
                ui.end_row();
            }
        });
    });
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    } else {
        s.to_string()
    }
}
