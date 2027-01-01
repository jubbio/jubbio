//! Device-local launcher appearance. The preference is a small fixed identifier,
//! never a file, URL, SVG or executable path supplied by the user.
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicU8, AtomicUsize, Ordering},
        OnceLock,
    },
};

#[path = "app_icon/art.rs"]
mod art;
#[cfg(windows)]
#[path = "app_icon/windows.rs"]
mod win;

#[cfg(windows)]
pub use win::tray_handle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Choice {
    #[default]
    Classic,
    Violet,
    Ocean,
    Coral,
}

impl Choice {
    pub const ALL: [Self; 4] = [Self::Classic, Self::Violet, Self::Ocean, Self::Coral];

    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Violet => "violet",
            Self::Ocean => "ocean",
            Self::Coral => "coral",
        }
    }

    pub fn png(self, side: u32) -> Option<Vec<u8>> {
        art::png(self, side)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub fn rgba(self, side: u32) -> Option<Vec<u8>> {
        Some(art::frame(self, side)?.into_raw())
    }
}

const PREF: &str = "app-icon-v1";
static WINDOW: AtomicUsize = AtomicUsize::new(0);

fn read(dir: &Path) -> Choice {
    let path = dir.join(PREF);
    let Ok(meta) = path.symlink_metadata() else {
        return Choice::Classic;
    };
    if !meta.is_file() || meta.len() > 16 {
        return Choice::Classic;
    }
    let mut bytes = Vec::with_capacity(16);
    if fs::File::open(path)
        .and_then(|f| f.take(17).read_to_end(&mut bytes))
        .is_err()
    {
        return Choice::Classic;
    }
    Choice::ALL
        .into_iter()
        .find(|icon| bytes == icon.id().as_bytes())
        .unwrap_or_default()
}

// A crash can leave a private staging file, never a partial active setting.
// New writes will not reuse a stale file or follow a link at either name.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    if !dir.symlink_metadata()?.is_dir() || path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let temp = dir.join(format!(
        ".jubbio-icon-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&temp)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn selection() -> &'static AtomicU8 {
    static ICON: OnceLock<AtomicU8> = OnceLock::new();
    ICON.get_or_init(|| {
        let choice = crate::platform::prefs_dir().as_deref().map(read).unwrap_or_default();
        AtomicU8::new(choice as u8)
    })
}

pub fn current() -> Choice {
    Choice::ALL[selection().load(Ordering::Acquire) as usize]
}

fn save(dir: &Path, choice: Choice, state: &AtomicU8) -> io::Result<()> {
    replace(&dir.join(PREF), choice.id().as_bytes())?;
    state.store(choice as u8, Ordering::Release);
    Ok(())
}

/// Called on the UI thread before tray installation. The default path leaves
/// the native icon untouched and creates no files.
pub fn install(handle: usize) {
    WINDOW.store(handle, Ordering::Release);
    let choice = current();
    if choice != Choice::Classic {
        apply_window(choice);
    }
}

/// Applies immediately, independently of server-synchronised theme settings.
pub fn select(choice: Choice) -> io::Result<()> {
    let dir = crate::platform::prefs_dir().ok_or(io::ErrorKind::NotFound)?;
    if art::frame(choice, 32).is_none() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    save(&dir, choice, selection())?;
    apply_window(choice);
    crate::os::tray::refresh_app_icon();
    Ok(())
}

fn apply_window(choice: Choice) {
    let window = WINDOW.load(Ordering::Acquire);
    #[cfg(windows)]
    {
        win::set_window(window, choice);
        win::sync_shortcuts(choice);
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        use objc2::{AnyThread, MainThreadMarker};
        use objc2_app_kit::{NSApplication, NSImage};
        use objc2_foundation::NSData;
        let Some(main) = MainThreadMarker::new() else { return };
        let Some(png) = choice.png(256) else { return };
        let data = NSData::with_bytes(&png);
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            return;
        };
        // The app owns its Dock icon. No bundle file is rewritten.
        unsafe {
            NSApplication::sharedApplication(main).setApplicationIconImage(Some(&image));
        }
    }
    #[cfg(target_os = "linux")]
    if window != 0 {
        let _ = set_x11_icon(window as u32, choice);
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    let _ = (choice, window);
}

#[cfg(target_os = "linux")]
fn set_x11_icon(window: u32, choice: Choice) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::{
        connection::Connection,
        protocol::xproto::{AtomEnum, ConnectionExt, PropMode},
        wrapper::ConnectionExt as _,
    };
    let (conn, _) = x11rb::connect(None)?;
    let property = conn.intern_atom(false, b"_NET_WM_ICON")?.reply()?.atom;
    let mut pixels = Vec::new();
    for side in [32, 64, 128] {
        let frame = art::frame(choice, side).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
        pixels.extend([side, side]);
        pixels.extend(frame.pixels().map(|pixel| {
            let [r, g, b, a] = pixel.0;
            u32::from_be_bytes([a, r, g, b])
        }));
    }
    conn.change_property32(PropMode::REPLACE, window, property, AtomEnum::CARDINAL, &pixels)?
        .check()?;
    conn.flush()?;
    Ok(())
}

#[cfg(test)]
#[path = "app_icon/tests.rs"]
mod tests;
