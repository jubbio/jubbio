use super::controls::{panel, title, toggle_row};
use super::view::{Changes, Section, Switch};
use super::{trs, HomeView, Select, ShortcutKind, Tab, Theme};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

#[cfg(all(test, debug_assertions))]
#[gpui::test]
fn native_voice_tabs_follow_the_current_viewport_and_switch_without_saving(cx: &mut gpui::TestAppContext) {
    use gpui::{px, size, Modifiers};
    cx.update(jubbio_ui::init);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("voice+video-dirty".to_owned(), cx);
        home
    });
    for (width, columns) in [(1408., 4), (837., 2), (580., 1), (1408., 4)] {
        cx.simulate_resize(size(px(width), px(900.)));
        for _ in 0..2 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
        }
        let tabs = Section::ALL.map(|(tab, ..)| {
            cx.debug_bounds(tab.id()).unwrap_or_else(|| {
                let state = view.read_with(cx, |home, _| home.settings.as_ref().map(|s| (s.active == Tab::Voice, s.voice.section)));
                panic!("missing {} at width {width}: {state:?}", tab.id())
            })
        });
        for (i, rect) in tabs.iter().enumerate() {
            assert!(rect.origin.x >= px(0.) && rect.right() <= px(width), "tab outside window: {rect:?}");
            assert_eq!(rect.origin.y == tabs[0].origin.y, i < columns, "width={width} tab {i}");
        }
        let section = if width == 837. { Section::Shortcuts } else { Section::Video };
        let target = cx.debug_bounds(section.id()).unwrap();
        cx.simulate_click(target.center(), Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear());
        view.read_with(cx, |home, _| {
            let settings = home.settings.as_ref().unwrap();
            assert_eq!(settings.voice.section, section);
            assert!(settings.dirty, "tab change must not discard the camera draft");
        });
    }
}

impl HomeView {
    #[cfg(debug_assertions)]
    pub(crate) fn bench_voice_settings(&mut self, case: &str, cx: &mut Context<Self>) -> bool {
        use crate::{home::Fetch, voice::devices::Devices};
        let section = match case {
            "audio" | "loading" | "empty" | "error" | "ptt" => Section::Audio,
            "video" | "video-dirty" => Section::Video,
            "shortcuts" => Section::Shortcuts,
            "sounds" => Section::Sounds,
            _ => return false,
        };
        let Some(state) = self.settings.as_mut() else { return false };
        state.voice_devices = Some(match case {
            "loading" => Fetch::Loading,
            "empty" => Fetch::Ready(Devices::default()),
            "error" => Fetch::Failed(String::new()),
            _ => {
                let mut devices = Devices::default();
                devices.inputs.push(("fixture-mic".into(), "USB Mikrofon".into()));
                devices.outputs.push(("fixture-output".into(), "Kulaklık".into()));
                Fetch::Ready(devices)
            }
        });
        if case == "ptt" { state.voice.prefs.push_to_talk = true; }
        if case == "video-dirty" { state.voice.layout.toggle(Switch::Camera, &self.voice.panel.view); }
        self.select_voice_section(section, cx);
        self.settings_recompute_dirty();
        true
    }

    pub(super) fn select_voice_section(&mut self, section: Section, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut().filter(|s| s.active == Tab::Voice) else { return };
        if state.voice.section == section { return; }
        state.voice.section = section;
        state.voice_shortcut = Default::default();
        state.content_scroll.set_offset(gpui::point(px(0.), px(0.)));
        self.settings_stop_voice_mic_test();
        cx.notify();
    }

    pub(super) fn voice_section_tabs(&self, section: Section, width: f32, cx: &mut Context<Self>) -> jubbio_ui::Tabs {
        let mut tabs = jubbio_ui::Tabs::new("voice-settings-sections", section.id())
            .settings_grid(Section::columns(width));
        for (key, title, icon) in Section::ALL {
            tabs = tabs.tab_with_icon(key.id(), trs(title), icon);
        }
        tabs.on_change(cx.listener(|this, id: &SharedString, _, cx| {
            if let Some((key, ..)) = Section::ALL.into_iter().find(|(key, ..)| key.id() == id.as_ref()) {
                this.select_voice_section(key, cx);
            }
        }))
    }

