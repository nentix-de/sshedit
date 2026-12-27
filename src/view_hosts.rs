//! Hosts: list (middle) and detail (right). Rare actions live in the "…" and context menus,
//! warnings right at the field.

use crate::app::{App, DetailTab, Dialog, Env, HostRef};
use crate::style::{self, Glyph, Led, Pal};
use eframe::egui::{self, text::LayoutJob, Color32, FontId, RichText, Sense, TextFormat, Vec2};
use sshedit::sshconfig::{host_matches, split_lines, Block, BlockKind};
use sshedit::t;
use sshedit::validate::{is_known_option, Severity};

const FORM_KEYS: &[&str] = &[
    "hostname",
    "user",
    "port",
    "identityfile",
    "identitiesonly",
    "proxyjump",
    "forwardagent",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HostAction {
    CopyCmd,
    Effective,
    Test,
    Duplicate,
    Rename,
    Delete,
}

pub fn led_for(s: Severity) -> Led {
    match s {
        Severity::Error => Led::Error,
        Severity::Warning => Led::On,
        Severity::Info => Led::Off,
    }
}

fn matches_filter(b: &Block, f: &str) -> bool {
    if f.is_empty() {
        return true;
    }
    let f = f.to_lowercase();
    [
        b.patterns(),
        b.get("hostname").unwrap_or_default(),
        b.get("user").unwrap_or_default(),
    ]
    .iter()
    .any(|s| s.to_lowercase().contains(&f))
}

fn subtitle(b: &Block) -> String {
    let host = b.get("hostname").unwrap_or_default();
    let user = b.get("user").unwrap_or_default();
    let port = b.get("port").unwrap_or_default();
    if host.is_empty() {
        let n = b.directives().len();
        return if user.is_empty() {
            t!("hosts.options", count = n)
        } else {
            t!("hosts.user_options", user = user, count = n)
        };
    }
    let mut s = String::new();
    if !user.is_empty() {
        s.push_str(&user);
        s.push('@');
    }
    s.push_str(&host);
    if !port.is_empty() {
        s.push(':');
        s.push_str(&port);
    }
    s
}

/// Monochrome highlighting for the raw text.
pub fn highlight(ui: &egui::Ui, text: &str, wrap: f32) -> LayoutJob {
    let pal = Pal::of(ui);
    let mono = FontId::monospace(12.5);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let fmt = |c: Color32, italic: bool, underline: bool| TextFormat {
        font_id: mono.clone(),
        color: c,
        italics: italic,
        underline: if underline {
            egui::Stroke::new(1.0, c)
        } else {
            egui::Stroke::NONE
        },
        ..Default::default()
    };
    for l in split_lines(text) {
        if l.is_comment() {
            job.append(&l.text, 0.0, fmt(pal.muted, true, false));
        } else if let Some(d) = l.directive() {
            let k = d.key_lower();
            let head = k == "host" || k == "match";
            job.append(&d.indent, 0.0, fmt(pal.text, false, false));
            if head {
                let f = TextFormat {
                    font_id: FontId::monospace(12.5),
                    color: pal.text,
                    ..Default::default()
                };
                job.append(&d.key, 0.0, f.clone());
                job.append(&d.sep, 0.0, f.clone());
                job.append(
                    &d.value,
                    0.0,
                    TextFormat {
                        background: pal.muted.gamma_multiply(0.18),
                        ..f
                    },
                );
            } else {
                job.append(
                    &d.key,
                    0.0,
                    fmt(
                        if is_known_option(&k) { pal.muted } else { pal.text },
                        false,
                        !is_known_option(&k),
                    ),
                );
                job.append(&d.sep, 0.0, fmt(pal.text, false, false));
                job.append(&d.value, 0.0, fmt(pal.text, false, false));
            }
            job.append(&d.trailing, 0.0, fmt(pal.text, false, false));
        } else {
            job.append(&l.text, 0.0, fmt(pal.text, false, false));
        }
        if !l.eol.is_empty() {
            job.append("\n", 0.0, fmt(pal.text, false, false));
        }
    }
    job
}

/// Label on the left side of a form (muted).
pub fn label(ui: &mut egui::Ui, text: &str) {
    let pal = Pal::of(ui);
    ui.label(RichText::new(text).color(pal.muted));
}

/// Title of the detail view (about 18 px at most) with a muted addition.
pub fn two_step_title(ui: &mut egui::Ui, main: &str, sub: &str) {
    let pal = Pal::of(ui);
    ui.label(RichText::new(main).size(18.0).strong().color(pal.text));
    if !sub.is_empty() {
        ui.label(RichText::new(sub).color(pal.muted));
    }
}

/// Value ssh would inherit (from matching pattern blocks or ssh defaults), used as placeholder.
fn inherited(env: &Env, h: HostRef, key: &str) -> Option<String> {
    let b = env.ws.docs.get(h.0)?.cfg.blocks.get(h.1)?;
    let name = b.pattern_list().into_iter().find(|p| !p.starts_with('!'))?;
    // Same order as ssh: if the include is at the top of the main file, included files come first.
    let include_first = env
        .ws
        .docs
        .first()
        .is_some_and(|d| d.cfg.preamble_directives().iter().any(|x| x.key_lower() == "include"));
    let mut order: Vec<usize> = (0..env.ws.docs.len()).collect();
    if include_first && order.len() > 1 {
        order.rotate_left(1);
    }
    for di in order {
        for (bi, ob) in env.ws.docs[di].cfg.blocks.iter().enumerate() {
            if (di, bi) == (h.0, h.1) || ob.kind() != BlockKind::Host {
                continue;
            }
            if host_matches(&ob.pattern_list(), &name) {
                if let Some(v) = ob.get(key) {
                    return Some(v);
                }
            }
        }
    }
    match key.to_ascii_lowercase().as_str() {
        "port" => Some("22".into()),
        "identitiesonly" | "forwardagent" => Some("no".into()),
        "hostname" if !b.is_pattern() => Some(name),
        _ => None,
    }
}

impl App {
    pub fn hosts_view(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        egui::Panel::left("hostlist")
            .default_size(290.0)
            .size_range(230.0..=440.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.canvas)
                    .inner_margin(egui::Margin::symmetric(10, 10)),
            )
            .show(ui, |ui| self.host_list(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.canvas)
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(ui, |ui| self.host_detail(ui));
    }

    /// Menu items for a host (for the "…" menu and the context menu).
    fn host_menu(&self, ui: &mut egui::Ui, h: HostRef) -> Option<HostAction> {
        let env = self.env.as_ref()?;
        let b = env.ws.docs.get(h.0)?.cfg.blocks.get(h.1)?;
        let concrete = !b.is_pattern();
        let ssh = self.tools.ssh.is_some();
        let mut act = None;
        let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, short: &str, a: HostAction| {
            let mut btn = egui::Button::new(label);
            if !short.is_empty() {
                btn = btn.shortcut_text(short);
            }
            if ui.add_enabled(enabled, btn).clicked() {
                act = Some(a);
                ui.close();
            }
        };
        item(ui, concrete, t!("hosts.copy_command"), "", HostAction::CopyCmd);
        item(ui, concrete && ssh, t!("hosts.effective"), "", HostAction::Effective);
        item(
            ui,
            concrete && ssh && self.conn.is_none(),
            t!("hosts.test"),
            "",
            HostAction::Test,
        );
        ui.separator();
        item(ui, true, t!("hosts.duplicate"), &shortcut("D"), HostAction::Duplicate);
        item(ui, true, t!("hosts.rename_dialog"), "", HostAction::Rename);
        item(ui, true, t!("common.delete_dialog"), "⌫", HostAction::Delete);
        act
    }

    pub fn run_host_action(&mut self, h: HostRef, a: HostAction) {
        let name = self.host_name(h);
        match a {
            HostAction::CopyCmd => {
                let cmd = self.ssh_command(&name);
                if let Some(ctx) = &self.ctx {
                    ctx.copy_text(cmd.clone());
                }
                self.set_status(t!("hosts.copied", command = cmd));
            }
            HostAction::Effective => self.show_effective(&name),
            HostAction::Test => self.start_conn_test(&name),
            HostAction::Duplicate => self.duplicate_host(h),
            HostAction::Rename => {
                self.rename_buf = self
                    .env
                    .as_ref()
                    .and_then(|e| e.ws.docs.get(h.0))
                    .and_then(|d| d.cfg.blocks.get(h.1))
                    .map(|b| b.patterns())
                    .unwrap_or_default();
                self.dialog = Dialog::Rename(h);
            }
            HostAction::Delete => {
                let disp = self
                    .env
                    .as_ref()
                    .and_then(|e| e.ws.docs.get(h.0))
                    .and_then(|d| d.cfg.blocks.get(h.1))
                    .map(|b| b.display_name())
                    .unwrap_or_default();
                self.dialog = Dialog::ConfirmDeleteHost(h, disp);
            }
        }
    }

    fn host_list(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        let mut add_new = false;
        ui.horizontal(|ui| {
            let w = ui.available_width() - 34.0;
            let r = style::field(ui, &mut self.filter, w, t!("common.search"))
                .on_hover_text(t!("hosts.search_hint", shortcut = shortcut("F")));
            if self.focus_search {
                r.request_focus();
                self.focus_search = false;
            }
            let r = style::icon_btn(ui, Glyph::Plus, true, false)
                .on_hover_text(t!("hosts.new_hint", shortcut = shortcut("N")));
            add_new = r.clicked();
        });
        if add_new {
            self.new_host();
        }
        ui.add_space(4.0);
        let Some(env) = self.env.as_ref() else { return };
        let mut groups: Vec<(String, Option<usize>, Vec<HostRef>)> = Vec::new();
        let mut patterns = Vec::new();
        for (di, d) in env.ws.docs.iter().enumerate() {
            let mut rows = Vec::new();
            for (bi, b) in d.cfg.blocks.iter().enumerate() {
                if !matches_filter(b, &self.filter) {
                    continue;
                }
                if b.is_pattern() {
                    patterns.push(HostRef(di, bi));
                } else {
                    rows.push(HostRef(di, bi));
                }
            }
            groups.push((d.rel.clone(), Some(di), rows));
        }
        if !patterns.is_empty() {
            groups.push((t!("hosts.patterns").into(), None, patterns));
        }

        let mut clicked: Option<HostRef> = None;
        let mut raw_doc_click: Option<usize> = None;
        let mut drop: Option<(HostRef, HostRef)> = None;
        let mut action: Option<(HostRef, HostAction)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (label, doc, rows) in &groups {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::Label::new(RichText::new(label.to_uppercase()).small().strong().color(pal.muted))
                            .sense(Sense::click()),
                    );
                    if let Some(di) = doc {
                        let r = r
                            .on_hover_text(t!("hosts.raw_hint"))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.clicked() {
                            raw_doc_click = Some(*di);
                        }
                    } else {
                        r.on_hover_text(t!("hosts.patterns_hint"));
                    }
                    ui.label(RichText::new(rows.len().to_string()).small().color(pal.muted));
                    if doc.is_some_and(|d| env.ws.docs[d].dirty()) {
                        style::led(ui, Led::On).on_hover_text(t!("hosts.unsaved_hint"));
                    }
                });
                for h in rows {
                    let b = &env.ws.docs[h.0].cfg.blocks[h.1];
                    let selected = self.sel == Some(*h);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click_and_drag());
                    let p = ui.painter();
                    if selected {
                        p.rect_filled(rect, 6.0, pal.select);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 6.0, pal.select.gamma_multiply(0.5));
                    }
                    p.text(
                        rect.left_top() + Vec2::new(12.0, 6.0),
                        egui::Align2::LEFT_TOP,
                        b.display_name(),
                        FontId::proportional(14.0),
                        pal.text,
                    );
                    let sub = if doc.is_none() {
                        format!("{} · {}", env.ws.docs[h.0].rel, subtitle(b))
                    } else {
                        subtitle(b)
                    };
                    p.text(
                        rect.left_top() + Vec2::new(12.0, 24.0),
                        egui::Align2::LEFT_TOP,
                        sub,
                        FontId::proportional(11.5),
                        pal.muted,
                    );
                    // warning dot for real problems only (warning or error)
                    if let Some(s) = env.worst_for(*h).filter(|s| *s >= Severity::Warning) {
                        p.extend(style::led_shapes(
                            egui::pos2(rect.right() - 14.0, rect.center().y),
                            led_for(s),
                            &pal,
                        ));
                    }
                    resp.dnd_set_drag_payload(*h);
                    if resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    if resp.dnd_hover_payload::<HostRef>().is_some_and(|p| *p != *h) {
                        ui.painter()
                            .hline(rect.x_range(), rect.top(), egui::Stroke::new(2.0, pal.text));
                    }
                    if let Some(p) = resp.dnd_release_payload::<HostRef>() {
                        drop = Some((*p, *h));
                    }
                    if resp.clicked() || resp.secondary_clicked() {
                        clicked = Some(*h);
                    }
                    let hh = *h;
                    resp.context_menu(|ui| {
                        if let Some(a) = self.host_menu(ui, hh) {
                            action = Some((hh, a));
                        }
                    });
                }
            }
            for w in &env.ws.warnings {
                ui.add_space(4.0);
                style::field_note(ui, Led::On, w);
            }
        });
        if let Some(h) = clicked {
            self.sel = Some(h);
            self.raw_doc = h.0;
        }
        if let Some(d) = raw_doc_click {
            self.raw_doc = d;
            self.tab = DetailTab::Raw;
            if self.sel.is_some_and(|s| s.0 != d) {
                self.sel = None;
            }
        }
        if drop.is_some() {
            self.pending_move = drop;
        }
        if let Some((h, a)) = action {
            self.run_host_action(h, a);
        }
    }

    fn unique_name(&self, base: &str) -> String {
        let existing = self.env.as_ref().map(|e| e.ws.all_host_patterns()).unwrap_or_default();
        let mut n = base.to_string();
        let mut i = 2;
        while existing.iter().any(|e| e.eq_ignore_ascii_case(&n)) {
            n = format!("{base}-{i}");
            i += 1;
        }
        n
    }

    pub fn new_host(&mut self) {
        let name = self.unique_name("new-host");
        let doc = self.sel.map(|s| s.0).unwrap_or(self.raw_doc);
        if let Some(env) = self.env.as_mut() {
            let d = &mut env.ws.docs[doc];
            let i = d.cfg.add_block(&name, &[]);
            d.sync_from_cfg();
            env.revalidate();
            self.sel = Some(HostRef(doc, i));
            self.raw_doc = doc;
            self.tab = DetailTab::Form;
            self.set_status(t!("hosts.created", name = name));
        }
    }

    pub fn duplicate_host(&mut self, h: HostRef) {
        let base = format!("{}-copy", self.host_name(h));
        let name = self.unique_name(&base);
        if let Some(env) = self.env.as_mut() {
            let d = &mut env.ws.docs[h.0];
            let i = d.cfg.duplicate_block(h.1, &name);
            d.sync_from_cfg();
            env.revalidate();
            self.sel = Some(HostRef(h.0, i));
            self.set_status(t!("hosts.duplicated", name = name));
        }
    }

    fn host_detail(&mut self, ui: &mut egui::Ui) {
        let pal = Pal::of(ui);
        let Some(env) = self.env.as_ref() else { return };
        let sel = self
            .sel
            .filter(|h| env.ws.docs.get(h.0).is_some_and(|d| h.1 < d.cfg.blocks.len()));
        if let Some(h) = sel {
            self.raw_doc = h.0;
        }
        let doc_i = self.raw_doc.min(env.ws.docs.len().saturating_sub(1));
        let doc_rel = env.ws.docs[doc_i].rel.clone();

        // header: name and location, on the right Form|Raw text and "…"
        let mut action = None;
        let mut force_menu = self.force_menu;
        let mut tab = self.tab;
        ui.horizontal(|ui| {
            match sel {
                Some(h) => {
                    let b = &env.ws.docs[h.0].cfg.blocks[h.1];
                    let line_no = env.ws.docs[h.0].cfg.header_line_no(h.1);
                    two_step_title(
                        ui,
                        &b.display_name(),
                        &t!("hosts.location", file = doc_rel, line = line_no),
                    );
                    for i in env.issues_for(h).iter().filter(|i| i.key.as_deref() == Some("host")) {
                        style::led(ui, led_for(i.severity)).on_hover_text(&i.message);
                    }
                }
                None => two_step_title(ui, &doc_rel, ""),
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(h) = sel {
                    let r = style::icon_btn(ui, Glyph::Dots, true, false).on_hover_text(t!("common.more_actions"));
                    if force_menu {
                        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&r));
                        force_menu = false;
                    }
                    egui::Popup::menu(&r).show(|ui| {
                        ui.set_min_width(220.0);
                        action = self.host_menu(ui, h).map(|a| (h, a));
                    });
                }
                style::segmented(
                    ui,
                    "tabs",
                    &mut tab,
                    &[
                        (DetailTab::Form, t!("hosts.form"), None),
                        (DetailTab::Raw, t!("hosts.raw"), None),
                    ],
                );
            });
        });
        self.force_menu = force_menu;
        self.tab = tab;
        ui.add_space(6.0);
        if let Some((h, a)) = action {
            self.run_host_action(h, a);
        }

        match self.tab {
            DetailTab::Raw => self.raw_editor(ui, doc_i),
            DetailTab::Form => match sel {
                Some(h) => self.host_form(ui, h),
                None => {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(t!("hosts.none_selected")).color(pal.muted));
                    });
                }
            },
        }
    }

    fn raw_editor(&mut self, ui: &mut egui::Ui, doc_i: usize) {
        let pal = Pal::of(ui);
        let Some(env) = self.env.as_mut() else { return };
        let doc = &mut env.ws.docs[doc_i];
        let crlf = doc.raw.contains("\r\n");
        if crlf {
            ui.label(RichText::new(t!("hosts.crlf")).small().color(pal.muted));
        }
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
            let job = highlight(ui, text.as_str(), wrap);
            ui.painter().layout_job(job)
        };
        // The editor shows CRLF as LF; it is restored when writing back.
        let mut buf = if crlf {
            doc.raw.replace("\r\n", "\n")
        } else {
            doc.raw.clone()
        };
        let mut changed = false;
        let h = ui.available_height() - 12.0;
        style::sunken(ui, 10, |ui| {
            egui::ScrollArea::vertical()
                .max_height(h - 24.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let r = ui.add(
                        egui::TextEdit::multiline(&mut buf)
                            .code_editor()
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .desired_rows(24)
                            .layouter(&mut layouter),
                    );
                    changed = r.changed();
                });
        });
        if changed {
            doc.raw = if crlf {
                buf.replace("\r\n", "\n").replace('\n', "\r\n")
            } else {
                buf
            };
            doc.sync_from_raw();
            env.revalidate();
            self.clamp_sel();
        }
    }

    fn host_form(&mut self, ui: &mut egui::Ui, h: HostRef) {
        let pal = Pal::of(ui);
        let Some(env) = self.env.as_ref() else { return };
        let orig = env.ws.docs[h.0].cfg.blocks[h.1].clone();
        let mut b = orig.clone();
        let key_names: Vec<String> = env
            .keys
            .iter()
            .filter(|k| k.has_private())
            .map(|k| k.name.clone())
            .collect();
        let self_names = b.pattern_list();
        let hosts: Vec<String> = env
            .ws
            .concrete_hosts()
            .into_iter()
            .filter(|n| !self_names.contains(n))
            .collect();
        let issues: Vec<(Severity, Option<String>, String)> = env
            .issues_for(h)
            .iter()
            .map(|i| (i.severity, i.key.clone(), i.message.clone()))
            .collect();
        let notes_for = |key: &str| -> Vec<(Severity, String)> {
            issues
                .iter()
                .filter(|(_, k, _)| k.as_deref() == Some(key))
                .map(|(s, _, m)| (*s, m.clone()))
                .collect()
        };
        let inh = |key: &str| inherited(env, h, key).unwrap_or_default();
        let id = (h.0, b.patterns());

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 0,
                    right: 10,
                    top: 0,
                    bottom: 16,
                })
                .show(ui, |ui| {
                    let label_w = 140.0;
                    let field_w = (ui.available_width() - label_w - 60.0).clamp(220.0, 460.0);

                    // field with its notes right below
                    let row = |ui: &mut egui::Ui, b: &mut Block, key: &str, hint: String, width: f32| {
                        label(ui, key);
                        ui.vertical(|ui| {
                            let mut v = b.get(key).unwrap_or_default();
                            if style::field(ui, &mut v, width, &hint).changed() {
                                b.set(key, &v);
                            }
                            for (s, m) in notes_for(&key.to_ascii_lowercase()) {
                                style::field_note(ui, led_for(s), &m);
                            }
                        });
                        ui.end_row();
                    };

                    style::group(ui, |ui| {
                        style::section(ui, t!("hosts.connection"));
                        egui::Grid::new("form_conn")
                            .num_columns(2)
                            .spacing([16.0, 8.0])
                            .min_col_width(label_w)
                            .show(ui, |ui| {
                                row(ui, &mut b, "HostName", inh("hostname"), field_w);
                                row(ui, &mut b, "User", inh("user"), field_w);
                                row(ui, &mut b, "Port", inh("port"), 90.0);
                                label(ui, "ProxyJump");
                                ui.vertical(|ui| {
                                    let mut v = b.get("ProxyJump").unwrap_or_default();
                                    let ph = inh("proxyjump");
                                    if style::combo_field(
                                        ui,
                                        &mut v,
                                        &hosts,
                                        field_w,
                                        if ph.is_empty() { t!("hosts.no_jump") } else { &ph },
                                    )
                                    .changed()
                                    {
                                        b.set("ProxyJump", &v);
                                    }
                                    for (s, m) in notes_for("proxyjump") {
                                        style::field_note(ui, led_for(s), &m);
                                    }
                                });
                                ui.end_row();
                            });
                    });
                    ui.add_space(8.0);

                    style::group(ui, |ui| {
                        style::section(ui, t!("hosts.authentication"));
                        egui::Grid::new("form_auth")
                            .num_columns(2)
                            .spacing([16.0, 8.0])
                            .min_col_width(label_w)
                            .show(ui, |ui| {
                                label(ui, "IdentityFile");
                                ui.vertical(|ui| {
                                    let mut v = b.get("IdentityFile").unwrap_or_default();
                                    let ph = inh("identityfile");
                                    if style::combo_field(
                                        ui,
                                        &mut v,
                                        &key_names,
                                        field_w,
                                        if ph.is_empty() {
                                            t!("hosts.identity_placeholder")
                                        } else {
                                            &ph
                                        },
                                    )
                                    .changed()
                                    {
                                        b.set("IdentityFile", &v);
                                    }
                                    for (s, m) in notes_for("identityfile") {
                                        style::field_note(ui, led_for(s), &m);
                                    }
                                });
                                ui.end_row();
                                for key in ["IdentitiesOnly", "ForwardAgent"] {
                                    label(ui, key);
                                    let cur = b.get(key).unwrap_or_default().to_lowercase();
                                    let mut v = cur.clone();
                                    let std_label = t!("hosts.default_value", value = inh(&key.to_ascii_lowercase()));
                                    let shown = if v.is_empty() { std_label.clone() } else { v.clone() };
                                    style::combo(ui, key, &shown, 150.0, |ui| {
                                        ui.selectable_value(&mut v, String::new(), std_label.as_str());
                                        ui.selectable_value(&mut v, "yes".to_string(), "yes");
                                        ui.selectable_value(&mut v, "no".to_string(), "no");
                                    });
                                    if v != cur {
                                        b.set(key, &v);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                    ui.add_space(8.0);

                    // forwardings (collapsed when empty)
                    let fw: Vec<_> = b
                        .get_all("localforward")
                        .into_iter()
                        .chain(b.get_all("remoteforward"))
                        .collect();
                    style::group(ui, |ui| {
                        egui::CollapsingHeader::new(RichText::new(t!("hosts.forwardings", count = fw.len())).strong())
                            .id_salt(("fw", &id))
                            .default_open(!fw.is_empty())
                            .show(ui, |ui| {
                                let mut remove = None;
                                egui::Grid::new("form_fw")
                                    .num_columns(3)
                                    .spacing([10.0, 8.0])
                                    .show(ui, |ui| {
                                        for (idx, d) in &fw {
                                            ui.add_sized(
                                                [label_w - 10.0, 22.0],
                                                egui::Label::new(RichText::new(&d.key).color(pal.muted)),
                                            );
                                            let mut v = d.value.clone();
                                            if style::field(ui, &mut v, 260.0, t!("hosts.forward_placeholder"))
                                                .changed()
                                            {
                                                b.set_line(*idx, &d.key, &v);
                                            }
                                            if style::small(ui, "×").on_hover_text(t!("common.remove")).clicked() {
                                                remove = Some(*idx);
                                            }
                                            ui.end_row();
                                        }
                                    });
                                if let Some(i) = remove {
                                    b.remove_line(i);
                                }
                                ui.horizontal(|ui| {
                                    if style::small(ui, "+ LocalForward").clicked() {
                                        b.add_line("LocalForward", "8080 localhost:80");
                                    }
                                    if style::small(ui, "+ RemoteForward").clicked() {
                                        b.add_line("RemoteForward", "9000 localhost:9000");
                                    }
                                });
                            });
                    });
                    ui.add_space(8.0);

                    // more options (collapsed when empty), with the note at the very bottom
                    let mut first_seen: Vec<String> = Vec::new();
                    let mut others = Vec::new();
                    for (idx, d) in b.directives() {
                        let k = d.key_lower();
                        if k == "localforward" || k == "remoteforward" {
                            continue;
                        }
                        if FORM_KEYS.contains(&k.as_str()) && !first_seen.contains(&k) {
                            first_seen.push(k);
                            continue;
                        }
                        others.push((idx, d));
                    }
                    let has_notes = !b.notes_text().is_empty();
                    style::group(ui, |ui| {
                        egui::CollapsingHeader::new(
                            RichText::new(t!("hosts.more_options", count = others.len())).strong(),
                        )
                        .id_salt(("more", &id))
                        .default_open(!others.is_empty() || has_notes)
                        .show(ui, |ui| {
                            let mut remove: Option<usize> = None;
                            // Fixed rows instead of a grid: after expanding, a grid gave the fields only their
                            // minimum width (cut-off names, note wrapping vertically).
                            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                            for (idx, d) in &others {
                                ui.horizontal(|ui| {
                                    let mut k = d.key.clone();
                                    let mut v = d.value.clone();
                                    let rk = style::field(ui, &mut k, label_w + 40.0, t!("hosts.option"));
                                    ui.vertical(|ui| {
                                        let rv = style::field(ui, &mut v, field_w - 40.0, t!("hosts.value"));
                                        if (rk.changed()
                                            && k != d.key
                                            && !k.trim().is_empty()
                                            && !k.contains(char::is_whitespace))
                                            || rv.changed()
                                        {
                                            b.set_line(*idx, &k, &v);
                                        }
                                        for (s, m) in notes_for(&d.key_lower()) {
                                            style::field_note(ui, led_for(s), &m);
                                        }
                                    });
                                    if style::small(ui, "×").on_hover_text(t!("hosts.option_remove")).clicked() {
                                        remove = Some(*idx);
                                    }
                                });
                            }
                            ui.horizontal(|ui| {
                                style::field(ui, &mut self.new_opt.0, label_w + 40.0, t!("hosts.option_new"));
                                style::field(ui, &mut self.new_opt.1, field_w - 40.0, t!("hosts.value"));
                                let ok = !self.new_opt.0.trim().is_empty()
                                    && !self.new_opt.0.trim().contains(char::is_whitespace)
                                    && !self.new_opt.1.trim().is_empty();
                                if style::btn(ui, "+", ok, style::Kind::Small)
                                    .on_hover_text(t!("hosts.option_add"))
                                    .clicked()
                                {
                                    b.add_line(self.new_opt.0.trim(), self.new_opt.1.trim());
                                    self.new_opt = (String::new(), String::new());
                                }
                            });
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(label_w + 24.0, 28.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_width(label_w + 24.0);
                                        ui.add_space(8.0);
                                        ui.label(RichText::new(t!("hosts.note")).color(pal.muted))
                                            .on_hover_text(t!("hosts.note_hint"));
                                    },
                                );
                                let mut notes = b.notes_text();
                                if style::multiline(ui, &mut notes, field_w - 40.0, 1, "").changed() {
                                    b.set_notes_text(&notes);
                                }
                            });
                            if let Some(i) = remove {
                                b.remove_line(i);
                            }
                        });
                    });
                });
        });

        if b != orig {
            if let Some(env) = self.env.as_mut() {
                let doc = &mut env.ws.docs[h.0];
                doc.cfg.blocks[h.1] = b;
                doc.sync_from_cfg();
                env.revalidate();
            }
        }
    }
}

/// Displays a shortcut the way the operating system does.
pub fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        t!("common.shortcut_ctrl", key = key)
    }
}
