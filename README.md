<h1><img src="assets/icon/sshedit.svg" width="36" alt="" align="top"> sshedit</h1>

A small desktop editor for your SSH configuration and keys, for macOS and Windows.

[![Build](https://img.shields.io/github/actions/workflow/status/nentix-de/sshedit/ci.yml?branch=main&style=flat&label=build)](https://github.com/nentix-de/sshedit/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nentix-de/sshedit?style=flat)](https://github.com/nentix-de/sshedit/releases/latest)
[![License: MIT](https://img.shields.io/github/license/nentix-de/sshedit?style=flat)](LICENSE)
![Platforms: macOS and Windows](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-lightgrey?style=flat)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img src="docs/screenshot-light.png" alt="sshedit showing a list of hosts and the connection settings of one host">
</picture>

## Features

- **Hosts:** edit hosts in a form or as raw text, including files pulled in with `Include`. Comments, order and formatting of your file stay as they are.
- **Hints:** unknown options, missing keys, invalid ports, duplicate names and unknown jump hosts are marked right at the field.
- **Keys:** see type, fingerprint and which hosts use a key, copy public keys and generate new ones with `ssh-keygen`.
- **known_hosts:** search entries and remove single ones.
- **Checks:** show the effective configuration of a host (`ssh -G`) or test the connection.
- **Light and dark mode**, in English and German. [More languages are welcome.](CONTRIBUTING.md#adding-a-language)

## How it treats your files

- Before anything is saved, you see the changes and confirm them.
- Every file is copied to `.sshedit-backups` inside your SSH folder before it is changed or deleted. These backups are never cleaned up automatically, and a deleted private key stays there until you remove it.
- sshedit only reads and writes files inside the folder you selected, `~/.ssh` by default.
- The content of private keys is never displayed. The app learns about them only through `ssh-keygen -l`.
- There is no telemetry and no update check. The app itself makes no network connections; only the connection test runs `ssh`, and only when you ask for it.

## Installation

Download the latest version for macOS or Windows from the [releases page](https://github.com/nentix-de/sshedit/releases/latest), or [build it yourself](#building-from-source).

sshedit uses the OpenSSH tools `ssh` and `ssh-keygen`. macOS includes them. On Windows, they are the optional feature "OpenSSH Client".

> [!NOTE]
> The downloads are **not signed** with a paid Apple or Microsoft certificate, so your system warns you the first time. Each release includes `SHA256SUMS.txt`, which lets you check that your download is complete and unchanged. If you prefer not to run unsigned programs, build sshedit from source.

**macOS** (11 or later, Apple Silicon and Intel)

1. Open the downloaded `.dmg` file and drag sshedit onto the Applications folder.
2. Open sshedit from your Applications folder. macOS blocks it the first time.
3. Go to System Settings, then Privacy & Security, scroll down and click **Open Anyway**.

**Windows** (64-bit)

1. Unzip the download and put `sshedit.exe` wherever you like. There is no installer.
2. When SmartScreen appears, click **More info**, then **Run anyway**.

The automated tests pass on Windows, but the app has had little hands-on testing there yet. Please [report problems](https://github.com/nentix-de/sshedit/issues).

## Building from source

You need [Rust](https://rustup.rs) 1.95 or later.

```sh
git clone https://github.com/nentix-de/sshedit.git
cd sshedit
cargo run --release
```

On macOS, `scripts/build-macos-app.sh` creates `dist/sshedit.app`, and `scripts/build-macos-dmg.sh` packs it into a disk image. Linux is not tested.

To try sshedit without touching your own configuration, start it with another folder:

```sh
cargo run --release -- --dir path/to/folder
```

## Contributing

Bug reports, translations and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). sshedit includes the [Inter](https://github.com/rsms/inter) font under the [SIL Open Font License](assets/fonts/LICENSE-Inter.txt). Release downloads contain the licenses of all other components.

sshedit is an independent project and not affiliated with OpenSSH.
