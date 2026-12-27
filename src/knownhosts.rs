//! Reads known_hosts and removes single entries without touching anything else.

use crate::sshconfig::{join_lines, split_lines};
use crate::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownHost {
    /// Index of the line in the file (0-based)
    pub line: usize,
    pub marker: Option<String>,
    pub hosts: String,
    pub hashed: bool,
    pub key_type: String,
    pub key: String,
    pub comment: String,
}

impl KnownHost {
    pub fn hosts_display(&self) -> String {
        if self.hashed {
            t!("known_hosts.hashed").to_string()
        } else {
            self.hosts.replace(',', ", ")
        }
    }
    pub fn short_key(&self) -> String {
        short_key(&self.key)
    }
}

pub fn short_key(k: &str) -> String {
    let chars: Vec<char> = k.chars().collect();
    if chars.len() <= 24 {
        return k.to_string();
    }
    let head: String = chars[..12].iter().collect();
    let tail: String = chars[chars.len() - 10..].iter().collect();
    format!("{head}…{tail}")
}

pub fn parse(text: &str) -> Vec<KnownHost> {
    let mut out = Vec::new();
    for (i, l) in split_lines(text).iter().enumerate() {
        let t = l.text.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut tok = t.split_whitespace();
        let mut first = tok.next().unwrap_or("");
        let mut marker = None;
        if first.starts_with('@') {
            marker = Some(first.to_string());
            first = tok.next().unwrap_or("");
        }
        let key_type = tok.next().unwrap_or("").to_string();
        let key = tok.next().unwrap_or("").to_string();
        let comment = tok.collect::<Vec<_>>().join(" ");
        out.push(KnownHost {
            line: i,
            marker,
            hosts: first.to_string(),
            hashed: first.starts_with("|1|"),
            key_type,
            key,
            comment,
        });
    }
    out
}

/// Removes exactly one line; everything else stays byte-identical.
pub fn remove_line(text: &str, line: usize) -> String {
    let mut lines = split_lines(text);
    if line < lines.len() {
        let removed = lines.remove(line);
        if removed.eol.is_empty() {
            if let Some(prev) = lines.last_mut() {
                prev.eol.clear();
            }
        }
    }
    join_lines(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_remove() {
        let t = include_str!("../tests/fixtures/ssh/known_hosts");
        let e = parse(t);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].hosts, "web,192.0.2.10");
        assert_eq!(e[0].key_type, "ssh-ed25519");
        let r = remove_line(t, e[0].line);
        assert_eq!(parse(&r).len(), 1);
        assert!(r.starts_with("gateway.example.com"));
        let h = parse("|1|abc=|def= ssh-rsa AAAA\r\n@revoked x ssh-ed25519 BBBB c\r\n");
        assert!(h[0].hashed);
        assert_eq!(h[0].hosts_display(), "hashed");
        assert_eq!(h[1].marker.as_deref(), Some("@revoked"));
        assert_eq!(remove_line("a\r\nb\r\nc", 2), "a\r\nb");
        assert_eq!(remove_line("a\r\nb\r\nc\r\n", 1), "a\r\nc\r\n");
    }
}
