#!/bin/sh
# Packs dist/sshedit.app into dist/sshedit.dmg, the installation window for macOS.
# Run scripts/build-macos-app.sh first.
set -eu
cd "$(dirname "$0")/.."

test -d dist/sshedit.app || { echo "dist/sshedit.app is missing, run scripts/build-macos-app.sh first" >&2; exit 1; }
if [ ! -x target/dmg-tools/bin/dmgbuild ]; then
    python3 -m venv target/dmg-tools
    target/dmg-tools/bin/pip install --quiet --disable-pip-version-check dmgbuild==2.0.0
fi
rm -f dist/sshedit.dmg
target/dmg-tools/bin/dmgbuild -s packaging/macos/dmg.py sshedit dist/sshedit.dmg
echo "Built dist/sshedit.dmg"
