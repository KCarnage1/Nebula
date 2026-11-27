//! Launcher look and feel: light/dark palettes, accent presets and accent
//! colors sampled from the desktop wallpaper.

use crate::config::{AccentMode, Settings, ThemeMode};
use egui::{Color32, CornerRadius, Shadow, Stroke, Visuals};

/// Accent presets. Ember is the brand color: one warm signal on neutral surfaces,
/// used for the primary action and live controls only.
pub const ACCENTS: [(&str, [u8; 3]); 6] = [
    ("Ember", [255, 106, 26]),
    ("Signal", [61, 220, 132]),
    ("Cobalt", [59, 130, 246]),
    ("Rose", [244, 63, 94]),
    ("Violet", [139, 92, 246]),
    ("Sand", [214, 180, 120]),
];

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub stroke: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn luminance(c: [u8; 3]) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// Nudges an accent so it reads well against the background.
fn adapt_accent(c: [u8; 3], dark: bool) -> [u8; 3] {
    let mut hsv = rgb_to_hsv(c);
    if dark {
        hsv.2 = hsv.2.max(0.75);
        hsv.1 = hsv.1.clamp(0.45, 0.85);
    } else {
        hsv.2 = hsv.2.min(0.62);
        hsv.1 = hsv.1.max(0.55);
    }
    hsv_to_rgb(hsv)
}

pub fn resolve_dark(mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => crate::platform::system_prefers_dark().unwrap_or(true),
    }
}

pub fn palette(settings: &Settings, wallpaper_accent: Option<[u8; 3]>) -> Palette {
    let dark = resolve_dark(settings.theme);
    let base = match &settings.accent {
        AccentMode::Preset(i) => ACCENTS.get(*i).unwrap_or(&ACCENTS[0]).1,
        AccentMode::Custom(c) => *c,
        AccentMode::Wallpaper => wallpaper_accent
            .or_else(crate::platform::system_accent)
            .unwrap_or(ACCENTS[0].1),
    };
    let a = adapt_accent(base, dark);
    let on_accent = if luminance(a) > 0.45 { Color32::from_rgb(12, 12, 16) } else { Color32::WHITE };
    // Warm neutral surfaces: the accent is the only saturated color on screen.
    if dark {
        Palette {
            dark,
            bg: Color32::from_rgb(19, 18, 17),
            panel: Color32::from_rgb(24, 23, 22),
            card: Color32::from_rgb(30, 29, 27),
            card_hover: Color32::from_rgb(38, 37, 34),
            stroke: Color32::from_rgb(48, 46, 42),
            text: Color32::from_rgb(237, 234, 228),
            text_weak: Color32::from_rgb(166, 161, 152),
            accent: rgb(a),
            accent_soft: Color32::from_rgba_unmultiplied(a[0], a[1], a[2], 36),
            on_accent,
            good: Color32::from_rgb(74, 222, 128),
            warn: Color32::from_rgb(250, 204, 21),
            bad: Color32::from_rgb(248, 113, 113),
        }
    } else {
        Palette {
            dark,
            bg: Color32::from_rgb(246, 245, 242),
            panel: Color32::from_rgb(240, 238, 234),
            card: Color32::WHITE,
            card_hover: Color32::from_rgb(242, 240, 236),
            stroke: Color32::from_rgb(227, 224, 218),
            text: Color32::from_rgb(26, 25, 23),
            text_weak: Color32::from_rgb(94, 90, 83),
            accent: rgb(a),
            accent_soft: Color32::from_rgba_unmultiplied(a[0], a[1], a[2], 28),
            on_accent,
            good: Color32::from_rgb(21, 128, 61),
            warn: Color32::from_rgb(161, 98, 7),
            bad: Color32::from_rgb(220, 38, 38),
        }
    }
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.extreme_bg_color = if p.dark { Color32::from_rgb(14, 16, 22) } else { Color32::from_rgb(236, 238, 243) };
    v.faint_bg_color = p.card;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0f32, p.on_accent);
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0f32, p.stroke);
    v.window_shadow = Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(if p.dark { 110 } else { 40 }) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if p.dark { 90 } else { 30 }) };
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;

    let r = CornerRadius::same(10);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0f32, p.stroke);
    w.noninteractive.fg_stroke = Stroke::new(1.0f32, p.text);
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = p.card_hover;
    w.inactive.weak_bg_fill = p.card_hover;
    w.inactive.bg_stroke = Stroke::new(1.0f32, p.stroke);
    w.inactive.fg_stroke = Stroke::new(1.0f32, p.text);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = p.card_hover;
    w.hovered.weak_bg_fill = p.card_hover;
    w.hovered.bg_stroke = Stroke::new(1.0f32, p.text_weak);
    w.hovered.fg_stroke = Stroke::new(1.5f32, p.text);
    w.hovered.corner_radius = r;

    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.accent;
    w.active.bg_stroke = Stroke::new(1.0f32, p.accent);
    w.active.fg_stroke = Stroke::new(1.5f32, p.on_accent);
    w.active.corner_radius = r;

    w.open = w.hovered;

    // Keyboard focus stays visible: a 2px accent ring.
    v.selection.stroke = Stroke::new(2.0f32, p.accent);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        // 4/8 spacing scale.
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.slider_width = 220.0;
        s.spacing.combo_width = 180.0;
        use egui::{FontFamily, FontId, TextStyle};
        let body = FontFamily::Proportional;
        let display = FontFamily::Name(crate::ui::DISPLAY_FONT.into());
        s.text_styles.insert(TextStyle::Heading, FontId::new(24.0, display));
        s.text_styles.insert(TextStyle::Body, FontId::new(15.0, body.clone()));
        s.text_styles.insert(TextStyle::Button, FontId::new(15.0, FontFamily::Name(crate::ui::STRONG_FONT.into())));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, body));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace));
    });
}

