//! Time-based animation helpers. Every animation is skipped when the user
//! turns on Reduce motion.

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
