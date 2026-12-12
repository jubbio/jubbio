#!/usr/bin/env bash
# Signs, notarizes and staples Jubbio.app, then writes Jubbio-<arch>.dmg and Jubbio-<arch>.zip next to the other artifacts
# (what electron-builder does with `hardenedRuntime`, `entitlements` and `notarize: true`).
#
#   tools/macos/sign-and-package.sh <arch: arm64|x64> [out-dir]
#
# Environment (the same secrets as the Electron workflow):
#   APPLE_ID, APPLE_APP_SPECIFIC_PASSWORD, APPLE_TEAM_ID   notarization
#   MACOS_IDENTITY                                         optional: the "Developer ID Application: …" identity; found in the
#                                                          keychain when unset
#   MACOS_SIGN=0                                           skip signing and notarization (a dry run: the packages are unsigned)
set -euo pipefail

arch="${1:?arch label: arm64 or x64}"
out="${2:-release}"

root="$(cd "$(dirname "$0")/../.." && pwd)"
case "$arch" in
  arm64) folder="mac-arm64" ;;
  x64) folder="mac" ;;
  *) echo "unknown arch $arch" >&2; exit 1 ;;
esac
app="$root/$out/$folder/Jubbio.app"
[ -d "$app" ] || { echo "missing $app (run bundle.sh first)" >&2; exit 1; }
entitlements="$root/packaging/macos/entitlements.plist"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# A signing tool that waits for a keychain prompt or an unreachable timestamp server never returns on a CI runner:
# stop it after `secs` seconds so the job fails with a message instead of hanging for hours.
run_limited() {
  secs="$1"; shift
  status=0
  perl -e 'alarm shift; exec @ARGV' "$secs" "$@" || status=$?
  if [ "$status" -eq 142 ]; then echo "timed out after ${secs}s: $*" >&2; fi
  return "$status"
}

if [ "${MACOS_SIGN:-1}" != "0" ]; then
  : "${APPLE_ID:?APPLE_ID is required to notarize}"
  : "${APPLE_APP_SPECIFIC_PASSWORD:?APPLE_APP_SPECIFIC_PASSWORD is required to notarize}"
  : "${APPLE_TEAM_ID:?APPLE_TEAM_ID is required to notarize}"
  identity="${MACOS_IDENTITY:-$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application:[^"]*\)".*/\1/p' | head -n 1)}"
  [ -n "$identity" ] || { echo "no Developer ID Application identity in the keychain" >&2; exit 1; }

  echo "signing identity: $identity"
  security list-keychains -d user >&2
  security find-identity -v -p codesigning >&2

  # hardened runtime + timestamp, the entitlements of the app (camera, microphone, network, screen capture)
  run_limited 900 codesign -vv --force --options runtime --timestamp --entitlements "$entitlements" --sign "$identity" "$app"
  codesign --verify --deep --strict --verbose=2 "$app"

  # notarize the app, then staple the ticket to it so it opens offline
  ditto -c -k --keepParent "$app" "$work/notarize.zip"
  run_limited 2700 xcrun notarytool submit "$work/notarize.zip" \
    --apple-id "$APPLE_ID" --password "$APPLE_APP_SPECIFIC_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait --timeout 40m
  xcrun stapler staple "$app"
  xcrun stapler validate "$app"
else
  echo "MACOS_SIGN=0: the packages are not signed or notarized" >&2
fi

# the update archive (what the updater downloads) and the installer image
zip="$root/$out/Jubbio-$arch.zip"
dmg="$root/$out/Jubbio-$arch.dmg"
rm -f "$zip" "$dmg"
ditto -c -k --sequesterRsrc --keepParent "$app" "$zip"

mkdir -p "$work/dmg"
cp -R "$app" "$work/dmg/Jubbio.app"
ln -s /Applications "$work/dmg/Applications"
# hdiutil sizes the scratch volume itself and can come up short ("No space left on device" on the volume, not the disk),
# so give it room to spare; UDZO drops the free space again.
dmg_mb=$(( $(du -sk "$work/dmg" | cut -f1) / 1024 * 3 / 2 + 100 ))
hdiutil create -volname "Jubbio" -srcfolder "$work/dmg" -fs HFS+ -size "${dmg_mb}m" -ov -format UDZO "$dmg"
if [ "${MACOS_SIGN:-1}" != "0" ]; then
  run_limited 900 codesign -vv --force --timestamp --sign "$identity" "$dmg"
fi
echo "$zip"
echo "$dmg"
