# Contributing

Thank you for helping! For larger changes, please open an issue first so we can talk about the idea.

## Reporting a bug

Tell us your operating system, the sshedit version (menu "…", then "About sshedit") and the steps that lead to the problem. **Never post private keys, and replace real host names, user names and addresses** with made-up ones such as `web.example.com`.

## Adding a language

Each language is one file in [`locales/`](locales). No programming needed:

1. Copy `locales/en.json` to a file named after the [language code](https://en.wikipedia.org/wiki/List_of_ISO_639_language_codes), for example `locales/fr.json`.
2. Set `language.name` to the name of the language in that language, for example `Français`.
3. Translate the texts on the right. Leave the keys on the left and placeholders such as `{name}` unchanged.
4. Open a pull request.

The language then appears in the settings automatically. Texts you leave out are shown in English. `cargo test` checks the file for unknown keys and wrong placeholders; it also runs on your pull request.

The built-in font covers Latin, Greek and Cyrillic scripts. Other scripts need an additional font, so please open an issue first.

## Changing code

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

- Interface texts belong in `locales/en.json` and are used with `t!("key")`.
- File access goes through the guard in `src/guard.rs`, which rejects paths outside the selected folder.
- Tests only use temporary folders and made-up values, never `~/.ssh`.
- The icon is defined in `src/icon.rs`, the arrow in the macOS installation window in `examples/icons.rs`. After changing either, run `cargo run --example icons` on macOS.
- Commit messages say what the commit does, for example "Add French translation".

## Publishing a release

For maintainers:

1. Set the version in `Cargo.toml`, run `cargo build`, and update `CHANGELOG.md`.
2. Commit, then push a tag such as `v0.1.0`.
3. GitHub Actions builds the downloads and creates a draft release. Test the downloads, then publish the draft.
