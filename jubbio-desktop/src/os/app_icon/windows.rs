use super::{replace, Choice};
use std::ffi::OsString;
use std::os::windows::{
    ffi::{OsStrExt, OsStringExt},
    fs::MetadataExt,
};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::{Mutex, OnceLock};
use windows::{
    core::{Interface, GUID, PCWSTR},
    Win32::{
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED, STGM_READWRITE,
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHChangeNotify, SHGetKnownFolderPath, ShellLink,
            KF_FLAG_DONT_VERIFY, SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW, SLGP_RAWPATH,
        },
    },
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, SendMessageW, ICON_BIG, ICON_SMALL, WM_SETICON,
};

// WM_SETICON and Explorer may keep using a handle after a different choice
// has been selected. Share a bounded set (at most eight) for process lifetime.
fn handle(icon: Choice, large: bool) -> Option<isize> {
    static HANDLES: [OnceLock<Option<isize>>; 8] = [const { OnceLock::new() }; 8];
    *HANDLES[icon as usize * 2 + large as usize].get_or_init(|| {
        let side = if large { 64 } else { 32 };
        let png = icon.png(side)?;
        let hicon = unsafe {
            CreateIconFromResourceEx(
                png.as_ptr(),
                png.len() as u32,
                1,
                0x0003_0000,
                side as i32,
                side as i32,
                0,
            )
        };
        (!hicon.is_null()).then_some(hicon as isize)
    })
}

pub fn tray_handle() -> Option<isize> {
    handle(super::current(), false)
}

pub(super) fn set_window(window: usize, choice: Choice) {
    if window == 0 {
        return;
    }
    for kind in [ICON_BIG, ICON_SMALL] {
        if let Some(icon) = handle(choice, kind == ICON_BIG) {
            unsafe {
                SendMessageW(window as _, WM_SETICON, kind as usize, icon);
            }
        }
    }
}

fn ico(icon: Choice) -> Option<Vec<u8>> {
    let sizes = [16, 24, 32, 48, 64, 128, 256];
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut frames = Vec::new();
    for side in sizes {
        let bytes = icon.png(side)?;
        let offset = (6 + sizes.len() * 16 + frames.len()) as u32;
        out.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        frames.extend(bytes);
    }
    out.extend(frames);
    Some(out)
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn path_of(buf: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(
        &buf[..buf.iter().position(|&u| u == 0).unwrap_or(buf.len())],
    ))
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let buf = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).ok()? };
    let path = PathBuf::from(OsString::from_wide(unsafe { buf.as_wide() }));
    unsafe { CoTaskMemFree(Some(buf.0.cast())) }
    // Avoid redirected network paths.
    matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
        .then_some(path)
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_str()
        .zip(b.to_str())
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

fn icon_path(dir: &Path, choice: Choice) -> PathBuf {
    dir.join(format!("{}-v1.ico", choice.id()))
}