// ---------------------------------------------------------------------------
// Wallpaper palette extraction
// ---------------------------------------------------------------------------

pub fn rgb_to_hsv(c: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn hsv_to_rgb((h, s, v): (f32, f32, f32)) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r, g, b].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Extracts up to five vibrant colors from an image, most prominent first.
///
/// Pixels are binned by hue and weighted by saturation x brightness, so a
/// small bright area beats a large gray one. The bins' mean colors are the palette.
pub fn extract_palette(img: &image::RgbImage) -> Vec<[u8; 3]> {
    const BINS: usize = 24;
    let mut weight = [0f32; BINS];
    let mut sum = [[0f32; 3]; BINS];
    for p in img.pixels() {
        let (h, s, v) = rgb_to_hsv(p.0);
        if s < 0.22 || v < 0.18 {
            continue;
        }
        let w = s * v;
        let bin = ((h / 360.0) * BINS as f32) as usize % BINS;
        weight[bin] += w;
        for i in 0..3 {
            sum[bin][i] += p.0[i] as f32 * w;
        }
    }
    let mut order: Vec<usize> = (0..BINS).filter(|&i| weight[i] > 0.0).collect();
    order.sort_by(|a, b| weight[*b].partial_cmp(&weight[*a]).unwrap());
    let mut out: Vec<[u8; 3]> = Vec::new();
    for i in order {
        // Skip bins adjacent to one already chosen to keep the palette varied.
        let c = sum[i].map(|v| (v / weight[i]).round() as u8);
        let (h, _, _) = rgb_to_hsv(c);
        if out.iter().any(|o| {
            let d = (rgb_to_hsv(*o).0 - h).abs();
            d.min(360.0 - d) < 25.0
        }) {
            continue;
        }
        out.push(c);
        if out.len() == 5 {
            break;
        }
    }
    out
}

pub fn wallpaper_palette() -> Option<Vec<[u8; 3]>> {
    let path = crate::platform::wallpaper()?;
    let img = image::open(&path).ok()?.thumbnail(96, 96).to_rgb8();
    let pal = extract_palette(&img);
    (!pal.is_empty()).then_some(pal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_roundtrip() {
        for c in [[255, 0, 0], [12, 200, 90], [139, 92, 246], [10, 10, 10]] {
            let back = hsv_to_rgb(rgb_to_hsv(c));
            for i in 0..3 {
                assert!((back[i] as i32 - c[i] as i32).abs() <= 1, "{c:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn palette_prefers_vibrant_area() {
        let mut img = image::RgbImage::from_pixel(40, 40, image::Rgb([90, 90, 90]));
        for x in 0..10 {
            for y in 0..10 {
                img.put_pixel(x, y, image::Rgb([240, 30, 60]));
            }
        }
        let pal = extract_palette(&img);
        assert_eq!(pal.len(), 1);
        assert!(pal[0][0] > 200);
    }
}
