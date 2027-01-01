//! Jubbio on GPUI (successor of the Slint client in `jubbio-native`).
// A release build is a window program: without this Windows opens a console window next to it on every start. Debug builds
// keep the console for the log lines.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod actions;
mod drafts;
mod name_style;
mod profile_effects;
mod overlay;
mod updater;
#[cfg(test)]
mod backend_events_tests;
mod activity;
mod api;
mod bench;
mod startup;
mod shell_cache;
mod api_feedback;
mod app_api;
mod app_store;
mod app_tour;
mod auth;
mod category_settings;
mod channel_settings;
mod settings_permissions;
mod channels_store;
mod chat;
mod content;
mod create_group;
mod create_server;
mod dashboard;
mod dates;
mod diagnostics;
mod discover;
mod dm_cards;
mod dm_profile;
mod group_members;
mod friend_events;
mod members_presence;
mod members_sidebar;
mod download;
mod edit_group;
mod feed;
mod forum;
mod forward_dialog;
mod friends;
mod gallery;
mod gateway;
mod google;
mod guild_channels;
mod guild_preview;
mod guild_suggestions;
mod guild_admin_tools;
mod shared_guild_actions;
mod developer_actions;
mod guild_community;
mod invite_modal;
mod app_bridge;
mod app_channel;
mod app_transport;
mod member_journey;
mod quick_switcher;
mod shortcuts;
mod folder_modal;
mod timeout_modal;
mod moderation_ui;
mod banners;
mod device_alerts;
mod changelog_ui;
mod guild_update;
mod dm_call;
mod gw_events;
mod gw_stores;
mod home;
mod http_log;
mod home_data;
mod i18n;
mod scroll_cull {
    //! The kit's scroll-time culling (`jubbio_ui::scroll_cull`), under the path the pages already use.
    pub use jubbio_ui::scroll_cull::{cull, page};
}
mod input;
mod app_notifications;
mod legacy_session;
mod link_warning;
mod media;
mod menus;
mod navigation;
mod nexus;
mod os;
mod panes;
mod platform;
mod profile_modal;
mod profile_store;
mod profile_suggestions;
mod account_suggestions;
mod profile_theme;
mod rail;
mod permissions;
mod guild_access;
mod guild_actions;
mod reaction_hover;
mod realtime;
mod realtime_data;
mod report_dialog;
mod rest;
mod rules;
mod server;
mod server_tag;
mod server_settings;
mod server_settings_community;
mod server_settings_hooks;
mod server_settings_creator;
mod server_settings_emojis;
mod server_settings_invites;
mod server_settings_members;
mod server_settings_onboarding;
mod server_settings_ownership;
mod server_settings_partnership;
mod server_settings_perms;
mod server_settings_roles;
mod server_settings_template;
mod server_settings_theme;
mod session;
mod session_refresh;
mod shell;
mod sidebar;
mod start_chat;
mod store;
mod store_detail;
#[cfg(test)]
mod store_layout_tests;
mod store_oauth;
mod stream_embed;
mod stream_channel;
mod tasks;
mod theme;
mod title_bar;
mod ui;
mod forum_prefs;
mod forum_unread;
mod unread;
mod url_channel;
mod user_menu;
mod user_popover;
mod user_settings;
mod user_settings_voice;
mod user_settings_profile;
mod user_settings_profile_preview;
mod user_settings_profile_dialogs;
mod user_settings_modals;
mod audio_player;
mod video;
mod voice;
mod voice_recorder;
mod wire;

use gpui::{prelude::*, App, Application, Timer, WindowOptions};
use std::sync::Arc;
use std::time::Duration;

/// What the REST client asks for tokens (see `session_refresh`).
pub(crate) type C = Arc<dyn session_refresh::Session>;

/// Every file under `assets/`, embedded once by the `jubbio-ui` crate.
mod embedded {
    pub use jubbio_ui::assets::FILES;
}

use jubbio_ui::assets::Assets as EmbeddedAssets;

