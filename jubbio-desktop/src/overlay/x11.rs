//! Linux (X11): always on top, out of the taskbar and, while it is only looked at, clicks pass through (an empty input
//! region). Wayland offers a client neither, so the overlay stays an ordinary window there.
use x11rb::connection::Connection;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt as _, EventMask};
use x11rb::wrapper::ConnectionExt as _;

pub fn style(window: u32, passive: bool) {
    let _ = apply(window, passive);
}

fn apply(window: u32, passive: bool) -> Result<(), Box<dyn std::error::Error>> {
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> { Ok(connection.intern_atom(false, name.as_bytes())?.reply()?.atom) };
    let state = atom("_NET_WM_STATE")?;
    for name in ["_NET_WM_STATE_ABOVE", "_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_STICKY"] {
        // 1 = add
        let event = ClientMessageEvent::new(32, window, state, [1, atom(name)?, 0, 1, 0]);
        connection.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event)?;
    }
    if passive {
        connection.shape_rectangles(shape::SO::SET, shape::SK::INPUT, x11rb::protocol::xproto::ClipOrdering::UNSORTED, window, 0, 0, &[])?;
    } else {
        connection.shape_mask(shape::SO::SET, shape::SK::INPUT, window, 0, 0, x11rb::NONE)?;
    }
    connection.flush()?;
    Ok(())
}
