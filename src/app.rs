//! App state, actions, window frame (top bar, sidebar, status bar) and dialogs.

use crate::style;
use eframe::egui;
use sshedit::fsops::{self, BackupSet};
use sshedit::guard::Guard;
use sshedit::keys::{self, KeyInfo};
use sshedit::knownhosts::{self, KnownHost};
use sshedit::settings::Settings;
use sshedit::tools::{self, KeyKind, Tools};
use sshedit::validate::{self, Issue, Severity};
use sshedit::workspace::Workspace;
use sshedit::{i18n, t};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Hosts,
    Keys,
    KnownHosts,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DetailTab {
    Form,
    Raw,
}

/// Reference to a block: (file index, block index)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HostRef(pub usize, pub usize);

pub enum Dialog {
    None,
    ConfirmDeleteHost(HostRef, String),
    SaveDiff,
    Output { title: String, text: String, error: bool },
    GenerateKey,
    ConfirmRemoveKnownHost(usize, String),
    ConfirmDeleteKey(String, Vec<PathBuf>),
    ConfirmClose,
    ConfirmSwitchDir(PathBuf),
    About,
    Rename(HostRef),
}

pub struct GenForm {
    pub name: String,
    pub kind: KeyKind,
    pub comment: String,
    pub pass: String,
    pub pass2: String,
    pub error: Option<String>,
}

impl Default for GenForm {
    fn default() -> Self {
        GenForm {
            name: "id_ed25519_new".into(),
            kind: KeyKind::Ed25519,
            comment: "sshedit".into(),
            pass: String::new(),
            pass2: String::new(),
            error: None,
        }
    }
}

/// Location of a backup as shown in messages.
fn backup_folder(stamp: &str) -> String {
    format!("{}/{stamp}", fsops::BACKUP_DIR)
}

/// Everything that belongs to the active working folder.
pub struct Env {
    pub guard: Guard,
    pub ws: Workspace,
    pub keys: Vec<KeyInfo>,
    pub kh_text: Option<String>,
    pub kh: Vec<KnownHost>,
    pub issues: Vec<Issue>,
    pub backups: Vec<BackupSet>,
}

impl Env {
    pub fn open(dir: &Path, tools: &Tools) -> Result<Env, String> {
        let scratch = std::env::temp_dir().join(format!("sshedit-{}", std::process::id()));
        let guard = Guard::new(dir)
            .map_err(|e| e.to_string())?
            .with_scratch(&scratch)
            .map_err(|e| e.to_string())?;
        let ws = Workspace::load(&guard);
        let keys = keys::scan(&guard, tools);
        let mut env = Env {
            guard,
            ws,
            keys,
            kh_text: None,
            kh: Vec::new(),
            issues: Vec::new(),
            backups: Vec::new(),
        };
        env.reload_known_hosts();
        env.revalidate();
        env.backups = fsops::list_backups(&env.guard);
        Ok(env)
    }

    pub fn reload_known_hosts(&mut self) {
        let p = self.guard.workdir().join("known_hosts");
        self.kh_text = if fsops::exists(&self.guard, &p) {
            fsops::read_to_string(&self.guard, &p).ok()
        } else {
            None
        };
        self.kh = self.kh_text.as_deref().map(knownhosts::parse).unwrap_or_default();
    }

    pub fn revalidate(&mut self) {
        self.issues = validate::validate(&self.guard, &self.ws);
    }

    pub fn issues_for(&self, h: HostRef) -> Vec<&Issue> {
        self.issues
            .iter()
            .filter(|i| i.doc == h.0 && i.block == Some(h.1))
            .collect()
    }

    pub fn worst_for(&self, h: HostRef) -> Option<Severity> {
        self.issues_for(h).iter().map(|i| i.severity).max()
    }

    pub fn config_path_display(&self) -> PathBuf {
        self.guard.workdir_display().join("config")
    }
}

pub struct Shot {
    pub path: PathBuf,
    pub frame: u32,
    pub requested: bool,
    pub done: Arc<AtomicBool>,
    pub error: Arc<Mutex<Option<String>>>,
}

