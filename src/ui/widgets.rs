//! Small reusable widgets in the launcher's visual language.

use crate::theme::Palette;
use egui::{Align, Color32, CornerRadius, Layout, Margin, Response, RichText, Sense, Stroke, Ui, Vec2};

/// Display face (Russo One) for titles and hero numbers.
pub fn display(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).size(size).family(egui::FontFamily::Name(super::DISPLAY_FONT.into()))
}

/// Semibold body face for labels and section titles.
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(egui::FontFamily::Name(super::STRONG_FONT.into()))
}

pub fn card<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let shown = egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0f32, pal.stroke))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    // Border warms toward the accent while the pointer is over the card.
    let rect = shown.response.rect;
    let hover = ui.ctx().animate_bool(shown.response.id.with("card-hover"), ui.rect_contains_pointer(rect));
    if hover > 0.0 {
        let a = pal.accent;
        let edge = Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), (hover * 90.0) as u8);
        ui.painter().rect_stroke(rect, 16.0, Stroke::new(1.0f32, edge), egui::StrokeKind::Inside);
    }
    shown.inner
}

pub fn page_header(ui: &mut Ui, pal: &Palette, title: &str, subtitle: &str) {
    ui.add_space(4.0);
    ui.label(display(title, 30.0).color(pal.text));
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).size(14.0).color(pal.text_weak));
    ui.add_space(20.0);
}

pub fn section(ui: &mut Ui, pal: &Palette, title: &str, subtitle: &str) {
    ui.label(strong(title).size(18.0).color(pal.text));
    if !subtitle.is_empty() {
        ui.label(RichText::new(subtitle).size(14.0).color(pal.text_weak));
    }
    ui.add_space(8.0);
}

/// iOS-style switch.
pub fn toggle(ui: &mut Ui, pal: &Palette, on: &mut bool) -> Response {
    let size = Vec2::new(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, ""));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let off_bg = if pal.dark { Color32::from_rgb(52, 58, 74) } else { Color32::from_rgb(203, 208, 219) };
        let bg = lerp_color(off_bg, pal.accent, t);
        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, bg);
        if resp.hovered() {
            ui.painter().rect_stroke(rect, radius, Stroke::new(1.0f32, pal.accent), egui::StrokeKind::Outside);
        }
        let cx = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        ui.painter().circle_filled(egui::pos2(cx, rect.center().y), radius - 3.0, Color32::WHITE);
    }
    resp
}

/// `c` with a different alpha.
pub fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// A labelled row with a description on the left and a control on the right.
pub fn setting_row<R>(ui: &mut Ui, pal: &Palette, label: &str, desc: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    setting_row_tagged(ui, pal, label, desc, None, control)
}

/// Like [`setting_row`], with a FastFlag allowlist badge beside the label.
pub fn setting_row_tagged<R>(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    desc: &str,
    allow: Option<crate::fflags::Allow>,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut out = None;
    ui.horizontal(|ui| {
        let control_w = 300.0f32.min(ui.available_width() * 0.45);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width() - control_w - 8.0, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(strong(label).color(pal.text));
                    if let Some(a) = allow {
                        allow_badge(ui, pal, a);
                    }
                });
                if !desc.is_empty() {
                    ui.label(RichText::new(desc).size(12.5).color(pal.text_weak));
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            out = Some(control(ui));
        });
    });
    ui.add_space(6.0);
    out.unwrap()
}

pub fn toggle_row(ui: &mut Ui, pal: &Palette, label: &str, desc: &str, value: &mut bool) -> bool {
    setting_row(ui, pal, label, desc, |ui| toggle(ui, pal, value).changed())
}

pub fn badge(ui: &mut Ui, pal: &Palette, text: &str, color: Color32) -> Response {
    let fill = tint(color, 22);
    // Text stays readable on the tint: pulled toward the page's text ink.
    let ink = lerp_color(color, pal.text, 0.5);
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0f32, tint(color, 70)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).size(12.0).color(ink)))
        .response
}

