//! Loads `config` and all files pulled in by `Include` from the working folder.

use crate::fsops;
use crate::guard::{normalize, Guard};
use crate::sshconfig::{split_lines, wildcard_match_cs, ConfigFile};
use crate::t;
use crate::tools::expand_tilde;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ConfigDoc {
    pub path: PathBuf,
    pub rel: String,
    /// Content on disk; `None` if the file does not exist yet.
    pub original: Option<String>,
    pub cfg: ConfigFile,
    pub raw: String,
    pub error: Option<String>,
}

impl ConfigDoc {
    pub fn from_text(path: PathBuf, rel: String, original: Option<String>) -> Self {
        let text = original.clone().unwrap_or_default();
        ConfigDoc {
            path,
            rel,
            original,
            cfg: ConfigFile::parse(&text),
            raw: text,
            error: None,
        }
    }

    pub fn dirty(&self) -> bool {
        match &self.original {
            Some(o) => *o != self.raw,
            None => !self.raw.is_empty(),
        }
    }

    /// After changes in the form: regenerate the raw text.
    pub fn sync_from_cfg(&mut self) {
        self.raw = self.cfg.serialize();
    }

    /// After changes in the raw text: parse it again.
    pub fn sync_from_raw(&mut self) {
        self.cfg = ConfigFile::parse(&self.raw);
    }

    pub fn revert(&mut self) {
        self.raw = self.original.clone().unwrap_or_default();
        self.sync_from_raw();
    }
}

#[derive(Clone, Debug, Default)]
pub struct Workspace {
    pub docs: Vec<ConfigDoc>,
    pub warnings: Vec<String>,
}

