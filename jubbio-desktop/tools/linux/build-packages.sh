#!/usr/bin/env bash
set -euo pipefail

version="${1:?version}"
out="${2:-release}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid package version: $version" >&2; exit 1; }

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
payload="$work/payload"

install -Dm755 target/release/Jubbio "$payload/usr/bin/Jubbio"
install -Dm644 packaging/linux/jubbio.desktop "$payload/usr/share/applications/jubbio.desktop"
install -Dm644 packaging/linux/jubbio.png "$payload/usr/share/icons/hicolor/256x256/apps/jubbio.png"
install -Dm644 THIRD_PARTY_NOTICES.md "$payload/usr/share/doc/jubbio/THIRD_PARTY_NOTICES.md"
# The public repository keeps the license above the desktop crate.
license=../LICENSE
[[ -s "$license" ]] || license=LICENSE
[[ -s "$license" ]] || { echo "Missing Jubbio LICENSE" >&2; exit 1; }
install -Dm644 "$license" "$payload/usr/share/doc/jubbio/LICENSE"

mkdir -p "$work/debian"
cat > "$work/debian/control" <<EOF
Source: jubbio
Section: net
Priority: optional
Maintainer: Jubbio <support@jubbio.com>

Package: jubbio
Architecture: any
Description: Jubbio Desktop App
EOF
deb_deps="$(cd "$work" && dpkg-shlibdeps -O "$payload/usr/bin/Jubbio")"
[[ "$deb_deps" == shlibs:Depends=?* ]] || { echo 'Missing Debian shared library dependencies' >&2; exit 1; }
mkdir -p "$payload/DEBIAN"
cat > "$payload/DEBIAN/control" <<EOF
Package: jubbio
Version: $version
Architecture: amd64
Section: net
Priority: optional
Maintainer: Jubbio <support@jubbio.com>
Depends: ${deb_deps#shlibs:Depends=}
Homepage: https://jubbio.com
Description: Jubbio Desktop App
EOF
dpkg-deb --root-owner-group --build "$payload" "$out/Jubbio.deb"

rpm_top="$work/rpm"
rpmbuild -bb --target x86_64 --define "_topdir $rpm_top" \
  --define "jubbio_version $version" --define "jubbio_payload $payload" packaging/linux/jubbio.spec
install -m644 "$rpm_top/RPMS/x86_64/jubbio-$version-1.x86_64.rpm" "$out/Jubbio.rpm"

test "$(dpkg-deb -f "$out/Jubbio.deb" Package)" = jubbio
test "$(dpkg-deb -f "$out/Jubbio.deb" Version)" = "$version"
test "$(dpkg-deb -f "$out/Jubbio.deb" Architecture)" = amd64
test "$(rpm -qp --qf '%{NAME} %{VERSION} %{ARCH}' "$out/Jubbio.rpm")" = "jubbio $version x86_64"

# Both formats must ship the license alongside the third-party notices.
dpkg-deb --fsys-tarfile "$out/Jubbio.deb" | tar -xOf - ./usr/share/doc/jubbio/LICENSE | cmp - "$license"
rpm -qpl "$out/Jubbio.rpm" | grep -Fx /usr/share/doc/jubbio/LICENSE
