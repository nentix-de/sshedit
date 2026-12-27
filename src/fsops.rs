//! File operations, all of them checked by the [`Guard`].
//! Every write is preceded by a backup and happens atomically.

use crate::guard::Guard;
use crate::t;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const BACKUP_DIR: &str = ".sshedit-backups";

pub type Res<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn read_to_string(guard: &Guard, p: &Path) -> Res<String> {
    let c = guard.check(p).map_err(err)?;
    let bytes = fs::read(&c).map_err(|e| format!("{}: {e}", p.display()))?;
    String::from_utf8(bytes).map_err(|_| t!("file.not_utf8", path = p.display()))
}

pub fn exists(guard: &Guard, p: &Path) -> bool {
    guard.check(p).map(|c| c.exists()).unwrap_or(false)
}

pub fn is_file(guard: &Guard, p: &Path) -> bool {
    guard.check(p).map(|c| c.is_file()).unwrap_or(false)
}

pub fn metadata(guard: &Guard, p: &Path) -> Res<fs::Metadata> {
    let c = guard.check(p).map_err(err)?;
    fs::metadata(c).map_err(err)
}

/// Unix mode (e.g. 0o600). `None` on Windows.
pub fn mode_of(guard: &Guard, p: &Path) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata(guard, p).ok().map(|m| m.permissions().mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        let _ = (guard, p);
        None
    }
}

/// Entries of a folder (paths only), checked by the guard.
pub fn read_dir(guard: &Guard, dir: &Path) -> Res<Vec<PathBuf>> {
    let c = guard.check(dir).map_err(err)?;
    let mut v: Vec<PathBuf> = fs::read_dir(c)
        .map_err(err)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    v.sort();
    Ok(v)
}

pub fn create_dir_all(guard: &Guard, dir: &Path) -> Res<PathBuf> {
    let c = guard.check(dir).map_err(err)?;
    fs::create_dir_all(&c).map_err(err)?;
    Ok(c)
}

/// Unique, timestamped folder name for one save operation.
pub fn new_backup_stamp(guard: &Guard) -> String {
    let base = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let root = guard.workdir().join(BACKUP_DIR);
    let mut stamp = base.clone();
    let mut n = 2;
    while exists(guard, &root.join(&stamp)) {
        stamp = format!("{base}_{n}");
        n += 1;
    }
    stamp
}

/// Copies `p` to `<working folder>/.sshedit-backups/<stamp>/<relative path>`.
/// Permissions are kept. Returns `None` if the file does not exist (yet).
pub fn backup(guard: &Guard, p: &Path, stamp: &str) -> Res<Option<PathBuf>> {
    let src = guard.check(p).map_err(err)?;
    if !src.is_file() {
        return Ok(None);
    }
    let rel = guard.relative(&src);
    let mut dest = guard.workdir().join(BACKUP_DIR).join(stamp);
    for part in rel.split('/') {
        dest.push(part);
    }
    if let Some(parent) = dest.parent() {
        create_dir_all(guard, parent)?;
    }
    let dest = guard.check(&dest).map_err(err)?;
    if dest.exists() {
        return Err(t!("file.backup_exists", path = dest.display()));
    }
    fs::copy(&src, &dest).map_err(|e| t!("file.backup_failed", error = e))?;
    let perms = fs::metadata(&src).map_err(err)?.permissions();
    fs::set_permissions(&dest, perms).map_err(err)?;
    Ok(Some(dest))
}

/// Deletes exactly one file (never a folder, never recursively). It is first copied to
/// `.sshedit-backups/<stamp>/` so that it can be restored.
pub fn remove_file_with_backup(guard: &Guard, p: &Path, stamp: &str) -> Res<Option<PathBuf>> {
    let target = guard.check(p).map_err(err)?;
    let md = fs::symlink_metadata(&target).map_err(err)?;
    if !md.file_type().is_file() {
        return Err(t!("file.not_regular", path = target.display()));
    }
    let b = backup(guard, &target, stamp)?;
    fs::remove_file(&target).map_err(|e| t!("file.delete_failed", error = e))?;
    Ok(b)
}