/// Only ordinary shortcuts produced by packaging/windows/installer.nsi are
/// eligible. Never resolve the target, follow a reparse point, create a link
/// or replace a custom launch command, icon, or a different installation.
unsafe fn update_link(path: &Path, exe: &Path, dir: &Path, next: &Path) -> windows::core::Result<bool> {
    if path.file_name().is_none_or(|file| file != "Jubbio.lnk")
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0)
    {
        return Ok(false);
    }
    let path = wide(path);
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    let file: IPersistFile = link.cast()?;
    file.Load(PCWSTR(path.as_ptr()), STGM_READWRITE)?;
    let mut buf = vec![0u16; 32768];
    link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
    if !same(&path_of(&buf), exe) {
        return Ok(false);
    }
    buf.fill(0);
    link.GetArguments(&mut buf)?;
    if buf[0] != 0 {
        return Ok(false);
    }
    buf.fill(0);
    let mut index = 0;
    link.GetIconLocation(&mut buf, &mut index)?;
    let old = path_of(&buf);
    if index != 0
        || same(&old, next)
        || !same(&old, exe)
            && !Choice::ALL
                .into_iter()
                .any(|choice| same(&old, &icon_path(dir, choice)))
    {
        return Ok(false);
    }
    let icon = wide(next);
    link.SetIconLocation(PCWSTR(icon.as_ptr()), 0)?;
    file.Save(PCWSTR(path.as_ptr()), true)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_accepts_the_rendered_icon_and_all_launcher_sizes() {
        let bytes = ico(Choice::Coral).unwrap();
        assert_eq!(&bytes[..6], &[0, 0, 1, 0, 7, 0]);
        for (index, side) in [16, 24, 32, 48, 64, 128, 256].into_iter().enumerate() {
            let entry = &bytes[6 + index * 16..];
            let n = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            let image = image::load_from_memory(&bytes[offset..offset + n]).unwrap();
            assert_eq!((image.width(), image.height()), (side, side));
        }
        for choice in Choice::ALL {
            assert!(handle(choice, false).is_some());
            assert!(handle(choice, true).is_some());
        }
    }

    #[test]
    fn changes_only_a_matching_fixture_shortcut_and_preserves_launch_settings() {
        // No known-folder lookup, registry, notification API or running application.
        let root = super::super::tests::Scratch::new();
        let path = root.0.join("Jubbio.lnk");
        let target = root.0.join("fixture target.txt");
        let other = root.0.join("other.txt");
        let chosen = icon_path(&root.0, Choice::Violet);
        let custom = root.0.join("custom.ico");
        for file in [&target, &other, &chosen, &custom] {
            std::fs::write(file, b"fixture").unwrap();
        }
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let create = |icon: &Path, args: &str| {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(PCWSTR(wide(&target).as_ptr())).unwrap();
                link.SetIconLocation(PCWSTR(wide(icon).as_ptr()), 0).unwrap();
                link.SetArguments(PCWSTR(wide(Path::new(args)).as_ptr())).unwrap();
                let file: IPersistFile = link.cast().unwrap();
                file.Save(PCWSTR(wide(&path).as_ptr()), true).unwrap();
            };
            create(&target, "");
            assert!(!update_link(&path, &other, &root.0, &chosen).unwrap());
            assert!(update_link(&path, &target, &root.0, &chosen).unwrap());
            assert!(!update_link(&path, &target, &root.0, &chosen).unwrap());
            assert!(update_link(&path, &target, &root.0, &target).unwrap());
            assert!(!update_link(&path, &target, &root.0, &target).unwrap());
            create(&custom, "");
            assert!(!update_link(&path, &target, &root.0, &chosen).unwrap());
            create(&target, "--example");
            assert!(!update_link(&path, &target, &root.0, &chosen).unwrap());
            CoUninitialize();
        }
    }
}

// Explorer work runs away from GPUI. If several clicks race, the newest
// preference wins, even if its worker was scheduled before a previous one.
pub(super) fn sync_shortcuts(choice: Choice) {
    if cfg!(any(test, debug_assertions)) || crate::os::autostart::packaged() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    if !exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("Jubbio.exe"))
    {
        return;
    }
    let Some(root) = crate::platform::prefs_dir() else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("jubbio-app-icon".into())
        .spawn(move || {
            static SERIAL: Mutex<()> = Mutex::new(());
            let Ok(_guard) = SERIAL.lock() else { return };
            if choice != super::current() {
                return;
            }
            let dir = root.join("app-icons");
            let mut next = exe.clone();
            if choice != Choice::Classic {
                let Some(bytes) = ico(choice) else { return };
                next = icon_path(&dir, choice);
                if dir
                    .symlink_metadata()
                    .is_ok_and(|m| !m.is_dir() || m.file_attributes() & 0x400 != 0)
                {
                    return;
                }
                let valid = next
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() == bytes.len() as u64)
                    && std::fs::read(&next).is_ok_and(|data| data == bytes);
                if !valid && replace(&next, &bytes).is_err() {
                    return;
                }
            }
            unsafe {
                if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
                    return;
                }
                for id in [FOLDERID_Programs, FOLDERID_Desktop] {
                    let Some(base) = known_folder(&id) else { continue };
                    let path = base.join("Jubbio.lnk");
                    if let Ok(true) = update_link(&path, &exe, &dir, &next) {
                        let path = wide(&path);
                        SHChangeNotify(
                            SHCNE_UPDATEITEM,
                            SHCNF_PATHW | SHCNF_FLUSHNOWAIT,
                            Some(path.as_ptr().cast()),
                            None,
                        );
                    }
                }
                CoUninitialize();
            }
        });
}
