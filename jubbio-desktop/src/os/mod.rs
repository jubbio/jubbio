//! Desktop shell pieces that sit outside the GPUI render tree (PK-2).

pub mod app_icon;
pub mod autostart;
pub mod deep_link;
pub mod global_hook;
pub mod notifications;
pub mod permissions;
pub mod protocol;
pub mod singleton;
#[cfg(windows)]
pub mod taskbar;
pub mod tray;
pub mod window_state;