pub struct App {
    pub settings: Settings,
    pub shot: Option<Shot>,
    pub tools: Tools,
    pub env: Option<Env>,
    pub env_error: Option<String>,
    pub view: View,
    pub sel: Option<HostRef>,
    pub raw_doc: usize,
    pub tab: DetailTab,
    pub filter: String,
    pub kh_filter: String,
    pub key_sel: Option<usize>,
    pub kh_sel: Option<usize>,
    pub dialog: Dialog,
    pub status: Option<(String, bool)>,
    pub conn: Option<(String, Receiver<Result<String, String>>)>,
    pub gen: GenForm,
    pub new_opt: (String, String),
    pub allow_close: bool,
    pub title: String,
    pub pending_move: Option<(HostRef, HostRef)>,
    /// The status message is an error from saving (the LED may turn red)
    pub status_save_error: bool,
    pub status_since: std::time::Instant,
    pub rename_buf: String,
    pub focus_search: bool,
    /// Screenshots only: show the "…" menu in the detail header opened
    pub force_menu: bool,
    pub ctx: Option<egui::Context>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        dir: Option<PathBuf>,
        shot: Option<PathBuf>,
    ) -> App {
        style::setup_fonts(&cc.egui_ctx);
        style::setup_style(&cc.egui_ctx);
        cc.egui_ctx.set_theme(style::theme_pref(&settings.theme));
        let tools = Tools::detect();
        let mut app = App {
            settings,
            shot: shot.map(|path| Shot {
                path,
                frame: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
                error: Arc::new(Mutex::new(None)),
            }),
            tools,
            env: None,
            env_error: None,
            view: View::Hosts,
            sel: None,
            raw_doc: 0,
            tab: DetailTab::Form,
            filter: String::new(),
            kh_filter: String::new(),
            key_sel: Some(0),
            kh_sel: None,
            dialog: Dialog::None,
            status: None,
            conn: None,
            gen: GenForm::default(),
            new_opt: (String::new(), String::new()),
            allow_close: false,
            title: String::new(),
            pending_move: None,
            status_save_error: false,
            status_since: std::time::Instant::now(),
            rename_buf: String::new(),
            focus_search: false,
            force_menu: false,
            ctx: Some(cc.egui_ctx.clone()),
        };
        let saved = app.settings.workdir.clone();
        let missing = saved.clone().filter(|d| dir.is_none() && !d.is_dir());
        app.open_dir(dir.or(saved.filter(|d| d.is_dir())));
        if let Some(d) = missing {
            app.set_error(t!("workdir.saved_missing", path = d.display()));
        }
        app
    }

    /// Opens a working folder (`~/.ssh` if none is given).
    pub fn open_dir(&mut self, dir: Option<PathBuf>) {
        let dir = dir
            .or_else(sshedit::defaultdir::user_ssh_dir)
            .ok_or_else(|| t!("workdir.default_missing").to_string());
        let result = dir.and_then(|d| Env::open(&d, &self.tools).map(|e| (d, e)));
        match result {
            Ok((_, env)) => {
                self.sel = env
                    .ws
                    .docs
                    .iter()
                    .enumerate()
                    .flat_map(|(di, d)| {
                        d.cfg
                            .blocks
                            .iter()
                            .enumerate()
                            .filter(|(_, b)| !b.is_pattern())
                            .map(move |(bi, _)| HostRef(di, bi))
                    })
                    .next();
                self.raw_doc = 0;
                self.key_sel = if env.keys.is_empty() { None } else { Some(0) };
                self.kh_sel = None;
                self.env = Some(env);
                self.env_error = None;
            }
            Err(e) => {
                self.env_error = Some(e.clone());
                self.set_error(t!("workdir.open_failed", error = e));
            }
        }
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), false));
        self.status_save_error = false;
        self.status_since = std::time::Instant::now();
    }

    pub fn set_error(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), true));
        self.status_save_error = false;
        self.status_since = std::time::Instant::now();
    }

    /// Error while saving. Only here the LED may turn red.
    pub fn set_save_error(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), true));
        self.status_save_error = true;
        self.status_since = std::time::Instant::now();
    }

    /// Renames a host (replaces the patterns in the header line).
    pub fn rename_host(&mut self, h: HostRef, name: &str) {
        if name.trim().is_empty() {
            return;
        }
        if let Some(env) = self.env.as_mut() {
            if let Some(b) = env.ws.docs.get_mut(h.0).and_then(|d| d.cfg.blocks.get_mut(h.1)) {
                b.set_patterns(name);
                env.ws.docs[h.0].sync_from_cfg();
                env.revalidate();
            }
        }
        self.set_status(t!("hosts.renamed", name = name.trim()));
    }

    pub fn dirty_count(&self) -> usize {
        self.env.as_ref().map(|e| e.ws.dirty_count()).unwrap_or(0)
    }

    pub fn save_settings(&mut self) {
        if self.shot.is_none() {
            if let Err(e) = self.settings.save() {
                self.set_error(t!("status.settings_not_saved", error = e));
            }
        }
    }

    /// Switches the language and rebuilds the texts that were created in the old one.
    pub fn change_language(&mut self, code: &str) {
        i18n::set_language(code);
        self.settings.language = code.to_string();
        self.save_settings();
        self.status = None;
        if self.dirty_count() == 0 {
            self.reload();
        } else if let Some(env) = self.env.as_mut() {
            env.keys = keys::scan(&env.guard, &self.tools);
            env.revalidate();
        }
    }

    /// Saves all changed files (backup, then atomic write).
    pub fn save_all(&mut self) {
        let Some(env) = self.env.as_mut() else { return };
        let stamp = fsops::new_backup_stamp(&env.guard);
        let mut saved = 0;
        let mut errors = Vec::new();
        for d in env.ws.docs.iter_mut().filter(|d| d.dirty()) {
            match fsops::save_with_backup(&env.guard, &d.path, d.raw.as_bytes(), &stamp) {
                Ok(_) => {
                    d.original = Some(d.raw.clone());
                    saved += 1;
                }
                Err(e) => errors.push(format!("{}: {e}", d.rel)),
            }
        }
        env.backups = fsops::list_backups(&env.guard);
        if errors.is_empty() {
            self.set_status(t!("status.saved", count = saved, folder = backup_folder(&stamp)));
        } else {
            self.set_save_error(t!("status.save_failed", error = errors.join("; ")));
        }
    }

    pub fn discard_all(&mut self) {
        if let Some(env) = self.env.as_mut() {
            for d in env.ws.docs.iter_mut() {
                d.revert();
            }
            env.revalidate();
        }
        self.clamp_sel();
        self.set_status(t!("status.discarded"));
    }

    pub fn reload(&mut self) {
        let dir = self.env.as_ref().map(|e| e.guard.workdir_display().to_path_buf());
        let keep = (self.sel, self.view);
        self.open_dir(dir);
        self.sel = keep.0;
        self.view = keep.1;
        self.clamp_sel();
        self.set_status(t!("status.reloaded"));
    }

    pub fn clamp_sel(&mut self) {
        if let (Some(HostRef(d, b)), Some(env)) = (self.sel, self.env.as_ref()) {
            let ok = env.ws.docs.get(d).is_some_and(|doc| b < doc.cfg.blocks.len());
            if !ok {
                self.sel = None;
            }
        }
        if let Some(env) = self.env.as_ref() {
            if self.raw_doc >= env.ws.docs.len() {
                self.raw_doc = 0;
            }
        }
    }

    pub fn host_name(&self, h: HostRef) -> String {
        self.env
            .as_ref()
            .and_then(|e| e.ws.docs.get(h.0))
            .and_then(|d| d.cfg.blocks.get(h.1))
            .map(|b| b.pattern_list().first().cloned().unwrap_or_default())
            .unwrap_or_default()
    }

    pub fn ssh_command(&self, host: &str) -> String {
        let p = self
            .env
            .as_ref()
            .map(|e| e.config_path_display().display().to_string())
            .unwrap_or_default();
        let p = if p.contains(' ') { format!("\"{p}\"") } else { p };
        format!("ssh -F {p} {host}")
    }

    pub fn show_effective(&mut self, host: &str) {
        let Some(env) = self.env.as_ref() else { return };
        let flat = env.ws.flatten(&env.guard);
        let note = if env.ws.dirty_count() > 0 {
            format!("\n{}", t!("hosts.effective_unsaved"))
        } else {
            String::new()
        };
        self.dialog = match tools::ssh_effective(&self.tools, &env.guard, &flat, host) {
            Ok(out) => Dialog::Output {
                title: t!("hosts.effective_title", host = host) + &note,
                text: out,
                error: false,
            },
            Err(e) => Dialog::Output {
                title: format!("ssh -G {host}"),
                text: e,
                error: true,
            },
        };
    }

    pub fn start_conn_test(&mut self, host: &str) {
        let Some(env) = self.env.as_ref() else { return };
        if self.conn.is_some() {
            return;
        }
        let flat = env.ws.flatten(&env.guard);
        let guard = env.guard.clone();
        let tools = self.tools.clone();
        let h = host.to_string();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(tools::ssh_test(&tools, &guard, &flat, &h));
        });
        self.conn = Some((host.to_string(), rx));
        self.set_status(t!("hosts.test_running", host = host));
    }

    pub(crate) fn poll_conn(&mut self, ctx: &egui::Context) {
        if let Some((host, rx)) = &self.conn {
            match rx.try_recv() {
                Ok(res) => {
                    let host = host.clone();
                    self.conn = None;
                    let (text, error) = match res {
                        Ok(t) => (t, false),
                        Err(e) => (e, true),
                    };
                    self.dialog = Dialog::Output {
                        title: t!("hosts.test_title", host = host),
                        text,
                        error,
                    };
                    self.status = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                }
                Err(_) => self.conn = None,
            }
        }
    }

    pub(crate) fn screenshot_tick(&mut self, ctx: &egui::Context) {
        let Some(s) = self.shot.as_mut() else { return };
        ctx.request_repaint();
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        s.frame += 1;
        if s.frame >= 120 && !s.requested {
            s.requested = true;
            let path = s.path.clone();
            let done = s.done.clone();
            let err = s.error.clone();
            let c2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for px in &img.pixels {
                    bytes.extend_from_slice(&[px.r(), px.g(), px.b(), 255]);
                }
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8) {
                    *err.lock().unwrap() = Some(e.to_string());
                }
                done.store(true, Ordering::SeqCst);
                c2.request_repaint();
            });
        }
        if s.done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if s.frame > 3000 {
            *s.error.lock().unwrap() = Some("No image received".into());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(crate) fn handle_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && self.shot.is_none()
            && !self.allow_close
            && self.dirty_count() > 0
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Dialog::ConfirmClose;
        }
    }

    pub(crate) fn update_title(&mut self, ctx: &egui::Context) {
        let path = self
            .env
            .as_ref()
            .map(|e| e.guard.workdir_display().display().to_string())
            .unwrap_or_else(|| t!("workdir.none").into());
        let dirty = if self.dirty_count() > 0 { " •" } else { "" };
        let t = format!("sshedit — {path}{dirty}");
        if t != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.title = t;
        }
        if self.shot.is_none() {
            if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
                self.settings.window_size = Some([r.width(), r.height()]);
            }
        }
    }

    // ---------------------------------------------------------------- Actions

    pub fn delete_host(&mut self, h: HostRef) {
        if let Some(env) = self.env.as_mut() {
            if let Some(doc) = env.ws.docs.get_mut(h.0) {
                if h.1 < doc.cfg.blocks.len() {
                    doc.cfg.remove_block(h.1);
                    doc.sync_from_cfg();
                }
            }
            env.revalidate();
        }
        self.sel = None;
        self.set_status(t!("hosts.deleted"));
    }

    pub fn delete_key(&mut self, name: String, files: Vec<PathBuf>) {
        let Some(env) = self.env.as_mut() else { return };
        let stamp = fsops::new_backup_stamp(&env.guard);
        let mut errors = Vec::new();
        for f in &files {
            if let Err(e) = fsops::remove_file_with_backup(&env.guard, f, &stamp) {
                errors.push(e);
            }
        }
        env.keys = keys::scan(&env.guard, &self.tools);
        env.backups = fsops::list_backups(&env.guard);
        env.revalidate();
        self.key_sel = if env.keys.is_empty() { None } else { Some(0) };
        if errors.is_empty() {
            self.set_status(t!("keys.deleted", name = name, folder = backup_folder(&stamp)));
        } else {
            self.set_save_error(errors.join("\n"));
        }
    }

    pub fn remove_known_host(&mut self, line: usize) {
        let Some(env) = self.env.as_mut() else { return };
        let Some(text) = env.kh_text.clone() else { return };
        let new = knownhosts::remove_line(&text, line);
        let path = env.guard.workdir().join("known_hosts");
        let stamp = fsops::new_backup_stamp(&env.guard);
        match fsops::save_with_backup(&env.guard, &path, new.as_bytes(), &stamp) {
            Ok(_) => {
                env.reload_known_hosts();
                env.backups = fsops::list_backups(&env.guard);
                self.kh_sel = None;
                self.set_status(t!("known_hosts.removed", folder = backup_folder(&stamp)));
            }
            Err(e) => self.set_save_error(t!("known_hosts.remove_failed", error = e)),
        }
    }

    pub fn generate_key(&mut self) {
        if self.gen.pass != self.gen.pass2 {
            self.gen.error = Some(t!("keys.passphrase_mismatch").into());
            return;
        }
        let Some(env) = self.env.as_mut() else { return };
        match tools::keygen_generate(
            &self.tools,
            &env.guard,
            &self.gen.name,
            self.gen.kind,
            &self.gen.comment,
            &self.gen.pass,
        ) {
            Ok(p) => {
                env.keys = keys::scan(&env.guard, &self.tools);
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.key_sel = env.keys.iter().position(|k| k.name == name);
                self.gen = GenForm::default();
                self.dialog = Dialog::None;
                env.revalidate();
                self.set_status(t!("keys.created", name = name));
            }
            Err(e) => self.gen.error = Some(e),
        }
    }

    pub fn switch_dir(&mut self, dir: Option<PathBuf>) {
        let before = self.env.as_ref().map(|e| e.guard.workdir_display().to_path_buf());
        self.env_error = None;
        let had = self.env.take();
        self.open_dir(dir.clone());
        if self.env_error.is_some() {
            // keep the previous folder
            if had.is_some() {
                self.env = had;
            }
            return;
        }
        let _ = before;
        self.settings.workdir = dir;
        self.save_settings();
        self.set_status(t!("status.switched_dir"));
    }

    /// Folder dialog for switching the working folder.
    pub fn pick_dir(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title(t!("workdir.choose_title"))
            .pick_folder()
        {
            self.request_switch_dir(dir);
        }
    }

    pub fn request_switch_dir(&mut self, dir: PathBuf) {
        if self.dirty_count() > 0 {
            self.dialog = Dialog::ConfirmSwitchDir(dir);
        } else {
            self.switch_dir(Some(dir));
        }
    }

    pub fn apply_pending_move(&mut self) {
        let Some((src, dst)) = self.pending_move.take() else {
            return;
        };
        if src == dst {
            return;
        }
        let Some(env) = self.env.as_mut() else { return };
        let new_ref = if src.0 == dst.0 {
            let doc = &mut env.ws.docs[src.0];
            doc.cfg.move_block(src.1, dst.1);
            doc.sync_from_cfg();
            HostRef(src.0, dst.1.min(doc.cfg.blocks.len() - 1))
        } else {
            let b = env.ws.docs[src.0].cfg.blocks.remove(src.1);
            env.ws.docs[src.0].sync_from_cfg();
            let idx = env.ws.docs[dst.0].cfg.insert_block(dst.1, b);
            env.ws.docs[dst.0].sync_from_cfg();
            HostRef(dst.0, idx)
        };
        env.revalidate();
        self.sel = Some(new_ref);
        self.set_status(t!("status.reordered"));
    }

    pub fn open_in_file_manager(&mut self, p: &Path) {
        let Some(env) = self.env.as_ref() else { return };
        let checked = match env.guard.check(p) {
            Ok(c) => c,
            Err(e) => {
                self.set_error(e.to_string());
                return;
            }
        };
        let prog = if cfg!(target_os = "macos") {
            "open"
        } else if cfg!(windows) {
            "explorer"
        } else {
            "xdg-open"
        };
        if let Err(e) = std::process::Command::new(prog).arg(&checked).spawn() {
            self.set_error(t!("workdir.reveal_failed", error = e));
        }
    }
}
