#!/usr/bin/env bash
# Local Flatpak build + install of the working tree (not the git tag): ./build.sh [run]
# Only files git tracks are exported (git add the new ones first).
# Needs flatpak, flatpak-builder, the flathub remote, and a generated cargo-sources.json.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
# The build needs shared/ (i18n + legal texts) next to Cargo.toml: present in the exported desktop repository, produced
# by the export script when this is the monorepo's jubbio-gpui folder.
if [ -d "$root/shared" ]; then
  repo="$root"
else
  repo="$(mktemp -d)/jubbio-desktop"
  node "$root/tools/export-desktop.cjs" "$repo"
fi
[ -f "$here/cargo-sources.json" ] || "$here/generate-cargo-sources.sh"

# The manifest names a git tag; for a local build swap that block for the checkout itself.
local_manifest="$here/com.jubbio.Jubbio.local.yml"
awk -v repo="$repo" '
  /# BEGIN git-source/ { print "      - type: dir\n        path: " repo "\n        skip: [.git, target, release]"; skip=1; next }
  /# END git-source/   { skip=0; next }
  !skip { print }' "$here/com.jubbio.Jubbio.yml" > "$local_manifest"

flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
cd "$here"
flatpak-builder --user --install --install-deps-from=flathub --force-clean --disable-rofiles-fuse \
  --state-dir="$here/.flatpak-builder" "$here/build-dir" "$local_manifest"
[ "${1:-}" = run ] && exec flatpak run com.jubbio.Jubbio
