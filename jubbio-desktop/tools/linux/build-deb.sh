#!/usr/bin/env bash
# Builds the Debian package (Jubbio.deb) for Debian, Ubuntu and Linux Mint (21.x "Vanessa"…"Virginia" on Ubuntu
# 22.04, 22.x "Wilma"… on Ubuntu 24.04, LMDE 6 on Debian 12).
#
#   bash tools/linux/build-deb.sh <version> [out-dir] [binary]
#
# The binary defaults to target/release/Jubbio (`cargo build --release`). The package installs:
#   /usr/bin/Jubbio (+ /usr/bin/jubbio)              the app
#   /usr/share/applications/jubbio.desktop           menu entry and the jubbio:// link handler
#   /usr/share/icons/hicolor/*/apps/jubbio.png       icons (Cinnamon, MATE and Xfce menus)
#   /usr/share/metainfo/com.jubbio.Jubbio.metainfo.xml  Software Manager listing
#   /usr/share/jubbio/mods/                          the built-in NylMod (.nmd) and the format notes
#   /usr/share/doc/jubbio/                           copyright, license and third-party notices
set -euo pipefail

version="${1:?usage: build-deb.sh <version> [out-dir] [binary]}"
out="${2:-release}"
binary="${3:-target/release/Jubbio}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid package version: $version" >&2; exit 1; }

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
[[ -x "$binary" ]] || { echo "No built app at $binary (run: cargo build --release)" >&2; exit 1; }
for tool in dpkg-deb dpkg-shlibdeps; do
  command -v "$tool" >/dev/null || { echo "$tool is missing (sudo apt install dpkg-dev)" >&2; exit 1; }
done
mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
payload="$work/payload"

case "$(dpkg --print-architecture 2>/dev/null || uname -m)" in
  amd64 | x86_64) arch=amd64 ;;
  arm64 | aarch64) arch=arm64 ;;
  *) echo "Unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac

install -Dm755 "$binary" "$payload/usr/bin/Jubbio"
ln -s Jubbio "$payload/usr/bin/jubbio"
install -Dm644 packaging/linux/jubbio.desktop "$payload/usr/share/applications/jubbio.desktop"
install -Dm644 packaging/linux/com.jubbio.Jubbio.metainfo.xml "$payload/usr/share/metainfo/com.jubbio.Jubbio.metainfo.xml"
install -Dm644 packaging/linux/jubbio.png "$payload/usr/share/icons/hicolor/256x256/apps/jubbio.png"
# Smaller icons for menus and panels, where an image tool is available (the 256 px one is used otherwise).
if command -v convert >/dev/null; then
  for size in 16 24 32 48 64 128; do
    mkdir -p "$payload/usr/share/icons/hicolor/${size}x${size}/apps"
    convert packaging/linux/jubbio.png -resize "${size}x${size}" "$payload/usr/share/icons/hicolor/${size}x${size}/apps/jubbio.png"
  done
fi
install -Dm644 assets/mods/show-deleted-messages.nmd "$payload/usr/share/jubbio/mods/show-deleted-messages.nmd"
install -Dm644 assets/mods/README.md "$payload/usr/share/jubbio/mods/README.md"

doc="$payload/usr/share/doc/jubbio"
install -Dm644 THIRD_PARTY_NOTICES.md "$doc/THIRD_PARTY_NOTICES.md"
license="$(ls LICENSE ../LICENSE 2>/dev/null | head -n1 || true)"
{
  echo 'Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/'
  echo 'Upstream-Name: Jubbio'
  echo 'Source: https://jubbio.com'
  echo
  echo 'Files: *'
  echo 'Copyright: Jubbio'
  echo 'License: AGPL-3.0'
  echo ' The full text is in /usr/share/doc/jubbio/LICENSE. Third-party components keep their own'
  echo ' licenses, listed in /usr/share/doc/jubbio/THIRD_PARTY_NOTICES.md.'
} > "$doc/copyright"
[[ -n "$license" ]] && install -m644 "$license" "$doc/LICENSE"
printf 'jubbio (%s) stable; urgency=medium\n\n  * Release %s.\n\n -- Jubbio <support@jubbio.com>  %s\n' \
  "$version" "$version" "$(date -R)" | gzip -9n > "$doc/changelog.gz"
chmod 644 "$doc/changelog.gz"

# The shared libraries the binary links (GTK, WebKitGTK, ALSA, PulseAudio, X11, Wayland, …).
mkdir -p "$work/debian"
printf 'Source: jubbio\n\nPackage: jubbio\nArchitecture: any\n' > "$work/debian/control"
deb_deps="$(cd "$work" && dpkg-shlibdeps -O "$payload/usr/bin/Jubbio" 2>/dev/null)"
[[ "$deb_deps" == shlibs:Depends=?* ]] || { echo 'Missing Debian shared library dependencies' >&2; exit 1; }
deb_deps="${deb_deps#shlibs:Depends=}"

mkdir -p "$payload/DEBIAN"
installed_kb="$(du -sk --exclude=DEBIAN "$payload" | cut -f1)"
cat > "$payload/DEBIAN/control" <<EOF
Package: jubbio
Version: $version
Architecture: $arch
Section: net
Priority: optional
Maintainer: Jubbio <support@jubbio.com>
Installed-Size: $installed_kb
Depends: $deb_deps, xdg-utils
Recommends: pulseaudio-utils | pipewire-pulse, libvulkan1, mesa-vulkan-drivers | vulkan-icd, libva2, xdg-desktop-portal-gtk | xdg-desktop-portal, gnome-keyring | kwalletmanager
Suggests: xapp-sn-watcher, v4l-utils
Homepage: https://jubbio.com
Description: Jubbio Desktop App
 Jubbio is a place to talk with your communities and friends: servers,
 channels, direct messages, voice and video, screen sharing and watching
 together. The interface is drawn natively on the GPU.
 .
 Includes the Mod Menu (NylMod .nmd files) and the built-in
 "show deleted messages" mod.
EOF

cat > "$payload/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "configure" ]; then
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
cat > "$payload/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 755 "$payload/DEBIAN/postinst" "$payload/DEBIAN/postrm"
(cd "$payload" && find usr -type f -print0 | sort -z | xargs -0 md5sum) > "$payload/DEBIAN/md5sums"
chmod 644 "$payload/DEBIAN/md5sums" "$payload/DEBIAN/control"
find "$payload" -type d -exec chmod 755 {} +

dpkg-deb --root-owner-group -Zxz --build "$payload" "$out/Jubbio.deb" >/dev/null
cp "$out/Jubbio.deb" "$out/jubbio_${version}_${arch}.deb"

test "$(dpkg-deb -f "$out/Jubbio.deb" Package)" = jubbio
test "$(dpkg-deb -f "$out/Jubbio.deb" Version)" = "$version"
test "$(dpkg-deb -f "$out/Jubbio.deb" Architecture)" = "$arch"
dpkg-deb -c "$out/Jubbio.deb" | grep './usr/bin/Jubbio$' >/dev/null
echo "Built $out/Jubbio.deb ($out/jubbio_${version}_${arch}.deb)"
echo "Install: sudo apt install $out/jubbio_${version}_${arch}.deb"
