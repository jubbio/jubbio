#!/usr/bin/env bash
# Metadata checks that need no build: ./lint.sh   (desktop-file-utils, appstream, flatpak-builder-lint)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
desktop-file-validate "$here/com.jubbio.Jubbio.desktop"
appstreamcli validate --pedantic --no-net "$here/com.jubbio.Jubbio.metainfo.xml"
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest "$here/com.jubbio.Jubbio.yml"
# after a build: repo and appstream checks of the exported repository
if [ -d "$here/repo" ]; then
  flatpak run --command=flatpak-builder-lint org.flatpak.Builder repo "$here/repo"
fi
