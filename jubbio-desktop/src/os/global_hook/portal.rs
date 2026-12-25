//! Push-to-talk, mute, deafen and overlay shortcuts through the xdg-desktop-portal `GlobalShortcuts` interface: the only
//! way an app in a Flatpak sandbox (and on Wayland at all) hears keys while another window has the focus.
//!
//! It differs from the Windows/X11 hook in one way the person will notice: the compositor owns the real key. The binding
//! from the settings page is only offered as the preferred trigger (XDG shortcut syntax, `CTRL+ALT+v`); the desktop shows
//! its own confirmation and lets the person pick another key, and mouse buttons or a lone modifier cannot be offered at all.
//! A desktop without the portal (or one that answers with an error) falls back to the X11 listener.
use super::*;
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static UNAVAILABLE: AtomicBool = AtomicBool::new(false);

pub(crate) fn shortcuts_unavailable() -> bool {
    UNAVAILABLE.load(Ordering::Relaxed)
}

fn set_unavailable(inner: &Inner, unavailable: bool) {
    if UNAVAILABLE.swap(unavailable, Ordering::Relaxed) != unavailable {
        inner.send(Event::PortalStatusChanged);
    }
}

pub fn install(inner: Arc<Inner>) {
    let spawned = std::thread::Builder::new().name("jubbio-global-shortcuts".into()).spawn({
        let inner = inner.clone();
        move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            let failure = match runtime {
                Ok(runtime) => match runtime.block_on(run(&inner)) {
                    Ok(()) => return,
                    Err(error) => error.to_string(),
                },
                Err(error) => error.to_string(),
            };
            eprintln!("voice: the GlobalShortcuts portal is not available ({failure}); listening on X11 instead");
            dispatch(&inner, "ptt", false);
            set_unavailable(&inner, true);
            super::rdev_hook::install(inner);
        }
    });
    if spawned.is_err() {
        eprintln!("voice: the global shortcut thread could not start");
        set_unavailable(&inner, true);
        super::rdev_hook::install(inner);
    }
}

/// What the portal is asked to bind, one entry per configured shortcut.
fn wanted(filters: &Filters) -> Vec<(&'static str, &'static str, Option<String>)> {
    let tr = crate::i18n::tr;
    [
        ("ptt", tr("voice.pttLabel"), filters.ptt.as_deref()),
        ("mute", tr("voice.muteLabel"), filters.mute.as_deref()),
        ("deafen", tr("voice.deafenLabel"), filters.deafen.as_deref()),
        ("overlay", tr("overlay.shortcutTitle"), filters.overlay.as_deref()),
    ]
    .into_iter()
    .filter(|(_, _, combo)| combo.is_some())
    .map(|(id, description, combo)| (id, description, combo.and_then(|combo| trigger(&parse_combo(Some(combo))?))))
    .collect()
}

async fn run(inner: &Arc<Inner>) -> ashpd::Result<()> {
    let portal = GlobalShortcuts::new().await?;
    let mut activated = std::pin::pin!(portal.receive_activated().await?);
    let mut deactivated = std::pin::pin!(portal.receive_deactivated().await?);
    let mut bound: Option<Vec<(&'static str, Option<String>)>> = None;
    let mut session = None;
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let wanted = wanted(&inner.filters());
                let key: Vec<_> = wanted.iter().map(|(id, _, trigger)| (*id, trigger.clone())).collect();
                if bound.as_ref() == Some(&key) {
                    continue;
                }
                bound = Some(key);
                if let Some(old) = session.take() {
                    let old: ashpd::desktop::Session<'_, GlobalShortcuts<'_>> = old;
                    // Closing a session can lose the corresponding key-up.
                    dispatch(inner, "ptt", false);
                    let _ = old.close().await;
                }
                if wanted.is_empty() {
                    continue;
                }
                let shortcuts: Vec<NewShortcut> = wanted
                    .iter()
                    .map(|(id, description, trigger)| NewShortcut::new(*id, *description).preferred_trigger(trigger.as_deref()))
                    .collect();
                let created = portal.create_session().await?;
                // The answer comes after the desktop's own confirmation; a refusal leaves the shortcuts unbound.
                let result = portal.bind_shortcuts(&created, &shortcuts, None).await
                    .and_then(|request| request.response());
                let missing = match result {
                    Ok(bindings) => wanted.iter().any(|(id, _, _)| {
                        !bindings.shortcuts().iter().any(|key| key.id() == *id && !key.trigger_description().is_empty())
                    }),
                    Err(error) => {
                        eprintln!("voice: the global shortcuts were not bound: {error}");
                        true
                    }
                };
                set_unavailable(inner, missing);
                session = Some(created);
            }
            Some(event) = activated.next() => dispatch(inner, event.shortcut_id(), true),
            Some(event) = deactivated.next() => dispatch(inner, event.shortcut_id(), false),
        }
    }
}

fn dispatch(inner: &Inner, id: &str, pressed: bool) {
    match id {
        "ptt" => {
            if inner.ptt_active.swap(pressed, Ordering::SeqCst) != pressed {
                inner.send(Event::Ptt(pressed));
            }
        }
        "mute" if pressed => inner.send(Event::Mute),
        "deafen" if pressed => inner.send(Event::Deafen),
        "overlay" if pressed => inner.send(Event::Overlay),
        _ => {}
    }
}

/// The preferred trigger in the XDG shortcuts syntax; `None` for a mouse button or a modifier key on its own.
fn trigger(combo: &Combo) -> Option<String> {
    if combo.mouse {
        return None;
    }
    let key = keysym(&combo.key)?;
    let mut parts = Vec::new();
    if combo.ctrl {
        parts.push("CTRL");
    }
    if combo.alt {
        parts.push("ALT");
    }
    if combo.shift {
        parts.push("SHIFT");
    }
    if combo.meta {
        parts.push("LOGO");
    }
    parts.push(&key);
    Some(parts.join("+"))
}

/// The XKB keysym name of a `KeyboardEvent.code`.
fn keysym(code: &str) -> Option<String> {
    if let Some(letter) = code.strip_prefix("Key").filter(|rest| rest.len() == 1) {
        return Some(letter.to_ascii_lowercase());
    }
    if let Some(digit) = code.strip_prefix("Digit").filter(|rest| rest.len() == 1) {
        return Some(digit.to_owned());
    }
    if code.strip_prefix('F').is_some_and(|number| number.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n))) {
        return Some(code.to_owned());
    }
    Some(
        match code {
            "Space" => "space",
            "Enter" => "Return",
            "Escape" => "Escape",
            "Tab" => "Tab",
            "Backspace" => "BackSpace",
            "CapsLock" => "Caps_Lock",
            "Backquote" => "grave",
            "Minus" => "minus",
            "Equal" => "equal",
            "BracketLeft" => "bracketleft",
            "BracketRight" => "bracketright",
            "Backslash" => "backslash",
            "Semicolon" => "semicolon",
            "Quote" => "apostrophe",
            "Comma" => "comma",
            "Period" => "period",
            "Slash" => "slash",
            "ArrowUp" => "Up",
            "ArrowDown" => "Down",
            "ArrowLeft" => "Left",
            "ArrowRight" => "Right",
            "Home" => "Home",
            "End" => "End",
            "PageUp" => "Page_Up",
            "PageDown" => "Page_Down",
            "Insert" => "Insert",
            "Delete" => "Delete",
            _ => return None,
        }
        .to_owned(),
    )
}
