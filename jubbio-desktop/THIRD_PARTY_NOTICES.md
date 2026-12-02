# Third-party notices

Jubbio's own code is covered by the license in the main repository. The
components below are third-party and keep their own licenses.

## Code

| Component | Location | License |
|---|---|---|
| GPUI (patched, see "JUBBIO PATCH" comments) | `vendor/gpui` | Apache-2.0 (`vendor/gpui/LICENSE-APACHE`) |
| webrtc-sys (patched) | `vendor/webrtc-sys` | Apache-2.0 (LiveKit) |
| xattr 0.2.3 (patched, ENOATTR on Linux) | `vendor/xattr` | MIT or Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`) |
| glib, proc-macro-error2 (patched) | `vendor/` | their upstream licenses (see each folder) |
| Rust crates | `Cargo.lock` | each crate's own license; run `cargo about` / `cargo deny` for the full list |

## Fonts

| Font | Location | License |
|---|---|---|
| Inter | `assets/fonts/inter` | SIL OFL 1.1 (`OFL-Inter.txt`) |
| Name-style fonts (Playfair Display, Abril Fatface, Press Start 2P, Tiny5, Caveat, Zeyada, Redaction 35/70, Audiowide and others, subsetted from the `@fontsource` packages) | `assets/fonts/name-styles` | SIL OFL 1.1, each by its own authors |

## Images and icons

| Asset | Location | License |
|---|---|---|
| Twemoji (flags, emoji sheets) | `assets/flags`, `assets/twemoji-sheet-*.png` | CC BY 4.0, Twitter, Inc. and other contributors (https://github.com/jdecked/twemoji) |
| Solar icon set (`solar-*.svg`) | `assets/icons` | CC BY 4.0, 480 Design (https://www.figma.com/community/file/1166831539721848736) |
| Lucide (`lucide-*.svg`) | `assets/icons` | ISC, Lucide Contributors (https://lucide.dev/license) |
| Simple Icons (`simple-*.svg`) | `assets/icons` | CC0 1.0 (https://simpleicons.org); the brand marks remain trademarks of their owners |
| Jubbio logos, `jubbio-*.svg`, task art | `assets/` | Jubbio branding, not licensed for reuse (see below) |

## Sounds

`assets/sounds/*.wav`: **the origin and license of these files are not recorded.**
Confirm them (or replace the files) before publishing.

## Branding

The name "Jubbio", the logos and the app icons are trademarks of their owner and
are not covered by the code license.
