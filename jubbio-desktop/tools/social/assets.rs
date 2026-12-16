use std::{env, fs, path::Path, process::Command};

/// A source export includes the finished bundle. In the monorepo Cargo tracks the actual
/// import graph, so editing native code does not rebuild Three.js or require a web server.
pub fn embed(root: &Path) {
    let out = std::path::PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut bundle = root.join("shared/social");
    println!("cargo:rerun-if-changed=tools/social");
    if !bundle.is_dir() {
        bundle = out.join("social");
        println!("cargo:rerun-if-changed=assets/fonts/inter/Inter-Variable.ttf");
        println!("cargo:rerun-if-changed=assets/fonts/inter/Inter-Variable-Italic.ttf");
        let inputs = out.join("social-inputs.txt");
        println!("cargo:rerun-if-changed=../package.json");
        if root.join("../package-lock.json").exists() {
            println!("cargo:rerun-if-changed=../package-lock.json");
        }
        let mut command = Command::new("node");
        command
            .current_dir(root)
            .arg("tools/social/build.mjs")
            .arg(&bundle)
            .arg(&inputs);
        if env::var("PROFILE").as_deref() == Ok("debug") {
            command.arg("--debug-rooms");
        }
        let status = command.status()
            .expect("Node is required to bundle the desktop social room");
        assert!(
            status.success(),
            "social room build failed, install web dependencies in the repository root"
        );
        for file in fs::read_to_string(inputs).unwrap().lines() {
            println!("cargo:rerun-if-changed={file}");
        }
    } else {
        println!("cargo:rerun-if-changed={}", bundle.display());
    }
    let mut map = String::from("match path {\n");
    let mut files: Vec<_> = fs::read_to_string(bundle.join("assets.txt"))
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    files.sort();
    for name in files {
        assert!(name
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':'])));
        let mime = match Path::new(&name).extension().and_then(|s| s.to_str()) {
            Some("html") => "text/html; charset=utf-8",
            Some("js") => "text/javascript; charset=utf-8",
            Some("css") => "text/css; charset=utf-8",
            Some("webp") => "image/webp",
            Some("png") => "image/png",
            Some("svg") => "image/svg+xml",
            Some("wav") => "audio/wav",
            Some("mp3") => "audio/mpeg",
            Some("woff2") => "font/woff2",
            Some("ttf") => "font/ttf",
            _ => "application/octet-stream",
        };
        let path = bundle.join(&name);
        map.push_str(&format!(
            "\"/{name}\" => Some(({mime:?}, include_bytes!({path:?}) as &[u8])),\n"
        ));
    }
    map.push_str("_ => None }");
    fs::write(out.join("social_assets.rs"), map).unwrap();
}
