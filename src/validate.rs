//! Validation with hints.

use crate::fsops;
use crate::guard::{normalize, Guard};
use crate::sshconfig::{host_matches, wildcard_match, BlockKind, Directive};
use crate::t;
use crate::tools::expand_tilde;
use crate::workspace::Workspace;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub severity: Severity,
    pub doc: usize,
    pub block: Option<usize>,
    /// Affected option in lower case, e.g. "port"; "host" for the block header.
    pub key: Option<String>,
    pub message: String,
}

pub const KNOWN_OPTIONS: &[&str] = &[
    "host",
    "match",
    "addkeystoagent",
    "addressfamily",
    "batchmode",
    "bindaddress",
    "bindinterface",
    "canonicaldomains",
    "canonicalizefallbacklocal",
    "canonicalizehostname",
    "canonicalizemaxdots",
    "canonicalizepermittedcnames",
    "casignaturealgorithms",
    "certificatefile",
    "challengeresponseauthentication",
    "channeltimeout",
    "checkhostip",
    "ciphers",
    "clearallforwardings",
    "compression",
    "connectionattempts",
    "connecttimeout",
    "controlmaster",
    "controlpath",
    "controlpersist",
    "dynamicforward",
    "enableescapecommandline",
    "enablesshkeysign",
    "escapechar",
    "exitonforwardfailure",
    "fingerprinthash",
    "forkafterauthentication",
    "forwardagent",
    "forwardx11",
    "forwardx11timeout",
    "forwardx11trusted",
    "gatewayports",
    "globalknownhostsfile",
    "gssapiauthentication",
    "gssapidelegatecredentials",
    "hashknownhosts",
    "hostbasedacceptedalgorithms",
    "hostbasedauthentication",
    "hostbasedkeytypes",
    "hostkeyalgorithms",
    "hostkeyalias",
    "hostname",
    "identitiesonly",
    "identityagent",
    "identityfile",
    "ignoreunknown",
    "include",
    "ipqos",
    "kbdinteractiveauthentication",
    "kbdinteractivedevices",
    "kexalgorithms",
    "knownhostscommand",
    "localcommand",
    "localforward",
    "loglevel",
    "logverbose",
    "macs",
    "nohostauthenticationforlocalhost",
    "numberofpasswordprompts",
    "obscurekeystroketiming",
    "passwordauthentication",
    "permitlocalcommand",
    "permitremoteopen",
    "pkcs11provider",
    "port",
    "preferredauthentications",
    "proxycommand",
    "proxyjump",
    "proxyusefdpass",
    "pubkeyacceptedalgorithms",
    "pubkeyacceptedkeytypes",
    "pubkeyauthentication",
    "refuseconnection",
    "rekeylimit",
    "remotecommand",
    "remoteforward",
    "requesttty",
    "requiredrsasize",
    "revokedhostkeys",
    "securitykeyprovider",
    "sendenv",
    "serveralivecountmax",
    "serveraliveinterval",
    "sessiontype",
    "setenv",
    "streamlocalbindmask",
    "streamlocalbindunlink",
    "stricthostkeychecking",
    "syslogfacility",
    "tag",
    "tcpkeepalive",
    "tunnel",
    "tunneldevice",
    "updatehostkeys",
    "user",
    "userknownhostsfile",
    "verifyhostkeydns",
    "versionaddendum",
    "visualhostkey",
    "warnweakcrypto",
    "xauthlocation",
    "usekeychain",
];

pub fn is_known_option(key: &str) -> bool {
    KNOWN_OPTIONS.contains(&key.to_ascii_lowercase().as_str())
}

/// Resolves the target of an IdentityFile value (relative = working folder).
pub fn resolve_identity(guard: &Guard, value: &str, home: Option<&Path>) -> std::path::PathBuf {
    let p = expand_tilde(value, home);
    let abs = if p.is_absolute() { p } else { guard.workdir().join(p) };
    normalize(&abs)
}

fn file_name_of(value: &str) -> String {
    value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(value)
        .trim_end_matches(".pub")
        .to_string()
}

/// Does an IdentityFile value use the key `key_name`? (path or file name)
pub fn identity_refers_to(value: &str, key_name: &str) -> bool {
    file_name_of(value) == key_name
}