fn main() {
    let started = std::time::Instant::now();
    // Enter before the singleton, GPUI, login, updater and audio devices.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--screen-publisher")) {
        voice::run_screen_publisher();
        return;
    }
    #[cfg(target_os = "macos")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-webrtc-linkage")) {
        let has_category = objc2::runtime::AnyClass::get(c"NSString")
            .is_some_and(|class| class.class_method(objc2::sel!(stringForStdString:)).is_some());
        if !has_category {
            eprintln!("WebRTC: +[NSString stringForStdString:] is missing from the application executable");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    {
        let mut args = std::env::args_os().skip(1);
        if args.next().as_deref() == Some(std::ffi::OsStr::new("--register-notification-shortcut")) {
            let Some(path) = args.next() else { std::process::exit(2) };
            if let Err(error) = os::notifications::register_shortcut(&path) {
                eprintln!("notification shortcut: {error}");
                std::process::exit(1);
            }
            return;
        }
    }
    // Started from a terminal, a window program still writes to it (`eprintln!`, the benchmark's results); started from the
    // shell or a shortcut there is no console to join and this does nothing.
    #[cfg(all(windows, not(debug_assertions)))]
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
    // Inside a Flatpak the kernel keyring (keyutils) is blocked by the sandbox's seccomp filter; use the Secret Service
    // (org.freedesktop.secrets) alone there.
    #[cfg(target_os = "linux")]
    if platform::flatpak() {
        keyring::set_default_credential_builder(keyring::secret_service::default_credential_builder());
    }
    diagnostics::install();
    let benchmark = bench::requested().is_some();
    if !benchmark {
        if !os::singleton::acquire() {
            return;
        }
        // before anything writes the files that tell a new installation apart
        os::autostart::enable_on_first_run();
        #[cfg(windows)]
        os::notifications::register_process_identity();
        // Registration can launch several OS helpers. Links received on this
        // launch already went through the singleton and don't depend on it.
        let _ = std::thread::Builder::new().name("protocol-registration".into()).spawn(os::protocol::register);
    }
    let restore = (!benchmark && std::env::var_os("JUBBIO_FORCE_LOGIN").is_none())
        .then(|| startup::restore(started));
    // Select the desktop microphone front end before any WebRTC factory exists.
    webrtc_sys::audio_track::ffi::configure_native_microphone(100, true);
    let app = Application::new().with_assets(EmbeddedAssets);
    app.on_open_urls(|urls| {
        for url in urls {
            os::deep_link::push(url);
        }
    });
    let background = !benchmark && os::singleton::autostart();
    app.run(move |cx: &mut App| {
        // Inter as the application-wide font, and the kit's key bindings.
        jubbio_ui::init(cx);
        input::bind_keys(cx);
        // Keep offline previews on the secondary display without changing the saved application window.
        let preview_display = benchmark.then(|| {
            let primary = cx.primary_display()?.id();
            cx.displays().into_iter().find(|display| display.id() != primary)
        }).flatten();
        let display_id = preview_display.as_ref().map(|d| d.id());
        let rail_bench = bench::requested().as_deref() == Some("rail");
        if rail_bench && (display_id.is_none() || cx.displays().len() != 2) {
            eprintln!("rail bench requires a second display");
            cx.quit();
            return;
        }
        let bounds = if let Some(display) = preview_display {
            let screen = display.bounds();
            let size = gpui::size(screen.size.width.min(gpui::px(1280.)), (screen.size.height - gpui::px(64.)).min(gpui::px(800.)));
            eprintln!("bench-display secondary {screen:?}");
            if rail_bench {
                // Leave room for the Windows per-monitor DPI transition. Maximizing would steal focus.
                let origin = screen.origin + gpui::point(gpui::px(32.), gpui::px(16.));
                let size = gpui::size(gpui::px(960.), gpui::px(600.));
                gpui::WindowBounds::Windowed(gpui::Bounds::new(origin, size))
            } else {
                gpui::WindowBounds::Maximized(gpui::Bounds::centered_at(screen.center(), size))
            }
        } else {
            os::window_state::initial_bounds(cx)
        };
        let mut home_slot = None;
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(bounds),
                    display_id,
                    focus: display_id.is_none() && !background,
                    show: !cfg!(windows) || !background,
                    window_min_size: Some(gpui::size(gpui::px(os::window_state::MIN_WIDTH), gpui::px(os::window_state::MIN_HEIGHT))),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some(if rail_bench { "Jubbio Rail Bench" } else { "Jubbio" }.into()),
                        appears_transparent: true,
                        traffic_light_position: {
                            #[cfg(target_os = "macos")]
                            {
                                Some(gpui::Point {
                                    x: gpui::px(12.0),
                                    y: gpui::px(10.0),
                                })
                            }
                            #[cfg(not(target_os = "macos"))]
                            {
                                None
                            }
                        },
                    }),
                    ..Default::default()
                },
                |window, cx| {
                    window.enable_button_press_feedback();
                    let home = cx.new(|cx| home::HomeView::new(cx, restore));
                    home_slot = Some(home.clone());
                    home
                },
            )
            .expect("open window");
        #[cfg(target_os = "macos")]
        install_macos_menu(window, cx);
        if benchmark {
            if display_id.is_none() { cx.activate(true); }
            return;
        }
        let home = home_slot.expect("home view");
        home.update(cx, |home, cx| {
            os::deep_link::drain_and_apply(home, cx);
        });
        install_shell(&window, cx);

        let poll = cx.spawn(async move |cx| loop {
            Timer::after(Duration::from_millis(300)).await;
            let quit = os::window_state::quitting();
            let _voice = window.update(cx, |home, window, cx| {
                if quit {
                    os::window_state::save(window);
                }
                os::deep_link::drain_and_apply(home, cx);
                for (url, name) in download::take_requests() {
                    home.download_chat_attachment(url, name, cx);
                }
                for command in os::tray::take_commands() {
                    match command {
                        #[cfg(not(windows))]
                        os::tray::Command::Show => window.activate_window(),
                        #[cfg(not(windows))]
                        os::tray::Command::Quit => os::window_state::request_quit(),
                        os::tray::Command::CheckUpdates => home.updater_check_by_user(cx),
                        #[cfg(windows)]
                        os::tray::Command::ToggleMic => home.toggle_self_mute(cx),
                        #[cfg(windows)]
                        os::tray::Command::ToggleDeafen => home.toggle_self_deaf(cx),
                        #[cfg(windows)]
                        os::tray::Command::LeaveVoice => home.leave_voice(cx),
                    }
                }
                if let Some((guild, channel)) = os::notifications::take_click() {
                    open_notification(home, guild.as_deref(), &channel, cx);
                }
                #[cfg(windows)]
                return home.voice_buttons();
            });
            // outside the update: the shell's calls can pump messages back into the window
            #[cfg(windows)]
            if let Ok(voice) = _voice {
                os::taskbar::sync(voice);
            }
            if quit {
                let _ = cx.update(|cx| cx.quit());
                break;
            }
        });
        poll.detach();
        if !background {
            cx.activate(true);
        } else {
            #[cfg(not(windows))]
            let _ = window.update(cx, |_, window, _| window.minimize_window());
            // The Windows tray registers on a separate thread. Give it time
            // to start, then offer a taskbar entry if registration failed.
            #[cfg(windows)]
            cx.spawn(async move |_| {
                Timer::after(Duration::from_secs(2)).await;
                if !os::tray::available() {
                    os::tray::show_minimized_if_hidden();
                }
            }).detach();
        }
    });
}

