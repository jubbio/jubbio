//! Tray icon and close-to-tray. GPUI has no tray API: Windows uses a small native message window on its own thread,
//! macOS a status item (`tray-icon`) and Linux a StatusNotifierItem over D-Bus (`ksni`). Where no tray could be
//! installed (no StatusNotifier host) closing quits.

#[cfg(windows)]
mod imp {
    use crate::os::{autostart, window_state};
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_MODIFY,
        NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyMenu, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, LoadIconW, RegisterClassW, RegisterWindowMessageW,
        SetForegroundWindow, ShowWindow, TrackPopupMenu, TranslateMessage, IDI_APPLICATION, MF_CHECKED,
        MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, SW_HIDE, SW_RESTORE, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE,
        WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
    };

    const CALLBACK: u32 = WM_APP + 1;
    const REFRESH_ICON: u32 = WM_APP + 2;
    const NIN_SELECT: u32 = 1024;
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    static MAIN: AtomicIsize = AtomicIsize::new(0);
    static TRAY: AtomicIsize = AtomicIsize::new(0);
    static ICON: AtomicIsize = AtomicIsize::new(0);
    pub(super) static INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn copy_wide(dst: &mut [u16], text: &str) {
        for (slot, value) in dst.iter_mut().zip(text.encode_utf16()) {
            *slot = value;
        }
    }

    fn main_window() -> HWND {
        MAIN.load(Ordering::SeqCst) as HWND
    }

    fn find_main() -> HWND {
        let class = wide("Zed::Window");
        let title = wide("Jubbio");
        unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) }
    }

    pub fn set_main_window(hwnd: isize) {
        MAIN.store(hwnd, Ordering::SeqCst);
    }

    pub fn show_minimized_if_hidden() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindowVisible, SW_SHOWMINNOACTIVE};
        let hwnd = main_window();
        if !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) == 0 } {
            unsafe { ShowWindow(hwnd, SW_SHOWMINNOACTIVE) };
        }
    }

    pub fn hide_main_window() {
        let hwnd = main_window();
        if !hwnd.is_null() {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }

    /// Minimised, or hidden into the tray.
    pub fn main_window_hidden() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        let hwnd = main_window();
        !hwnd.is_null() && unsafe { IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 }
    }

    pub fn restore_main_window() {
        let mut hwnd = main_window();
        if hwnd.is_null() {
            hwnd = find_main();
        }
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
    }

    pub(super) fn refresh_app_icon() {
        let hwnd = TRAY.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd, REFRESH_ICON, 0, 0); }
        }
    }

    fn load_icon() -> isize {
        if let Some(icon) = crate::os::app_icon::tray_handle() {
            return icon;
        }
        if let Some(bytes) = jubbio_ui::assets::get("jubbio.ico") {
            // `CreateIconFromResourceEx` wants the image data, not the whole ICO directory.
            if let Some((offset, size, width, height)) = ico_image(bytes) {
                let image = &bytes[offset..offset + size];
                let icon = unsafe {
                    CreateIconFromResourceEx(
                        image.as_ptr(),
                        image.len() as u32,
                        1,
                        0x0003_0000,
                        width,
                        height,
                        0,
                    )
                };
                if !icon.is_null() {
                    return icon as isize;
                }
            }
        }
        unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) as isize }
    }

    fn ico_image(bytes: &[u8]) -> Option<(usize, usize, i32, i32)> {
        let count = u16::from_le_bytes(bytes.get(4..6)?.try_into().ok()?) as usize;
        let mut best = None;
        for index in 0..count {
            let entry = 6 + index * 16;
            let width = *bytes.get(entry)? as i32;
            let height = *bytes.get(entry + 1)? as i32;
            let size = u32::from_le_bytes(bytes.get(entry + 8..entry + 12)?.try_into().ok()?) as usize;
            let offset = u32::from_le_bytes(bytes.get(entry + 12..entry + 16)?.try_into().ok()?) as usize;
            if offset + size > bytes.len() {
                continue;
            }
            let area = width.max(1) * height.max(1);
            if best.is_none_or(|(_, _, _, _, best_area)| area > best_area) {
                best = Some((offset, size, width.max(1), height.max(1), area));
            }
        }
        best.map(|(offset, size, width, height, _)| (offset, size, width, height))
    }

    fn base(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW::default();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = ICON.load(Ordering::SeqCst) as _;
        copy_wide(&mut data.szTip, "Jubbio");
        data
    }

    fn register_icon(hwnd: HWND) {
        let data = base(hwnd);
        let installed = unsafe {
            Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0
        };
        INSTALLED.store(installed, Ordering::SeqCst);
    }

    fn menu(hwnd: HWND) {
        let checked = if autostart::enabled() { MF_CHECKED } else { 0 };
        let show = wide(&crate::i18n::tr("tray.show"));
        let auto = wide(&crate::i18n::tr("tray.autoLaunch"));
        let updates = wide(&crate::i18n::tr("tray.checkUpdates"));
        let quit = wide(&crate::i18n::tr("tray.quit"));
        unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, show.as_ptr());
            if let Some(voice) = crate::os::taskbar::current() {
                let disabled = if voice.push_to_talk { MF_GRAYED } else { 0 };
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING | disabled, 5, wide(voice.mic_label()).as_ptr());
                AppendMenuW(menu, MF_STRING, 6, wide(voice.deaf_label()).as_ptr());
                AppendMenuW(menu, MF_STRING, 7, wide(voice.leave_label()).as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
            AppendMenuW(menu, MF_STRING | checked, 2, auto.as_ptr());
            AppendMenuW(menu, MF_STRING, 3, updates.as_ptr());
            AppendMenuW(menu, MF_STRING, 4, quit.as_ptr());
            let mut point = POINT::default();
            GetCursorPos(&mut point);
            SetForegroundWindow(hwnd);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            match command {
                1 => restore_main_window(),
                2 => autostart::set_enabled(!autostart::enabled()),
                3 => {
                    restore_main_window();
                    super::push(super::Command::CheckUpdates);
                }
                4 => {
                    window_state::request_quit();
                    let main = main_window();
                    if !main.is_null() {
                        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                            main,
                            WM_CLOSE,
                            0,
                            0,
                        );
                    }
                }
                5 => super::push(super::Command::ToggleMic),
                6 => super::push(super::Command::ToggleDeafen),
                7 => super::push(super::Command::LeaveVoice),
                _ => {}
            }
        }
    }

    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message != 0 && message == TASKBAR_CREATED.load(Ordering::SeqCst) {
            register_icon(hwnd);
            return 0;
        }
        if message == REFRESH_ICON {
            if let Some(icon) = crate::os::app_icon::tray_handle() {
                ICON.store(icon, Ordering::SeqCst);
                Shell_NotifyIconW(NIM_MODIFY, &base(hwnd));
            }
            return 0;
        }
        if message == CALLBACK {
            match lparam as u32 {
                WM_LBUTTONUP | NIN_SELECT => restore_main_window(),
                WM_RBUTTONUP => menu(hwnd),
                _ => {}
            }
            return 0;
        }
        let _ = wparam;
        DefWindowProcW(hwnd, message, wparam, lparam)
    }

    pub fn install() {
        std::thread::Builder::new()
            .name("jubbio-tray".into())
            .spawn(|| unsafe {
                let instance = GetModuleHandleW(std::ptr::null());
                TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::SeqCst);
                let class = wide("JubbioTray");
                let window_class = WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: instance,
                    lpszClassName: class.as_ptr(),
                    ..Default::default()
                };
                RegisterClassW(&window_class);
                let title = wide("JubbioTray");
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    title.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    // Explorer only broadcasts TaskbarCreated to top-level windows.
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    instance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    return;
                }
                TRAY.store(hwnd as isize, Ordering::SeqCst);
                let icon = load_icon();
                ICON.store(icon, Ordering::SeqCst);
                register_icon(hwnd);

                let mut message = MSG::default();
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            })
            .ok();
    }

    #[cfg(test)]
    mod tests {
        use super::ico_image;

        #[test]
        fn picks_the_largest_image_from_the_ico_directory() {
            let mut bytes = vec![0, 0, 1, 0, 2, 0];
            let entries: [(u8, u32, u32); 2] = [(16, 4, 38), (32, 8, 42)];
            for (size, bytes_in_resource, offset) in entries {
                bytes.extend([size, size, 0, 0]);
                bytes.extend(1u16.to_le_bytes());
                bytes.extend(32u16.to_le_bytes());
                bytes.extend(bytes_in_resource.to_le_bytes());
                bytes.extend(offset.to_le_bytes());
            }
            bytes.extend([0u8; 12]);
            assert_eq!(ico_image(&bytes), Some((42, 8, 32, 32)));
        }
    }
}

