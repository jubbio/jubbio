//! Embeds the app icon as win32 resource ID 1; gpui's Windows platform loads the
//! window/taskbar icon from that id (vendor/gpui platform.rs `load_icon`).
fn main() {
    use std::path::PathBuf;

    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo passes the manifest directory"));
    let shipped = root.join("shared");
    let source = if shipped.is_dir() { shipped } else { root.join("../src") };
    assert!(source.join("i18n/locales").is_dir() && source.join("data/legal").is_dir(),
        "missing shared resources: jubbio-desktop/shared (i18n/locales and data/legal)");
    println!("cargo:rustc-env=JUBBIO_SHARED_SRC={}", source.display());
    println!("cargo:rerun-if-changed={}", source.join("i18n/locales").display());
    println!("cargo:rerun-if-changed={}", source.join("data/legal").display());

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("app.rc", embed_resource::NONE)
            .manifest_required()
            .expect("failed to embed the Windows application icon");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // WebRTC links Swift libraries using @rpath. The system runtime is available on supported macOS versions.
        println!("cargo:rustc-link-arg-bin=Jubbio=-Wl,-rpath,/usr/lib/swift");
    }
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/jubbio.ico");
}
