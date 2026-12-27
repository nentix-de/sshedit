//! Key pairs in the working folder. The content of private keys is never read or shown;
//! all the app knows about them is what `ssh-keygen -l -f` reports.

use crate::fsops;
use crate::guard::Guard;
use crate::t;
use crate::tools::{self, Fingerprint, Tools};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct KeyWarning {
    /// About file permissions (otherwise about missing or unreadable files)
    pub permissions: bool,
    pub message: String,
}

impl KeyWarning {
    pub fn files(message: impl Into<String>) -> Self {
        KeyWarning {
            permissions: false,
            message: message.into(),
        }
    }

    #[cfg(unix)]
    fn permissions(message: impl Into<String>) -> Self {
        KeyWarning {
            permissions: true,
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct KeyInfo {
    pub name: String,
    pub private_path: Option<PathBuf>,
    pub pub_path: Option<PathBuf>,
    pub key_type: String,
    pub bits: Option<u32>,
    pub fingerprint: String,
    pub comment: String,
    pub private_mode: Option<u32>,
    pub pub_mode: Option<u32>,
    pub warnings: Vec<KeyWarning>,
    pub error: Option<String>,
}

impl KeyInfo {
    pub fn has_pub(&self) -> bool {
        self.pub_path.is_some()
    }
    pub fn has_private(&self) -> bool {
        self.private_path.is_some()
    }
}

const SKIP_NAMES: &[&str] = &[
    "config",
    "known_hosts",
    "known_hosts2",
    "known_hosts.old",
    "authorized_keys",
    "authorized_keys2",
    "environment",
    "rc",
];
const SKIP_EXT: &[&str] = &[
    "conf", "bak", "old", "orig", "tmp", "swp", "txt", "md", "json", "log", "sock",
];

fn skip_name(name: &str) -> bool {
    if name.starts_with('.') || SKIP_NAMES.contains(&name) {
        return true;
    }
    if name.starts_with("known_hosts") || name.starts_with("authorized_keys") {
        return true;
    }
    match name.rsplit_once('.') {
        Some((_, ext)) => SKIP_EXT.contains(&ext.to_ascii_lowercase().as_str()),
        None => false,
    }
}

fn read_ssh_string(buf: &[u8], pos: &mut usize) -> Option<Vec<u8>> {
    let len = u32::from_be_bytes(buf.get(*pos..*pos + 4)?.try_into().ok()?) as usize;
    *pos += 4;
    let v = buf.get(*pos..*pos + len)?.to_vec();
    *pos += len;
    Some(v)
}

fn mpint_bits(v: &[u8]) -> u32 {
    let v: Vec<u8> = v.iter().copied().skip_while(|b| *b == 0).collect();
    match v.first() {
        None => 0,
        Some(first) => (v.len() as u32 - 1) * 8 + (8 - first.leading_zeros()),
    }
}

/// Fingerprint of a public key (a line from a `.pub` file), like `ssh-keygen -l`.
pub fn pub_fingerprint(line: &str) -> Option<Fingerprint> {
    let mut parts = line.trim().splitn(3, char::is_whitespace);
    let ktype = parts.next()?;
    let b64 = parts.next()?;
    let comment = parts.next().unwrap_or("").trim().to_string();
    let blob = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let digest = Sha256::digest(&blob);
    let fp = format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest)
    );
    let mut pos = 0;
    let inner_type = String::from_utf8(read_ssh_string(&blob, &mut pos)?).ok()?;
    let (label, bits) = match inner_type.as_str() {
        "ssh-ed25519" => ("ED25519", Some(256)),
        "sk-ssh-ed25519@openssh.com" => ("ED25519-SK", Some(256)),
        "ssh-rsa" => {
            let _e = read_ssh_string(&blob, &mut pos)?;
            let n = read_ssh_string(&blob, &mut pos)?;
            ("RSA", Some(mpint_bits(&n)))
        }
        "ssh-dss" => {
            let p = read_ssh_string(&blob, &mut pos)?;
            ("DSA", Some(mpint_bits(&p)))
        }
        t if t.starts_with("ecdsa-sha2-nistp") => {
            let b = t.trim_start_matches("ecdsa-sha2-nistp").parse().ok();
            ("ECDSA", b)
        }
        t if t.starts_with("sk-ecdsa-sha2-nistp256") => ("ECDSA-SK", Some(256)),
        _ => ("?", None),
    };
    let _ = ktype;
    Some(Fingerprint {
        bits,
        fingerprint: fp,
        comment,
        key_type: label.to_string(),
    })
}

fn perm_warnings(info: &mut KeyInfo) {
    #[cfg(unix)]
    {
        if let Some(m) = info.private_mode {
            if m & 0o077 != 0 {
                info.warnings.push(KeyWarning::permissions(t!(
                    "keys.private_too_open",
                    mode = format!("{m:04o}")
                )));
            }
        }
        if let Some(m) = info.pub_mode {
            if m & 0o022 != 0 {
                info.warnings.push(KeyWarning::permissions(t!(
                    "keys.public_writable",
                    mode = format!("{m:04o}")
                )));
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = &info;
    }
}

/// Hint for Windows, where permissions are controlled by ACLs.
pub fn platform_perm_hint() -> Option<&'static str> {
    if cfg!(windows) {
        Some(t!("keys.acl_hint"))
    } else {
        None
    }
}

/// All keys and key pairs directly inside the working folder.
pub fn scan(guard: &Guard, tools: &Tools) -> Vec<KeyInfo> {
    let Ok(entries) = fsops::read_dir(guard, guard.workdir()) else {
        return Vec::new();
    };
    let files: Vec<(String, PathBuf)> = entries
        .into_iter()
        .filter(|p| fsops::is_file(guard, p))
        .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), p)))
        .collect();
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    let mut keys: Vec<KeyInfo> = Vec::new();

    for (name, path) in &files {
        if name.starts_with('.') || name.ends_with("-cert.pub") {
            continue;
        }
        if let Some(stem) = name.strip_suffix(".pub") {
            // key pair, or public key only
            let mut k = KeyInfo {
                name: stem.to_string(),
                pub_path: Some(path.clone()),
                pub_mode: fsops::mode_of(guard, path),
                ..Default::default()
            };
            if names.contains(&stem) {
                let pp = guard.workdir().join(stem);
                k.private_mode = fsops::mode_of(guard, &pp);
                k.private_path = Some(pp);
            }
            let fp = match tools.ssh_keygen {
                Some(_) => tools::keygen_fingerprint(tools, guard, path).or_else(|e| {
                    fsops::read_to_string(guard, path)
                        .ok()
                        .and_then(|t| pub_fingerprint(&t))
                        .ok_or(e)
                }),
                None => fsops::read_to_string(guard, path)
                    .map_err(|e| e.to_string())
                    .and_then(|t| pub_fingerprint(&t).ok_or_else(|| t!("keys.invalid_public").into())),
            };
            match fp {
                Ok(f) => {
                    k.key_type = f.key_type;
                    k.bits = f.bits;
                    k.fingerprint = f.fingerprint;
                    k.comment = f.comment;
                }
                Err(e) => k.error = Some(e),
            }
            perm_warnings(&mut k);
            keys.push(k);
        } else if !skip_name(name) && !names.contains(&format!("{name}.pub").as_str()) {
            // Possibly a private key without .pub: only `ssh-keygen -l` may look at it.
            if tools.ssh_keygen.is_none() {
                continue;
            }
            if let Ok(f) = tools::keygen_fingerprint(tools, guard, path) {
                let mut k = KeyInfo {
                    name: name.clone(),
                    private_path: Some(path.clone()),
                    private_mode: fsops::mode_of(guard, path),
                    key_type: f.key_type,
                    bits: f.bits,
                    fingerprint: f.fingerprint,
                    comment: f.comment,
                    ..Default::default()
                };
                perm_warnings(&mut k);
                k.warnings.push(KeyWarning::files(t!("keys.pub_missing")));
                keys.push(k);
            }
        }
    }
    keys.sort_by_key(|k| k.name.to_lowercase());
    keys
}