// ---------------------------------------------------------------------------
// macOS and Linux: the same tray with the menu of the Windows one (`tray.show`, `tray.autoLaunch`,
// `tray.checkUpdates`, `tray.quit`), as Electron's `createTray`. The tray runs beside GPUI and only queues
// commands (`Command`); the main window's poll task carries them out, since only it holds the window.
// ---------------------------------------------------------------------------

/// What the tray asked for that needs the main window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Bring the window back (menu entry or a click on the icon).
    #[cfg(not(windows))]
    Show,
    /// Quit for real: the close button only minimises while a tray exists.
    #[cfg(not(windows))]
    Quit,
    /// "Güncellemeleri denetle".
    CheckUpdates,
    /// The voice buttons of the taskbar preview and of the tray menu.
    #[cfg(windows)]
    ToggleMic,
    #[cfg(windows)]
    ToggleDeafen,
    #[cfg(windows)]
    LeaveVoice,
}

static COMMANDS: std::sync::Mutex<Vec<Command>> = std::sync::Mutex::new(Vec::new());
#[cfg(not(windows))]
static INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The commands queued since the last call (main thread).
pub fn take_commands() -> Vec<Command> {
    std::mem::take(&mut *COMMANDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

pub(super) fn push(command: Command) {
    COMMANDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(command);
}

/// The app logo as RGBA at `size` pixels a side.
#[cfg(target_os = "linux")]
fn icon_rgba(icon: crate::os::app_icon::Choice, size: u32) -> Option<Vec<u8>> {
    if icon != crate::os::app_icon::Choice::Classic {
        return icon.rgba(size);
    }
    let bytes = jubbio_ui::assets::get("desktop-app-logo.png")?;
    let image = image::load_from_memory(bytes).ok()?;
    Some(image.resize_exact(size, size, image::imageops::FilterType::Lanczos3).into_rgba8().into_vec())
}

#[cfg(not(windows))]
fn menu_text() -> [String; 4] {
    [
        crate::i18n::tr("tray.show").to_owned(),
        crate::i18n::tr("tray.autoLaunch").to_owned(),
        crate::i18n::tr("tray.checkUpdates").to_owned(),
        crate::i18n::tr("tray.quit").to_owned(),
    ]
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{menu_text, push, Command, INSTALLED};
    use crate::os::autostart;
    use std::cell::RefCell;
    use std::sync::atomic::Ordering;
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    thread_local! {
        /// The status item belongs to the main thread; dropping it removes the icon.
        static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    }

    pub(super) fn refresh_app_icon() {
        TRAY.with(|slot| {
            if let (Some(tray), Some(icon)) = (slot.borrow().as_ref(), status_icon()) {
                let _ = tray.set_icon(Some(icon));
            }
        });
    }

    fn status_icon() -> Option<Icon> {
        let choice = crate::os::app_icon::current();
        if choice != crate::os::app_icon::Choice::Classic {
            return Icon::from_rgba(choice.rgba(36)?, 36, 36).ok();
        }
        let svg = jubbio_ui::assets::get("icons/jubbio-logo-white.svg")?;
        // AppKit displays this at 18 points. Rasterize at 2x for Retina.
        let mut image = crate::media::rasterize_svg(svg, 36)?;
        let (width, height) = image.dimensions();
        // tiny-skia yields premultiplied RGBA. The tray PNG encoder expects straight alpha.
        for pixel in image.pixels_mut() {
            let [r, g, b, a] = pixel.0;
            let color = resvg::tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, a)?.demultiply();
            pixel.0 = [color.red(), color.green(), color.blue(), color.alpha()];
        }
        Icon::from_rgba(image.into_raw(), width, height).ok()
    }

    pub fn install() {
        if TRAY.with(|tray| tray.borrow().is_some()) {
            return;
        }
        let [show, auto, updates, quit] = menu_text();
        let menu = Menu::new();
        let show = MenuItem::with_id("show", show, true, None);
        let auto = CheckMenuItem::with_id("auto", auto, true, autostart::enabled(), None);
        let updates = MenuItem::with_id("updates", updates, true, None);
        let quit = MenuItem::with_id("quit", quit, true, None);
        if menu.append_items(&[&show, &auto, &updates, &quit]).is_err() {
            return;
        }
        let Some(icon) = status_icon() else { return };
        MenuEvent::set_event_handler(Some(|event: MenuEvent| {
            if event.id == "show" {
                push(Command::Show);
            } else if event.id == "auto" {
                autostart::set_enabled(!autostart::enabled());
            } else if event.id == "updates" {
                push(Command::Show);
                push(Command::CheckUpdates);
            } else if event.id == "quit" {
                push(Command::Quit);
            }
        }));
        // Left click opens the window (the menu stays on the right click), like the Windows icon.
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                push(Command::Show);
            }
        }));
        match TrayIconBuilder::new()
            .with_icon(icon)
            .with_icon_as_template(false)
            .with_tooltip("Jubbio")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
        {
            Ok(tray) => {
                TRAY.with(|slot| *slot.borrow_mut() = Some(tray));
                INSTALLED.store(true, Ordering::SeqCst);
            }
            Err(error) => eprintln!("tray: {error}"),
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{icon_rgba, menu_text, push, Command, INSTALLED};
    use crate::os::autostart;
    use ksni::blocking::TrayMethods;
    use ksni::menu::{CheckmarkItem, StandardItem};
    use std::sync::atomic::Ordering;

    struct Tray { icon: crate::os::app_icon::Choice }
    static REFRESH: std::sync::OnceLock<std::sync::mpsc::SyncSender<()>> = std::sync::OnceLock::new();

    pub(super) fn refresh_app_icon() {
        if let Some(tx) = REFRESH.get() { let _ = tx.try_send(()); }
    }

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "jubbio".into()
        }
        fn title(&self) -> String {
            "Jubbio".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            // The pixmap is ARGB32 in network byte order.
            icon_rgba(self.icon, 32)
                .map(|mut data| {
                    for pixel in data.chunks_exact_mut(4) {
                        pixel.rotate_right(1);
                    }
                    vec![ksni::Icon { width: 32, height: 32, data }]
                })
                .unwrap_or_default()
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            push(Command::Show);
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            let [show, auto, updates, quit] = menu_text();
            vec![
                StandardItem { label: show, activate: Box::new(|_| push(Command::Show)), ..Default::default() }.into(),
                CheckmarkItem {
                    label: auto,
                    checked: autostart::enabled(),
                    activate: Box::new(|_| autostart::set_enabled(!autostart::enabled())),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: updates,
                    activate: Box::new(|_| {
                        push(Command::Show);
                        push(Command::CheckUpdates);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem { label: quit, activate: Box::new(|_| push(Command::Quit)), ..Default::default() }.into(),
            ]
        }
    }

    pub fn install() {
        if INSTALLED.load(Ordering::SeqCst) {
            return;
        }
        // D-Bus runs on its own thread; a desktop without a StatusNotifier host reports an error here and the
        // window then simply closes to quit.
        let tray = Tray { icon: crate::os::app_icon::current() };
        let _ = std::thread::Builder::new().name("tray".into()).spawn(move || match tray.disable_dbus_name(crate::platform::flatpak()).spawn() {
            Ok(handle) => {
                let (tx, rx) = std::sync::mpsc::sync_channel(1);
                if REFRESH.set(tx).is_err() { return; }
                INSTALLED.store(true, Ordering::SeqCst);
                // Keep D-Bus work off the UI thread. Coalesce rapid changes.
                loop {
                    let _ = handle.update(|tray| tray.icon = crate::os::app_icon::current());
                    if rx.recv().is_err() { break; }
                }
            }
            Err(error) => eprintln!("tray: {error}"),
        });
    }
}

#[cfg(all(not(windows), not(target_os = "macos"), not(target_os = "linux")))]
mod imp {
    pub fn install() {}
}

pub fn refresh_app_icon() {
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    imp::refresh_app_icon();
}

pub fn available() -> bool {
    #[cfg(windows)]
    {
        imp::INSTALLED.load(std::sync::atomic::Ordering::SeqCst)
    }
    #[cfg(not(windows))]
    {
        INSTALLED.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn set_main_window(hwnd: isize) {
    #[cfg(windows)]
    imp::set_main_window(hwnd);
    #[cfg(not(windows))]
    let _ = hwnd;
}

pub fn install() {
    imp::install();
}

/// Hides the main window into the tray. Only Windows can hide a window; elsewhere the caller minimises it.
#[cfg(windows)]
pub use imp::show_minimized_if_hidden;

#[cfg(windows)]
pub fn hide_main_window() {
    imp::hide_main_window();
}

#[cfg(windows)]
pub fn main_window_hidden() -> bool {
    imp::main_window_hidden()
}

/// Brings the main window back (from the tray or behind a game).
pub fn restore_main_window() {
    #[cfg(windows)]
    imp::restore_main_window();
    #[cfg(not(windows))]
    push(Command::Show);
}
