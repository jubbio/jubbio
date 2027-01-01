use super::{capture::Source, engine, VoiceStatus};
use crate::ui::dialog::dialog_title;
use crate::{
    home::HomeView,
    i18n::tr,
    theme::{alpha, tw, Theme},
    ui::{icon, Dialog},
};
use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, FontWeight, MouseButton, SharedString};

/// The three tabs of `ScreenShareModal`.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PickerTab {
    #[default]
    Applications,
    Screens,
    Camera,
}

impl PickerTab {
    fn matches(self, source: &Source) -> bool {
        match (self, source) {
            (Self::Applications, Source::Screen { window, .. }) => *window,
            (Self::Screens, Source::Screen { window, .. }) => !*window,
            (Self::Camera, Source::Camera { .. }) => true,
            _ => false,
        }
    }
}

/// Stable identity of a source for the selection ring.
pub(crate) fn source_key(source: &Source) -> String {
    match source {
        Source::Camera { id, .. } => format!("camera:{id}"),
        Source::Screen { id, window, .. } => format!("screen:{window}:{id}"),
    }
}

pub(super) fn picker_camera_key(source: &Source) -> String {
    format!("picker-{}", source_key(source))
}

impl HomeView {
    /// Dialog stack of the voice feature: permission/blocked/reconnect first (they belong to the join flow), then the
    /// source picker with the quality dialog above it (the picker's quality key opens it).
    pub(crate) fn voice_layer(&mut self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(modal) = self.voice_permission_modal(cx) {
            return Some(modal);
        }
        if self.voice.quality_preferences_only && self.voice.quality.is_some() {
            return self.voice_quality_modal(cx);
        }
        self.check_sound_editor_scope();
        if self.voice.status == VoiceStatus::Idle {
            return None;
        }
        if self.server_settings.is_none() {
            if let Some(modal) = self.voice_sound_add_dialog(cx) { return Some(modal); }
        }
        if let Some(modal) = self.voice_blocked_modal(cx) {
            return Some(modal);
        }
        if let Some(modal) = self.voice_reconnect_modal(cx) {
            return Some(modal);
        }
        if let Some(modal) = self.dm_social_prompt(cx) {
            return Some(modal);
        }
        let picker = self.voice_picker_dialog(cx);
        let quality = self.voice_quality_modal(cx);
        let stats = self.voice_stream_stats_dialog(cx);
        if let Some(dialog) = self.voice_app_picker_panel(window, cx) {
            return Some(dialog);
        }
        match (picker, quality, stats) {
            (None, None, None) => self.voice_soundboard_panel(window, cx),
            (picker, quality, stats) => Some(
                div().absolute().inset_0().children(picker).children(quality).children(stats).into_any_element(),
            ),
        }
    }

    /// React `ScreenShareModal` (desktop picker): the title and the three tabs, the source tiles or the cameras, and the
    /// footer with the quality key, the share key and the preview menu.
    fn voice_picker_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.voice.picker?;
        let tab = self.voice.picker_tab;
        let selected = self.voice.picker_selected.clone();
        let sources: Vec<Source> = self.voice.snapshot.sources.iter().filter(|source| tab.matches(source)).cloned().collect();
        let sharing = self.voice.screen_active();
        let weak = cx.entity().downgrade();

