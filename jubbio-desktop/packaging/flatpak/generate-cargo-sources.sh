#!/usr/bin/env bash
# Writes cargo-sources.json (every crates.io crate of jubbio-gpui/Cargo.lock as an offline flatpak-builder source).
# Needs python3 with `aiohttp`, `tomlkit` and `PyYAML` (pip install aiohttp tomlkit PyYAML).
# Path crates (vendor/*) have no `source` in the lockfile and are skipped: they come with the repository.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
tools="${FLATPAK_BUILDER_TOOLS:-$here/.flatpak-builder-tools}"
[ -d "$tools" ] || git clone --depth 1 https://github.com/flatpak/flatpak-builder-tools.git "$tools"
python3 "$tools/cargo/flatpak-cargo-generator.py" "$here/../../Cargo.lock" -o "$here/cargo-sources.json"
echo "wrote $here/cargo-sources.json"
