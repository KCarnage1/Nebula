use super::widgets::*;
use crate::app::{App, ToastKind};
use crate::{paths, platform};
use egui::{RichText, Ui};

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    page_header(ui, &pal, "Settings", "How Nebula launches Roblox and integrates with Windows.");

    card(ui, &pal, |ui| {
        section(ui, &pal, "Launching", "");
        if toggle_row(
            ui,
            &pal,
            "Multi-instance",
            "Run several Roblox clients at once, for example one per saved account. Roblox may change how this works in future updates.",
            &mut app.settings.multi_instance,
        ) {
            app.mark_dirty();
            if let Err(e) = platform::set_multi_instance(app.settings.multi_instance) {
                app.toast(ToastKind::Error, format!("Multi-instance unavailable: {e}"));
            }
        }
        if toggle_row(ui, &pal, "Minimize after launch", "Keeps Nebula out of the way while you play.", &mut app.settings.minimize_on_launch) {
            app.mark_dirty();
        }
        if toggle_row(
            ui,
            &pal,
            "Open Roblox links with Nebula",
            "Play buttons on roblox.com launch through Nebula so your profile, mods and tracking apply. Turning this off restores the previous handler.",
            &mut app.settings.register_protocol,
        ) {
            match platform::register_protocol(app.settings.register_protocol) {
                Ok(()) => {
                    app.mark_dirty();
                    app.toast(ToastKind::Success, if app.settings.register_protocol { "Nebula now handles Roblox links" } else { "Roblox links restored" });
                }
                Err(e) => {
                    app.settings.register_protocol = !app.settings.register_protocol;
                    app.toast(ToastKind::Error, format!("{e}"));
                }
            }
        }
    });
    ui.add_space(12.0);

    card(ui, &pal, |ui| {
        section(ui, &pal, "Keyboard shortcuts", "");
        egui::Grid::new("keys").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
            for (k, d) in [("Ctrl + Enter", "Launch Roblox with the active profile"), ("Ctrl + 1 … 9", "Switch to profile 1–9")] {
                badge(ui, &pal, k, pal.text_weak);
                ui.label(RichText::new(d).color(pal.text));
                ui.end_row();
            }
        });
    });
    ui.add_space(12.0);

    card(ui, &pal, |ui| {
        section(ui, &pal, "Folders", "");
        let p = paths::get();
        for (label, path) in [
            ("Nebula data", &p.root),
            ("Roblox versions", &p.versions),
            ("Mods", &p.mods),
            ("Backups", &p.backups),
            ("Roblox logs", &p.roblox_logs()),
        ] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).strong().color(pal.text));
                ui.label(RichText::new(path.display().to_string()).monospace().size(12.0).color(pal.text_weak));
                if ui.small_button("Open").clicked() {
                    let _ = open::that(path);
                }
            });
        }
    });
    ui.add_space(12.0);

    card(ui, &pal, |ui| {
        section(ui, &pal, "About", "");
        ui.label(RichText::new(format!("Nebula Launcher v{}", env!("CARGO_PKG_VERSION"))).color(pal.text));
        ui.label(
            RichText::new("An independent launcher. Not affiliated with or endorsed by Roblox Corporation. Roblox is a trademark of Roblox Corporation.")
                .size(12.5)
                .color(pal.text_weak),
        );
    });
}
