# Security

## Reporting a problem

Please report security problems privately: open the [Security tab](https://github.com/nentix-de/sshedit/security) of this repository and choose "Report a vulnerability". Do not open a public issue, and never send private keys.

Fixes are made for the latest version.

## Good to know

- Backups in `.sshedit-backups` are plain copies with the same permissions as the original. They include private keys you deleted in the app.
- When you generate a key with a passphrase, sshedit passes the passphrase to `ssh-keygen` as a command line argument. While that command runs, other programs on your computer may be able to see it. If that matters to you, run `ssh-keygen` in a terminal instead.
- Release downloads are not signed. Compare them with `SHA256SUMS.txt` or build from source.
