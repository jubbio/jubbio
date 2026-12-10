# xattr 0.2.3 compatibility patch

Vendored from the crates.io xattr 0.2.3 release, under its original MIT/Apache-2.0
licenses. GPUI's zed-async-tar dependency requires the 0.2 API.

Linux and Android use libc::ENODATA for a missing extended attribute. Use that
constant instead of the removed libc::ENOATTR alias. macOS and BSD keep their
native libc::ENOATTR. Public APIs and filesystem operations are unchanged.

Upstream context: https://github.com/rust-lang/libc/issues/1356
