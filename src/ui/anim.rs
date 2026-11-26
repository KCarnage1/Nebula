//! Time-based animation helpers. Every animation is skipped when the user
//! turns on Reduce motion.

use egui::{Color32, Pos2, Rect, Shape};
use std::time::Instant;

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Eased progress (0..=1) of an animation that began at `since`.
/// Requests another frame while it is still running.
pub fn progress(ctx: &egui::Context, since: Instant, seconds: f32, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 1.0;
    }
    let t = since.elapsed().as_secs_f32() / seconds;
    if t < 1.0 {
        ctx.request_repaint();
    }
    ease_out_cubic(t)
}

/// A smooth radial glow: a triangle fan whose color fades to transparent at the
/// rim. Vertices are clamped to `bounds`; the rim is invisible, so clamping hides
/// the overflow without visible edges.
pub fn soft_glow(center: Pos2, radius: f32, color: Color32, alpha: f32, bounds: Rect) -> Shape {
    const SEGMENTS: u32 = 48;
    let mut mesh = egui::Mesh::default();
    let inner = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 255.0) as u8);
    let mid = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 0.35 * 255.0) as u8);
    let clamp = |p: Pos2| Pos2::new(p.x.clamp(bounds.left(), bounds.right()), p.y.clamp(bounds.top(), bounds.bottom()));
    mesh.colored_vertex(clamp(center), inner);
    // Two rings (mid, rim) give an eased falloff instead of a linear cone.
    for i in 0..SEGMENTS {
        let a = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let dir = egui::vec2(a.cos(), a.sin());
        mesh.colored_vertex(clamp(center + dir * radius * 0.45), mid);
        mesh.colored_vertex(clamp(center + dir * radius), Color32::TRANSPARENT);
    }
    for i in 0..SEGMENTS {
        let (m0, r0) = (1 + 2 * i, 2 + 2 * i);
        let (m1, r1) = (1 + 2 * ((i + 1) % SEGMENTS), 2 + 2 * ((i + 1) % SEGMENTS));
        mesh.add_triangle(0, m0, m1);
        mesh.add_triangle(m0, r0, r1);
        mesh.add_triangle(m0, r1, m1);
    }
    Shape::mesh(mesh)
}

/// Slowly drifting nebula glows inside `rect`.
pub fn nebula(rect: Rect, time: f64, accent: Color32, dark: bool) -> Vec<Shape> {
    let t = time as f32;
    let alpha = if dark { 0.26 } else { 0.16 };
    let rose = Color32::from_rgb(244, 63, 94);
    let blobs = [
        (0.84, 0.45, 0.62, 0.11, 0.0, accent),
        (0.62, 0.55, 0.42, 0.07, 2.1, rose),
        (0.97, 0.60, 0.40, 0.09, 4.2, accent),
    ];
    blobs
        .iter()
        .map(|&(fx, fy, r, speed, phase, color)| {
            let c = Pos2::new(
                rect.left() + rect.width() * (fx + 0.06 * (t * speed + phase).sin()),
                rect.top() + rect.height() * (fy + 0.08 * (t * speed * 1.3 + phase).cos()),
            );
            soft_glow(c, rect.height() * r, color, alpha, rect.shrink(1.0))
        })
        .collect()
}
