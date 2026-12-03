#!/usr/bin/env bash
# Builds Jubbio.app around a release binary (electron-builder's `mac` layout: release/mac-arm64/Jubbio.app, release/mac/Jubbio.app).
#
#   tools/macos/bundle.sh <rust-target> <arch: arm64|x64> <version> [out-dir]
#
# The binary must exist already: `cargo build --release --target <rust-target>`.
set -euo pipefail

target="${1:?rust target, e.g. aarch64-apple-darwin}"
arch="${2:?arch label: arm64 or x64}"
version="${3:?version}"
out="${4:-release}"

root="$(cd "$(dirname "$0")/../.." && pwd)"
binary="$root/target/$target/release/Jubbio"
[ -f "$binary" ] || { echo "missing $binary (run cargo build --release --target $target first)" >&2; exit 1; }

case "$arch" in
  arm64) folder="mac-arm64" ;;
  x64) folder="mac" ;;
  *) echo "unknown arch $arch" >&2; exit 1 ;;
esac

app="$root/$out/$folder/Jubbio.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/Jubbio"
chmod +x "$app/Contents/MacOS/Jubbio"
cp "$root/packaging/macos/icon.icns" "$app/Contents/Resources/JubbioAppIcon.icns"
sed "s/@VERSION@/$version/g" "$root/packaging/macos/Info.plist.in" > "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
plutil -lint "$app/Contents/Info.plist" 2>/dev/null || true
echo "$app"
