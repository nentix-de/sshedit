//! Window frame: top bar, sidebar, status bar and dialogs.

use crate::app::{App, Dialog, View};
use crate::style::{self, Glyph, Icon, Kind, Led, Pal};
use crate::view_hosts::shortcut;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Sense, Vec2};
use sshedit::fsops;
use sshedit::t;
use sshedit::tools::KeyKind;

type AppAction = Box<dyn FnOnce(&mut App)>;

impl App {
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        let mut menu_action: Option<u8> = None;
        egui::Panel::top("top")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.canvas)
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .stroke(egui::Stroke::new(1.0, pal.line)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("sshedit").strong().size(14.5).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = style::icon_btn(ui, Glyph::Dots, true, false).on_hover_text(t!("menu.title"));
                        egui::Popup::menu(&r).show(|ui| {
                            ui.set_min_width(200.0);
                            if ui
                                .add(egui::Button::new(t!("menu.reload")).shortcut_text(shortcut("R")))
                                .clicked()
                            {
                                menu_action = Some(1);
                                ui.close();
                            }
                            if ui
                                .add_enabled(self.dirty_count() > 0, egui::Button::new(t!("menu.discard")))
                                .clicked()
                            {
                                menu_action = Some(2);
                                ui.close();
                            }
                            ui.separator();
                            if ui.button(t!("menu.about")).clicked() {
                                menu_action = Some(3);
                                ui.close();
                            }
                        });
                        let dirty = self.dirty_count();
                        let r = style::btn(ui, t!("menu.save"), dirty > 0, Kind::Primary)
                            .on_hover_text(t!("menu.save_hint", shortcut = shortcut("S")));
                        if r.clicked() {
                            self.dialog = Dialog::SaveDiff;
                        }
                    });
                });
            });
        match menu_action {
            Some(1) => self.reload_checked(),
            Some(2) => self.discard_all(),
            Some(3) => self.dialog = Dialog::About,
            _ => {}
        }
    }

    pub(crate) fn reload_checked(&mut self) {
        if self.dirty_count() > 0 {
            self.set_error(t!("status.save_before_reload"));
        } else {
            self.reload();
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        let mut goto_settings = false;
        egui::Panel::bottom("status")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.sidebar)
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .stroke(egui::Stroke::new(1.0, pal.line)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(env) = &self.env {
                        let full = env.guard.workdir_display().to_path_buf();
                        let r = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(crate::view_other::tilde_path(&full)).small().monospace(),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_text(t!("status.open_settings_hint", path = full.display()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        goto_settings = r.clicked();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let n = self.dirty_count();
                        if n > 0 {
                            ui.label(
                                RichText::new(if n == 1 {
                                    t!("status.unsaved_one", count = n)
                                } else {
                                    t!("status.unsaved_other", count = n)
                                })
                                .small(),
                            );
                            style::led(ui, Led::On);
                            ui.add_space(8.0);
                        }
                        for (name, p) in [("ssh-keygen", &self.tools.ssh_keygen), ("ssh", &self.tools.ssh)] {
                            if p.is_none() {
                                ui.label(RichText::new(t!("status.tool_missing", tool = name)).small());
                                style::led(ui, Led::On);
                                ui.add_space(8.0);
                            }
                        }
                        // Errors stay visible, success messages disappear after a few seconds.
                        if let Some((s, err)) = &self.status {
                            let fresh = self.status_since.elapsed().as_secs_f32() < 6.0;
                            if *err || fresh {
                                ui.add(egui::Label::new(RichText::new(s).small()).truncate());
                                if *err {
                                    style::led(ui, if self.status_save_error { Led::Error } else { Led::On });
                                }
                            }
                            if fresh && !*err {
                                ui.ctx().request_repaint_after(std::time::Duration::from_secs(6));
                            }
                        }
                    });
                });
            });
        if goto_settings {
            self.view = View::Settings;
        }
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        egui::Panel::left("nav")
            .exact_size(190.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.sidebar)
                    .inner_margin(egui::Margin::symmetric(10, 12))
                    .stroke(egui::Stroke::new(1.0, pal.line)),
            )
            .show(ui, |ui| {
                let counts = self.env.as_ref().map(|e| {
                    (
                        e.ws.docs.iter().map(|d| d.cfg.blocks.len()).sum::<usize>(),
                        e.keys.len(),
                        e.kh.len(),
                    )
                });
                let items = [
                    (View::Hosts, Icon::Hosts, "Hosts", counts.map(|c| c.0)),
                    (View::Keys, Icon::Keys, t!("nav.keys"), counts.map(|c| c.1)),
                    (View::KnownHosts, Icon::KnownHosts, "known_hosts", counts.map(|c| c.2)),
                    (View::Settings, Icon::Settings, t!("nav.settings"), None),
                ];
                for (v, icon, label, count) in items {
                    let selected = self.view == v;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                    let p = ui.painter();
                    if selected {
                        p.rect_filled(rect, 6.0, pal.select);
                        p.rect_filled(
                            Rect::from_min_size(rect.min + Vec2::new(0.0, 7.0), Vec2::new(3.0, 18.0)),
                            2.0,
                            pal.text,
                        );
                    } else if resp.hovered() {
                        p.rect_filled(rect, 6.0, pal.select.gamma_multiply(0.5));
                    }
                    let col = if selected { pal.text } else { pal.muted };
                    style::paint_icon(
                        p,
                        Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(17.0)),
                        icon,
                        col,
                    );
                    p.text(
                        Pos2::new(rect.left() + 38.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(14.0),
                        if selected {
                            pal.text
                        } else {
                            pal.text.gamma_multiply(0.85)
                        },
                    );
                    if let Some(c) = count {
                        p.text(
                            Pos2::new(rect.right() - 10.0, rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            c.to_string(),
                            FontId::proportional(12.0),
                            pal.muted,
                        );
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.view = v;
                    }
                }
            });
    }

    // ------------------------------------------------------------ Dialogs

    fn modal(&self, ctx: &egui::Context, id: &str, width: f32, content: impl FnOnce(&mut egui::Ui)) {
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(20);
        egui::Modal::new(egui::Id::unique(id)).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            content(ui);
        });
    }

    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut action: Option<AppAction> = None;
        match &self.dialog {
            Dialog::None => {}
            Dialog::ConfirmDeleteHost(h, name) => {
                let (h, name) = (*h, name.clone());
                self.modal(ctx, "del", 380.0, |ui| {
                    ui.heading(t!("dialog.delete_host_title"));
                    ui.label(t!("dialog.delete_host_text", name = name));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("common.delete"), true, Kind::Primary).clicked() {
                            action = Some(Box::new(move |app: &mut App| app.delete_host(h)));
                            close = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            Dialog::ConfirmDeleteKey(name, files) => {
                let (name, files) = (name.clone(), files.clone());
                self.modal(ctx, "delkey", 420.0, |ui| {
                    ui.heading(t!("dialog.delete_key_title"));
                    ui.label(t!("dialog.delete_key_text"));
                    for f in &files {
                        ui.label(
                            RichText::new(
                                f.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default(),
                            )
                            .monospace(),
                        );
                    }
                    ui.label(
                        RichText::new(t!("dialog.delete_key_note", folder = fsops::BACKUP_DIR))
                            .color(Pal::of(ui).muted),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("common.delete"), true, Kind::Primary).clicked() {
                            let (name, files) = (name.clone(), files.clone());
                            action = Some(Box::new(move |app: &mut App| app.delete_key(name, files)));
                            close = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            Dialog::ConfirmRemoveKnownHost(line, desc) => {
                let (line, desc) = (*line, desc.clone());
                self.modal(ctx, "delkh", 400.0, |ui| {
                    ui.heading(t!("dialog.remove_entry_title"));
                    ui.label(t!("dialog.remove_entry_text", name = desc));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("common.remove"), true, Kind::Primary).clicked() {
                            action = Some(Box::new(move |app: &mut App| app.remove_known_host(line)));
                            close = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            Dialog::ConfirmClose => {
                self.modal(ctx, "close", 380.0, |ui| {
                    ui.heading(t!("dialog.close_title"));
                    ui.label(t!("dialog.close_text"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("dialog.close_confirm"), true, Kind::Primary).clicked() {
                            action = Some(Box::new(|app: &mut App| app.allow_close = true));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            close = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            Dialog::ConfirmSwitchDir(p) => {
                let p = p.clone();
                self.modal(ctx, "switch", 420.0, |ui| {
                    ui.heading(t!("dialog.switch_title"));
                    ui.label(t!("dialog.switch_text"));
                    ui.label(RichText::new(p.display().to_string()).monospace());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("dialog.switch_confirm"), true, Kind::Primary).clicked() {
                            action = Some(Box::new(move |app: &mut App| app.switch_dir(Some(p))));
                            close = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            Dialog::Output { title, text, error } => {
                let (title, text, error) = (title.clone(), text.clone(), *error);
                let mut open = true;
                egui::Window::new(title)
                    .open(&mut open)
                    .default_size([620.0, 460.0])
                    .collapsible(false)
                    .show(ctx, |ui| {
                        if error {
                            ui.horizontal(|ui| {
                                style::led(ui, Led::Error);
                                ui.label(RichText::new(t!("dialog.error")).strong());
                            });
                        }
                        if style::button(ui, t!("dialog.copy")).clicked() {
                            ctx.copy_text(text.clone());
                        }
                        ui.add_space(4.0);
                        style::sunken(ui, 8, |ui| {
                            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                                ui.add(egui::Label::new(RichText::new(text.as_str()).monospace()).selectable(true));
                            });
                        });
                    });
                if !open {
                    close = true;
                }
            }
            Dialog::SaveDiff => {
                let docs: Vec<(String, String, String)> = self
                    .env
                    .as_ref()
                    .map(|env| {
                        env.ws
                            .docs
                            .iter()
                            .filter(|d| d.dirty())
                            .map(|d| (d.rel.clone(), d.original.clone().unwrap_or_default(), d.raw.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                self.modal(ctx, "diff", 720.0, |ui| {
                    ui.heading(t!("dialog.diff_title"));
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                        for (rel, old, new) in &docs {
                            ui.label(RichText::new(rel).strong());
                            diff_view(ui, old, new);
                            ui.add_space(8.0);
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("dialog.save"), true, Kind::Primary)
                            .on_hover_text(t!("dialog.save_hint", folder = fsops::BACKUP_DIR))
                            .clicked()
                        {
                            action = Some(Box::new(|app: &mut App| app.save_all()));
                            close = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            Dialog::GenerateKey => {
                let mut do_gen = false;
                let mut g = std::mem::take(&mut self.gen);
                self.modal(ctx, "gen", 420.0, |ui| {
                    let pal = Pal::of(ui);
                    ui.heading(t!("dialog.generate_title"));
                    let _ = &pal;
                    ui.add_space(4.0);
                    egui::Grid::new("gen_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(t!("dialog.file_name"));
                            style::field(ui, &mut g.name, 260.0, "id_ed25519_new");
                            ui.end_row();
                            ui.label(t!("common.type"));
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut g.kind, KeyKind::Ed25519, t!("dialog.ed25519"));
                                ui.radio_value(&mut g.kind, KeyKind::Rsa4096, "RSA 4096");
                            });
                            ui.end_row();
                            ui.label(t!("common.comment"));
                            style::field(ui, &mut g.comment, 260.0, "");
                            ui.end_row();
                            ui.label(t!("dialog.passphrase"));
                            style::password(ui, &mut g.pass, 260.0, t!("dialog.optional"));
                            ui.end_row();
                            ui.label(t!("dialog.repeat"));
                            style::password(ui, &mut g.pass2, 260.0, "");
                            ui.end_row();
                        });
                    if let Some(e) = &g.error {
                        ui.horizontal(|ui| {
                            style::led(ui, Led::Error);
                            ui.label(e);
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("dialog.generate"), true, Kind::Primary)
                            .on_hover_text(t!("dialog.generate_hint"))
                            .clicked()
                        {
                            do_gen = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
                self.gen = g;
                if do_gen {
                    action = Some(Box::new(|app: &mut App| app.generate_key()));
                }
            }
            Dialog::Rename(h) => {
                let h = *h;
                let mut name = std::mem::take(&mut self.rename_buf);
                let mut ok = false;
                self.modal(ctx, "rename", 360.0, |ui| {
                    ui.heading(t!("dialog.rename_title"));
                    ui.add_space(4.0);
                    let r = style::field(ui, &mut name, 320.0, t!("dialog.rename_placeholder"));
                    r.request_focus();
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if style::btn(ui, t!("dialog.rename"), !name.trim().is_empty(), Kind::Primary).clicked()
                            || (enter && !name.trim().is_empty())
                        {
                            ok = true;
                            close = true;
                        }
                        if style::button(ui, t!("common.cancel")).clicked() {
                            close = true;
                        }
                    });
                });
                if ok {
                    let n = name.clone();
                    action = Some(Box::new(move |app: &mut App| app.rename_host(h, &n)));
                }
                self.rename_buf = name;
            }
            Dialog::About => {
                self.modal(ctx, "about", 380.0, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                        style::paint_logo(ui.painter(), r, &Pal::of(ui));
                        ui.add_space(4.0);
                        ui.heading("sshedit");
                    });
                    ui.add_space(12.0);
                    ui.label(t!("dialog.version", version = env!("CARGO_PKG_VERSION")));
                    ui.add_space(4.0);
                    ui.label(RichText::new(t!("dialog.about_text")).color(Pal::of(ui).muted));
                    ui.add_space(16.0);
                    if style::button(ui, t!("dialog.close")).clicked() {
                        close = true;
                    }
                });
            }
        }
        if close {
            self.dialog = Dialog::None;
        }
        if let Some(a) = action {
            a(self);
        }
    }
}

impl App {
    /// Shortcuts: Cmd/Ctrl+S, N, F, D, R and Delete/Backspace (with confirmation).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        if !matches!(self.dialog, Dialog::None) {
            return;
        }
        let hit = |k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, k)));
        if hit(Key::S) && self.dirty_count() > 0 {
            self.dialog = Dialog::SaveDiff;
        }
        if hit(Key::N) {
            match self.view {
                View::Hosts => self.new_host(),
                View::Keys if self.tools.ssh_keygen.is_some() => {
                    self.gen = Default::default();
                    self.dialog = Dialog::GenerateKey;
                }
                _ => {}
            }
        }
        if hit(Key::F) {
            if !matches!(self.view, View::Hosts | View::KnownHosts) {
                self.view = View::Hosts;
            }
            self.focus_search = true;
        }
        if hit(Key::D) && self.view == View::Hosts {
            if let Some(h) = self.sel {
                self.run_host_action(h, crate::view_hosts::HostAction::Duplicate);
            }
        }
        if hit(Key::R) {
            self.reload_checked();
        }
        let typing = ctx.egui_wants_keyboard_input();
        let del = !typing && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
        if del {
            match self.view {
                View::Hosts => {
                    if let Some(h) = self.sel {
                        self.run_host_action(h, crate::view_hosts::HostAction::Delete);
                    }
                }
                View::KnownHosts => {
                    if let Some(line) = self.kh_sel {
                        let desc = self
                            .env
                            .as_ref()
                            .and_then(|e| e.kh.iter().find(|k| k.line == line))
                            .map(|k| k.hosts_display())
                            .unwrap_or_default();
                        self.dialog = Dialog::ConfirmRemoveKnownHost(line, desc);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Monochrome line diff, old to new.
pub fn diff_view(ui: &mut egui::Ui, old: &str, new: &str) {
    let pal = Pal::of(ui);
    let diff = similar::TextDiff::from_lines(old, new);
    style::sunken(ui, 8, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for group in diff.grouped_ops(3) {
            for op in group {
                for change in diff.iter_changes(&op) {
                    let line = change.value().trim_end_matches(['\n', '\r']);
                    let crlf = if change.value().ends_with("\r\n") {
                        "  ⏎CRLF"
                    } else {
                        ""
                    };
                    let (text, bg, color) = match change.tag() {
                        similar::ChangeTag::Delete => (format!("- {line}"), pal.select.gamma_multiply(0.6), pal.muted),
                        similar::ChangeTag::Insert => (format!("+ {line}{crlf}"), pal.select, pal.text),
                        similar::ChangeTag::Equal => (format!("  {line}"), Color32::TRANSPARENT, pal.muted),
                    };
                    egui::Frame::new().fill(bg).corner_radius(3).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let mut rt = RichText::new(text).monospace().color(color);
                        if change.tag() == similar::ChangeTag::Insert {
                            rt = rt.strong();
                        }
                        ui.label(rt);
                    });
                }
            }
            ui.label(RichText::new("…").color(pal.muted));
        }
        if old == new {
            ui.label(t!("dialog.diff_none"));
        }
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshot_tick(&ctx);
        self.handle_close(&ctx);
        self.update_title(&ctx);
        self.poll_conn(&ctx);
        self.shortcuts(&ctx);

        self.top_bar(ui);
        self.status_bar(ui);
        self.nav(ui);
        let pal = Pal::of(ui);
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, pal.canvas);
            if self.env.is_none() && self.view != View::Settings {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.label(self.env_error.clone().unwrap_or_else(|| t!("workdir.none_open").into()));
                    ui.add_space(8.0);
                    if style::button(ui, t!("workdir.choose")).clicked() {
                        self.pick_dir();
                    }
                });
                return;
            }
            match self.view {
                View::Hosts => self.hosts_view(ui),
                View::Keys => self.keys_view(ui),
                View::KnownHosts => self.known_hosts_view(ui),
                View::Settings => self.settings_view(ui),
            }
        });
        self.apply_pending_move();
        self.dialogs(&ctx);
    }

    fn on_exit(&mut self) {
        if self.shot.is_none() {
            let _ = self.settings.save();
        }
        if let Some(env) = &self.env {
            if let Some(s) = env.guard.scratch() {
                let _ = std::fs::remove_dir_all(s);
            }
        }
    }
}
