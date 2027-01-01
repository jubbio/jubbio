//! The dropdowns of the floating control bar (React `BarPopovers.tsx` / `ControlBarButtons.tsx`): the camera menu (device,
//! mirror, preview, video settings), the stream menu (mode, desktop audio, preview thumbnail, settings) and the leave
//! menu that replaces the leave key while a remote stream is being watched.
use super::capture::Source;
use super::{engine, quality_prefs, QualitySetting};
use crate::home::HomeView;
use crate::i18n::{tr};
use crate::menus::Owner;
use crate::ui::MenuEntry;
use crate::theme::{alpha, tw, Theme};
use gpui::{div, prelude::*, px, AnyElement, Context, Window};

impl HomeView {
    fn open_bar_menu(&mut self, owner: Owner, anchor_key: &'static str, entries: Vec<MenuEntry>, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_menu.as_ref().is_some_and(|open| std::mem::discriminant(&open.owner) == std::mem::discriminant(&owner)) {
            self.open_menu = None;
            cx.notify();
            return;
        }
        let Some(anchor) = crate::ui::anchor::bounds(anchor_key) else { return };
        self.show_menu(owner, entries, Vec::new(), anchor.origin, window, cx);
        if let Some(open) = &self.open_menu {
            open.menu.update(cx, |menu, _| {
                menu.set_toggle_trigger(anchor);
                menu.place_above(anchor, 13.0, window);
            });
        }
    }

    // --- camera ------------------------------------------------------------------------------------------------------

    pub(crate) fn open_voice_camera_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Sources);
        }
        let entries = self.voice_camera_entries();
        self.open_bar_menu(Owner::VoiceCamera, "voice-bar-camera-menu", entries, window, cx);
    }

    fn voice_cameras(&self) -> Vec<(String, String)> {
        self.voice
            .snapshot
            .sources
            .iter()
            .filter_map(|source| match source {
                Source::Camera { id, name } => Some((id.clone(), name.clone())),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn voice_camera_entries(&self) -> Vec<MenuEntry> {
        let cameras = self.voice_cameras();
        let stored = quality_prefs::camera_device();
        // `activeId = selected || cameras[0]`
        let active = stored.filter(|id| cameras.iter().any(|(camera, _)| camera == id)).or_else(|| cameras.first().map(|(id, _)| id.clone()));
        let active_name = active
            .as_ref()
            .and_then(|id| cameras.iter().find(|(camera, _)| camera == id))
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| tr("voice.screenShare.camera").to_owned());
        let mut devices: Vec<MenuEntry> = cameras
            .iter()
            .map(|(id, name)| MenuEntry::item(format!("camera-device:{id}"), name.clone()).selected(active.as_deref() == Some(id.as_str())))
            .collect();
        if devices.is_empty() {
            devices.push(MenuEntry::item("camera-none", tr("voice.noDevices")).disabled(true));
        }
        vec![
            MenuEntry::item("camera-devices", tr("voice.screenShare.camera"))
                .description(active_name)
                .submenu(devices)
                .submenu_width(256.0),
            MenuEntry::item("camera-mirror", tr("voice.mirrorCamera")).checked(self.voice.panel.view.mirror_camera).keep_open(),
            MenuEntry::item("camera-preview", tr("voice.previewCamera")).icon("icons/solar-eye-bold.svg").checked(self.voice.camera_preview).keep_open(),
            MenuEntry::separator(),
            MenuEntry::item("camera-settings", tr("voice.videoSettings")).icon("icons/solar-settings-bold.svg"),
        ]
    }

    pub(crate) fn voice_camera_picked(&mut self, action: &str, menu: &gpui::Entity<crate::ui::Menu>, cx: &mut Context<Self>) {
        if let Some(id) = action.strip_prefix("camera-device:") {
            self.choose_voice_camera(id.to_owned(), cx);
        } else {
            match action {
                "camera-mirror" => {
                    self.voice.panel.view.mirror_camera = !self.voice.panel.view.mirror_camera;
                    self.voice.panel.view.save();
                }
                "camera-preview" => self.set_voice_camera_preview(!self.voice.camera_preview, cx),
                "camera-settings" => self.start_voice_quality(false, cx),
                _ => return,
            }
        }
        let entries = self.voice_camera_entries();
        menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
        cx.notify();
    }

    /// `choose`: remembers the camera and, while the camera is on, switches to it.
    fn choose_voice_camera(&mut self, id: String, cx: &mut Context<Self>) {
        quality_prefs::set_camera_device(&id);
        let source = self.voice.snapshot.sources.iter().find(|source| matches!(source, Source::Camera { id: camera, .. } if *camera == id)).cloned();
        if let (Some(source), Some(engine)) = (source.clone(), &self.voice.engine) {
            if self.voice.snapshot.camera {
                engine.send(engine::Command::Video { source, audio: None });
            }
        }
        if self.voice.camera_preview {
            self.set_voice_camera_preview(true, cx);
        }
    }

    /// The camera the next start uses: the remembered one when it is still plugged in.
    pub(crate) fn voice_preferred_camera(&self) -> Option<Source> {
        let id = quality_prefs::camera_device()?;
        self.voice.snapshot.sources.iter().find(|source| matches!(source, Source::Camera { id: camera, .. } if *camera == id)).cloned()
    }

    /// The "Kamerayı önizle" switch: a local capture that is shown but never published.
    pub(crate) fn set_voice_camera_preview(&mut self, on: bool, cx: &mut Context<Self>) {
        self.voice.camera_preview = on;
        let source = on
            .then(|| {
                self.voice_preferred_camera().or_else(|| {
                    self.voice.snapshot.sources.iter().find(|source| matches!(source, Source::Camera { .. })).cloned()
                })
            })
            .flatten();
        if on && source.is_none() {
            self.voice.camera_preview = false;
        }
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::PreviewCamera { source, picker: false });
        }
        cx.notify();
    }

    // --- stream ------------------------------------------------------------------------------------------------------

    pub(crate) fn open_voice_stream_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fetch_voice_policy(cx);
        let entries = self.voice_stream_entries();
        self.open_bar_menu(Owner::VoiceStream, "voice-bar-screen-menu", entries, window, cx);
    }

    pub(crate) fn voice_stream_entries(&self) -> Vec<MenuEntry> {
        let stored = quality_prefs::load(true);
        let saved = QualitySetting::saved_screen(stored);
        let (h, fps) = self.voice.snapshot.screen_limits
            .map(|l| (l.height, l.fps)).unwrap_or((saved.height, saved.fps));
        let mode = QualitySetting::screen_preset(h, fps, stored);
        let custom = mode.is_none();
        let (max_height, max_fps, _) = self.voice_policy_caps(true);
        let mut entries = vec![MenuEntry::heading(tr("voice.streamMode"))];
        for (index, preset) in QualitySetting::SCREEN.iter().enumerate() {
            let locked = i64::from(preset.height) > max_height || i64::from(preset.fps) > max_fps;
            entries.push(MenuEntry::item(format!("stream-mode:{index}"), tr(super::modals::SCREEN_PRESETS[index].0))
                .description(format!("{}p · {} FPS{}", preset.height, preset.fps, if locked { " · Nexus" } else { "" }))
                .selected(mode == Some(index)).disabled(locked));
        }
        entries.push(
            MenuEntry::item("stream-custom", tr("server.custom"))
                .description(tr("voice.customModeHint"))
                .selected(custom),
        );
        entries.push(MenuEntry::separator());
        entries.push(MenuEntry::item("stream-audio", tr("voice.captureDesktopAudio")).checked(quality_prefs::desktop_audio()).keep_open());
        entries.push(MenuEntry::item("stream-hidepreview", tr("voice.hideStreamPreview")).checked(self.voice.panel.view.hide_screen_preview).keep_open());
        #[cfg(windows)]
        entries.push(MenuEntry::item("stream-low-latency", tr("voice.lowLatencyVideo"))
            .description(tr("voice.lowLatencyVideoHint"))
            .checked(quality_prefs::low_latency_video()).keep_open());
        entries.push(MenuEntry::separator());
        if self.voice.snapshot.screen {
            use super::pen::Mode;
            let pen = &self.voice.snapshot.pen;
            entries.push(MenuEntry::heading(tr("screenPen.title")));
            if !self.voice.guild_id.as_deref().is_some_and(|g| g.starts_with("dm-call-")) {
                entries.push(MenuEntry::item("pen-room", tr(if pen.room { "screenPen.roomOn" } else { "screenPen.roomOff" }))
                    .selected(pen.mode == Some(Mode::Room)).disabled(pen.pending));
            }
            entries.push(MenuEntry::item("pen-allow", tr("screenPen.allow")).description(tr("screenPen.hint"))
                .selected(pen.mode == Some(Mode::Allow)).disabled(pen.pending));
            entries.push(MenuEntry::item("pen-off", tr("screenPen.off"))
                .selected(pen.mode == Some(Mode::Off) || pen.mode == Some(Mode::Room) && !pen.room
                    && self.voice.guild_id.as_deref().is_some_and(|g| g.starts_with("dm-call-"))).disabled(pen.pending));
            entries.push(MenuEntry::separator());
        }
        entries.push(MenuEntry::item("stream-settings", tr("voice.screenShareSettings")).icon("icons/solar-settings-bold.svg"));
        entries
    }

    pub(crate) fn voice_stream_picked(&mut self, action: &str, menu: &gpui::Entity<crate::ui::Menu>, cx: &mut Context<Self>) {
        if let Some(index) = action.strip_prefix("stream-mode:").and_then(|index| index.parse::<usize>().ok()) {
            self.pick_stream_mode(index, cx);
        } else {
            match action {
                "stream-custom" | "stream-settings" => {
                    self.start_voice_quality(true, cx);
                    return;
                }
                "stream-audio" => quality_prefs::set_desktop_audio(!quality_prefs::desktop_audio()),
                #[cfg(windows)]
                "stream-low-latency" => quality_prefs::set_low_latency_video(!quality_prefs::low_latency_video()),
                "pen-room" | "pen-allow" | "pen-off" => {
                    let mode = match action {
                        "pen-room" => super::pen::Mode::Room,
                        "pen-allow" => super::pen::Mode::Allow,
                        _ => super::pen::Mode::Off,
                    };
                    if let Some(engine) = &self.voice.engine {
                        engine.send(engine::Command::Pen(super::pen::Command::Set(mode)));
                    }
                    return;
                }
                "stream-hidepreview" => self.toggle_own_screen_preview(),
                _ => return,
            }
        }
        let entries = self.voice_stream_entries();
        menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
        cx.notify();
    }

    /// `pick`: stores the mode (dropping a custom value) and, while sharing, applies it to the live stream.
    fn pick_stream_mode(&mut self, index: usize, cx: &mut Context<Self>) {
        let preset = QualitySetting::SCREEN[index.min(QualitySetting::SCREEN.len() - 1)];
        let (max_height, max_fps, max_kbps) = self.voice_policy_caps(true);
        if i64::from(preset.height) > max_height || i64::from(preset.fps) > max_fps { return; }
        let height = i64::from(preset.height).min(max_height.max(2));
        let fps = i64::from(preset.fps).min(max_fps.max(1));
        let bitrate = i64::from(preset.bitrate).min(max_kbps);
        let mut settings = QualitySetting { width: 0, height: height as u32, fps: fps as u32, bitrate: bitrate.max(1) as u32 };
        settings.width = ((settings.height as f32 * 16.0 / 9.0) as u32).max(2);
        quality_prefs::save(true, quality_prefs::Stored::Preset(index));
        self.voice.screen_setting = settings;
        self.voice.quality_preset = index;
        if let (Some(engine), Some(limits)) = (&self.voice.engine, settings.limits()) {
            engine.send(engine::Command::Quality { screen: true, limits });
        }
        cx.notify();
    }

    // --- leave -------------------------------------------------------------------------------------------------------

    pub(crate) fn open_voice_leave_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entries = vec![MenuEntry::item("leave-call", tr("voice.leaveCall")).icon("icons/solar-call-cancel-bold.svg")];
        self.open_bar_menu(Owner::VoiceLeave, "voice-bar-leave-menu", entries, window, cx);
    }

    pub(crate) fn voice_leave_picked(&mut self, action: &str, cx: &mut Context<Self>) {
        if action == "leave-call" {
            self.leave_voice(cx);
        }
    }

    /// The left half of the split leave key: stops watching every remote stream (`handleStopWatching`).
    pub(crate) fn voice_stop_watching(&mut self, cx: &mut Context<Self>) {
        self.voice_set_watch(Default::default(), cx);
    }

    /// The streams this client receives (`watchStream` / `unwatchStream`): the engine follows the set.
    pub(crate) fn voice_set_watch(&mut self, watched: std::collections::BTreeSet<String>, cx: &mut Context<Self>) {
        self.voice.watch = watched;
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Watch(self.voice.watch.iter().cloned().collect()));
        }
        cx.notify();
    }
}

