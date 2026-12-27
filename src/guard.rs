//! Central guard: every file operation of the app passes through here.
//!
//! Anything outside the working folder (or the internal temp folder) is rejected,
//! including attempts via `..` and symlinks.

use crate::t;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardError(pub String);

impl fmt::Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GuardError {}

#[derive(Clone, Debug)]
pub struct Guard {
    workdir: PathBuf,
    workdir_display: PathBuf,
    scratch: Option<PathBuf>,
}

/// Makes a path absolute and resolves `.` and `..` lexically (no file system access).
pub fn normalize(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn comp_strings(p: &Path) -> Vec<String> {
    p.components()
        .filter_map(|c| match c {
            Component::Prefix(pre) => {
                // Windows: treat `\\?\C:` and `C:` as equal.
                let s = pre.as_os_str().to_string_lossy().to_lowercase();
                Some(s.trim_start_matches(r"\\?\").to_string())
            }
            Component::RootDir => None,
            other => Some(other.as_os_str().to_string_lossy().into_owned()),
        })
        .collect()
}

/// `path` is inside `root` (or is `root`), ignoring case.
fn starts_with_ci(path: &Path, root: &Path) -> bool {
    let p = comp_strings(path);
    let r = comp_strings(root);
    r.len() <= p.len()
        && r.iter()
            .zip(p.iter())
            .all(|(a, b)| a.to_lowercase() == b.to_lowercase())
}

fn starts_with_platform(path: &Path, root: &Path) -> bool {
    if cfg!(any(target_os = "linux", target_os = "freebsd")) {
        let p = comp_strings(path);
        let r = comp_strings(root);
        r.len() <= p.len() && r.iter().zip(p.iter()).all(|(a, b)| a == b)
    } else {
        starts_with_ci(path, root)
    }
}

/// Like `fs::canonicalize`, but without the `\\?\` prefix on Windows.
/// Programs such as `ssh.exe` and `explorer.exe` cannot handle that notation.
fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    fs::canonicalize(path).map(plain_path)
}

#[cfg(windows)]
fn plain_path(path: PathBuf) -> PathBuf {
    use std::path::Prefix;
    let is_verbatim_disk = matches!(
        path.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::VerbatimDisk(_))
    );
    // Very long paths only work with the prefix.
    match path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(plain) if is_verbatim_disk && plain.len() < 260 => PathBuf::from(plain),
        _ => path,
    }
}

#[cfg(not(windows))]
fn plain_path(path: PathBuf) -> PathBuf {
    path
}

/// Canonicalizes the longest existing part of the path and appends the rest.
fn canonicalize_lenient(lex: &Path) -> Result<PathBuf, GuardError> {
    let mut existing = lex.to_path_buf();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        match canonicalize(&existing) {
            Ok(mut c) => {
                for part in rest.iter().rev() {
                    c.push(part);
                }
                return Ok(c);
            }
            Err(_) => {
                let name = existing.file_name().map(|n| n.to_os_string());
                match (name, existing.parent()) {
                    (Some(n), Some(parent)) => {
                        rest.push(n);
                        existing = parent.to_path_buf();
                    }
                    _ => return Err(GuardError(t!("guard.unresolvable", path = lex.display()))),
                }
            }
        }
    }
}

impl Guard {
    /// Guard for the working folder.
    pub fn new(workdir: &Path) -> Result<Self, GuardError> {
        let lex = normalize(workdir);
        let canon =
            canonicalize(&lex).map_err(|e| GuardError(t!("guard.workdir_missing", path = lex.display(), error = e)))?;
        if !canon.is_dir() {
            return Err(GuardError(t!("guard.workdir_not_folder", path = lex.display())));
        }
        Ok(Guard {
            workdir: canon,
            workdir_display: lex,
            scratch: None,
        })
    }

    /// Additionally allows an internal temp folder (for `ssh -G` with inlined includes).
    pub fn with_scratch(mut self, scratch: &Path) -> Result<Self, GuardError> {
        fs::create_dir_all(scratch).map_err(|e| GuardError(t!("guard.temp_folder", error = e)))?;
        let c = canonicalize(scratch).map_err(|e| GuardError(t!("guard.temp_folder", error = e)))?;
        self.scratch = Some(c);
        Ok(self)
    }

