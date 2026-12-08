#!/usr/bin/env bash
# Linux Mint (21.x, 22.x, LMDE 6) / Ubuntu / Debian: installs the build tools, builds the app and the .deb, and
# optionally installs it.
#
#   bash tools/linux/mint-build.sh            # build release/jubbio_<version>_amd64.deb
#   bash tools/linux/mint-build.sh --install  # … and install it with apt
#
# Needs sudo for apt. libwebrtc's hermetic libc++ needs clang 21 or newer; it comes from apt.llvm.org when the
# system's own clang is older. The first build compiles WebRTC and the GPU backends and takes a while.
set -euo pipefail

install_after=false
[[ "${1:-}" == "--install" ]] && install_after=true

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
. /etc/os-release
# Linux Mint names its Ubuntu base in UBUNTU_CODENAME; LMDE and Debian in DEBIAN_CODENAME / VERSION_CODENAME.
base="${UBUNTU_CODENAME:-${DEBIAN_CODENAME:-${VERSION_CODENAME:-}}}"
echo "System: ${PRETTY_NAME:-unknown} (base: ${base:-unknown})"

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  build-essential pkg-config cmake curl gpg ca-certificates imagemagick dpkg-dev \
  libclang-dev libssl-dev libdbus-1-dev libudev-dev \
  libx11-dev libxcb1-dev libxcb-xkb-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxext-dev libxrandr-dev libxdamage-dev libxfixes-dev libxcomposite-dev libxtst-dev libxt-dev libxdo-dev \
  libgbm-dev libdrm-dev libvulkan-dev libfontconfig-dev libfreetype-dev \
  libasound2-dev libpulse-dev libv4l-dev libva-dev \
  libglib2.0-dev libgtk-3-dev libwebkit2gtk-4.1-dev

clang_major() { "$1" -dM -E -x c++ /dev/null 2>/dev/null | awk '/__clang_major__/ {print $3}'; }
cxx=""
for candidate in clang++-22 clang++-21 clang++; do
  if command -v "$candidate" >/dev/null && [[ "$(clang_major "$candidate")" -ge 21 ]]; then cxx="$candidate"; break; fi
done
if [[ -z "$cxx" ]]; then
  [[ -n "$base" ]] || { echo "Cannot tell the distribution base for apt.llvm.org; install clang 21 yourself" >&2; exit 1; }
  echo "Installing clang 21 from apt.llvm.org ($base)"
  sudo install -d -m 0755 /etc/apt/keyrings
  curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key | sudo gpg --dearmor --yes -o /etc/apt/keyrings/apt.llvm.org.gpg
  echo "deb [signed-by=/etc/apt/keyrings/apt.llvm.org.gpg] https://apt.llvm.org/$base/ llvm-toolchain-$base-21 main" \
    | sudo tee /etc/apt/sources.list.d/llvm-21.list >/dev/null
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends clang-21
  cxx=clang++-21
fi
export CXX="$cxx" CC="${cxx/clang++/clang}"
echo "C/C++ compiler: $CC / $CXX"

if ! command -v cargo >/dev/null; then
  [[ -x "$HOME/.cargo/bin/cargo" ]] || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  . "$HOME/.cargo/env"
fi

cargo build --locked --release
version="$(sed -n 's/^version = "\([0-9.]*\)".*/\1/p' Cargo.toml | head -n1)"
bash tools/linux/build-deb.sh "$version" release target/release/Jubbio
deb="release/jubbio_${version}_$(dpkg --print-architecture).deb"

if $install_after; then
  sudo apt-get install -y "./$deb"
  echo "Installed. Start Jubbio from the menu or run: jubbio"
else
  echo "Install with: sudo apt install ./$deb"
fi
