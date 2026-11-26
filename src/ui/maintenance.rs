use super::icon;
use super::widgets::*;
use crate::app::{App, Msg, ToastKind};
use crate::config::UpdateChannel;
use crate::{bootstrapper, launcher, logger, maintenance, mods, paths, updater};
use egui::{Align, Layout, RichText, Ui, Vec2};

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let ctx = ui.ctx().clone();
    page_header(ui, &pal, "Maintenance", "Clean caches, repair the client, roll back settings and manage updates.");

    // ---------------- Cache cleaner
    card(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| section(ui, &pal, "Cache cleaner", "Frees disk space. Files in use by a running client are skipped."));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, &pal, "Scan").clicked() {
                    app.bg(&ctx, || Msg::CacheScan(maintenance::cache_targets()));
                }
            });
        });
        match app.maint.targets.clone() {
            // Small (four entries); cloning keeps the borrow of `app` free for the closures below.
            None => {
                ui.label(RichText::new("Scan to see how much space can be freed.").color(pal.text_weak));
            }
            Some(targets) => {
                let mut total = 0;
                for t in &targets {
                    let mut on = app.maint.selected.contains(t.label);
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, "").changed() {
                            if on {
                                app.maint.selected.insert(t.label.to_string());
                            } else {
                                app.maint.selected.remove(t.label);
                            }
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(t.label).strong().color(pal.text));
                            ui.label(RichText::new(t.description).size(12.0).color(pal.text_weak));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(paths::human_bytes(t.size)).color(pal.text));
                        });
                    });
                    if on {
                        total += t.size;
                    }
                }
                ui.add_space(6.0);
                ui.add_enabled_ui(total > 0, |ui| {
                    if primary_button(ui, &pal, &format!("Clean {}", paths::human_bytes(total)), Vec2::new(160.0, 34.0)).clicked() {
                        let chosen: Vec<_> = targets.iter().filter(|t| app.maint.selected.contains(t.label)).map(|t| t.path.clone()).collect();
                        app.bg(&ctx, move || {
                            let (mut freed, mut skipped) = (0, 0);
                            for p in chosen {
                                let (f, s) = maintenance::clean(&p);
                                freed += f;
                                skipped += s;
                            }
                            let mut msg = format!("Freed {}", paths::human_bytes(freed));
                            if skipped > 0 {
                                msg.push_str(&format!(" ({skipped} item(s) in use were skipped)"));
                            }
                            Msg::Toast(ToastKind::Success, msg)
                        });
                        app.maint.targets = None;
                    }
                });
            }
        }
    });
    ui.add_space(12.0);

    // ---------------- Repair
    card(ui, &pal, |ui| {
        section(ui, &pal, "Repair", "");
        if let Some(p) = &app.maint.repairing {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(&p.stage);
            });
            ui.add(egui::ProgressBar::new(p.fraction).fill(pal.accent));
        }
        let busy = app.maint.repairing.is_some() || app.launching.is_some();
        setting_row(ui, &pal, "Reinstall Roblox", "Downloads a fresh, checksum-verified copy of the current version.", |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                if ghost_button(ui, &pal, "Repair install").clicked() {
                    app.maint.repairing = Some(bootstrapper::Progress { stage: "Starting repair".into(), fraction: 0.0 });
                    let channel = app.settings.roblox_channel.clone();
                    let tx = app.tx.clone();
                    let ctx2 = ctx.clone();
                    app.bg(&ctx, move || {
                        let progress = move |p| {
                            let _ = tx.send(Msg::RepairProgress(p));
                            ctx2.request_repaint();
                        };
                        Msg::RepairDone(launcher::repair(&channel, &progress).map_err(|e| format!("{e:#}")))
                    });
                }
            });
        });
        setting_row(ui, &pal, "Restore original files", "Removes all mods, crosshairs, cursors and fonts from installed versions.", |ui| {
            if ghost_button(ui, &pal, "Restore").clicked() {
                let mut n = 0;
                for v in bootstrapper::installed_versions() {
                    if mods::restore_originals(&bootstrapper::version_dir(&v)).is_ok() {
                        n += 1;
                    }
                }
                app.toast(ToastKind::Success, format!("Restored original files in {n} version(s)"));
            }
        });
        setting_row(ui, &pal, "Reset active profile", "Returns every setting in this profile to Roblox defaults.", |ui| {
            if danger_button(ui, &pal, "Reset").clicked() {
                let _ = maintenance::take_snapshot(&app.profiles, "before reset");
                let p = app.profile_mut();
                p.performance = Default::default();
                p.customization = Default::default();
                p.custom_flags.clear();
                app.toast(ToastKind::Info, "Profile reset. A snapshot was saved first.");
            }
        });
    });
    ui.add_space(12.0);

    // ---------------- Crash-safe rollback
    card(ui, &pal, |ui| {
        section(ui, &pal, "Crash-safe boot", "If Roblox exits right after starting, Nebula restores the last configuration that launched successfully.");
        if toggle_row(ui, &pal, "Automatic rollback", "", &mut app.settings.crash_rollback) {
            app.mark_dirty();
        }
        setting_row(ui, &pal, "Startup window", "A client that survives this long counts as a good launch.", |ui| {
            if ui.add(egui::Slider::new(&mut app.settings.crash_window_secs, 5..=120).suffix(" s")).changed() {
                app.mark_dirty();
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Snapshots").strong().color(pal.text));
            if ui.small_button("Take snapshot now").clicked() {
                match maintenance::take_snapshot(&app.profiles, "manual") {
                    Ok(_) => {
                        app.refresh_cache();
                        app.toast(ToastKind::Success, "Snapshot saved");
                    }
                    Err(e) => app.toast(ToastKind::Error, format!("{e}")),
                }
            }
        });
        let good = app.cache.last_good.clone();
        if let Some(g) = &good {
            ui.label(RichText::new(format!("Last known good: {}", g.created.map(|c| c.format("%b %d %H:%M").to_string()).unwrap_or_default())).size(12.5).color(pal.good));
        }
        for snap in app.cache.snapshots.clone() {
            ui.horizontal(|ui| {
                let when = snap.created.map(|c| c.format("%b %d %H:%M:%S").to_string()).unwrap_or_default();
                ui.label(RichText::new(format!("{when} · {} · {} profiles", snap.reason, snap.profiles.len())).size(12.5).color(pal.text_weak));
                if ui.small_button("Restore").clicked() && !snap.profiles.is_empty() {
                    let _ = maintenance::take_snapshot(&app.profiles, "before restore");
                    app.profiles.profiles = snap.profiles.clone();
                    app.mark_dirty();
                    app.refresh_cache();
                    app.toast(ToastKind::Success, format!("Restored snapshot from {when}"));
                }
            });
        }
    });
    ui.add_space(12.0);

    // ---------------- Updates
    card(ui, &pal, |ui| {
        section(ui, &pal, "Updates", "");
        setting_row(ui, &pal, "Launcher channel", "Stable is tested; Preview gets features early; Nightly is built every day.", |ui| {
            let mut ch = app.settings.launcher_channel;
            let opts: Vec<(UpdateChannel, &str)> = UpdateChannel::ALL.iter().map(|c| (*c, c.label())).collect();
            if segmented(ui, &pal, &mut ch, &opts) {
                app.settings.launcher_channel = ch;
                app.mark_dirty();
                app.maint.update = None;
            }
        });
        setting_row(ui, &pal, "Update source", "GitHub repository (owner/name) that publishes launcher releases.", |ui| {
            if ui.add(egui::TextEdit::singleline(&mut app.settings.update_repo).hint_text("owner/nebula-launcher").desired_width(220.0)).changed() {
                app.mark_dirty();
            }
        });
        if toggle_row(ui, &pal, "Check for launcher updates on start", "", &mut app.settings.check_launcher_updates) {
            app.mark_dirty();
        }
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!app.maint.checking_update, |ui| {
                if ghost_button(ui, &pal, if app.maint.checking_update { "Checking…" } else { "Check now" }).clicked() {
                    app.check_updates(&ctx);
                }
            });
            ui.label(RichText::new(format!("Current: v{}", updater::current_version())).size(12.5).color(pal.text_weak));
        });
        if let Some(e) = &app.maint.update_error {
            ui.label(RichText::new(e).size(12.5).color(pal.warn));
        }
        if let Some(r) = app.maint.update.clone() {
            info_banner(ui, &pal, pal.accent, icon::ARROW_CIRCLE_UP, &format!("{} is available on the {} channel.", r.name.clone().unwrap_or(r.tag_name.clone()), app.settings.launcher_channel.label()));
            if let Some(body) = &r.body {
                ui.collapsing("Release notes", |ui| {
                    ui.label(RichText::new(body).size(12.5).color(pal.text_weak));
                });
            }
            ui.add_enabled_ui(!app.maint.installing_update, |ui| {
                if ui.link("View release on GitHub").clicked() {
                    let _ = open::that(&r.html_url);
                }
                if primary_button(ui, &pal, "Install update", Vec2::new(150.0, 32.0)).clicked() {
                    app.maint.installing_update = true;
                    app.bg(&ctx, move || Msg::UpdateInstalled(updater::install(&r).map_err(|e| format!("{e:#}"))));
                }
            });
        }
        ui.separator();
        setting_row(ui, &pal, "Roblox channel", "LIVE is the public release. Other channels only work if your account is enrolled.", |ui| {
            if ui.add(egui::TextEdit::singleline(&mut app.settings.roblox_channel).desired_width(140.0)).changed() {
                app.mark_dirty();
            }
        });
        if toggle_row(ui, &pal, "Update Roblox automatically", "When off, the newest installed version is used.", &mut app.settings.auto_update_roblox) {
            app.mark_dirty();
        }
        setting_row(ui, &pal, "Keep previous versions", "Older installs kept for quick rollback.", |ui| {
            if ui.add(egui::Slider::new(&mut app.settings.keep_old_versions, 0..=3)).changed() {
                app.mark_dirty();
            }
        });
        let versions = bootstrapper::installed_versions();
        if !versions.is_empty() {
            ui.label(RichText::new("Installed versions").strong().color(pal.text));
            for (i, v) in versions.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(v).monospace().size(12.5).color(pal.text_weak));
                    if i == 0 {
                        badge(ui, &pal, "Newest", pal.good);
                    }
                });
            }
        }
    });
    ui.add_space(12.0);

    // ---------------- Logs
    card(ui, &pal, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| section(ui, &pal, "Launcher log", ""));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, &pal, "Open logs folder").clicked() {
                    let _ = open::that(&paths::get().logs);
                }
            });
        });
        egui::ScrollArea::vertical().max_height(220.0).stick_to_bottom(true).show(ui, |ui| {
            logger::with_recent(|lines| {
                for l in lines {
                    let color = match l.level {
                        log::Level::Error => pal.bad,
                        log::Level::Warn => pal.warn,
                        _ => pal.text_weak,
                    };
                    ui.label(RichText::new(format!("{}  {}", l.time.format("%H:%M:%S"), l.text)).monospace().size(12.0).color(color));
                }
            });
        });
    });
}