    pub fn workdir(&self) -> &Path {
        &self.workdir
    }

    /// The working folder as the user selected it (for display).
    pub fn workdir_display(&self) -> &Path {
        &self.workdir_display
    }

    pub fn scratch(&self) -> Option<&Path> {
        self.scratch.as_deref()
    }

    /// Is the path lexically inside the working folder? No file system access.
    pub fn is_inside_lexical(&self, p: &Path) -> bool {
        let lex = normalize(p);
        starts_with_platform(&lex, &self.workdir) || starts_with_platform(&lex, &self.workdir_display)
    }

    /// Checks a path. Relative paths are relative to the working folder.
    /// Returns the canonical path or rejects it.
    pub fn check(&self, p: &Path) -> Result<PathBuf, GuardError> {
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.workdir.join(p)
        };
        let lex = normalize(&abs);
        // Check lexically first, then canonicalize, so nothing outside is ever touched.
        let inside_lex = starts_with_platform(&lex, &self.workdir)
            || starts_with_platform(&lex, &self.workdir_display)
            || self.scratch.as_ref().is_some_and(|s| starts_with_platform(&lex, s));
        if !inside_lex {
            return Err(GuardError(t!("guard.outside", path = lex.display())));
        }
        let canon = canonicalize_lenient(&lex)?;
        let inside = starts_with_platform(&canon, &self.workdir)
            || self.scratch.as_ref().is_some_and(|s| starts_with_platform(&canon, s));
        if !inside {
            return Err(GuardError(t!("guard.symlink_outside", path = lex.display())));
        }
        Ok(canon)
    }

    /// Path relative to the working folder, for display.
    pub fn relative(&self, p: &Path) -> String {
        let c = comp_strings(p);
        for root in [&self.workdir, &self.workdir_display] {
            let r = comp_strings(root);
            if starts_with_platform(p, root) && c.len() >= r.len() {
                return c[r.len()..].join("/");
            }
        }
        p.display().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sshedit-guard-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn confines_to_workdir() {
        let base = tmp("a");
        let home = base.join("home");
        let fake_ssh = home.join(".ssh");
        fs::create_dir_all(&fake_ssh).unwrap();
        let work = base.join("work");
        fs::create_dir_all(&work).unwrap();
        let g = Guard::new(&work).unwrap();
        assert!(g.check(Path::new("config")).is_ok());
        assert!(g.check(&work.join("sub/new.conf")).is_ok());
        assert!(g.check(&fake_ssh.join("config")).is_err());
        assert!(g.check(&base.join("other")).is_err());
        assert!(g.check(Path::new("../home/.ssh/id_rsa")).is_err());
        // upper and lower case
        assert!(g.check(&home.join(".SSH").join("config")).is_err());
        // a .ssh folder is allowed as the working folder
        assert!(Guard::new(&fake_ssh).is_ok());
        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(windows)]
    #[test]
    fn workdir_has_no_verbatim_prefix() {
        let base = tmp("c");
        let g = Guard::new(&base).unwrap();
        assert!(!g.workdir().to_string_lossy().starts_with(r"\\?\"));
        assert!(!g
            .check(Path::new("config"))
            .unwrap()
            .to_string_lossy()
            .starts_with(r"\\?\"));
        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_out_of_workdir() {
        let base = tmp("b");
        let home = base.join("home");
        let fake_ssh = home.join(".ssh");
        fs::create_dir_all(&fake_ssh).unwrap();
        fs::write(fake_ssh.join("id_x"), "dummy").unwrap();
        let work = base.join("work");
        fs::create_dir_all(&work).unwrap();
        std::os::unix::fs::symlink(fake_ssh.join("id_x"), work.join("link")).unwrap();
        std::os::unix::fs::symlink(&base, work.join("up")).unwrap();
        let g = Guard::new(&work).unwrap();
        assert!(g.check(Path::new("link")).is_err());
        assert!(g.check(Path::new("up/home/.ssh/id_x")).is_err());
        assert!(g.check(Path::new("up/elsewhere")).is_err());
        // the working folder itself may be a symlink
        let l = base.join("sshlink");
        std::os::unix::fs::symlink(&fake_ssh, &l).unwrap();
        assert!(Guard::new(&l).is_ok());
        let _ = fs::remove_dir_all(&base);
    }
}