        // Header: the title and the tab strip (`flex gap-1 p-[3px] rounded-[10px] bg-white/[0.04]`).
        let tabs = [
            (PickerTab::Applications, "voice.screenShare.applications", "icons/solar-screencast-bold-duotone.svg"),
            (PickerTab::Screens, "voice.screenShare.screens", "icons/solar-monitor-bold-duotone.svg"),
            (PickerTab::Camera, "voice.screenShare.camera", "icons/solar-camera-bold-duotone.svg"),
        ];
        let mut strip = div().flex().gap(px(4.0)).p(px(3.0)).rounded(px(10.0)).bg(alpha(tw::white(), 0.04));
        for (kind, label, glyph) in tabs {
            let active = tab == kind;
            strip = strip.child(
                div()
                    .id(SharedString::from(format!("voice-picker-tab-{label}")))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .py(px(9.0))
                    .px(px(12.0))
                    .rounded(px(7.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .when(active, |d| d.bg(Theme::surface_raised()).text_color(Theme::text_primary()))
                    .when(!active, |d| d.text_color(Theme::text_tertiary()).hover(|s| s.text_color(Theme::text_secondary())))
                    .child(icon(glyph, 15.0, if active { Theme::text_primary() } else { Theme::text_tertiary() }))
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.voice.picker_tab == kind { return; }
                        this.stop_picker_camera();
                        this.voice.picker_tab = kind;
                        this.voice.picker_selected = None;
                        this.sync_picker_camera(cx);
                        cx.notify();
                    })),
            );
        }
        let header = div()
            .px(px(20.0))
            .pt(px(20.0))
            .pb(px(16.0))
            .child(div().mb(px(16.0)).child(dialog_title(tr("voice.screenShare.title"), 15.0)))
            .child(strip);

        // Screen/window tiles, a single camera preview, or the empty state.
        let camera = tab == PickerTab::Camera;
        let mut content = div().id("voice-sources-scroll").px(px(20.0)).pb(px(16.0)).max_h(px(340.0)).overflow_y_scroll();
        if sources.is_empty() {
            let glyph = match tab {
                PickerTab::Applications => "icons/solar-screencast-bold-duotone.svg",
                PickerTab::Screens => "icons/solar-monitor-bold-duotone.svg",
                PickerTab::Camera => "icons/solar-camera-bold-duotone.svg",
            };
            content = content.child(
                div()
                    .h(px(160.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .mb(px(12.0))
                            .size(px(56.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(16.0))
                            .bg(alpha(tw::white(), 0.04))
                            .child(icon(glyph, 28.0, alpha(Theme::text_tertiary(), 0.6))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(tr(if camera { "voice.screenShare.noCamera" } else { "voice.screenShare.noSource" })),
                    ),
            );
        } else if camera {
            if let Some(source) = sources.iter().find(|source| selected.as_ref().is_some_and(|key| *key == source_key(source))) {
                content = content.child(self.picker_camera_preview(source, &sources, cx));
            } else {
                content = content.child(div().h(px(198.0)).flex().items_center().justify_center()
                    .text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("voice.screenShare.cameraLoading")));
            }
        } else {
            let mut grid = div().w_full().grid().grid_cols(2).gap(px(12.0)).p(px(2.0));
            for (index, source) in sources.iter().cloned().enumerate() {
                let key = source_key(&source);
                let chosen = selected.as_deref() == Some(key.as_str());
                let name = source.name().to_owned();
                let pick = cx.listener({
                    let key = key.clone();
                    move |this, _, _, cx| {
                        this.voice.picker_selected = Some(key.clone());
                        cx.notify();
                    }
                });
                let check = chosen.then(|| {
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(Theme::accent_primary())
                        .child(icon("icons/lucide-check.svg", 12.0, tw::black()))
                });
                let id = ElementId::Name(format!("voice-source-{index}").into());
                // `aspect-video` tile on a black/80 ground: the still of the source (the placeholder glyph until it
                // arrives or when the preview switch is off), the name over a dark strip.
                let thumb = if self.voice.preview_disabled { None } else { self.voice.thumbs.get(&key).cloned() };
                grid = grid.child(
                    div()
                        .id(id)
                        .relative()
                        .min_w_0()
                        .h(px(97.0))
                        .rounded(px(12.0))
                        .overflow_hidden()
                        .cursor_pointer()
                        .bg(alpha(tw::black(), 0.8))
                        .border_1()
                        .when(chosen, |d| d.border_color(Theme::accent_primary()))
                        .when(!chosen, |d| d.border_color(alpha(tw::white(), 0.06)).hover(|s| s.border_color(alpha(tw::white(), 0.14))))
                        .child(match thumb {
                            Some(picture) => crate::media::picture(picture, format!("voice-thumb-{key}"))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(gpui::ObjectFit::Contain)
                                .into_any_element(),
                            None => div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(alpha(Theme::surface_inset(), 0.5))
                                .child(icon("icons/solar-screencast-bold-duotone.svg", 32.0, alpha(tw::white(), 0.2)))
                                .into_any_element(),
                        })
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(40.0))
                                .bg(gpui::linear_gradient(
                                    180.0,
                                    gpui::linear_color_stop(alpha(tw::black(), 0.0), 0.0),
                                    gpui::linear_color_stop(alpha(tw::black(), 0.9), 1.0),
                                )),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .px(px(10.0))
                                .pb(px(8.0))
                                .text_size(px(11.0))
                                .line_height(px(11.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(alpha(tw::white(), 0.9))
                                .truncate()
                                .child(SharedString::from(name)),
                        )
                        .children(check)
                        .on_click(pick),
                );
            }
            content = content.child(grid);
        }

        // Footer: the quality key (green dot while sharing), the share key, the preview menu key.
        let can_share = self.voice_picker_choice().is_some()
            && (tab == PickerTab::Camera || self.allow_share_sound(&self.chosen_share_sound()));
        let key_button = |id: &'static str| {
            div()
                .id(id)
                .h(px(38.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .rounded(px(12.0))
                .bg(alpha(tw::white(), 0.04))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(tw::white(), 0.07)))
        };
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(20.0))
            .py(px(14.0))
            .border_t_1()
            .border_color(alpha(tw::white(), 0.04))
            .bg(alpha(Theme::surface_base(), 0.5))
            .child(
                key_button("voice-picker-quality")
                    .px(px(12.0))
                    .child(icon("icons/solar-tuning-2-bold-duotone.svg", 18.0, Theme::text_secondary()))
                    .when(sharing, |d| d.child(div().size(px(6.0)).rounded_full().bg(tw::green_400())))
                    .on_click(cx.listener(|this, _, _, cx| this.start_voice_quality(true, cx))),
            )
            .child(
                div()
                    .id("voice-picker-share")
                    .flex_1()
                    .h(px(38.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.0))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .bg(Theme::accent_primary())
                    .text_color(Theme::on_accent_button())
                    .when(!can_share, |d| d.opacity(0.5))
                    .when(can_share, |d| d.cursor_pointer().hover(|s| s.opacity(0.9)))
                    .child(tr("voice.screenShare.share"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(source) = this.voice_picker_choice() {
                            this.start_picked_source(source, cx);
                        }
                    })),
            )
            .child(
                key_button("voice-picker-menu")
                    .w(px(38.0))
                    .child(crate::ui::anchor::probe("voice-picker-menu"))
                    .child(icon("icons/solar-menu-dots-bold.svg", 18.0, Theme::text_tertiary()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| this.open_voice_share_menu(window, cx))),
            );

        Some(
            Dialog::new("voice-sources")
                .plain()
                .max_width(400.0)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.close_voice_picker();
                        cx.notify();
                    });
                })
                .child(header)
                .child(content)
                .children((tab != PickerTab::Camera).then(|| self.share_sound_picker(cx)))
                .child(footer)
                .into_any_element(),
        )
    }

    fn picker_camera_preview(&self, source: &Source, sources: &[Source], cx: &mut Context<Self>) -> impl IntoElement {
        let key = picker_camera_key(source);
        let picture = self.voice.snapshot.videos.get(&key).map(|video| video.image.clone());
        let error = self.voice.snapshot.picker_camera_error.as_ref()
            .filter(|(failed, _)| *failed == key).map(|(_, error)| *error);
        let retry_source = source.clone();
        let panel = div().id("voice-picker-camera-preview").relative().w_full().h(px(198.0))
            .rounded(px(12.0)).overflow_hidden().bg(tw::black()).border_1().border_color(Theme::border_subtle())
            .child(match picture {
                Some(image) => crate::media::picture(image, key)
                    .absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
                None => div().absolute().inset_0().flex().flex_col().gap(px(8.0)).items_center().justify_center()
                    .text_size(px(12.0)).text_color(Theme::text_secondary())
                    .child(tr(error.unwrap_or("voice.screenShare.cameraLoading")))
                    .when(error.is_some(), |status| status.child(
                        div().id("voice-picker-camera-retry").px(px(12.0)).py(px(6.0)).rounded(px(8.0))
                            .bg(Theme::surface_overlay()).cursor_pointer().child(tr("voicePermission.retry"))
                            .on_click(cx.listener(move |this, _, _, cx| this.select_picker_camera(retry_source.clone(), cx))),
                    )).into_any_element(),
            })
            .child(div().absolute().left_0().right_0().bottom_0().px(px(12.0)).py(px(8.0))
                .bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(alpha(tw::black(), 0.0), 0.0),
                    gpui::linear_color_stop(alpha(tw::black(), 0.8), 1.0),
                ))
                .text_size(px(11.0)).text_color(tw::white()).truncate().child(source.name().to_owned()));
        let mut view = div().w_full().flex().flex_col().gap(px(12.0)).child(panel);
        if sources.len() > 1 {
            let mut devices = div().flex().flex_wrap().gap(px(8.0));
            for (index, device) in sources.iter().enumerate() {
                let active = device == source;
                let device = device.clone();
                devices = devices.child(div().id(("voice-picker-camera-device", index))
                    .max_w_full().truncate().px(px(12.0)).py(px(6.0)).rounded(px(8.0))
                    .text_size(px(11.0)).cursor_pointer()
                    .when(active, |row| row.bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text()))
                    .when(!active, |row| row.bg(Theme::surface_overlay()).text_color(Theme::text_secondary())
                        .hover(|style| style.text_color(Theme::text_primary())))
                    .child(device.name().to_owned())
                    .on_click(cx.listener(move |this, _, _, cx| this.select_picker_camera(device.clone(), cx))));
            }
            view = view.child(devices);
        }
        view
    }

    pub(super) fn open_camera_picker(&mut self, cx: &mut Context<Self>) {
        self.close_voice_picker();
        self.voice.picker = Some(false);
        self.voice.picker_tab = PickerTab::Camera;
        self.sync_picker_camera(cx);
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Sources);
        }
    }

    pub(super) fn sync_picker_camera(&mut self, cx: &mut Context<Self>) {
        if self.voice.picker.is_none() || self.voice.picker_tab != PickerTab::Camera
            || self.voice.snapshot.phase != engine::Phase::Connected
        {
            return;
        }
        if self.voice_picker_choice().is_some_and(|source| PickerTab::Camera.matches(&source)) {
            return;
        }
        if let Some(source) = self.voice_preferred_camera().or_else(|| {
            self.voice.snapshot.sources.iter().find(|source| PickerTab::Camera.matches(source)).cloned()
        }) {
            self.select_picker_camera(source, cx);
        } else {
            self.stop_picker_camera();
            self.voice.picker_selected = None;
        }
    }

    fn select_picker_camera(&mut self, source: Source, cx: &mut Context<Self>) {
        let key = source_key(&source);
        if self.voice.picker_selected.as_deref() == Some(&key)
            && !self.voice.snapshot.picker_camera_error.as_ref()
                .is_some_and(|(failed, _)| *failed == picker_camera_key(&source))
        { return; }
        self.voice.picker_selected = Some(key);
        self.voice.camera_preview = false;
        self.voice.preview_mirror = None;
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::PreviewCamera { source: Some(source), picker: true });
        }
        cx.notify();
    }

    fn stop_picker_camera(&self) {
        if self.voice.picker_tab == PickerTab::Camera && self.voice.picker_selected.is_some() {
            if let Some(engine) = &self.voice.engine {
                engine.send(engine::Command::PreviewCamera { source: None, picker: true });
            }
        }
    }

    pub(super) fn close_voice_picker(&mut self) {
        self.stop_picker_camera();
        self.voice.picker = None;
        self.voice.picker_audio = None;
        self.voice.picker_selected = None;
        self.clear_voice_thumbnails();
    }

    /// The source the share key would start.
    pub(crate) fn voice_picker_choice(&self) -> Option<Source> {
        let key = self.voice.picker_selected.as_deref()?;
        self.voice.snapshot.sources.iter().find(|source| source_key(source) == key).cloned()
    }

    /// `handleShare`: starts the capture of the chosen source and moves to the room.
    pub(crate) fn start_picked_source(&mut self, source: Source, cx: &mut Context<Self>) {
        let audio = matches!(&source, Source::Screen { .. }).then(|| self.chosen_share_sound());
        if audio.as_ref().is_some_and(|choice| !self.allow_share_sound(choice)) {
            self.toast(crate::auth::ToastKind::Warning, tr("virtualAudio.unavailable"), "", cx);
            return;
        }
        if !self.guard_voice_source(&source, cx) { return; }
        self.close_voice_picker();
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Video { source, audio });
        }
        self.open_voice_media(cx);
    }

    /// The `⋯` menu of the footer: the preview-thumbnail switch (`showPreview`).
    fn open_voice_share_menu(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(anchor) = crate::ui::anchor::bounds("voice-picker-menu") else { return };
        let entries = self.voice_share_menu_entries();
        self.show_menu(crate::menus::Owner::VoiceSharePreview, entries, Vec::new(), anchor.origin, window, cx);
        if let Some(open) = &self.open_menu {
            open.menu.update(cx, |menu, _| menu.place_above_end(anchor, 8.0, window));
        }
    }

    fn voice_share_menu_entries(&self) -> Vec<crate::ui::MenuEntry> {
        vec![crate::ui::MenuEntry::item("share-preview", tr("voice.screenShare.showPreview"))
            .description(tr("voice.screenShare.showPreviewDescription"))
            .checked(!self.voice.preview_disabled)
            .keep_open()]
    }

    pub(crate) fn voice_share_menu_picked(&mut self, action: &str, menu: &gpui::Entity<crate::ui::Menu>, cx: &mut Context<Self>) {
        if action != "share-preview" {
            return;
        }
        self.voice.preview_disabled = !self.voice.preview_disabled;
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Preview(!self.voice.preview_disabled));
        }
        let entries = self.voice_share_menu_entries();
        menu.update(cx, |menu, cx| menu.refresh_entries(entries, cx));
        cx.notify();
    }
}

