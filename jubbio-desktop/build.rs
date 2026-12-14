//! Embeds the app icon as win32 resource ID 1; gpui's Windows platform loads the
//! window/taskbar icon from that id (vendor/gpui platform.rs `load_icon`).
#[path = "tools/social/assets.rs"]
mod social_assets;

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
    println!("cargo:rerun-if-changed={}", source.join("data/legal").display());

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=src/voice/capture/gpu_video.h");
        println!("cargo:rerun-if-changed=src/voice/capture/gpu_share.cpp");
        cc::Build::new()
            .cpp(true)
            // C++/WinRT needs standard <coroutine> on recent MSVC toolchains.
            .std("c++20")
            .flag_if_supported("/EHsc")
            .file("src/voice/capture/gpu_share.cpp")
            .compile("jubbio-screen");
        for library in ["windowsapp", "d3d11", "dxgi", "mfplat", "mfuuid", "strmiids", "wmcodecdspuuid"] {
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
        embed_resource::compile("app.rc", embed_resource::NONE)
            .manifest_required()
            .expect("failed to embed the Windows application icon");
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
