#!/usr/bin/env bash
# Prints the sha256 of the libwebrtc archive the manifest declares and shows its layout, so the `archive` source's
# `sha256` and `strip-components` can be set. Run on Linux; downloads ~100 MB.
set -euo pipefail
tag="${1:-webrtc-a545de4}"   # webrtc-sys-build's WEBRTC_TAG
url="https://github.com/livekit/rust-sdks/releases/download/$tag/webrtc-linux-x64-release.zip"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
curl -fL "$url" -o "$tmp/webrtc.zip"
sha256sum "$tmp/webrtc.zip"
echo "--- top of the archive (the folder LK_CUSTOM_WEBRTC must point at holds include/, lib/, webrtc.ninja):"
unzip -l "$tmp/webrtc.zip" | awk 'NR>3 {print $4}' | cut -d/ -f1-2 | sort -u | head -20