fn has_wild(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

/// Resolves an include pattern (glob) relative to the working folder, always via the guard.
pub fn resolve_include(guard: &Guard, pattern: &str, home: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    let p = expand_tilde(pattern, home);
    let abs = if p.is_absolute() { p } else { guard.workdir().join(p) };
    let abs = normalize(&abs);
    // base = everything before the first component with a wildcard
    let comps: Vec<Component> = abs.components().collect();
    let first_wild = comps.iter().position(|c| has_wild(&c.as_os_str().to_string_lossy()));
    let Some(fw) = first_wild else {
        guard
            .check(&abs)
            .map_err(|e| t!("include.error", pattern = pattern, error = e))?;
        return Ok(if fsops::is_file(guard, &abs) { vec![abs] } else { vec![] });
    };
    let mut base = PathBuf::new();
    for c in &comps[..fw] {
        base.push(c.as_os_str());
    }
    guard
        .check(&base)
        .map_err(|e| t!("include.error", pattern = pattern, error = e))?;
    let mut current = vec![base];
    for (i, c) in comps[fw..].iter().enumerate() {
        let part = c.as_os_str().to_string_lossy().into_owned();
        let last = fw + i + 1 == comps.len();
        let mut next = Vec::new();
        for dir in &current {
            if has_wild(&part) {
                if let Ok(entries) = fsops::read_dir(guard, dir) {
                    for e in entries {
                        let name = e.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        if name.starts_with('.') && !part.starts_with('.') {
                            continue;
                        }
                        if wildcard_match_cs(&part, &name) {
                            next.push(e);
                        }
                    }
                }
            } else {
                next.push(dir.join(&part));
            }
        }
        if !last {
            next.retain(|d| guard.check(d).map(|c| c.is_dir()).unwrap_or(false));
        }
        current = next;
    }
    current.retain(|f| fsops::is_file(guard, f));
    current.sort();
    Ok(current)
}

/// Include values of a file.
pub fn include_patterns(cfg: &ConfigFile) -> Vec<String> {
    cfg.all_directives()
        .into_iter()
        .filter(|d| d.key_lower() == "include")
        .flat_map(|d| d.args())
        .collect()
}

impl Workspace {
    pub fn load(guard: &Guard) -> Workspace {
        let mut ws = Workspace::default();
        let home = dirs::home_dir();
        let main = guard.workdir().join("config");
        let original = if fsops::exists(guard, &main) {
            match fsops::read_to_string(guard, &main) {
                Ok(t) => Some(t),
                Err(e) => {
                    ws.warnings.push(e);
                    None
                }
            }
        } else {
            ws.warnings.push(t!("include.no_config").into());
            None
        };
        ws.docs.push(ConfigDoc::from_text(main, "config".into(), original));
        let mut i = 0;
        while i < ws.docs.len() && ws.docs.len() < 64 {
            let pats = include_patterns(&ws.docs[i].cfg);
            for pat in pats {
                match resolve_include(guard, &pat, home.as_deref()) {
                    Ok(files) => {
                        if files.is_empty() {
                            ws.warnings.push(t!("include.no_match", pattern = pat));
                        }
                        for f in files {
                            let canon = guard.check(&f).unwrap_or(f.clone());
                            if ws
                                .docs
                                .iter()
                                .any(|d| guard.check(&d.path).ok().as_ref() == Some(&canon))
                            {
                                continue;
                            }
                            match fsops::read_to_string(guard, &f) {
                                Ok(t) => {
                                    let rel = guard.relative(&canon);
                                    ws.docs.push(ConfigDoc::from_text(f, rel, Some(t)));
                                }
                                Err(e) => ws.warnings.push(e),
                            }
                        }
                    }
                    Err(e) => ws.warnings.push(e),
                }
            }
            i += 1;
        }
        ws
    }

    pub fn dirty_count(&self) -> usize {
        self.docs.iter().filter(|d| d.dirty()).count()
    }

    /// All host patterns of all files.
    pub fn all_host_patterns(&self) -> Vec<String> {
        self.docs
            .iter()
            .flat_map(|d| d.cfg.blocks.iter())
            .filter(|b| b.kind() == crate::sshconfig::BlockKind::Host)
            .flat_map(|b| b.pattern_list())
            .collect()
    }

    /// Concrete host names (without wildcards).
    pub fn concrete_hosts(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .all_host_patterns()
            .into_iter()
            .filter(|p| !p.contains(['*', '?', '!']))
            .collect();
        v.dedup();
        v
    }

    /// Main configuration with includes inlined (for `ssh -G`;
    /// ssh would otherwise always look for relative includes in `~/.ssh`).
    pub fn flatten(&self, guard: &Guard) -> String {
        let home = dirs::home_dir();
        let mut out = String::new();
        let all = self.docs.iter().map(|d| d.raw.to_lowercase()).collect::<String>();
        if all.contains("usekeychain") && !all.contains("ignoreunknown") {
            out.push_str("IgnoreUnknown UseKeychain\n");
        }
        if let Some(main) = self.docs.first() {
            self.flatten_doc(guard, main, home.as_deref(), 0, &mut out);
        }
        out
    }

    fn flatten_doc(&self, guard: &Guard, doc: &ConfigDoc, home: Option<&Path>, depth: usize, out: &mut String) {
        for l in split_lines(&doc.raw) {
            let d = l.directive();
            if let Some(d) = d.filter(|d| d.key_lower() == "include") {
                out.push_str(&format!("# --- {} (inlined) ---\n", d.value));
                if depth > 15 {
                    continue;
                }
                for pat in d.args() {
                    if let Ok(files) = resolve_include(guard, &pat, home) {
                        for f in files {
                            let c = guard.check(&f).ok();
                            if let Some(sub) = self.docs.iter().find(|x| guard.check(&x.path).ok() == c) {
                                self.flatten_doc(guard, sub, home, depth + 1, out);
                                if !out.ends_with('\n') {
                                    out.push('\n');
                                }
                            }
                        }
                    }
                }
            } else {
                out.push_str(&l.text);
                out.push('\n');
            }
        }
    }
}
