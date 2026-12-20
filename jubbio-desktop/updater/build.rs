//! The updater wears the app's icon (also drawn big in its window) and version info.
#[path = "../packaging/windows/version.rs"]
mod windows_version;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_version::compile();
    }
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../assets/jubbio.ico");
}
