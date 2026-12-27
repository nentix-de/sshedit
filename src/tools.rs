//! Calls to `ssh` and `ssh-keygen` (found via PATH).

use crate::fsops;
use crate::guard::Guard;
use crate::t;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub ssh: Option<PathBuf>,
    pub ssh_keygen: Option<PathBuf>,
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let c = dir.join(&exe);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    #[cfg(windows)]
    {
        // OpenSSH client that ships with Windows
        if let Some(root) = std::env::var_os("SystemRoot") {
            let c = PathBuf::from(root).join("System32").join("OpenSSH").join(&exe);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

impl Tools {
    pub fn detect() -> Tools {
        Tools {
            ssh: find_in_path("ssh"),
            ssh_keygen: find_in_path("ssh-keygen"),
        }
    }
}

fn command(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c.stdin(Stdio::null());
    c
}

fn missing(name: &str) -> String {
    t!("tools.missing", tool = name)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub bits: Option<u32>,
    pub fingerprint: String,
    pub comment: String,
    pub key_type: String,
}

/// Parses a line like `256 SHA256:abc comment with spaces (ED25519)`.
pub fn parse_keygen_l(out: &str) -> Option<Fingerprint> {
    let line = out.lines().find(|l| !l.trim().is_empty())?.trim();
    let (bits, rest) = line.split_once(' ')?;
    let (fp, rest) = match rest.split_once(' ') {
        Some((a, b)) => (a, b),
        None => (rest, ""),
    };
    let (comment, key_type) = match rest.rfind(" (") {
        Some(p) if rest.ends_with(')') => (&rest[..p], &rest[p + 2..rest.len() - 1]),
        _ if rest.starts_with('(') && rest.ends_with(')') => ("", &rest[1..rest.len() - 1]),
        _ => (rest, ""),
    };
    Some(Fingerprint {
        bits: bits.parse().ok(),
        fingerprint: fp.to_string(),
        comment: comment.trim().to_string(),
        key_type: key_type.to_string(),
    })
}

/// `ssh-keygen -l -f <file>`: reports only type, bits, fingerprint and comment.
pub fn keygen_fingerprint(tools: &Tools, guard: &Guard, file: &Path) -> Result<Fingerprint, String> {
    let exe = tools.ssh_keygen.as_ref().ok_or_else(|| missing("ssh-keygen"))?;
    let f = guard.check(file).map_err(|e| e.to_string())?;
    let out = command(exe)
        .arg("-l")
        .arg("-E")
        .arg("sha256")
        .arg("-f")
        .arg(&f)
        .output()
        .map_err(|e| format!("ssh-keygen: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    parse_keygen_l(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| t!("tools.unexpected_output").to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Ed25519,
    Rsa4096,
}

/// Generates a new key, only inside the working folder and never over existing files.
pub fn keygen_generate(
    tools: &Tools,
    guard: &Guard,
    name: &str,
    kind: KeyKind,
    comment: &str,
    passphrase: &str,
) -> Result<PathBuf, String> {
    let exe = tools.ssh_keygen.as_ref().ok_or_else(|| missing("ssh-keygen"))?;
    let name = name.trim();
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':']) || name.ends_with(".pub") {
        return Err(t!("tools.invalid_name").into());
    }
    let path = guard.check(&guard.workdir().join(name)).map_err(|e| e.to_string())?;
    let pub_path = guard
        .check(&guard.workdir().join(format!("{name}.pub")))
        .map_err(|e| e.to_string())?;
    if path.exists() || pub_path.exists() {
        return Err(t!("tools.key_exists", name = name));
    }
    let mut c = command(exe);
    match kind {
        KeyKind::Ed25519 => c.args(["-t", "ed25519", "-a", "100"]),
        KeyKind::Rsa4096 => c.args(["-t", "rsa", "-b", "4096", "-a", "100"]),
    };
    let out = c
        .arg("-C")
        .arg(comment)
        .arg("-N")
        .arg(passphrase)
        .arg("-f")
        .arg(&path)
        .arg("-q")
        .output()
        .map_err(|e| format!("ssh-keygen: {e}"))?;
    if !out.status.success() {
        return Err(t!(
            "tools.keygen_failed",
            error = String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(path)
}

/// Writes the inlined configuration to the internal temp folder.
fn write_scratch_config(guard: &Guard, flattened: &str) -> Result<PathBuf, String> {
    let scratch = guard.scratch().ok_or_else(|| t!("tools.no_temp").to_string())?;
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = scratch.join(format!("effective-{n}.conf"));
    fsops::atomic_write(guard, &p, flattened.as_bytes())?;
    Ok(p)
}

fn run_ssh(
    tools: &Tools,
    guard: &Guard,
    flattened: &str,
    args: &[String],
    host: &str,
) -> Result<(bool, String, String), String> {
    let exe = tools.ssh.as_ref().ok_or_else(|| missing("ssh"))?;
    if host.trim().is_empty() || host.starts_with('-') {
        return Err(t!("tools.invalid_host").into());
    }
    let cfg = write_scratch_config(guard, flattened)?;
    let out = command(exe)
        .args(args)
        .arg("-F")
        .arg(&cfg)
        .arg("--")
        .arg(host)
        .current_dir(guard.workdir())
        .output();
    let _ = std::fs::remove_file(&cfg);
    let out = out.map_err(|e| format!("ssh: {e}"))?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// `ssh -G -F <config> <host>`: shows the effective configuration (no network access).
pub fn ssh_effective(tools: &Tools, guard: &Guard, flattened: &str, host: &str) -> Result<String, String> {
    let (ok, out, err) = run_ssh(tools, guard, flattened, &["-G".into()], host)?;
    if ok {
        Ok(out)
    } else {
        Err(err.trim().to_string())
    }
}

fn test_overrides(guard: &Guard) -> Vec<String> {
    let kh = guard.workdir().join("known_hosts");
    vec![
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "ConnectTimeout=5".into(),
        "-o".into(),
        format!("UserKnownHostsFile=\"{}\"", kh.display()),
        "-o".into(),
        "StrictHostKeyChecking=yes".into(),
        "-o".into(),
        "UpdateHostKeys=no".into(),
        "-o".into(),
        "ControlMaster=no".into(),
        "-o".into(),
        "ControlPath=none".into(),
        "-o".into(),
        "ClearAllForwardings=yes".into(),
    ]
}

pub fn expand_tilde(val: &str, home: Option<&Path>) -> PathBuf {
    if let (Some(rest), Some(h)) = (val.strip_prefix('~'), home) {
        let rest = rest.trim_start_matches(['/', '\\']);
        let mut p = h.to_path_buf();
        for part in rest.split(['/', '\\']).filter(|s| !s.is_empty()) {
            p.push(part);
        }
        p
    } else {
        PathBuf::from(val)
    }
}

/// Connection test, only on request: `ssh -o BatchMode=yes -o ConnectTimeout=5 -F … <host> exit`.
pub fn ssh_test(tools: &Tools, guard: &Guard, flattened: &str, host: &str) -> Result<String, String> {
    let mut args = test_overrides(guard);
    args.push("-T".into());
    let exe = tools.ssh.as_ref().ok_or_else(|| missing("ssh"))?;
    let cfg = write_scratch_config(guard, flattened)?;
    let res = command(exe)
        .args(&args)
        .arg("-F")
        .arg(&cfg)
        .arg("--")
        .arg(host)
        .arg("exit")
        .current_dir(guard.workdir())
        .output();
    let _ = std::fs::remove_file(&cfg);
    let res = res.map_err(|e| format!("ssh: {e}"))?;
    let err = String::from_utf8_lossy(&res.stderr).trim().to_string();
    if res.status.success() {
        Ok(format!(
            "{}{}",
            t!("tools.test_ok"),
            if err.is_empty() {
                String::new()
            } else {
                format!("\n{err}")
            }
        ))
    } else {
        let code = res.status.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into());
        Err(t!("tools.test_failed", code = code) + "\n" + &err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_l() {
        let f = parse_keygen_l("256 SHA256:abc example@test (ED25519)\n").unwrap();
        assert_eq!(f.bits, Some(256));
        assert_eq!(f.fingerprint, "SHA256:abc");
        assert_eq!(f.comment, "example@test");
        assert_eq!(f.key_type, "ED25519");
        let f = parse_keygen_l("3072 SHA256:x a b c (RSA)").unwrap();
        assert_eq!(f.comment, "a b c");
        let f = parse_keygen_l("256 SHA256:x no comment (ED25519)").unwrap();
        assert_eq!(f.comment, "no comment");
    }
}
