#!/usr/bin/env bash
# The caller supplies a private temporary directory, never the installed system.
set -euo pipefail
export LC_ALL=C
case $(uname -s) in
  MINGW*|MSYS*)
    # Git Bash ships GNU tar, but recent Windows includes the libarchive CLI.
    bsdtar() {
      case "$1" in
        -tf|-tvf) "$WINDIR/System32/tar.exe" "$@" | sed 's/\r$//' ;;
        *) "$WINDIR/System32/tar.exe" "$@" ;;
      esac
    }
    ;;
esac
command -v bsdtar >/dev/null || { echo 'Missing bsdtar (libarchive)' >&2; exit 1; }
srcdir=$PWD
pkgdir=$PWD/staged
source ./PKGBUILD
printf '%s  %s\n' "${sha256sums[0]}" "$_deb" | sha256sum -c - >/dev/null

# Read the resolved fields from Bash. Compare this with the .SRCINFO template
# and, on Arch, makepkg's own output before writing anything to the destination.
{
  printf 'pkgbase = %s\n' "$pkgname"
  for field in pkgdesc pkgver pkgrel url arch license checkdepends makedepends depends optdepends provides conflicts options source noextract sha256sums; do
    declare -n current="$field"
    printf "\t$field = %s\n" "${current[@]}"
    unset -n current
  done
  printf '\npkgname = %s\n' "$pkgname"
} > fields
prepare
package

# Optional post-build inspection. Never extract package paths or run its hooks.
if [[ -f built.pkg.tar ]]; then
  metadata=$(bsdtar -xOf built.pkg.tar .PKGINFO)
  for expected in "pkgname = $pkgname" "pkgver = $pkgver-$pkgrel" "arch = x86_64" "license = AGPL-3.0-only"; do
    [[ $(grep "^${expected%% *} = " <<< "$metadata") == "$expected" ]] || {
      echo "Arch package metadata mismatch: $expected" >&2
      exit 1
    }
  done
  listing=$(bsdtar -tvf built.pkg.tar)
  if grep -q '^[^d-]' <<< "$listing"; then
    echo 'Unexpected link or special file in Arch package' >&2
    exit 1
  fi
  files=$(cd "$pkgdir" && find usr -type f | sort)
  expected=$(printf '%s\n' .PKGINFO .BUILDINFO .MTREE "$files" | sort)
  contents=$(bsdtar -tf built.pkg.tar | grep -v '/$' | sort)
  [[ $expected == "$contents" ]] || { echo 'Unexpected Arch package files' >&2; exit 1; }
  while read -r name; do
    mode=-rw-r--r--
    if [[ $name == usr/bin/Jubbio ]]; then mode=-rwxr-xr-x; fi
    [[ $(bsdtar -tvf built.pkg.tar "$name") == "$mode"* ]] || {
      echo "Unexpected Arch package permissions: $name" >&2
      exit 1
    }
    bsdtar -xOf built.pkg.tar "$name" | cmp - "$pkgdir/$name" || {
      echo "Arch package contents differ: $name" >&2
      exit 1
    }
  done <<< "$files"
fi