/// Permissions for newly created files: 0600 on Unix, the system default elsewhere.
fn new_file_permissions() -> Option<fs::Permissions> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Some(fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Atomic write: temporary file in the same folder, then rename.
/// An existing file keeps its permissions (new files: 0600 on Unix).
pub fn atomic_write(guard: &Guard, p: &Path, bytes: &[u8]) -> Res<()> {
    let target = guard.check(p).map_err(err)?;
    let parent = target
        .parent()
        .ok_or_else(|| t!("file.no_parent").to_string())?
        .to_path_buf();
    let name = target
        .file_name()
        .ok_or_else(|| t!("file.no_name").to_string())?
        .to_string_lossy()
        .into_owned();
    let tmp = parent.join(format!(".{name}.sshedit-tmp-{}", std::process::id()));
    let tmp = guard.check(&tmp).map_err(err)?;
    let old_perms = fs::metadata(&target).ok().map(|m| m.permissions());

    let result = (|| -> Res<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| t!("file.temp_failed", error = e))?;
        f.write_all(bytes).map_err(err)?;
        f.sync_all().map_err(err)?;
        drop(f);
        if let Some(perm) = old_perms.or_else(new_file_permissions) {
            fs::set_permissions(&tmp, perm).map_err(err)?;
        }
        // std::fs::rename replaces existing files on Windows too (MOVEFILE_REPLACE_EXISTING).
        fs::rename(&tmp, &target).map_err(|e| t!("file.rename_failed", error = e))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Backup plus atomic write. Returns the backup path if the file already existed.
pub fn save_with_backup(guard: &Guard, p: &Path, bytes: &[u8], stamp: &str) -> Res<Option<PathBuf>> {
    let b = backup(guard, p, stamp)?;
    atomic_write(guard, p, bytes)?;
    Ok(b)
}

#[derive(Debug, Clone)]
pub struct BackupSet {
    pub stamp: String,
    pub dir: PathBuf,
    pub files: Vec<String>,
}

/// All backups, newest first.
pub fn list_backups(guard: &Guard) -> Vec<BackupSet> {
    let root = guard.workdir().join(BACKUP_DIR);
    let mut out = Vec::new();
    let Ok(dirs) = read_dir(guard, &root) else {
        return out;
    };
    for d in dirs {
        if !d.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        collect_files(guard, &d, &d, &mut files);
        out.push(BackupSet {
            stamp: d.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            dir: d,
            files,
        });
    }
    out.sort_by(|a, b| b.stamp.cmp(&a.stamp));
    out
}

fn collect_files(guard: &Guard, root: &Path, dir: &Path, out: &mut Vec<String>) {
    if let Ok(entries) = read_dir(guard, dir) {
        for e in entries {
            if e.is_dir() {
                collect_files(guard, root, &e, out);
            } else if let Ok(rel) = e.strip_prefix(root) {
                out.push(
                    rel.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_and_atomic_write() {
        let base = std::env::temp_dir().join(format!("sshedit-fsops-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        fs::create_dir_all(home.join(".ssh")).unwrap();
        let work = base.join("work");
        fs::create_dir_all(work.join("config.d")).unwrap();
        fs::write(work.join("config.d/a.conf"), "Host a\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(work.join("config.d/a.conf"), fs::Permissions::from_mode(0o640)).unwrap();
        }
        let g = Guard::new(&work).unwrap();
        let stamp = new_backup_stamp(&g);
        let b = save_with_backup(&g, Path::new("config.d/a.conf"), b"Host b\n", &stamp)
            .unwrap()
            .unwrap();
        assert_eq!(fs::read_to_string(&b).unwrap(), "Host a\n");
        assert_eq!(fs::read_to_string(work.join("config.d/a.conf")).unwrap(), "Host b\n");
        assert!(b.ends_with(Path::new("config.d").join("a.conf")));
        #[cfg(unix)]
        {
            assert_eq!(mode_of(&g, Path::new("config.d/a.conf")), Some(0o640));
            assert_eq!(mode_of(&g, &b), Some(0o640));
        }
        // no temporary files left behind
        let names: Vec<_> = fs::read_dir(work.join("config.d")).unwrap().collect();
        assert_eq!(names.len(), 1);
        // writing outside the working folder is rejected
        assert!(atomic_write(&g, &home.join(".ssh/config"), b"x").is_err());
        assert!(!home.join(".ssh/config").exists());
        assert_eq!(list_backups(&g).len(), 1);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_file_only_with_backup() {
        let base = std::env::temp_dir().join(format!("sshedit-rm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let work = base.join("work");
        fs::create_dir_all(work.join("sub")).unwrap();
        fs::write(work.join("key"), "k").unwrap();
        fs::write(work.join("sub/inner"), "i").unwrap();
        let g = Guard::new(&work).unwrap();
        let stamp = new_backup_stamp(&g);
        let b = remove_file_with_backup(&g, Path::new("key"), &stamp).unwrap().unwrap();
        assert!(!work.join("key").exists(), "the file is deleted");
        assert_eq!(fs::read_to_string(b).unwrap(), "k", "the copy stays in the backup");
        // folders are never deleted, not even recursively
        assert!(remove_file_with_backup(&g, Path::new("sub"), &stamp).is_err());
        assert!(work.join("sub/inner").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
