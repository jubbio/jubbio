//! `Jubbio-Updater.exe`: started by the app when the user takes an update. It owns the screen while the app is closed:
//! a small window with the logo and a progress bar, the swap of `Jubbio.exe` behind it, and the new version started at the
//! end. `--silent` (tests, scripts) does the same without the window.
//!
//! ```text
//! Jubbio-Updater.exe --target <Jubbio.exe> --source <downloaded exe> [--pid <running app>] [--sha512 <base64>] [--size <bytes>]
//!                    [--from 0.1.0] [--version 0.2.0] [--lang tr] [--silent]
//! Jubbio-Updater.exe --preview [--lang tr]        the window of a successful update, nothing touched
//! Jubbio-Updater.exe --preview-fail [--lang tr]   the window of a failed one
//! ```
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod apply;
mod render;
mod text;
#[cfg(windows)]
mod window;

use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub job: apply::Job,
    pub from: String,
    pub version: String,
    pub lang: String,
    pub silent: bool,
    /// `Some(false)`: show the screens of a successful update, `Some(true)` of a failed one, without touching any file.
    pub preview: Option<bool>,
    /// `--snapshot out.png`: draw one frame to a picture (`--progress 0.4`, `--sliding`, `--preview-fail`) and exit.
    pub snapshot: Option<PathBuf>,
    pub progress: Option<f32>,
    pub sliding: bool,
}

/// `Err` names what is missing.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut args = Args::default();
    let mut iterator = arguments.into_iter();
    let (mut target, mut source) = (None, None);
    while let Some(flag) = iterator.next() {
        let mut value = || iterator.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--silent" => args.silent = true,
            "--snapshot" => args.snapshot = Some(PathBuf::from(value()?)),
            "--progress" => args.progress = value()?.parse().ok(),
            "--sliding" => args.sliding = true,
            "--preview" => args.preview = Some(false),
            "--preview-fail" => args.preview = Some(true),
            "--target" => target = Some(PathBuf::from(value()?)),
            "--source" => source = Some(PathBuf::from(value()?)),
            "--pid" => args.job.pid = value()?.parse().ok().filter(|pid| *pid != 0),
            "--sha512" => args.job.sha512 = Some(value()?),
            "--size" => args.job.size = value()?.parse().ok(),
            "--from" => args.from = value()?,
            "--version" => args.version = value()?,
            "--lang" => args.lang = value()?,
            _ => {}
        }
    }
    if args.preview.is_some() || args.snapshot.is_some() {
        if args.from.is_empty() {
            args.from = "0.1.0".into();
        }
        if args.version.is_empty() {
            args.version = "0.2.0".into();
        }
        return Ok(args);
    }
    args.job.target = target.ok_or("--target is missing")?;
    args.job.source = source.ok_or("--source is missing")?;
    Ok(args)
}

fn main() {
    let args = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("Jubbio-Updater: {message}");
            std::process::exit(2);
        }
    };
    if let Some(path) = &args.snapshot {
        std::process::exit(snapshot(&args, path));
    }
    #[cfg(windows)]
    let code = if args.silent { window::run_silent(&args) } else { window::run(&args) };
    #[cfg(not(windows))]
    let code = {
        struct Quiet;
        impl apply::Reporter for Quiet {
            fn phase(&self, _: apply::Phase) {}
            fn progress(&self, _: Option<f32>) {}
        }
        if apply::run(&args.job, &Quiet).is_ok() { 0 } else { 1 }
    };
    std::process::exit(code);
}

/// One frame as a PNG, for looking at the design without a window (and for the scripts that check it).
fn snapshot(args: &Args, path: &std::path::Path) -> i32 {
    let text = text::for_language(&args.lang);
    let failed = args.preview == Some(true);
    let phase = if failed {
        apply::Phase::Failed(String::new())
    } else if args.sliding {
        apply::Phase::Waiting
    } else {
        apply::Phase::Replacing
    };
    let versions = format!("{} → {}", args.from, args.version);
    let view = render::View {
        title: if failed { text.failed } else { text.title },
        line: text.line(&phase),
        versions: &versions,
        failed,
        bar: if args.sliding { render::Bar::Sliding(20) } else { render::Bar::Done(args.progress.unwrap_or(0.55)) },
    };
    match render::frame(&view, 2.0).map(|pixmap| pixmap.save_png(path)) {
        Some(Ok(())) => 0,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_arguments_the_app_passes_are_read() {
        let args = parse(words("--pid 4242 --target C:/Jubbio.exe --source C:/t/u.exe --sha512 AbC== --size 99 --from 0.1.0 --version 0.2.0 --lang tr")).unwrap();
        assert_eq!(args.job.pid, Some(4242));
        assert_eq!(args.job.target, PathBuf::from("C:/Jubbio.exe"));
        assert_eq!(args.job.size, Some(99));
        assert_eq!(args.job.sha512.as_deref(), Some("AbC=="));
        assert_eq!((args.from.as_str(), args.version.as_str(), args.lang.as_str()), ("0.1.0", "0.2.0", "tr"));
        assert!(!args.silent);
    }

    #[test]
    fn a_target_and_a_source_are_required() {
        assert!(parse(words("--source a")).is_err());
        assert!(parse(words("--target a")).is_err());
        assert!(parse(words("--target a --source b --silent")).unwrap().silent);
        assert_eq!(parse(words("--target a --source b --pid 0")).unwrap().job.pid, None);
    }
}