/// What the in-game overlay's source picker lists (`overlay.html` source modal).
#[derive(Clone)]
pub(crate) struct OverlaySource {
    pub key: String,
    pub name: String,
    pub kind: OverlaySourceKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverlaySourceKind {
    Application,
    Screen,
    Camera,
}

impl HomeView {
    /// The overlay asks the engine for the screens, windows and cameras and captures their stills.
    pub(crate) fn overlay_open_sources(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Sources);
        }
        self.load_voice_thumbnails(cx);
    }

    pub(crate) fn overlay_sources(&self) -> Vec<OverlaySource> {
        self.voice
            .snapshot
            .sources
            .iter()
            .map(|source| OverlaySource {
                key: source_key(source),
                name: source.name().to_owned(),
                kind: match source {
                    Source::Camera { .. } => OverlaySourceKind::Camera,
                    Source::Screen { window: true, .. } => OverlaySourceKind::Application,
                    Source::Screen { .. } => OverlaySourceKind::Screen,
                },
            })
            .collect()
    }

    fn guard_voice_source(&mut self, source: &Source, cx: &mut Context<Self>) -> bool {
        let action = if matches!(source, Source::Camera { .. }) { "voice.camera" } else { "voice.stream" };
        let guild = self.voice.guild_id.clone();
        let allowed = self.guard_voice_moderation(action, guild.as_deref(), cx);
        if allowed && matches!(source, Source::Screen { .. }) { self.overlay_sharing_requested(cx); }
        allowed
    }

    /// `share-screen:` / `share-camera:` of the overlay: starts the capture of the chosen source.
    pub(crate) fn overlay_share(&mut self, key: &str, audio: bool, cx: &mut Context<Self>) {
        let Some(source) = self.voice.snapshot.sources.iter().find(|source| source_key(source) == key).cloned() else { return };
        if !self.guard_voice_source(&source, cx) { return; }
        if let Some(engine) = &self.voice.engine {
            engine.send(engine::Command::Video { source, audio: Some(audio.into()) });
        }
        self.clear_voice_thumbnails();
        cx.notify();
    }
}
