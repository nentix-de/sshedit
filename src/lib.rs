//! sshedit core library (parser, guard, file operations, keys, known_hosts).

pub mod defaultdir;
pub mod fsops;
pub mod guard;
pub mod i18n;
pub mod icon;
pub mod keys;
pub mod knownhosts;
pub mod settings;
pub mod sshconfig;
pub mod tools;
pub mod validate;
pub mod workspace;

#[cfg(test)]
mod integration_tests {
    use crate::guard::Guard;
    use crate::workspace::Workspace;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// Copies the fixtures to a temp folder (tests never write to the originals).
    fn copy_fixtures(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("sshedit-it-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        fs::create_dir_all(home.join(".ssh")).unwrap();
        let work = base.join("work");
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("fixtures")
                .join("ssh"),
            &work,
        );
        // Placeholders instead of keys: the checks only need the files to exist.
        for name in ["example_ed25519", "example_alt", "example_rsa"] {
            fs::write(work.join(name), "placeholder, not a key\n").unwrap();
        }
        (base, home, work)
    }

    fn copy_dir(src: &Path, dst: &Path) {
        fs::create_dir_all(dst).unwrap();
        for e in fs::read_dir(src).unwrap() {
            let e = e.unwrap();
            let t = dst.join(e.file_name());
            if e.path().is_dir() {
                copy_dir(&e.path(), &t);
            } else {
                fs::copy(e.path(), t).unwrap();
            }
        }
    }

    #[test]
    fn workspace_loads_includes_and_roundtrips() {
        let (base, _home, work) = copy_fixtures("ws");
        let g = Guard::new(&work).unwrap();
        let ws = Workspace::load(&g);
        assert_eq!(ws.docs.len(), 2, "{:?}", ws.warnings);
        assert_eq!(ws.docs[1].rel, "config.d/extra.conf");
        for d in &ws.docs {
            assert_eq!(&d.cfg.serialize(), d.original.as_ref().unwrap());
            assert!(!d.dirty());
        }
        // saving without changes keeps the file byte-identical
        let stamp = crate::fsops::new_backup_stamp(&g);
        for d in &ws.docs {
            crate::fsops::save_with_backup(&g, &d.path, d.cfg.serialize().as_bytes(), &stamp).unwrap();
        }
        assert_eq!(
            fs::read(work.join("config")).unwrap(),
            fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ssh/config")).unwrap()
        );
        let flat = ws.flatten(&g);
        assert!(flat.contains("Host mirror-b"));
        assert!(!flat.contains("\nInclude "));

        let issues = crate::validate::validate(&g, &ws);
        let msgs: Vec<_> = issues.iter().map(|i| i.message.clone()).collect();
        assert!(
            !msgs.iter().any(|m| m.contains("IdentityFile")),
            "key is in the working folder: {msgs:?}"
        );
        assert!(!msgs.iter().any(|m| m.contains("Unknown option")), "{msgs:?}");
        assert!(!msgs.iter().any(|m| m.contains("ProxyJump")), "{msgs:?}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn validation_finds_problems() {
        let (base, _home, work) = copy_fixtures("val");
        fs::write(
            work.join("config"),
            "Host a\n  Port 70000\n  Frobnicate yes\n  IdentityFile missing_key\n  ProxyJump nowhere\nHost a\n  HostName x\n",
        )
        .unwrap();
        let g = Guard::new(&work).unwrap();
        let ws = Workspace::load(&g);
        let issues = crate::validate::validate(&g, &ws);
        // every warning knows its field (it is shown right next to it)
        for k in ["port", "frobnicate", "identityfile", "proxyjump", "host"] {
            assert!(issues.iter().any(|i| i.key.as_deref() == Some(k)), "{k}");
        }
        let msgs: Vec<_> = issues.into_iter().map(|i| i.message).collect();
        for needle in ["Port", "Unknown option", "does not exist", "unknown host", "Duplicate"] {
            assert!(msgs.iter().any(|m| m.contains(needle)), "{needle}: {msgs:?}");
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn effective_config() {
        let tools = crate::tools::Tools::detect();
        if tools.ssh.is_none() {
            eprintln!("ssh not found, test skipped");
            return;
        }
        let (base, _home, work) = copy_fixtures("eff");
        let g = Guard::new(&work).unwrap().with_scratch(&base.join("scratch")).unwrap();
        let ws = Workspace::load(&g);
        let flat = ws.flatten(&g);
        let out = crate::tools::ssh_effective(&tools, &g, &flat, "database").unwrap();
        assert!(out.contains("hostname 198.51.100.5"), "{out}");
        assert!(out.contains("proxyjump gateway"), "{out}");
        let out = crate::tools::ssh_effective(&tools, &g, &flat, "mirror-b").unwrap();
        assert!(out.contains("port 2200"), "{out}");
        let _ = fs::remove_dir_all(&base);
    }

    /// Keys are only ever created at runtime, in the temp folder.
    #[test]
    fn generates_and_lists_keys() {
        let tools = crate::tools::Tools::detect();
        if tools.ssh_keygen.is_none() {
            eprintln!("ssh-keygen not found, test skipped");
            return;
        }
        let base = std::env::temp_dir().join(format!("sshedit-it-gen-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let g = Guard::new(&base).unwrap();
        let gen = || {
            crate::tools::keygen_generate(
                &tools,
                &g,
                "example_new",
                crate::tools::KeyKind::Ed25519,
                "example@test",
                "",
            )
        };
        gen().unwrap();
        assert!(gen().is_err(), "existing keys are never overwritten");
        let keys = crate::keys::scan(&g, &tools);
        assert_eq!(keys.len(), 1);
        assert_eq!(
            (keys[0].name.as_str(), keys[0].comment.as_str()),
            ("example_new", "example@test")
        );
        assert!(keys[0].has_pub() && keys[0].has_private());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn include_outside_workdir_is_ignored() {
        let (base, home, work) = copy_fixtures("inc");
        fs::write(home.join(".ssh").join("secret.conf"), "Host secret\n").unwrap();
        let abs = home.join(".ssh").join("*.conf");
        fs::write(
            work.join("config"),
            format!("Include \"{}\"\nInclude ../home/.ssh/*\n", abs.display()),
        )
        .unwrap();
        let g = Guard::new(&work).unwrap();
        let ws = Workspace::load(&g);
        assert_eq!(ws.docs.len(), 1);
        assert!(
            !ws.warnings.is_empty(),
            "an include outside the working folder must be reported"
        );
        let _ = fs::remove_dir_all(&base);
    }
}
