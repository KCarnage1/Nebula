use super::icon;
use super::widgets::*;
use crate::accounts::{self, AccountStore};
use crate::app::{App, Msg, ToastKind};
use crate::secure;
use egui::{Align, Layout, RichText, Ui, Vec2};

pub fn show(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let ctx = ui.ctx().clone();
    page_header(ui, &pal, "Accounts", "Switch between saved Roblox accounts without signing in each time.");

    // Add account
    card(ui, &pal, |ui| {
        section(ui, &pal, "Add an account", "Paste the account's .ROBLOSECURITY cookie from a browser where you're signed in.");
        if secure::IS_ENCRYPTED {
            info_banner(ui, &pal, pal.good, icon::LOCK_SIMPLE, "Sessions are encrypted with Windows DPAPI, so only your Windows user on this PC can read them. They never leave your computer except to talk to roblox.com.");
        } else {
            info_banner(ui, &pal, pal.warn, icon::WARNING, "Encrypted storage is only available on Windows. On this platform sessions are stored unencrypted.");
        }
        ui.add_space(4.0);
        info_banner(ui, &pal, pal.bad, icon::SHIELD_WARNING, "A session cookie gives full access to the account. Never paste it anywhere else, and never share it. If anyone asks for it, it's a scam.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.cookie_input)
                    .password(true)
                    .hint_text("_|WARNING:-DO-NOT-SHARE-THIS…")
                    .desired_width(ui.available_width() - 150.0),
            );
            let busy = app.verifying_account;
            ui.add_enabled_ui(!busy && !app.cookie_input.trim().is_empty(), |ui| {
                if primary_button(ui, &pal, if busy { "Verifying…" } else { "Verify & save" }, Vec2::new(140.0, 32.0)).clicked() {
                    app.verifying_account = true;
                    let raw = app.cookie_input.clone();
                    app.bg(&ctx, move || Msg::AccountVerified(accounts::verify_cookie(&raw).map_err(|e| format!("{e:#}"))));
                }
            });
        });
        ui.collapsing("How do I find it?", |ui| {
            ui.label(RichText::new("1. Sign in at roblox.com in your browser.\n2. Open developer tools (F12) → Application/Storage → Cookies → https://www.roblox.com.\n3. Copy the value of .ROBLOSECURITY.\nSigning out on the website invalidates the saved session.").color(pal.text_weak));
        });
    });
    ui.add_space(12.0);

    // Saved accounts
    section(ui, &pal, "Saved accounts", "The active account is used when you join a game from Nebula (quick join, server browser, favorites).");
    if app.accounts.accounts.is_empty() {
        ui.label(RichText::new("No accounts saved. Without one, Roblox uses whoever is signed in to the Roblox app.").color(pal.text_weak));
    }
    let mut set_active = None;
    let mut remove = None;
    let mut notes_changed = false;
    let active = app.settings.active_account;
    let confirm = app.confirm_remove_account;
    for acc in app.accounts.accounts.iter_mut() {
        card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                match app.headshots.get(&acc.user_id) {
                    Some(url) => {
                        ui.add(egui::Image::new(url).fit_to_exact_size(Vec2::splat(52.0)).corner_radius(26));
                    }
                    None => {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(52.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 26.0, pal.accent_soft);
                        let initial = acc.display_name.chars().next().unwrap_or('?').to_string();
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, initial, egui::FontId::proportional(22.0), pal.accent);
                    }
                }
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&acc.display_name).strong().size(16.0).color(pal.text));
                        if active == Some(acc.user_id) {
                            badge(ui, &pal, "Active", pal.good);
                        }
                    });
                    let last = acc.last_used.map(|t| t.with_timezone(&chrono::Local).format("%b %d, %H:%M").to_string()).unwrap_or_else(|| "never".into());
                    ui.label(RichText::new(format!("@{} · ID {} · last used {last}", acc.username, acc.user_id)).size(12.5).color(pal.text_weak));
                    notes_changed |= ui
                        .add(egui::TextEdit::singleline(&mut acc.note).hint_text("Note (e.g. alt for trading)").desired_width(260.0))
                        .changed();
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if confirm == Some(acc.user_id) {
                        if danger_button(ui, &pal, "Confirm remove").clicked() {
                            remove = Some(acc.user_id);
                        }
                    } else if danger_button(ui, &pal, "Remove").clicked() {
                        app.confirm_remove_account = Some(acc.user_id);
                    }
                    if active != Some(acc.user_id) && ghost_button(ui, &pal, "Use").clicked() {
                        set_active = Some(Some(acc.user_id));
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
    if app.settings.active_account.is_some() && ghost_button(ui, &pal, "Use Roblox app login instead").clicked() {
        set_active = Some(None);
    }
    if let Some(a) = set_active {
        app.settings.active_account = a;
        app.mark_dirty();
    }
    if let Some(id) = remove {
        app.accounts.accounts.retain(|a| a.user_id != id);
        if app.settings.active_account == Some(id) {
            app.settings.active_account = None;
            app.mark_dirty();
        }
        app.confirm_remove_account = None;
        notes_changed = true;
    }
    if notes_changed {
        if let Err(e) = app.accounts.save() {
            app.toast(ToastKind::Error, format!("Could not save accounts: {e}"));
        }
    }
    ui.add_space(12.0);

    // Backups
    card(ui, &pal, |ui| {
        section(ui, &pal, "Backups", "Backups stay encrypted to this Windows user, so they restore on this PC only.");
        if ghost_button(ui, &pal, "Back up now").clicked() {
            match app.accounts.backup() {
                Ok(p) => {
                    app.refresh_cache();
                    app.toast(ToastKind::Success, format!("Backup saved: {}", p.display()));
                }
                Err(e) => app.toast(ToastKind::Error, format!("Backup failed: {e}")),
            }
        }
        let backups = app.cache.account_backups.clone();
        for b in backups.iter() {
            ui.horizontal(|ui| {
                let name = b.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(name).monospace().size(12.5).color(pal.text_weak));
                if ui.small_button("Restore").clicked() {
                    match AccountStore::restore(b) {
                        Ok(store) => {
                            let n = store.accounts.len();
                            for a in store.accounts {
                                app.accounts.upsert(a);
                            }
                            let _ = app.accounts.save();
                            app.fetch_headshots(&ctx);
                            app.toast(ToastKind::Success, format!("Restored {n} account(s)"));
                        }
                        Err(e) => app.toast(ToastKind::Error, format!("{e:#}")),
                    }
                }
            });
        }
    });
}