/// Content of the `.pub` file (public, may go to the clipboard).
pub fn public_key_text(guard: &Guard, key: &KeyInfo) -> Result<String, String> {
    let p = key.pub_path.as_ref().ok_or_else(|| t!("keys.no_pub").to_string())?;
    Ok(fsops::read_to_string(guard, p)?.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a public key line from placeholder bytes (not a real key).
    fn pub_line(key_type: &str, fields: &[&[u8]], comment: &str) -> String {
        let mut blob = Vec::new();
        for f in std::iter::once(&key_type.as_bytes()).chain(fields) {
            blob.extend_from_slice(&(f.len() as u32).to_be_bytes());
            blob.extend_from_slice(f);
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(blob);
        format!("{key_type} {b64} {comment}")
    }

    #[test]
    fn fingerprints_of_public_keys() {
        let f = pub_fingerprint(&pub_line("ssh-ed25519", &[&[7; 32]], "example@test")).unwrap();
        assert_eq!(f.key_type, "ED25519");
        assert_eq!(f.bits, Some(256));
        assert_eq!(f.comment, "example@test");
        assert!(f.fingerprint.starts_with("SHA256:"));
        // RSA modulus as mpint: leading zero byte, then 384 bytes with the top bit set
        let mut n = vec![0u8];
        n.extend([0xC5; 384]);
        let f = pub_fingerprint(&pub_line("ssh-rsa", &[&[1, 0, 1], &n], "")).unwrap();
        assert_eq!(f.key_type, "RSA");
        assert_eq!(f.bits, Some(3072));
    }

    #[test]
    fn skip_rules() {
        assert!(skip_name("config"));
        assert!(skip_name("known_hosts"));
        assert!(skip_name("x.conf"));
        assert!(!skip_name("id_ed25519"));
    }
}