fn check_directive(
    guard: &Guard,
    ws: &Workspace,
    d: &Directive,
    ignore: &[String],
    home: Option<&Path>,
    out: &mut Vec<String>,
    sev: &mut Vec<Severity>,
) {
    let k = d.key_lower();
    let mut push = |s: Severity, m: String| {
        sev.push(s);
        out.push(m);
    };
    if !is_known_option(&k) {
        if !ignore.iter().any(|p| wildcard_match(p, &k)) {
            push(Severity::Warning, t!("check.unknown_option", option = d.key));
        }
        return;
    }
    match k.as_str() {
        "port" => {
            let v = d.value_unquoted();
            match v.parse::<u32>() {
                Ok(p) if (1..=65535).contains(&p) => {}
                _ => push(Severity::Error, t!("check.port_range", value = v)),
            }
        }
        "identityfile" => {
            let v = d.value_unquoted();
            if v.eq_ignore_ascii_case("none") || v.is_empty() {
                return;
            }
            if v.contains('%') || v.contains("${") {
                push(Severity::Info, t!("check.identity_placeholder", value = v));
                return;
            }
            let target = resolve_identity(guard, &v, home);
            if !guard.is_inside_lexical(&target) {
                // Paths outside are never read; we only check whether a key with the same name
                // is in the working folder.
                let name = file_name_of(&v);
                if !fsops::exists(guard, &guard.workdir().join(&name)) {
                    push(Severity::Warning, t!("check.identity_outside", name = name, value = v));
                }
            } else if !fsops::exists(guard, &target) {
                push(Severity::Warning, t!("check.identity_missing", value = v));
            }
        }
        "proxyjump" => {
            let v = d.value_unquoted();
            if v.eq_ignore_ascii_case("none") {
                return;
            }
            let concrete = ws.concrete_hosts();
            let blocks: Vec<Vec<String>> = ws
                .docs
                .iter()
                .flat_map(|d| d.cfg.blocks.iter())
                .filter(|b| b.kind() == BlockKind::Host && b.is_pattern())
                .map(|b| b.pattern_list())
                .collect();
            for hop in v.split(',') {
                let h = hop.trim().trim_start_matches("ssh://");
                let h = h.rsplit_once('@').map(|(_, h)| h).unwrap_or(h);
                let h = h.split(':').next().unwrap_or(h);
                if h.is_empty() {
                    continue;
                }
                let known = concrete.iter().any(|c| c.eq_ignore_ascii_case(h))
                    || blocks
                        .iter()
                        .filter(|p| !p.iter().all(|x| x == "*"))
                        .any(|p| host_matches(p, h));
                if !known {
                    push(Severity::Warning, t!("check.jump_unknown", host = h));
                }
            }
        }
        _ => {}
    }
}

pub fn validate(guard: &Guard, ws: &Workspace) -> Vec<Issue> {
    let home = dirs::home_dir();
    let mut issues = Vec::new();
    // collect IgnoreUnknown patterns
    let ignore: Vec<String> = ws
        .docs
        .iter()
        .flat_map(|d| d.cfg.all_directives())
        .filter(|d| d.key_lower() == "ignoreunknown")
        .flat_map(|d| {
            d.value_unquoted()
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .collect::<Vec<_>>()
        })
        .collect();

    for (di, doc) in ws.docs.iter().enumerate() {
        let mut msgs = Vec::new();
        let mut sev = Vec::new();
        let mut keys = Vec::new();
        for d in doc.cfg.preamble_directives() {
            check_directive(guard, ws, &d, &ignore, home.as_deref(), &mut msgs, &mut sev);
            keys.resize(msgs.len(), Some(d.key_lower()));
        }
        for ((m, s), k) in msgs.into_iter().zip(sev).zip(keys) {
            issues.push(Issue {
                severity: s,
                doc: di,
                block: None,
                key: k,
                message: m,
            });
        }
        for (bi, b) in doc.cfg.blocks.iter().enumerate() {
            let mut msgs = Vec::new();
            let mut sev = Vec::new();
            let mut keys = Vec::new();
            for (_, d) in b.directives() {
                check_directive(guard, ws, &d, &ignore, home.as_deref(), &mut msgs, &mut sev);
                keys.resize(msgs.len(), Some(d.key_lower()));
            }
            if b.patterns().trim().is_empty() {
                msgs.push(t!("check.host_unnamed").into());
                sev.push(Severity::Error);
                keys.push(Some("host".into()));
            }
            for ((m, s), k) in msgs.into_iter().zip(sev).zip(keys) {
                issues.push(Issue {
                    severity: s,
                    doc: di,
                    block: Some(bi),
                    key: k,
                    message: m,
                });
            }
        }
    }

    // duplicate host names
    let mut seen: Vec<(String, usize, usize)> = Vec::new();
    for (di, doc) in ws.docs.iter().enumerate() {
        for (bi, b) in doc.cfg.blocks.iter().enumerate() {
            if b.kind() != BlockKind::Host {
                continue;
            }
            for p in b.pattern_list() {
                if p.starts_with('!') {
                    continue;
                }
                for (name, odi, obi) in &seen {
                    if name.eq_ignore_ascii_case(&p) {
                        let other = t!(
                            "check.location",
                            file = ws.docs[*odi].rel,
                            line = ws.docs[*odi].cfg.header_line_no(*obi)
                        );
                        let here = t!("check.location", file = doc.rel, line = doc.cfg.header_line_no(bi));
                        issues.push(Issue {
                            severity: Severity::Warning,
                            doc: di,
                            block: Some(bi),
                            key: Some("host".into()),
                            message: t!("check.duplicate_later", name = p, location = other),
                        });
                        issues.push(Issue {
                            severity: Severity::Warning,
                            doc: *odi,
                            block: Some(*obi),
                            key: Some("host".into()),
                            message: t!("check.duplicate_first", name = p, location = here),
                        });
                    }
                }
                seen.push((p, di, bi));
            }
        }
    }
    issues
}
