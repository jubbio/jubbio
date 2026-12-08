<div align="center">

# Jubbio

**The Jubbio desktop app. Native, GPU-accelerated, written in Rust.**

[Download](https://github.com/jubbio/jubbio/releases/latest) &nbsp;·&nbsp;
[Website](https://jubbio.com) &nbsp;·&nbsp;
[Release notes](.github/release-notes) &nbsp;·&nbsp;
[License](LICENSE)

![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-informational)
![Rust](https://img.shields.io/badge/built%20with-Rust-orange)
![License](https://img.shields.io/badge/license-AGPL--3.0-blue)

</div>

---

## Overview

Jubbio is a place to talk with your communities and friends: servers, channels, direct messages,
voice and video, screen sharing and watching together. This repository holds the desktop client.

Unlike most desktop chat apps, it is not a web page in a wrapper. The interface is drawn natively
on the GPU with [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), so it starts
quickly, scrolls smoothly and stays light on memory. A web view is used only where a page really is
web content, such as embedded players and mini apps.

## Download

Get the latest build from the [Releases](https://github.com/jubbio/jubbio/releases/latest) page.

| Platform | Package |
|---|---|
| Windows | Installer |
| macOS | Signed and notarized disk image |
| Linux | AppImage, `.deb` and `.rpm` |

The app checks for updates on its own and verifies every update against a signed feed before
installing it.

## Features

- **Messaging.** Servers, channels, direct messages and group chats, with rich embeds, replies,
  reactions, attachments and message search with filters.
- **Voice and video.** Low-latency calls and screen sharing over WebRTC (LiveKit).
- **Watch together.** Shared playback with friends inside a call.
- **Accounts.** Sign in with several accounts and switch between them without leaving the app.
- **Notifications.** Native desktop notifications with real message previews.
- **Localization.** The interface is translated into many languages and shares its strings with
  the web app.
- **Mod Menu (NylMod).** Settings → Advanced → Mod Menu loads `.nmd` mod files that switch on client
  features and themes. The built-in mod keeps messages others delete visible, marked as deleted.
  The format is described in [`jubbio-desktop/assets/mods/README.md`](jubbio-desktop/assets/mods/README.md).
- **Custom theme without Nexus.** The custom accent colour works for every account; without Nexus it
  is kept on this computer.

## Repository layout

```
.
├── jubbio-desktop/        The application
│   ├── src/               Application code
│   ├── crates/jubbio-ui/  Component kit: design tokens, components, gallery
│   ├── updater/           Standalone updater
│   ├── shared/            Locale files and legal texts shared with the web app
│   ├── assets/            Fonts, icons, flags, emoji sheets
│   ├── packaging/         Windows installer, macOS bundle, Linux packages
│   ├── tools/             Release, signing and update feed scripts
│   └── vendor/            Patched third-party crates (see THIRD_PARTY_NOTICES.md)
└── .github/
    ├── workflows/         Release pipelines for Windows, macOS and Linux
    └── release-notes/     One file per released version
```

## Building from source

You need a recent stable [Rust toolchain](https://rustup.rs) and the native build tools for your
platform.

| Platform | Requirements |
|---|---|
| Windows | Visual Studio Build Tools with the C++ workload, CMake |
| macOS | Xcode command line tools, CMake |
| Linux | A C/C++ toolchain, `clang`, `cmake`, `pkg-config` and the development packages listed in [`release-linux.yml`](.github/workflows/release-linux.yml) |

```sh
cd jubbio-desktop
cargo run --release
```

The first build compiles WebRTC and the GPU backends and takes a while. Later builds are
incremental.

### Linux Mint, Ubuntu and Debian (`.deb`)

One script installs the build tools (clang 21 from apt.llvm.org when needed), builds the app and
packages it as `release/jubbio_<version>_amd64.deb`; `--install` also installs it with apt:

```sh
cd jubbio-desktop
bash tools/linux/mint-build.sh --install
```

With an existing `cargo build --release`, `bash tools/linux/build-deb.sh <version>` only packages it.
The [`build-deb.yml`](.github/workflows/build-deb.yml) workflow builds the same package on Ubuntu
22.04 (installs on Linux Mint 21.x and 22.x) and uploads it as the `jubbio-deb` artifact.

To work on the interface without building the whole application, run the component gallery:

```sh
cargo run -p jubbio-ui --example gallery
```

## Releases

Releases are built by GitHub Actions. Pushing a tag that starts with `v` runs
[`release.yml`](.github/workflows/release.yml), which builds all three platforms, signs the
installers and update feed, and publishes the release with the notes from
`.github/release-notes/<tag>.md`.

## Contributing

Bug reports and ideas are welcome in the [issue tracker](https://github.com/jubbio/jubbio/issues).
When you report a problem, include your operating system, the app version and, if you can, the
steps that reproduce it.

## License

Jubbio is licensed under the [GNU Affero General Public License v3.0](LICENSE).
Third-party components keep their own licenses, listed in
[`jubbio-desktop/THIRD_PARTY_NOTICES.md`](jubbio-desktop/THIRD_PARTY_NOTICES.md).