pub fn allow_badge(ui: &mut Ui, pal: &Palette, allow: crate::fflags::Allow) -> Response {
    use crate::fflags::Allow;
    let (color, glyph, help) = match allow {
        Allow::Yes => (pal.good, super::icon::CHECK, "On Roblox's FastFlag allowlist: the client honors this override."),
        Allow::No => (pal.bad, super::icon::PROHIBIT, "Not on the allowlist: current Roblox clients ignore this override."),
        Allow::Unknown => (pal.warn, super::icon::QUESTION, "Allowlist status unconfirmed; it may have no effect."),
    };
    badge(ui, pal, &format!("{glyph} {}", allow.label()), color).on_hover_text(help)
}

pub fn primary_button(ui: &mut Ui, pal: &Palette, text: &str, size: Vec2) -> Response {
    ui.add(
        egui::Button::new(strong(text).size(16.0).color(pal.on_accent))
            .fill(pal.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(12))
            .min_size(size),
    )
}

pub fn ghost_button(ui: &mut Ui, pal: &Palette, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(pal.text))
            .fill(pal.card_hover)
            .stroke(Stroke::new(1.0f32, pal.stroke))
            .corner_radius(CornerRadius::same(9)),
    )
}

pub fn danger_button(ui: &mut Ui, pal: &Palette, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(pal.bad))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0f32, tint(pal.bad, 120)))
            .corner_radius(CornerRadius::same(9)),
    )
}

/// Segmented control over a small set of options.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, pal: &Palette, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    // Rows place controls right-to-left; reverse so options still read left-to-right.
    let rtl = ui.layout().prefer_right_to_left();
    egui::Frame::new()
        .fill(pal.card_hover)
        .stroke(Stroke::new(1.0f32, pal.stroke))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                let ordered: Vec<&(T, &str)> = if rtl { options.iter().rev().collect() } else { options.iter().collect() };
                for (v, label) in ordered {
                    let selected = *value == *v;
                    let (fill, color) = if selected { (pal.accent, pal.on_accent) } else { (Color32::TRANSPARENT, pal.text_weak) };
                    let btn = egui::Button::new(RichText::new(*label).color(color).size(13.5))
                        .fill(fill)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8));
                    if ui.add(btn).clicked() && !selected {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub fn stat_tile(ui: &mut Ui, pal: &Palette, label: &str, value: &str, hint: &str, width: f32) {
    egui::Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0f32, pal.stroke))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(width);
            ui.vertical(|ui| {
                ui.label(RichText::new(label).size(12.5).color(pal.text_weak));
                ui.add(egui::Label::new(display(value, 28.0).color(pal.text)).truncate());
                if !hint.is_empty() {
                    ui.label(RichText::new(hint).size(12.0).color(pal.text_weak));
                }
            });
        });
}

pub fn info_banner(ui: &mut Ui, pal: &Palette, color: Color32, icon: &str, text: &str) {
    egui::Frame::new()
        .fill(tint(color, 16))
        .stroke(Stroke::new(1.0f32, tint(color, 80)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(icon).color(color).size(15.0));
                ui.label(RichText::new(text).color(pal.text).size(13.5));
            });
        });
}

/// Horizontal meter, e.g. server fill.
pub fn meter(ui: &mut Ui, pal: &Palette, frac: f32, color: Color32, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
    let track = if pal.dark { Color32::from_rgb(40, 45, 58) } else { Color32::from_rgb(226, 229, 236) };
    ui.painter().rect_filled(rect, 4.0, track);
    let mut fill = rect;
    fill.set_width((rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 8.0 } else { 0.0 }));
    ui.painter().rect_filled(fill, 4.0, color);
    resp
}

pub fn color_swatch(ui: &mut Ui, pal: &Palette, rgb: [u8; 3], selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    ui.painter().circle_filled(rect.center(), 13.0, c);
    if selected {
        ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(2.0f32, pal.text));
    } else if resp.hovered() {
        ui.painter().circle_stroke(rect.center(), 15.0, Stroke::new(1.5f32, pal.stroke));
    }
    resp
}

/// 1234 -> "1.2K", 5_600_000 -> "5.6M".
pub fn compact(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1}K", n as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}B", n as f64 / 1e9),
    }
}

pub fn format_duration(d: chrono::Duration) -> String {
    let s = d.num_seconds().max(0);
    let (h, m) = (s / 3600, (s % 3600) / 60);
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{s}s")
    }
}
