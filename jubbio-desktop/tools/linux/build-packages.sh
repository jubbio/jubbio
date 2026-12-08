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
if [[ -f LICENSE ]]; then
  install -Dm644 LICENSE "$payload/usr/share/doc/jubbio/LICENSE"
fi

# The Debian/Ubuntu/Linux Mint package has its own script (also usable on its own after a local build).
bash tools/linux/build-deb.sh "$version" "$out" target/release/Jubbio
rm -f "$out/jubbio_${version}_amd64.deb"

rpm_top="$work/rpm"
rpmbuild -bb --target x86_64 --define "_topdir $rpm_top" \
  --define "jubbio_version $version" --define "jubbio_payload $payload" packaging/linux/jubbio.spec
install -m644 "$rpm_top/RPMS/x86_64/jubbio-$version-1.x86_64.rpm" "$out/Jubbio.rpm"

test "$(rpm -qp --qf '%{NAME} %{VERSION} %{ARCH}' "$out/Jubbio.rpm")" = "jubbio $version x86_64"