    pub(super) fn commit_voice_layout(&mut self, changes: Changes, epoch: u64) {
        if !changes.pending() { return; }
        if changes.merge(&mut self.voice.panel.view) {
            self.toggle_own_screen_preview();
        } else {
            self.voice.panel.view.save();
        }
        if let Some(state) = self.settings.as_mut().filter(|s| s.fetch_epoch == epoch && s.voice.layout == changes) {
            state.voice.layout = Default::default();
        }
    }

    fn layout_row(&self, key: Switch, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else { return div().into_any_element() };
        let value = state.voice.layout.value(key, &self.voice.panel.view);
        let on_toggle = cx.listener(move |this, _, _, cx| {
            if let Some(state) = this.settings.as_mut().filter(|s| !s.saving) {
                state.voice.layout.toggle(key, &this.voice.panel.view);
                this.settings_recompute_dirty();
                cx.notify();
            }
        });
        let ends = (matches!(key, Switch::Camera | Switch::NoVideo), matches!(key, Switch::HidePreview));
        toggle_row(key.label(), key.label(), None, value, state.saving, ends, on_toggle)
    }

    pub(super) fn voice_video_sections(&self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else { return div().into_any_element() };
        let motion = Select::new("voice-avatar-motion", Some(SharedString::from(state.voice.prefs.avatar_animation.name())))
            .full_width()
            .height(40.)
            .option("speaking", trs("voiceRoster.speaking"))
            .option("always", trs("voiceRoster.always"))
            .option("never", trs("voiceRoster.never"))
            .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                if let Some(s) = this.settings.as_mut() {
                    s.voice.prefs.avatar_animation = crate::voice::prefs::AvatarAnimation::parse(value.as_ref());
                }
                this.settings_recompute_dirty();
                cx.notify();
            }));
        let inline = width >= 448.;
        let motion_row = div()
            .w_full().flex().gap(px(12.)).px(px(16.)).py(px(12.))
            .map(|d| if inline { d.items_center() } else { d.flex_col() })
            .child(div().min_w_0().when(inline, |d| d.flex_1())
                .text_size(px(13.)).line_height(px(19.5)).font_weight(FontWeight::SEMIBOLD)
                .text_color(Theme::text_primary()).child(trs("voiceRoster.avatar")))
            .child(div().when(inline, |d| d.w(px(224.))).child(motion))
            .into_any_element();
        div().w_full().flex().flex_col().gap(px(24.))
            .child(div().flex().flex_col().gap(px(12.))
                .child(title("voice.cameraAndStream"))
                .child(panel(vec![
                    self.layout_row(Switch::Camera, cx),
                    self.layout_row(Switch::Mirror, cx),
                    self.layout_row(Switch::HidePreview, cx),
                ])))
            .child(div().flex().flex_col().gap(px(12.))
                .child(title("voice.viewSettings"))
                .child(panel(vec![
                    self.layout_row(Switch::NoVideo, cx),
                    self.layout_row(Switch::Speakers, cx),
                    motion_row,
                ])))
            .into_any_element()
    }

    pub(super) fn voice_shortcut(&mut self, kind: ShortcutKind, cx: &mut Context<Self>) -> AnyElement {
        let (icon, label, about) = match kind {
            ShortcutKind::Ptt => ("icons/solar-microphone-bold-duotone.svg", "voice.pttLabel", "voice.pttDescription"),
            ShortcutKind::Mute => ("icons/solar-muted-bold-duotone.svg", "voice.muteLabel", "voice.muteDescription"),
            ShortcutKind::Deafen => ("icons/solar-headphones-round-bold-duotone.svg", "voice.deafenLabel", "voice.deafenDescription"),
        };
        let choose_mode = kind == ShortcutKind::Ptt && self.settings.as_ref().is_none_or(|s| !s.voice.prefs.push_to_talk);
        self.voice_shortcut_row(kind, icon, label, about, choose_mode, cx)
    }

    pub(super) fn voice_shortcuts(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div().w_full().flex().flex_col().gap(px(12.))
            .child(title("voice.shortcuts"))
            .child(panel(vec![
                self.voice_shortcut(ShortcutKind::Ptt, cx),
                self.voice_shortcut(ShortcutKind::Mute, cx),
                self.voice_shortcut(ShortcutKind::Deafen, cx),
            ]))
            .into_any_element()
    }
}
