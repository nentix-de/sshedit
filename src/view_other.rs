//! Keys, known_hosts and settings.

use crate::app::{App, Dialog, Env, HostRef, View};
use crate::style::{self, Glyph, Led, Pal};
use crate::view_hosts::{label, two_step_title};
use eframe::egui::{self, FontId, RichText, Sense, Vec2};
use sshedit::keys::{self, KeyWarning};
use sshedit::validate::identity_refers_to;
use sshedit::{i18n, t};

fn mono(t: impl Into<String>) -> RichText {
    RichText::new(t).monospace()
}

fn list_panel(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let pal = Pal::of(ui);
    egui::Panel::left(id.to_string())
        .default_size(290.0)
        .size_range(230.0..=440.0)
        .frame(
            egui::Frame::new()
                .fill(pal.canvas)
                .inner_margin(egui::Margin::symmetric(10, 10)),
        )
        .show(ui, add);
}

fn detail_frame(pal: &Pal) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.canvas)
        .inner_margin(egui::Margin::symmetric(18, 12))
}

/// Path shortened with ~ (display only; nothing is read).
pub fn tilde_path(p: &std::path::Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rest) = p.strip_prefix(&home) {
            let sep = std::path::MAIN_SEPARATOR;
            return format!("~{sep}{}", rest.display());
        }
    }
    p.display().to_string()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyAction {
    CopyPub,
    CopyFp,
    Reveal,
    Delete,
}

impl App {
    // ------------------------------------------------------------ Keys

