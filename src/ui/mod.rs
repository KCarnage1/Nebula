//! Top-level layout: sidebar navigation, status bar, toasts and page dispatch.

mod accounts;
mod activity;
pub mod anim;
mod customize;
mod flags;
mod home;
mod maintenance;
mod performance;
mod profiles;
mod servers;
mod settings;
pub mod widgets;

pub use egui_phosphor::regular as icon;

use crate::app::{App, Page, ToastKind};
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Vec2};
use std::time::Duration;

const ICON_PNG: &[u8] = include_bytes!("../../assets/icon-256.png");

/// Display face for titles (Russo One) and the semibold body face used for emphasis.
pub const DISPLAY_FONT: &str = "display";
pub const STRONG_FONT: &str = "strong";
pub const PREVIEW_FONT: &str = "preview";

/// Builds the font set: Chakra Petch for UI text, Russo One for titles, Phosphor
/// icons as a fallback in every family, and an optional user font for previews.
pub fn install_fonts(ctx: &egui::Context, preview: Option<Vec<u8>>) {
    use egui::{FontData, FontFamily};
    use std::sync::Arc;
    let mut fonts = egui::FontDefinitions::default();
    let add = |fonts: &mut egui::FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "chakra", include_bytes!("../../assets/fonts/ChakraPetch-Regular.ttf"));
    add(&mut fonts, "chakra-semibold", include_bytes!("../../assets/fonts/ChakraPetch-SemiBold.ttf"));
    add(&mut fonts, "russo", include_bytes!("../../assets/fonts/RussoOne-Regular.ttf"));
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // Fallbacks after the primary face: icons first, then egui's defaults (symbols, emoji).
    let defaults: Vec<String> = fonts.families[&FontFamily::Proportional]
        .iter()
        .filter(|f| f.as_str() != "phosphor")
        .cloned()
        .collect();
    let family = |primary: &str| -> Vec<String> {
        let mut v = vec![primary.to_string(), "phosphor".to_string()];
        v.extend(defaults.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, family("chakra"));
    fonts.families.insert(FontFamily::Name(STRONG_FONT.into()), family("chakra-semibold"));
    fonts.families.insert(FontFamily::Name(DISPLAY_FONT.into()), family("russo"));
    let preview_family = match preview {
        Some(bytes) => {
            fonts.font_data.insert("user-preview".into(), Arc::new(FontData::from_owned(bytes)));
            family("user-preview")
        }
        None => family("chakra"),
    };
    fonts.families.insert(FontFamily::Name(PREVIEW_FONT.into()), preview_family);
    ctx.set_fonts(fonts);
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    if app.page != app.shown_page {
        app.shown_page = app.page;
        app.page_since = std::time::Instant::now();
        app.refresh_cache();
    }
    sidebar(app, ctx);
    status_bar(app, ctx);
    let pal = app.pal;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(pal.bg).inner_margin(Margin::symmetric(28, 20)))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().id_salt(app.page.label()).auto_shrink([false, false]).show(ui, |ui| {
                let max_w = 1040.0f32.min(ui.available_width());
                ui.set_max_width(max_w);
                // Page enter: fade in while sliding up a few pixels.
                let t = anim::progress(ui.ctx(), app.page_since, 0.28, app.settings.reduce_motion);
                ui.multiply_opacity(t);
                ui.add_space((1.0 - t) * 16.0);
                match app.page {
                    Page::Home => home::show(app, ui),
                    Page::Servers => servers::show(app, ui),
                    Page::Flags => flags::show(app, ui),
                    Page::Performance => performance::show(app, ui),
                    Page::Customize => customize::show(app, ui),
                    Page::Accounts => accounts::show(app, ui),
                    Page::Profiles => profiles::show(app, ui),
                    Page::Activity => activity::show(app, ui),
                    Page::Maintenance => maintenance::show(app, ui),
                    Page::Settings => settings::show(app, ui),
                }
                ui.add_space(24.0);
            });
        });
    toasts(app, ctx);
}

fn sidebar(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal;
    egui::SidePanel::left("nav")
        .exact_width(228.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(pal.panel)
                .stroke(Stroke::new(1.0f32, pal.stroke))
                .inner_margin(Margin::symmetric(14, 18)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Image::from_bytes("bytes://nebula-icon.png", ICON_PNG)
                        .fit_to_exact_size(Vec2::splat(38.0)),
                );
                ui.vertical(|ui| {
                    ui.add_space(1.0);
                    ui.label(widgets::display("Nebula", 21.0).color(pal.text));
                    ui.label(RichText::new("Launcher").size(12.0).color(pal.text_weak));
                });
            });
            ui.add_space(18.0);

            // The selection pill is painted beneath the items and glides between them.
            let pill_slot = ui.painter().add(egui::Shape::Noop);
            let mut selected_rect = None;
            for page in Page::ALL {
                let selected = app.page == page;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                let hover = ui.ctx().animate_bool_responsive(resp.id, resp.hovered() && !selected);
                if selected {
                    selected_rect = Some(rect);
                } else if hover > 0.0 {
                    ui.painter().rect_filled(rect, 10.0, widgets::lerp_color(Color32::TRANSPARENT, pal.card_hover, hover));
                }
                let color = if selected { pal.text } else { pal.text_weak };
                ui.painter().text(
                    rect.left_center() + Vec2::new(16.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    page.icon(),
                    egui::FontId::proportional(18.0),
                    if selected { pal.accent } else { color },
                );
                ui.painter().text(
                    rect.left_center() + Vec2::new(44.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    page.label(),
                    egui::FontId::new(15.0, egui::FontFamily::Name(STRONG_FONT.into())),
                    color,
                );
                if resp.clicked() {
                    app.page = page;
                }
                ui.add_space(2.0);
            }
            if let Some(target) = selected_rect {
                let secs = if app.settings.reduce_motion { 0.0 } else { 0.22 };
                let y = ui.ctx().animate_value_with_time(egui::Id::new("nav-pill"), target.top(), secs);
                let pill = egui::Rect::from_min_size(egui::pos2(target.left(), y), target.size());
                let bar = egui::Rect::from_min_size(pill.left_top() + Vec2::new(0.0, 9.0), Vec2::new(3.0, 20.0));
                ui.painter().set(
                    pill_slot,
                    egui::Shape::Vec(vec![
                        egui::Shape::rect_filled(pill, 10.0, pal.accent_soft),
                        egui::Shape::rect_filled(bar, 2.0, pal.accent),
                    ]),
                );
            }

            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).size(12.0).color(pal.text_weak));
                ui.add_space(4.0);
                let account = app
                    .settings
                    .active_account
                    .and_then(|id| app.accounts.get(id))
                    .map(|a| a.display_name.clone())
                    .unwrap_or_else(|| "Roblox app login".into());
                chip(ui, &pal, icon::USER_CIRCLE, &account);
                let idx = app.active_profile_index();
                chip(ui, &pal, icon::STACK, &format!("{}  ·  Ctrl+{}", app.settings.active_profile, idx + 1));
            });
        });
}