impl HomeView {
    /// The camera menu's preview: the local capture in a small card at the bottom left of the room, mirrored like the
    /// web's `-scale-x-100` when the mirror switch is on.
    pub(crate) fn voice_camera_preview_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.voice.camera_preview {
            return None;
        }
        let frame = self.voice.snapshot.videos.get("preview").map(|video| video.image.clone());
        let shown = match frame {
            Some(frame) if self.voice.panel.view.mirror_camera => {
                if let Some((source, mirrored)) = &self.voice.preview_mirror {
                    if std::sync::Arc::ptr_eq(source, &frame) {
                        Some(mirrored.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
                .or_else(|| {
                    if let Some(image) = frame.mirrored_planar() {
                        let image = std::sync::Arc::new(image);
                        self.voice.preview_mirror = Some((frame.clone(), image.clone()));
                        return Some(image);
                    }
                    let size = frame.size(0);
                    let (width, height): (u32, u32) = (size.width.0.try_into().ok()?, size.height.0.try_into().ok()?);
                    let pixels = super::panel::layout::mirror_pixels(width as usize, frame.as_bytes(0)?);
                    let image = std::sync::Arc::new(gpui::RenderImage::new([image::Frame::new(image::RgbaImage::from_raw(width, height, pixels)?)]));
                    self.voice.preview_mirror = Some((frame.clone(), image.clone()));
                    Some(image)
                })
            }
            other => other,
        };
        let weak = cx.entity().downgrade();
        Some(
            div()
                .absolute()
                .left(px(24.0))
                .bottom(px(96.0))
                .w(px(256.0))
                .h(px(144.0))
                .rounded(px(8.0))
                .overflow_hidden()
                .bg(tw::black())
                .border_1()
                .border_color(alpha(tw::white(), 0.1))
                .shadow_lg()
                .occlude()
                .child(match shown {
                    Some(image) => crate::media::picture(image, "voice-camera-preview").size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
                    None => div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.0))
                        .text_color(Theme::text_tertiary())
                        .child(tr("common.loading"))
                        .into_any_element(),
                })
                .child(
                    div()
                        .id("voice-camera-preview-close")
                        .absolute()
                        .top(px(6.0))
                        .right(px(6.0))
                        .size(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alpha(tw::black(), 0.55))
                        .cursor_pointer()
                        .child(crate::ui::icon("icons/lucide-x.svg", 14.0, tw::white()))
                        .on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.set_voice_camera_preview(false, cx));
                        }),
                )
                .into_any_element(),
        )
    }
}
