#!/bin/sh
# Builds dist/sshedit.app.
#
#   scripts/build-macos-app.sh              for this Mac
#   scripts/build-macos-app.sh --universal  for Apple Silicon and Intel
set -eu
cd "$(dirname "$0")/.."

export MACOSX_DEPLOYMENT_TARGET=11.0
# Keep local paths (user name, folders) out of the program.
export RUSTFLAGS="--remap-path-prefix=$HOME=home --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$PWD=sshedit"

if [ "${1:-}" = "--universal" ]; then
    targets="aarch64-apple-darwin x86_64-apple-darwin"
else
    targets=$(rustc -vV | sed -n 's/^host: //p')
fi

binaries=""
for target in $targets; do
    cargo build --locked --release --target "$target"
    binaries="$binaries target/$target/release/sshedit"
done

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
app=dist/sshedit.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# shellcheck disable=SC2086
lipo -create $binaries -output "$app/Contents/MacOS/sshedit"
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
cp assets/icon/sshedit.icns LICENSE "$app/Contents/Resources/"
# shellcheck disable=SC2086
python3 scripts/third_party_licenses.py "$app/Contents/Resources/THIRD-PARTY-LICENSES.txt" $targets

# Ad-hoc signature: Apple Silicon refuses to run unsigned programs. This is not a
# Developer ID signature, so macOS still warns about downloaded copies.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "Built $app ($version)"