    pub fn keys_view(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        let can_gen = self.tools.ssh_keygen.is_some();
        let mut clicked = None;
        let mut open_gen = false;
        let key_sel = self.key_sel;
        let env = self.env.as_ref();
        list_panel(ui, "keylist", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("keys.pairs")).small().strong().color(pal.muted))
                    .on_hover_text(t!("keys.pairs_hint"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    open_gen = style::icon_btn(ui, Glyph::Plus, can_gen, false)
                        .on_hover_text(t!("keys.new_hint"))
                        .on_disabled_hover_text(t!("keys.keygen_missing"))
                        .clicked();
                });
            });
            ui.add_space(2.0);
            let Some(env) = env else { return };
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, k) in env.keys.iter().enumerate() {
                    let selected = key_sel == Some(i);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
                    let p = ui.painter();
                    if selected {
                        p.rect_filled(rect, 6.0, pal.select);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 6.0, pal.select.gamma_multiply(0.5));
                    }
                    style::paint_icon(
                        p,
                        egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 18.0, rect.center().y),
                            Vec2::splat(17.0),
                        ),
                        style::Icon::Keys,
                        pal.muted,
                    );
                    p.text(
                        rect.left_top() + Vec2::new(36.0, 6.0),
                        egui::Align2::LEFT_TOP,
                        &k.name,
                        FontId::proportional(14.0),
                        pal.text,
                    );
                    let bits = k
                        .bits
                        .map(|b| format!(" · {}", t!("keys.bits", count = b)))
                        .unwrap_or_default();
                    p.text(
                        rect.left_top() + Vec2::new(36.0, 24.0),
                        egui::Align2::LEFT_TOP,
                        format!("{}{bits}", if k.key_type.is_empty() { "?" } else { &k.key_type }),
                        FontId::proportional(11.5),
                        pal.muted,
                    );
                    let warn = !k.has_pub() || !k.warnings.is_empty() || k.error.is_some();
                    let resp = if warn {
                        p.extend(style::led_shapes(
                            egui::pos2(rect.right() - 14.0, rect.center().y),
                            Led::On,
                            &pal,
                        ));
                        resp.on_hover_text(if k.has_pub() {
                            t!("keys.check_details")
                        } else {
                            t!("keys.no_pub_short")
                        })
                    } else {
                        resp
                    };
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
        if clicked.is_some() {
            self.key_sel = clicked;
        }
        if open_gen {
            self.gen = Default::default();
            self.dialog = Dialog::GenerateKey;
        }
        egui::CentralPanel::default().frame(detail_frame(&pal)).show(ui, |ui| {
            if let Some(env) = self.env.take() {
                self.key_detail(ui, &env);
                self.env = Some(env);
            }
        });
    }

    fn key_detail(&mut self, ui: &mut egui::Ui, env: &Env) {
        let pal = Pal::of(ui);
        let Some(k) = self.key_sel.and_then(|i| env.keys.get(i)).cloned() else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.label(RichText::new(t!("keys.none_selected")).color(pal.muted)));
            return;
        };
        let mut users: Vec<(HostRef, String, String)> = Vec::new();
        for (di, d) in env.ws.docs.iter().enumerate() {
            for (bi, b) in d.cfg.blocks.iter().enumerate() {
                for (_, dir) in b.get_all("identityfile") {
                    if identity_refers_to(&dir.value_unquoted(), &k.name) {
                        users.push((HostRef(di, bi), b.display_name(), d.rel.clone()));
                    }
                }
            }
        }
        let mut action = None;
        ui.horizontal(|ui| {
            two_step_title(ui, &k.name, "");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = style::icon_btn(ui, Glyph::Dots, true, false).on_hover_text(t!("common.more_actions"));
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_min_width(240.0);
                    if ui
                        .add_enabled(k.has_pub(), egui::Button::new(t!("keys.copy_public")))
                        .clicked()
                    {
                        action = Some(KeyAction::CopyPub);
                        ui.close();
                    }
                    if ui.button(t!("keys.copy_fingerprint")).clicked() {
                        action = Some(KeyAction::CopyFp);
                        ui.close();
                    }
                    if ui.button(t!("keys.reveal")).clicked() {
                        action = Some(KeyAction::Reveal);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(t!("common.delete_dialog")).clicked() {
                        action = Some(KeyAction::Delete);
                        ui.close();
                    }
                });
            });
        });
        ui.add_space(8.0);
        let mut goto: Option<HostRef> = None;
        egui::Grid::new("keygrid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .min_col_width(120.0)
            .show(ui, |ui| {
                label(ui, t!("common.type"));
                let bits = k
                    .bits
                    .map(|b| format!(" · {}", t!("keys.bits", count = b)))
                    .unwrap_or_default();
                ui.label(format!(
                    "{}{bits}",
                    if k.key_type.is_empty() {
                        t!("keys.unknown_type")
                    } else {
                        &k.key_type
                    }
                ));
                ui.end_row();
                label(ui, t!("keys.fingerprint"));
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(mono(&k.fingerprint)).selectable(true));
                    if style::copy_glyph(ui)
                        .on_hover_text(t!("keys.copy_fingerprint"))
                        .clicked()
                    {
                        action = Some(KeyAction::CopyFp);
                    }
                });
                ui.end_row();
                label(ui, t!("common.comment"));
                ui.label(if k.comment.is_empty() { "–" } else { &k.comment });
                ui.end_row();
                let mut warnings = k.warnings.clone();

                if !k.has_private() {
                    warnings.push(KeyWarning::files(t!("keys.public_only")));
                }
                if let Some(e) = &k.error {
                    warnings.push(KeyWarning::files(e.clone()));
                }
                for w in &warnings {
                    label(
                        ui,
                        if w.permissions {
                            t!("keys.permissions")
                        } else {
                            t!("keys.files")
                        },
                    );
                    style::field_note(ui, Led::On, &w.message);
                    ui.end_row();
                }
                if let Some(hint) = keys::platform_perm_hint() {
                    label(ui, t!("keys.permissions"));
                    ui.label(RichText::new(t!("keys.check_acls")).color(pal.muted))
                        .on_hover_text(hint);
                    ui.end_row();
                }
                label(ui, t!("keys.used_by"));
                ui.horizontal_wrapped(|ui| {
                    if users.is_empty() {
                        ui.label(RichText::new("–").color(pal.muted));
                    }
                    for (h, name, rel) in &users {
                        if ui.link(name).on_hover_text(rel.as_str()).clicked() {
                            goto = Some(*h);
                        }
                    }
                });
                ui.end_row();
            });
        match action {
            Some(KeyAction::CopyPub) => match keys::public_key_text(&env.guard, &k) {
                Ok(t) => {
                    ui.ctx().copy_text(t);
                    self.set_status(t!("keys.public_copied", name = k.name));
                }
                Err(e) => self.set_error(e),
            },
            Some(KeyAction::CopyFp) => {
                ui.ctx().copy_text(k.fingerprint.clone());
                self.set_status(t!("keys.fingerprint_copied"));
            }
            Some(KeyAction::Reveal) => {
                if let Some(p) = k.pub_path.clone().or(k.private_path.clone()) {
                    match env.guard.check(&p) {
                        Ok(c) => {
                            if let Err(e) = reveal(&c) {
                                self.set_error(e);
                            }
                        }
                        Err(e) => self.set_error(e.to_string()),
                    }
                }
            }
            Some(KeyAction::Delete) => {
                let files: Vec<_> = [k.private_path.clone(), k.pub_path.clone()]
                    .into_iter()
                    .flatten()
                    .collect();
                self.dialog = Dialog::ConfirmDeleteKey(k.name.clone(), files);
            }
            None => {}
        }
        if let Some(h) = goto {
            self.sel = Some(h);
            self.view = View::Hosts;
        }
    }

    // ------------------------------------------------------------ known_hosts

    pub fn known_hosts_view(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        let Some(env) = self.env.as_ref() else { return };
        let f = self.kh_filter.to_lowercase();
        let entries: Vec<_> = env
            .kh
            .iter()
            .filter(|e| {
                f.is_empty()
                    || e.hosts.to_lowercase().contains(&f)
                    || e.key_type.to_lowercase().contains(&f)
                    || (e.hashed && t!("known_hosts.hashed").to_lowercase().contains(&f))
            })
            .cloned()
            .collect();
        let exists = env.kh_text.is_some();
        let mut clicked = None;
        let mut remove: Option<(usize, String)> = None;
        let mut copy: Option<String> = None;
        egui::CentralPanel::default().frame(detail_frame(&pal)).show(ui, |ui| {
            let r = style::field(ui, &mut self.kh_filter, 320.0, t!("common.search"))
                .on_hover_text(t!("known_hosts.search_hint"));
            if self.focus_search {
                r.request_focus();
                self.focus_search = false;
            }
            ui.add_space(8.0);
            if !exists {
                ui.label(RichText::new(t!("known_hosts.no_file")).color(pal.muted));
                return;
            }
            style::group(ui, |ui| {
                egui_extras::TableBuilder::new(ui)
                    .striped(true)
                    .sense(Sense::click())
                    .resizable(false)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(egui_extras::Column::initial(260.0).at_least(140.0))
                    .column(egui_extras::Column::initial(150.0))
                    .column(egui_extras::Column::remainder().at_least(160.0))
                    .header(24.0, |mut h| {
                        for t in ["Host", t!("common.type"), t!("known_hosts.key")] {
                            h.col(|ui| {
                                ui.label(RichText::new(t).strong());
                            });
                        }
                    })
                    .body(|mut body| {
                        for e in &entries {
                            body.row(28.0, |mut row| {
                                row.set_selected(self.kh_sel == Some(e.line));
                                row.col(|ui| {
                                    if e.hashed {
                                        ui.label(RichText::new(t!("known_hosts.hashed")).italics())
                                            .on_hover_text(&e.hosts);
                                    } else {
                                        ui.add(egui::Label::new(e.hosts_display()).truncate());
                                    }
                                });
                                row.col(|ui| {
                                    match &e.marker {
                                        Some(m) => ui.label(format!("{} ({m})", e.key_type)),
                                        None => ui.label(&e.key_type),
                                    };
                                });
                                row.col(|ui| {
                                    ui.label(mono(e.short_key())).on_hover_text(&e.key);
                                });
                                let resp = row.response();
                                if resp.clicked() || resp.secondary_clicked() {
                                    clicked = Some(e.line);
                                }
                                resp.context_menu(|ui| {
                                    if ui.button(t!("known_hosts.copy_key")).clicked() {
                                        copy = Some(format!("{} {}", e.key_type, e.key));
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui
                                        .add(egui::Button::new(t!("known_hosts.remove_dialog")).shortcut_text("⌫"))
                                        .clicked()
                                    {
                                        remove = Some((e.line, e.hosts_display()));
                                        ui.close();
                                    }
                                });
                            });
                        }
                    });
            });
        });
        if clicked.is_some() {
            self.kh_sel = clicked;
        }
        if let Some(t) = copy {
            ui.ctx().copy_text(t);
            self.set_status(t!("known_hosts.key_copied"));
        }
        if let Some((line, desc)) = remove {
            self.dialog = Dialog::ConfirmRemoveKnownHost(line, desc);
        }
    }

    // ------------------------------------------------------------ Settings

    pub fn settings_view(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        let path = self.env.as_ref().map(|e| e.guard.workdir_display().to_path_buf());
        let backups = self.env.as_ref().map(|e| e.backups.clone()).unwrap_or_default();
        let backup_root = self
            .env
            .as_ref()
            .map(|e| e.guard.workdir().join(sshedit::fsops::BACKUP_DIR));
        let (mut pick, mut reset, mut open_dir, mut about, mut theme_changed) = (false, false, false, false, false);
        let mut language_changed = None;
        let mut open_backup: Option<std::path::PathBuf> = None;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.canvas)
                    .inner_margin(egui::Margin::symmetric(24, 16)),
            )
            .show(ui, |ui| {
                egui::Grid::new("settings")
                    .num_columns(2)
                    .spacing([20.0, 12.0])
                    .min_col_width(150.0)
                    .show(ui, |ui| {
                        label(ui, t!("settings.workdir"));
                        ui.horizontal(|ui| {
                            if let Some(p) = &path {
                                ui.add(egui::Label::new(mono(tilde_path(p))).truncate())
                                    .on_hover_text(format!("{}", p.display()));
                            }
                            pick = style::button(ui, t!("settings.change")).clicked();
                            let r =
                                style::icon_btn(ui, Glyph::Dots, true, false).on_hover_text(t!("common.more_actions"));
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(220.0);
                                if ui.button(t!("settings.use_default")).clicked() {
                                    reset = true;
                                    ui.close();
                                }
                                if ui.button(t!("settings.open_folder")).clicked() {
                                    open_dir = true;
                                    ui.close();
                                }
                            });
                        });
                        ui.end_row();
                        if let Some(e) = &self.env_error {
                            ui.label("");
                            style::field_note(ui, Led::Error, e);
                            ui.end_row();
                        }

                        label(ui, t!("settings.appearance"));
                        let mut t: &str = match self.settings.theme.as_str() {
                            "light" => "light",
                            "dark" => "dark",
                            _ => "system",
                        };
                        if style::segmented(
                            ui,
                            "theme",
                            &mut t,
                            &[
                                ("system", t!("settings.theme_system"), None),
                                ("light", t!("settings.theme_light"), None),
                                ("dark", t!("settings.theme_dark"), None),
                            ],
                        ) {
                            self.settings.theme = t.to_string();
                            theme_changed = true;
                        }
                        ui.end_row();

                        label(ui, t!("settings.language"));
                        let mut language = i18n::current().code;
                        style::combo(ui, "language", i18n::current().name(), 150.0, |ui| {
                            for l in i18n::languages() {
                                ui.selectable_value(&mut language, l.code, l.name());
                            }
                        });
                        language_changed = (language != i18n::current().code).then_some(language);
                        ui.end_row();

                        label(ui, t!("settings.tools"));
                        let missing: Vec<&str> = [("ssh", &self.tools.ssh), ("ssh-keygen", &self.tools.ssh_keygen)]
                            .iter()
                            .filter(|(_, p)| p.is_none())
                            .map(|(n, _)| *n)
                            .collect();
                        let paths = [&self.tools.ssh, &self.tools.ssh_keygen]
                            .iter()
                            .filter_map(|p| p.as_ref().map(|p| p.display().to_string()))
                            .collect::<Vec<_>>()
                            .join("\n");
                        ui.horizontal(|ui| {
                            if missing.is_empty() {
                                ui.label(t!("settings.tools_found")).on_hover_text(paths);
                            } else {
                                style::field_note(
                                    ui,
                                    Led::On,
                                    &t!("settings.tools_missing", tools = missing.join(", ")),
                                );
                            }
                            if style::small(ui, t!("settings.tools_retry")).clicked() {
                                self.tools = sshedit::tools::Tools::detect();
                            }
                        });
                        ui.end_row();

                        label(ui, t!("settings.backups"));
                        ui.horizontal(|ui| {
                            match backups.first() {
                                Some(b) => {
                                    ui.label(t!("settings.backups_count", count = backups.len(), time = b.stamp))
                                }
                                None => ui.label(RichText::new(t!("settings.backups_none")).color(pal.muted)),
                            }
                            .on_hover_text(t!("settings.backups_hint", folder = sshedit::fsops::BACKUP_DIR));
                            if !backups.is_empty() {
                                if style::button(ui, t!("settings.backups_open")).clicked() {
                                    open_backup = backup_root.clone();
                                }
                                let r = style::icon_btn(ui, Glyph::Dots, true, false)
                                    .on_hover_text(t!("settings.backups_single"));
                                egui::Popup::menu(&r).show(|ui| {
                                    ui.set_min_width(260.0);
                                    for b in backups.iter().take(15) {
                                        if ui.button(format!("{}  ·  {}", b.stamp, b.files.join(", "))).clicked() {
                                            open_backup = Some(b.dir.clone());
                                            ui.close();
                                        }
                                    }
                                });
                            }
                        });
                        ui.end_row();
                    });
                ui.add_space(16.0);
                about = ui.link(RichText::new(t!("menu.about")).small()).clicked();
            });
        if theme_changed {
            ui.ctx().set_theme(style::theme_pref(&self.settings.theme));
            self.save_settings();
        }
        if let Some(code) = language_changed {
            self.change_language(code);
        }
        if pick {
            self.pick_dir();
        }
        if reset {
            if self.dirty_count() > 0 {
                self.set_error(t!("status.save_first"));
            } else {
                self.switch_dir(None);
            }
        }
        if open_dir {
            if let Some(p) = path {
                self.open_in_file_manager(&p);
            }
        }
        if let Some(p) = open_backup {
            self.open_in_file_manager(&p);
        }
        if about {
            self.dialog = Dialog::About;
        }
    }
}

/// Reveals a file in the file manager (the guard has already checked the path).
fn reveal(p: &std::path::Path) -> Result<(), String> {
    let res = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg("-R").arg(p).spawn()
    } else if cfg!(windows) {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(p.as_os_str());
        std::process::Command::new("explorer").arg(arg).spawn()
    } else {
        std::process::Command::new("xdg-open")
            .arg(p.parent().unwrap_or(p))
            .spawn()
    };
    res.map(|_| ()).map_err(|e| t!("workdir.manager_failed", error = e))
}
