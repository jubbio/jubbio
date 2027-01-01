//! Embeds the app icon as win32 resource ID 1; gpui's Windows platform loads the
//! window/taskbar icon from that id (vendor/gpui platform.rs `load_icon`).
#[path = "tools/social/assets.rs"]
mod social_assets;

// The UI needs static strings, not a heap-allocated JSON tree per language.
// Each sorted entry contains offsets to its key and value. The next key
// (or the trailing sentinel) marks the end of the value.
fn pack_catalog(path: &std::path::Path, output: &std::path::Path) {
    fn collect<'a>(prefix: &str, node: &'a serde_json::Value, strings: &mut Vec<(String, &'a str)>) {
        if let Some(text) = node.as_str() {
            strings.push((prefix.to_owned(), text));
        } else if let Some(map) = node.as_object() {
            // Keys containing dots were never reachable by segment lookup.
            for (key, value) in map.iter().filter(|(key, _)| !key.contains('.')) {
                collect(&format!("{prefix}.{key}"), value, strings);
            }
        }
    }
    let raw = std::fs::read(path).unwrap();
    let root: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let mut strings = Vec::new();
    for (key, value) in root.as_object().unwrap().iter().filter(|(key, _)| !key.contains('.')) {
        collect(key, value, &mut strings);
    }
    strings.sort_unstable();
    let mut data = Vec::new();
    let mut index = Vec::new();
    let start = (2 * strings.len() + 1) * 4;
    for (key, value) in strings {
        for part in [key.as_str(), value] {
            index.extend_from_slice(&u32::try_from(start + data.len()).unwrap().to_le_bytes());
            data.extend_from_slice(part.as_bytes());
        }
    }
    index.extend_from_slice(&u32::try_from(start + data.len()).unwrap().to_le_bytes());
    index.extend_from_slice(&data);
    std::fs::write(output, index).unwrap();
}

#[path = "packaging/windows/version.rs"]
mod windows_version;

fn main() {
    use std::path::PathBuf;

    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo passes the manifest directory"));
    social_assets::embed(&root);
    let shipped = root.join("shared");
    let source = if shipped.is_dir() { shipped } else { root.join("../src") };
    assert!(source.join("i18n/locales").is_dir() && source.join("data/legal").is_dir(),
        "missing shared resources: shared/ (or ../src in the monorepo) must hold i18n/locales and data/legal");
    println!("cargo:rustc-env=JUBBIO_SHARED_SRC={}", source.display());
    println!("cargo:rerun-if-changed={}", source.join("i18n/locales").display());
    let output = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for entry in std::fs::read_dir(source.join("i18n/locales")).unwrap().flatten() {
        let path = entry.path();
        let Some(code) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        if code.len() == 2 && path.extension().is_some_and(|ext| ext == "json") {
            pack_catalog(&path, &output.join(format!("{code}.catalog")));
        }
    }
    println!("cargo:rerun-if-changed={}", source.join("data/legal").display());

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=src/voice/capture/gpu_video.h");
        println!("cargo:rerun-if-changed=src/voice/capture/gpu_share.cpp");
        println!("cargo:rerun-if-changed=src/voice/capture/pen_overlay.cpp");
        cc::Build::new()
            .cpp(true)
            // C++/WinRT needs standard <coroutine> on recent MSVC toolchains.
            .std("c++20")
            .flag_if_supported("/EHsc")
            .file("src/voice/capture/gpu_share.cpp")
            .file("src/voice/capture/pen_overlay.cpp")
            .compile("jubbio-screen");
        for library in ["gdiplus", "dwmapi", "gdi32", "user32", "windowsapp", "d3d11", "dxgi", "mfplat", "mfuuid", "strmiids", "wmcodecdspuuid"] {
            println!("cargo:rustc-link-lib={library}");
        }
        println!("cargo:rerun-if-env-changed=JUBBIO_BUNDLED_UPDATER");
        let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo passes the build output directory"))
            .join("bundled-updater.exe");
        if let Some(updater) = std::env::var_os("JUBBIO_BUNDLED_UPDATER") {
            let updater = PathBuf::from(updater);
            println!("cargo:rerun-if-changed={}", updater.display());
            std::fs::copy(updater, output).expect("copy the bundled Windows updater");
        } else {
            std::fs::write(output, []).expect("write the developer build's empty updater resource");
        }
        windows_version::compile();
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/voice/capture/camera.m");
        cc::Build::new()
            .file("src/voice/capture/camera.m")
            .flag("-fobjc-arc")
            .compile("jubbio-camera");
        for framework in ["AVFoundation", "CoreGraphics", "CoreMedia", "CoreVideo", "Foundation"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        // webrtc-sys is an rlib. Cargo does not forward its -ObjC link argument to
        // Jubbio, so category-only objects such as NSString (StdString) can be lost.
        println!("cargo:rustc-link-arg-bin=Jubbio=-Wl,-ObjC");
        // WebRTC links Swift libraries using @rpath. The system runtime is available on supported macOS versions.
        println!("cargo:rustc-link-arg-bin=Jubbio=-Wl,-rpath,/usr/lib/swift");
    }
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/jubbio.ico");
}
