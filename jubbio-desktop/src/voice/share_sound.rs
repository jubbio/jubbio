//! Screen audio belongs to this picker only, never to the voice microphone setting.
use super::desktop_audio::{eligible, Sound};
use crate::{
    home::{Fetch, HomeView},
    i18n::tr,
    theme::Theme,
    ui::Select,
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};

impl HomeView {
    pub(super) fn prepare_share_sound(&mut self, cx: &mut Context<Self>) {
        self.voice.picker_audio = Some(Sound::from(super::quality_prefs::desktop_audio()));
        self.refresh_voice_devices(cx);
    }

    fn share_inputs(&self) -> &[(String, String)] {
        match &self.voice.devices {
            Some(Fetch::Ready(devices)) => &devices.inputs,
            _ => &[],
        }
    }

    pub(super) fn chosen_share_sound(&self) -> Sound {
        self.voice
            .picker_audio
            .clone()
            .unwrap_or_else(|| super::quality_prefs::desktop_audio().into())
    }

    pub(super) fn allow_share_sound(&self, choice: &Sound) -> bool {
        choice.available(self.share_inputs())
    }

    pub(super) fn share_sound_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.chosen_share_sound();
        let valid = self.allow_share_sound(&current);
        let mut select = Select::new("share-sound-source", Some(SharedString::from(current.key())))
            .full_width()
            .option("off", tr("common.none"))
            .option("system", tr("voice.captureDesktopAudio"));
        for (id, name) in self.share_inputs() {
            if !eligible(id, name) {
                continue;
            }
            let option = Sound::Virtual {
                id: id.clone(),
                name: name.clone(),
            };
            if self.allow_share_sound(&option) {
                select = select.option(SharedString::from(option.key()), SharedString::from(name.clone()));
            }
        }
        let select = select.on_change(cx.listener(|this, key: &SharedString, _, cx| {
            let chosen = match key.as_ref() {
                "off" => Sound::Off,
                "system" => Sound::System,
                value => {
                    let Some(id) = value.strip_prefix("input:") else {
                        return;
                    };
                    let Some((id, name)) = this.share_inputs().iter().find(|(k, _)| k == id) else {
                        return;
                    };
                    Sound::Virtual {
                        id: id.clone(),
                        name: name.clone(),
                    }
                }
            };
            if this.allow_share_sound(&chosen) {
                this.voice.picker_audio = Some(chosen);
                cx.notify();
            }
        }));
        div()
            .w_full()
            .flex_none()
            .px(px(20.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .text_size(px(12.0))
            .text_color(Theme::text_secondary())
            .child(tr("virtualAudio.source"))
            .child(select)
            .when(matches!(current, Sound::Virtual { .. }), |body| {
                body.child(tr(if valid {
                    "virtualAudio.warning"
                } else {
                    "virtualAudio.unavailable"
                }))
            })
            .into_any_element()
    }
}

#[cfg(any(test, debug_assertions))]
impl HomeView {
    /// An offline source picker. No capture or device enumeration is started.
    pub(crate) fn bench_share_audio(&mut self, mode: &str) {
        use super::{capture::Source, devices::Devices, engine, ui, VoiceStatus};
        self.voice_prepare_join("qa-guild".into(), "qa-chat".into(), "Genel Ses".into());
        self.voice.status = VoiceStatus::Joined;
        self.voice.snapshot.phase = engine::Phase::Connected;
        self.voice.snapshot.identity = "1".into();
        self.voice.picker = Some(true);
        self.voice.picker_tab = ui::PickerTab::Applications;
        let mut devices = Devices::default();
        let id = String::from("vb-cable");
        let name = String::from("CABLE Output (VB-Audio Virtual Cable)");
        devices.inputs.push(("internal-mic".into(), "Mikrofon".into()));
        if !matches!(mode, "missing" | "empty") {
            devices.inputs.push((id.clone(), name.clone()));
        }
        self.voice.devices = Some(Fetch::Ready(devices));
        self.voice.picker_audio = Some(match mode {
            "system" => Sound::System,
            "off" => Sound::Off,
            _ => Sound::Virtual { id, name },
        });
        if mode != "empty" {
            self.voice.snapshot.sources = ["Jubbio", "Tarayıcı", "Sunum"]
                .into_iter().enumerate().map(|(i, label)| Source::Screen {
                    id: 2000 + i as u64, name: label.into(), window: true,
                }).collect();
            self.voice.picker_selected = Some(ui::source_key(&self.voice.snapshot.sources[0]));
        }
    }
}

#[cfg(test)]
#[gpui::test]
fn share_source_disappearing_keeps_picker_open_without_substituting_mic(cx: &mut gpui::TestAppContext) {
    use gpui::AppContext as _;
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |view, cx| {
        view.bench_share_audio("selected");
        let choice = view.chosen_share_sound();
        let microphone = view.voice.prefs.input_device.clone();
        assert!(view.allow_share_sound(&choice));
        view.voice.devices = Some(Fetch::Ready(super::devices::Devices::default()));
        assert!(!view.allow_share_sound(&choice));
        let source = view.voice_picker_choice().unwrap();
        view.start_picked_source(source, cx);
        assert_eq!(view.voice.picker, Some(true));
        assert!(view.chosen_share_sound() == choice);
        assert_eq!(view.voice.prefs.input_device, microphone);
        assert!(view.allow_share_sound(&Sound::Off));
        assert!(view.allow_share_sound(&Sound::System));
    });
}