fn chip(ui: &mut egui::Ui, pal: &crate::theme::Palette, icon: &str, text: &str) {
    egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0f32, pal.stroke))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).color(pal.accent));
                ui.add(egui::Label::new(RichText::new(text).size(12.5).color(pal.text)).truncate());
            });
        });
    ui.add_space(4.0);
}

fn status_bar(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal;
    egui::TopBottomPanel::bottom("status")
        .exact_height(34.0)
        .frame(
            egui::Frame::new()
                .fill(pal.panel)
                .stroke(Stroke::new(1.0f32, pal.stroke))
                .inner_margin(Margin::symmetric(16, 6)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(p) = &app.launching {
                    ui.spinner();
                    ui.label(RichText::new(&p.stage).size(12.5).color(pal.text));
                    ui.add(
                        egui::ProgressBar::new(p.fraction)
                            .animate(!app.settings.reduce_motion)
                            .desired_width(220.0)
                            .desired_height(8.0)
                            .fill(pal.accent)
                            .corner_radius(CornerRadius::same(4)),
                    );
                } else if app.instances.is_empty() {
                    ui.label(RichText::new("●").color(pal.text_weak).size(12.0));
                    ui.label(RichText::new("Ready").size(12.5).color(pal.text_weak));
                } else {
                    ui.label(RichText::new("●").color(pal.good).size(12.0));
                    let n = app.instances.len();
                    ui.label(
                        RichText::new(format!("{n} Roblox client{} running", if n == 1 { "" } else { "s" }))
                            .size(12.5)
                            .color(pal.text),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let flags = app.compiled_flags().len();
                    ui.label(RichText::new(format!("{flags} flags")).size(12.0).color(pal.text_weak));
                    ui.label(RichText::new("·").color(pal.text_weak));
                    let fps = app.profile().performance.fps_cap;
                    let fps_text = if fps == 0 { "FPS default".to_string() } else { format!("{fps} FPS") };
                    ui.label(RichText::new(fps_text).size(12.0).color(pal.text_weak));
                    ui.label(RichText::new("·").color(pal.text_weak));
                    ui.label(RichText::new(&app.settings.roblox_channel).size(12.0).color(pal.text_weak));
                });
            });
        });
}

fn toasts(app: &mut App, ctx: &egui::Context) {
    // Toasts auto-dismiss within 3-5 s.
    const LIFE: Duration = Duration::from_millis(4500);
    app.toasts.retain(|t| t.born.elapsed() < LIFE);
    let pal = app.pal;
    let reduce = app.settings.reduce_motion;
    let mut dismiss = None;
    // The newest toast slides the stack in from the right.
    let slide = app
        .toasts
        .last()
        .map(|t| 1.0 - anim::progress(ctx, t.born, 0.3, reduce))
        .unwrap_or(0.0);
    egui::Area::new(egui::Id::new("toasts"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0 + slide * 60.0, -48.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_max_width(380.0);
            for (i, t) in app.toasts.iter().enumerate().rev().take(4) {
                let (color, glyph) = match t.kind {
                    ToastKind::Info => (pal.accent, icon::INFO),
                    ToastKind::Success => (pal.good, icon::CHECK_CIRCLE),
                    ToastKind::Warning => (pal.warn, icon::WARNING),
                    ToastKind::Error => (pal.bad, icon::X_CIRCLE),
                };
                let age = t.born.elapsed().as_secs_f32();
                let fade_in = anim::progress(ctx, t.born, 0.25, reduce);
                let fade_out = if reduce { 1.0 } else { ((LIFE.as_secs_f32() - age) / 0.5).clamp(0.0, 1.0) };
                if fade_out < 1.0 {
                    ctx.request_repaint();
                }
                let resp = ui.scope(|ui| {
                    ui.multiply_opacity(fade_in * fade_out);
                    egui::Frame::new()
                    .fill(pal.panel)
                    .stroke(Stroke::new(1.0f32, color))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .shadow(ctx.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(glyph).color(color).size(17.0));
                            ui.label(RichText::new(&t.text).color(pal.text).size(13.5));
                        });
                    })
                    .response
                    .interact(Sense::click())
                })
                .inner;
                if resp.clicked() {
                    dismiss = Some(i);
                }
                ui.add_space(6.0);
            }
        });
    if let Some(i) = dismiss {
        app.toasts.remove(i);
    }
}
