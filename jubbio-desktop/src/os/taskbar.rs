//! The voice buttons under the taskbar preview (`ITaskbarList3`): microphone, deafen and leave while in a room.
//! Everything here runs on the window's thread; only `current` is also read by the tray's thread.

use crate::os::tray::Command;
use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    ITaskbarList3, TaskbarList, THBF_DISABLED, THBF_ENABLED, THBF_HIDDEN, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, RegisterWindowMessageW, WM_COMMAND};

/// `THBN_CLICKED`, in the high word of `WM_COMMAND`.
const CLICKED: usize = 0x1800;
const MIC: u32 = 1;
const DEAF: u32 = 2;
const LEAVE: u32 = 3;

/// What the buttons show while connected to a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceButtons {
    pub muted: bool,
    pub deafened: bool,
    /// Push-to-talk owns the microphone: its button is disabled.
    pub push_to_talk: bool,
}

impl VoiceButtons {
    pub fn mic_label(&self) -> &'static str {
        crate::i18n::tr(if self.push_to_talk {
            "voice.pttLabel"
        } else if self.muted {
            "app.voicePanel.unmute"
        } else {
            "app.voicePanel.mute"
        })
    }

    pub fn deaf_label(&self) -> &'static str {
        crate::i18n::tr(if self.deafened { "app.voicePanel.undeafen" } else { "app.voicePanel.deafen" })
    }

    pub fn leave_label(&self) -> &'static str {
        crate::i18n::tr("voiceReconnect.disconnect")
    }
}

static CURRENT: Mutex<Option<VoiceButtons>> = Mutex::new(None);

thread_local! {
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static ADDED: Cell<bool> = const { Cell::new(false) };
    static CREATED_MESSAGE: Cell<u32> = const { Cell::new(0) };
    static LIST: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
    /// mic on, mic off, headphones on, headphones off, leave
    static ICONS: [isize; 5] = [
        icon(include_bytes!("../../assets/thumbar/mic-on.png")),
        icon(include_bytes!("../../assets/thumbar/mic-off.png")),
        icon(include_bytes!("../../assets/thumbar/headphone-on.png")),
        icon(include_bytes!("../../assets/thumbar/headphone-off.png")),
        icon(include_bytes!("../../assets/thumbar/disconnect.png")),
    ];
}

fn icon(png: &[u8]) -> isize {
    unsafe { CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x0003_0000, 16, 16, 0) as isize }
}

pub fn current() -> Option<VoiceButtons> {
    *CURRENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Listens for the buttons' clicks on the main window. Call on its thread.
pub fn install(hwnd: isize) {
    let name: Vec<u16> = "TaskbarButtonCreated".encode_utf16().chain(Some(0)).collect();
    CREATED_MESSAGE.set(unsafe { RegisterWindowMessageW(name.as_ptr()) });
    if unsafe { SetWindowSubclass(hwnd as HWND, Some(procedure), 1, 0) } != 0 {
        WINDOW.set(hwnd);
    }
}

/// Shows the buttons for the state of the room, or hides them outside one.
pub fn sync(state: Option<VoiceButtons>) {
    let previous = std::mem::replace(&mut *CURRENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), state);
    if previous != state || (state.is_some() && !ADDED.get()) {
        apply(state);
    }
}

fn button(id: u32, icon: isize, tip: &str, hidden: bool, disabled: bool) -> THUMBBUTTON {
    let mut button = THUMBBUTTON {
        dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
        iId: id,
        hIcon: HICON(icon),
        dwFlags: if hidden {
            THBF_HIDDEN
        } else if disabled {
            THBF_DISABLED
        } else {
            THBF_ENABLED
        },
        ..Default::default()
    };
    // the last unit stays zero
    let room = button.szTip.len() - 1;
    for (slot, unit) in button.szTip[..room].iter_mut().zip(tip.encode_utf16()) {
        *slot = unit;
    }
    button
}

fn apply(state: Option<VoiceButtons>) {
    let hwnd = WINDOW.get();
    // buttons can be added once and never removed, only hidden
    if hwnd == 0 || (state.is_none() && !ADDED.get()) {
        return;
    }
    let list = LIST.with(|list| list.borrow().clone()).or_else(|| {
        let list: ITaskbarList3 = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }.ok()?;
        unsafe { list.HrInit() }.ok()?;
        LIST.with(|slot| *slot.borrow_mut() = Some(list.clone()));
        Some(list)
    });
    let Some(list) = list else { return };
    let hidden = state.is_none();
    let shown = state.unwrap_or(VoiceButtons { muted: false, deafened: false, push_to_talk: false });
    let icons = ICONS.with(|icons| *icons);
    let buttons = [
        button(MIC, icons[usize::from(shown.muted)], shown.mic_label(), hidden, shown.push_to_talk),
        button(DEAF, icons[2 + usize::from(shown.deafened)], shown.deaf_label(), hidden, false),
        button(LEAVE, icons[4], shown.leave_label(), hidden, false),
    ];
    let window = windows::Win32::Foundation::HWND(hwnd);
    if ADDED.get() {
        let _ = unsafe { list.ThumbBarUpdateButtons(window, &buttons) };
    } else if unsafe { list.ThumbBarAddButtons(window, &buttons) }.is_ok() {
        ADDED.set(true);
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_COMMAND && (wparam >> 16) & 0xffff == CLICKED {
        match (wparam & 0xffff) as u32 {
            MIC => crate::os::tray::push(Command::ToggleMic),
            DEAF => crate::os::tray::push(Command::ToggleDeafen),
            LEAVE => crate::os::tray::push(Command::LeaveVoice),
            _ => {}
        }
        return 0;
    }
    // the taskbar button is new (first shown, back from the tray, Explorer restarted): it has no buttons yet
    if message != 0 && message == CREATED_MESSAGE.get() {
        ADDED.set(false);
        apply(current());
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
}