#[cfg(target_os = "macos")]
gpui::actions!(jubbio, [Quit]);

#[cfg(target_os = "macos")]
fn install_macos_menu(window: gpui::WindowHandle<home::HomeView>, cx: &mut App) {
    cx.on_action(move |_: &Quit, cx| {
        os::window_state::request_quit();
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| os::window_state::save(window));
            cx.quit();
        });
    });
    cx.bind_keys([gpui::KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus(vec![gpui::Menu {
        name: "Jubbio".into(),
        items: vec![gpui::MenuItem::action(i18n::tr("tray.quit"), Quit)],
    }]);
}

/// Registers close-to-tray and the native tray, and remembers the main window handle.
fn install_shell(window: &gpui::WindowHandle<home::HomeView>, cx: &mut App) {
    let _ = window.update(cx, |_home, window, cx| {
        #[cfg(target_os = "macos")]
        _home.overlay_install_shortcut_monitor(window, cx);
        #[cfg(windows)]
        {
            use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = HasWindowHandle::window_handle(window) {
                if let RawWindowHandle::Win32(win) = handle.as_raw() {
                    os::tray::set_main_window(win.hwnd.get());
                    os::app_icon::install(win.hwnd.get() as usize);
                    os::taskbar::install(win.hwnd.get());
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let handle = HasWindowHandle::window_handle(window).ok().map(|h| h.as_raw());
            os::app_icon::install(match handle {
                Some(RawWindowHandle::Xcb(xcb)) => xcb.window.get() as usize,
                Some(RawWindowHandle::Xlib(xlib)) => xlib.window as usize,
                _ => 0,
            });
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        os::app_icon::install(0);
        // The status item of macOS must be created on this (main) thread.
        os::tray::install();
        window.on_window_should_close(cx, |window, _| {
            os::window_state::save(window);
            if os::tray::available() && !os::window_state::quitting() {
                #[cfg(windows)]
                os::tray::hide_main_window();
                // Only Windows can hide a window: elsewhere it is minimised and the tray brings it back.
                #[cfg(not(windows))]
                window.minimize_window();
                false
            } else {
                true
            }
        });
    });
}

fn open_notification(
    home: &mut home::HomeView,
    guild: Option<&str>,
    channel: &str,
    cx: &mut gpui::Context<home::HomeView>,
) {
    if let Some(guild) = guild {
        if let Some(position) = home
            .data()
            .and_then(|data| data.guilds.iter().position(|item| item.id == guild))
        {
            home.select(Some(position), cx);
            home.open_channel(channel.to_owned(), cx);
        }
    } else if let Some(position) = home
        .data()
        .and_then(|data| data.dms.iter().position(|dm| dm.channel_id == channel))
    {
        home.open_dm(position, cx);
    }
}

mod inbox;

/// The bytes of an embedded asset (`assets/<name>`), for code that decodes them itself.
pub(crate) fn embedded_asset(name: &str) -> Option<&'static [u8]> {
    jubbio_ui::assets::get(name)
}
