#!/usr/bin/env bash
# Builds Jubbio.AppImage around the release binary (`cargo build --release` first). The name is the one the Electron build's
# AppImage had (`Jubbio.AppImage`), because both updaters look for exactly that file.
#
#   LINUXDEPLOY=/path/linuxdeploy-x86_64.AppImage APPIMAGETOOL=/path/appimagetool-x86_64.AppImage \
#     tools/linux/build-appimage.sh <version> [out-dir]
#
# linuxdeploy copies the shared libraries the binary links against into the AppDir (all but the ones every system has: its
# exclude list, which keeps the host's graphics and X11 libraries) and makes the binary find them; appimagetool packs the folder.
#
# Not run on Linux yet from this repository. Before the first release check the result on a clean machine of an older
# distribution (`ldd` inside the AppImage, then start it): the web view (wry/WebKitGTK) is the part most likely to need more.
set -euo pipefail

version="${1:?version}"
out="${2:-release}"
: "${LINUXDEPLOY:?path of linuxdeploy-x86_64.AppImage}"
: "${APPIMAGETOOL:?path of appimagetool-x86_64.AppImage}"

root="$(cd "$(dirname "$0")/../.." && pwd)"
binary="$root/target/release/Jubbio"
[ -f "$binary" ] || { echo "missing $binary (run cargo build --release first)" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
appdir="$work/Jubbio.AppDir"
mkdir -p "$appdir/usr/bin"
install -m 0755 "$binary" "$appdir/usr/bin/Jubbio"

# The tools are AppImages themselves, and CI machines have no FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
export VERSION="$version"
"$LINUXDEPLOY" \
  --appdir "$appdir" \
  --executable "$appdir/usr/bin/Jubbio" \
  --desktop-file "$root/packaging/linux/jubbio.desktop" \
  --icon-file "$root/packaging/linux/jubbio.png" \
  --icon-filename jubbio

mkdir -p "$root/$out"
ARCH=x86_64 "$APPIMAGETOOL" --no-appstream "$appdir" "$root/$out/Jubbio.AppImage"
chmod +x "$root/$out/Jubbio.AppImage"
echo "$root/$out/Jubbio.AppImage"
