//! The component gallery: every component of the kit in its variants, sizes and states, in the three
//! themes. The microphone test uses two local WebRTC peers without an account or server.
//!
//! ```text
//! cargo run -p jubbio-ui --example gallery
//! ```
//!
//! `JUBBIO_UI_THEME=dark|dark_v2|light` picks the starting theme and `JUBBIO_UI_SCROLL=<px>` the
//! starting scroll position (for screenshots).
use gpui::{
    point, size, Application, Bounds, ClickEvent, Div, FocusHandle, ScrollHandle, Task, TitlebarOptions, WindowBounds, WindowOptions,
};
use jubbio_ui::dialog::{dialog_body, dialog_description, dialog_footer, dialog_header, dialog_title};
use jubbio_ui::prelude::*;
use jubbio_ui::presence::presence_badge;
use jubbio_ui::sheet::{
    drawer_handle, sheet_description, sheet_footer, sheet_header, sheet_title,
};
use jubbio_ui::table::{table_caption, table_footer};
use jubbio_ui::{anchor, assets::Assets, FailedMessageNotice, ReleaseItem, ReleaseKind, ReleaseLabels, ReleaseList, ReleaseRow, ReleaseTimeline, SegmentedProgress};
use tokio::sync::{oneshot, watch};

#[path = "support/mic_loopback.rs"]
mod mic_loopback;

#[derive(PartialEq, Eq)]
enum MicState { Idle, Starting, Playing, Stopping }

struct Gallery {
    theme: SharedString,
    scroll: ScrollHandle,
    clicks: usize,
    agree: bool,
    newsletter: bool,
    sounds: bool,
    compact: bool,
    volume: f32,
    quality: f32,
    tab: SharedString,
    language: Option<SharedString>,
    region: Option<SharedString>,
    submitting: bool,
    dialog_open: bool,
    popover_open: bool,
    page: usize,
    sheet_open: bool,
    sheet_side: SheetSide,
    calendar_year: i32,
    calendar_month: u32,
    calendar_selected: Option<CalendarDate>,
    public_server: bool,
    nsfw: bool,
    hide_offline: bool,
    community: bool,
    toasts: Entity<ToastHost>,
    tour_step: Option<usize>,
    tour_focus: FocusHandle,
    before_tour_focus: Option<FocusHandle>,
    release_open: bool,
    release_dont_show: bool,
    release_selected: i64,
    failed_message: FailedMessageDemo,
    mic_devices: Option<mic_loopback::Devices>,
    mic_devices_loading: bool,
    mic_input: Option<SharedString>,
    mic_output: Option<SharedString>,
    mic_stop: Option<oneshot::Sender<()>>,
    mic_settings: mic_loopback::Settings,
    mic_changes: Option<watch::Sender<mic_loopback::Settings>>,
    mic_state: MicState,
    mic_error: Option<SharedString>,
    mic_noise_status: Option<SharedString>,
    mic_meter_task: Option<Task<()>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FailedMessageDemo { Failed, Retrying, Editing, Dismissed }

impl Gallery {
    fn new(cx: &mut Context<Self>) -> Self {
        let theme: SharedString = std::env::var("JUBBIO_UI_THEME").unwrap_or_else(|_| "dark".into()).into();
        apply_theme(&theme);
        let scroll = ScrollHandle::new();
        if let Some(offset) = std::env::var("JUBBIO_UI_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
            scroll.set_offset(point(px(0.0), px(-offset)));
        }
        let toasts = cx.new(|_| ToastHost::new());
        Self {
            theme,
            scroll,
            clicks: 0,
            agree: true,
            newsletter: false,
            sounds: true,
            compact: false,
            volume: 40.0,
            quality: 3.0,
            tab: "account".into(),
            language: None,
            region: Some("eu".into()),
            submitting: false,
            dialog_open: std::env::var("JUBBIO_UI_DIALOG").is_ok(),
            popover_open: false,
            page: 3,
            sheet_open: false,
            sheet_side: SheetSide::Right,
            calendar_year: 2026,
            calendar_month: 11,
            calendar_selected: Some(CalendarDate::new(2026, 11, 18)),
            public_server: true,
            nsfw: false,
            hide_offline: true,
            community: true,
            toasts,
            // `JUBBIO_UI_TOUR=<step>` opens the tour at that zero-based step (screenshots).
            tour_step: std::env::var("JUBBIO_UI_TOUR").ok().and_then(|v| v.parse::<usize>().ok()).map(|i| i.min(2)),
            tour_focus: cx.focus_handle(),
            before_tour_focus: None,
            // `JUBBIO_UI_RELEASE_NOTES=1` opens the release notes dialog (screenshots).
            release_open: std::env::var("JUBBIO_UI_RELEASE_NOTES").is_ok(),
            release_dont_show: false,
            release_selected: RELEASES[0].0,
            failed_message: FailedMessageDemo::Failed,
            mic_devices: None,
            mic_devices_loading: false,
            mic_input: None,
            mic_output: None,
            mic_stop: None,
            mic_settings: mic_loopback::Settings::default(),
            mic_changes: None,
            mic_state: MicState::Idle,
            mic_error: None,
            mic_noise_status: None,
            mic_meter_task: None,
        }
    }

    fn load_microphone_devices(&mut self, cx: &mut Context<Self>) {
        self.mic_devices_loading = true;
        self.mic_error = None;
        cx.spawn(async move |view, cx| {
            let result = cx.background_executor().spawn(async { mic_loopback::devices() }).await;
            let _ = view.update(cx, |this: &mut Self, cx| {
                this.mic_devices_loading = false;
                match result {
                    Ok(devices) => this.mic_devices = Some(devices),
                    Err(error) => this.mic_error = Some(error.to_string().into()),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn toggle_microphone_test(&mut self, cx: &mut Context<Self>) {
        if let Some(stop) = self.mic_stop.take() {
            self.mic_state = MicState::Stopping;
            let _ = stop.send(());
            cx.notify();
            return;
        }
        if self.mic_state != MicState::Idle || self.mic_devices_loading {
            return;
        }
        let (stop_tx, stop_rx) = oneshot::channel();
        let (ready_tx, ready_rx) = oneshot::channel();
        let (settings_tx, settings_rx) = watch::channel(self.mic_settings);
        self.mic_stop = Some(stop_tx);
        self.mic_changes = Some(settings_tx);
        self.mic_state = MicState::Starting;
        self.mic_error = None;
        let input = self.mic_input.as_ref().map(ToString::to_string);
        let output = self.mic_output.as_ref().map(ToString::to_string);
        let executor = cx.background_executor().clone();
        let timer = executor.clone();
        let test = executor.spawn(mic_loopback::run(timer, input, output, stop_rx, ready_tx, settings_rx));
        cx.spawn(async move |view, cx| {
            if ready_rx.await.is_ok() {
                let _ = view.update(cx, |this, cx| {
                    if this.mic_state == MicState::Starting {
                        this.mic_state = MicState::Playing;
                        this.start_microphone_meter(cx);
                        cx.notify();
                    }
                });
            }
            let result = test.await;
            let _ = view.update(cx, |this, cx| {
                this.mic_stop = None;
                this.mic_changes = None;
                this.mic_state = MicState::Idle;
                this.mic_error = result.err().map(|error| error.to_string().into());
                this.mic_meter_task = None;
                this.mic_noise_status = None;
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn start_microphone_meter(&mut self, cx: &mut Context<Self>) {
        use webrtc_sys::audio_track::microphone_noise_stats;

        self.mic_meter_task = Some(cx.spawn(async move |view, cx| {
            let mut previous = microphone_noise_stats();
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                let current = microphone_noise_stats();
                let frames = current.processed - previous.processed;
                let skipped = current.unsupported - previous.unsupported;
                let input = current.input_energy - previous.input_energy;
                let output = current.output_energy - previous.output_energy;
                previous = current;
                if view.update(cx, |this, cx| {
                    let status: SharedString = if !this.mic_settings.rnnoise {
                        "RNNoise kapalı".into()
                    } else if frames == 0 && skipped > 0 {
                        "RNNoise bu mikrofon biçimini işleyemedi".into()
                    } else if frames == 0 {
                        "RNNoise ses karesi bekliyor".into()
                    } else if input <= frames * 480 * 16 {
                        "RNNoise çalışıyor · Mikrofon girişi sessiz".into()
                    } else {
                        let reduction = (10.0 * (input as f64 / output.max(1) as f64).log10()).clamp(0.0, 60.0);
                        format!("RNNoise çalışıyor · Ölçülen bastırma {reduction:.0} dB").into()
                    };
                    if this.mic_noise_status.as_ref() != Some(&status) {
                        this.mic_noise_status = Some(status);
                        cx.notify();
                    }
                }).is_err() { break; }
            }
        }));
    }

    fn microphone_test(&self, cx: &mut Context<Self>) -> Div {
        let mut block = section("Mikrofon testi", "Yankı engelleme ve otomatik kazanç kapalı. Kendi sesini dinlerken kulaklık kullan.");
        let busy = self.mic_state != MicState::Idle;
        if let Some(devices) = &self.mic_devices {
            let select_device = |id, selected: &Option<SharedString>, devices: &[(String, String)]| {
                devices.iter().fold(
                    Select::new(id, Some(selected.clone().unwrap_or_else(|| "".into())))
                        .full_width().disabled(busy).option("", "Sistem varsayılanı"),
                    |select, (id, name)| select.option(SharedString::from(id.clone()), SharedString::from(name.clone())),
                )
            };
            let input = select_device("loopback-input", &self.mic_input, &devices.inputs)
                .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                    this.mic_input = (!value.is_empty()).then(|| value.clone());
                    cx.notify();
                }));
            let output = select_device("loopback-output", &self.mic_output, &devices.outputs)
                .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                    this.mic_output = (!value.is_empty()).then(|| value.clone());
                    cx.notify();
                }));
            block = block
                .child(v_flex().gap(px(6.0)).child("Mikrofon").child(input))
                .child(v_flex().gap(px(6.0)).child("Ses çıkışı").child(output));
        }
        let label = match self.mic_state {
            MicState::Idle => "Testi başlat",
            MicState::Starting => "Bağlantı kuruluyor · İptal et",
            MicState::Playing => "Testi durdur",
            MicState::Stopping => "Durduruluyor…",
        };
        block.child(h_flex().gap(px(12.0)).items_center().flex_wrap()
            .child(Button::new("loopback-toggle", label)
                .disabled(self.mic_state == MicState::Stopping || self.mic_devices_loading)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_microphone_test(cx))))
            .when(self.mic_devices.is_none(), |row| row.child(
                Button::new("loopback-devices", if self.mic_devices_loading { "Cihazlar aranıyor…" } else { "Cihaz seç" })
                    .variant(ButtonVariant::Secondary).disabled(busy || self.mic_devices_loading)
                    .on_click(cx.listener(|this, _, _, cx| this.load_microphone_devices(cx)))))
            .when(self.mic_state == MicState::Playing, |row| row.child("Konuştuğunda sesin geri gelecek.")))
            .child(self.microphone_settings(cx))
            .children(self.mic_noise_status.clone().map(|status| div().text_color(Theme::text_secondary()).child(status)))
            .children(self.mic_error.clone().map(|error| div().text_color(Theme::text_secondary()).child(error)))
    }

    fn change_microphone_settings(&mut self, change: impl FnOnce(&mut mic_loopback::Settings), cx: &mut Context<Self>) {
        change(&mut self.mic_settings);
        if let Some(changes) = &self.mic_changes {
            changes.send_replace(self.mic_settings);
        }
        cx.notify();
    }

    fn microphone_settings(&self, cx: &mut Context<Self>) -> Div {
        use mic_loopback::Settings;

        let toggle = |id: &'static str, label: &'static str, checked: bool, flip: fn(&mut Settings)| {
            h_flex().gap(px(12.0)).items_center().justify_between().child(label).child(
                Switch::new(id, checked).size(SwitchSize::Sm)
                    .on_toggle(cx.listener(move |this, _, _, cx| this.change_microphone_settings(flip, cx))),
            )
        };
        let level = |id: &'static str, label: &'static str, value: f32, max: f32, set: fn(&mut Settings, f32)| {
            v_flex().gap(px(6.0))
                .child(h_flex().justify_between().child(label).child(format!("%{value:.0}")))
                .child(Slider::new(id, value).range(0.0, max).step(1.0)
                    .on_change(cx.listener(move |this, value: &f32, _, cx| {
                        this.change_microphone_settings(|settings| set(settings, *value), cx);
                    })))
        };
        let settings = self.mic_settings;
        let bitrate = [16, 24, 32, 48, 64, 96, 128].into_iter().fold(
            Select::new("loopback-bitrate", Some(SharedString::from(settings.bitrate_kbps.to_string()))).full_width(),
            |select, rate| select.option(SharedString::from(rate.to_string()), SharedString::from(format!("{rate} kbps"))),
        ).on_change(cx.listener(|this, value: &SharedString, _, cx| {
            if let Ok(rate) = value.parse() {
                this.change_microphone_settings(|settings| settings.bitrate_kbps = rate, cx);
            }
        }));

        v_flex().gap(px(12.0)).pt(px(12.0)).border_t_1().border_color(Theme::border_default())
            .child(h_flex().child(Button::new("loopback-desktop-defaults", "Masaüstü varsayılanı").variant(ButtonVariant::Secondary).size(ButtonSize::Sm)
                .on_click(cx.listener(|this, _, _, cx| this.change_microphone_settings(|settings| *settings = Settings::default(), cx)))))
            .child(toggle("loopback-ns", "Yerel gürültü bastırma (RNNoise)", settings.rnnoise, |s| s.rnnoise = !s.rnnoise))
            .child(level("loopback-input-level", "Mikrofon seviyesi", settings.input_volume, 200.0, |s, value| s.input_volume = value))
            .child(level("loopback-output-level", "Dinleme seviyesi", settings.output_volume, 100.0, |s, value| s.output_volume = value))
            .child(v_flex().gap(px(6.0)).child("Opus bit hızı sınırı").child(bitrate))
    }

    fn close_dialog(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.dialog_open = false;
        cx.notify();
    }

    fn count(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.clicks += 1;
        cx.notify();
    }
}

fn apply_theme(theme: &str) {
    Theme::set_kind(match theme {
        "light" => ThemeKind::Light,
        "dark_v2" => ThemeKind::DarkV2,
        _ => ThemeKind::Dark,
    });
}

// ---------------------------------------------------------------------------
// Page furniture
// ---------------------------------------------------------------------------

/// A titled block: the component's name, its React source, then the examples.
fn section(title: &'static str, source: &'static str) -> Div {
    v_flex()
        .gap(px(16.0))
        .p(px(24.0))
        .radius(radius::XL)
        .border_1()
        .border_color(Theme::border_default())
        .bg(Theme::surface_raised())
        .child(
            v_flex()
                .gap(px(4.0))
                .child(div().text_px(text::LG).semibold().child(title))
                .child(div().text_px(text::XS).text_color(Theme::text_muted()).child(source)),
        )
}

/// One line of examples with a caption on the left.
fn row(caption: &'static str) -> Div {
    h_flex().gap(px(12.0)).flex_wrap().child(
        div()
            .w(px(120.0))
            .flex_none()
            .text_px(text::XS)
            .text_color(Theme::text_tertiary())
            .child(caption),
    )
}

fn swatch(name: &'static str, color: gpui::Rgba) -> Div {
    v_flex()
        .gap(px(6.0))
        .w(px(104.0))
        .child(
            div()
                .h(px(40.0))
                .radius(radius::MD)
                .border_1()
                .border_color(Theme::border_default())
                .bg(color),
        )
        .child(div().text_px(11.0).text_color(Theme::text_tertiary()).child(name))
}

/// Stands in for the application's text editor inside `Input` / `Textarea`.
fn fake_text(value: &'static str, placeholder: bool) -> Div {
    div()
        .text_color(if placeholder {
            alpha(Theme::text_muted(), 0.6)
        } else {
            Theme::text_primary()
        })
        .child(value)
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

/// Sample releases for the release notes section: (version, title, date, month).
const RELEASES: [(i64, &str, &str, &str); 4] = [
    (24, "Jubbio 4.2", "30 Kas 2026", "Kasım 2026"),
    (23, "Jubbio 4.1", "12 Kas 2026", "Kasım 2026"),
    (22, "Jubbio 4.0", "28 Eki 2026", "Ekim 2026"),
    (21, "Jubbio 3.9", "9 Eki 2026", "Ekim 2026"),
];

/// One sample release as the app draws it (src/changelog_ui.rs). The newest one has a media block.
fn sample_release(version: i64) -> ReleaseTimeline {
    let (_, title, date, _) = RELEASES.iter().copied().find(|r| r.0 == version).unwrap_or(RELEASES[0]);
    let mut timeline = ReleaseTimeline::new(title, date)
        .labels(ReleaseLabels { feature: "Yeni".into(), improvement: "İyileştirildi".into(), fix: "Düzeltildi".into() })
        .item(ReleaseItem::new(ReleaseKind::Feature, "Uygulama turu yeniden tasarlandı").description(
            "Tur artık hedefi yuvarlak bir boşlukla gösteriyor ve adımlar arasında kayarak geçiyor.",
        ))
        .item(ReleaseItem::new(ReleaseKind::Feature, "Ayarlarda Yenilikler sekmesi"))
        .item(ReleaseItem::new(ReleaseKind::Improvement, "Güncelleme ekranı parçalı ilerleme çubuğuyla geldi"))
        .item(ReleaseItem::new(ReleaseKind::Improvement, "Kesintiye uğrayan indirmeler kaldığı yerden devam ediyor"))
        .item(ReleaseItem::new(ReleaseKind::Fix, "Çok sayıda DM varken keşfet düğmesi turda görünmüyordu"))
        .item(ReleaseItem::new(ReleaseKind::Fix, "Sürüm notlarındaki videonun köşeleri taşıyordu"));
    if version == RELEASES[0].0 {
        timeline = timeline
            .intro("Daha akıcı bir Jubbio", "Bu sürümde turu, güncelleme ekranını ve sürüm notlarını baştan tasarladık.")
            .media(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::linear_gradient(
                        135.0,
                        gpui::linear_color_stop(jubbio_ui::theme::alpha(Theme::accent_primary(), 0.35), 0.0),
                        gpui::linear_color_stop(Theme::surface_overlay(), 1.0),
                    ))
                    .child(icon("icons/solar-stars-bold-duotone.svg", 48.0, Theme::accent_primary())),
            );
    }
    timeline
}

impl Gallery {
    /// Release notes: the post-update dialog and the settings' What's new page (src/changelog_ui.rs,
    /// src/user_settings_whats_new.rs) with sample data.
    fn release_notes_section(&self, cx: &mut Context<Self>) -> Div {
        let rows = RELEASES
            .iter()
            .map(|(id, title, _, month)| ReleaseRow { id: *id, title: (*title).into(), month: (*month).into() })
            .collect();
        div()
            .w_full()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(
                h_flex()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(12.0))
                    .child(
                        v_flex()
                            .gap(px(4.0))
                            .child(div().font(inter(FontWeight::SEMIBOLD)).child("Sürüm notları"))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(Theme::text_tertiary())
                                    .child("Güncellemeden sonra açılan pencere ve ayarlardaki Yenilikler sayfası."),
                            ),
                    )
                    .child(
                        Button::new("open-release-notes", "Sürüm notlarını aç")
                            .size(ButtonSize::Sm)
                            .icon("icons/solar-stars-bold-duotone.svg")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.release_open = true;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(24.0))
                    .child(
                        ReleaseList::new("gallery-releases", rows)
                            .selected(Some(self.release_selected))
                            .on_select(cx.listener(|this, id: &i64, _, cx| {
                                this.release_selected = *id;
                                cx.notify();
                            }))
                            .more("Daha eski sürümler", false, |_, _| {}),
                    )
                    .child(div().flex_1().min_w_0().child(sample_release(self.release_selected))),
            )
    }

    /// The post-update release notes dialog, laid out like `changelog_layer`.
    fn release_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Dialog {
        let gallery = cx.entity();
        let close = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.release_open = false;
            cx.notify();
        });
        Dialog::new("release-notes")
            .max_width(640.0)
            .on_dismiss(move |_, cx| {
                gallery.update(cx, |this, cx| {
                    this.release_open = false;
                    cx.notify();
                })
            })
            .child(
                div()
                    .w_full()
                    .max_h(window.viewport_size().height * 0.85)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(24.0))
                            .pt(px(24.0))
                            .pb(px(16.0))
                            .text_size(px(24.0))
                            .line_height(px(32.0))
                            .font(inter(FontWeight::BOLD))
                            .text_color(Theme::text_primary())
                            .child("Sürüm notları"),
                    )
                    .child(
                        div()
                            .id("release-notes-body")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(24.0))
                            .pb(px(8.0))
                            .child(sample_release(RELEASES[0].0)),
                    )
                    .child(
                        div()
                            .px(px(24.0))
                            .py(px(20.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("release-dont-show")
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.release_dont_show = !this.release_dont_show;
                                        cx.notify();
                                    }))
                                    .child(Checkbox::new("release-dont-show-box", self.release_dont_show))
                                    .child(div().text_size(px(14.0)).text_color(Theme::text_tertiary()).child("Tekrar gösterme")),
                            )
                            .child(
                                div()
                                    .id("release-close")
                                    .ml_auto()
                                    .h(px(36.0))
                                    .px(px(20.0))
                                    .flex()
                                    .items_center()
                                    .rounded(px(12.0))
                                    .bg(Theme::accent_primary())
                                    .cursor_pointer()
                                    .hover(|s| s.bg(jubbio_ui::theme::alpha(Theme::accent_primary(), 0.9)))
                                    .text_size(px(14.0))
                                    .font(inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::on_accent_button())
                                    .child("Kapat")
                                    .on_click(close),
                            ),
                    ),
            )
    }
}

/// The application's update screen card (src/updater/ui.rs), downloading and waiting.
fn update_cards() -> Div {
    div()
        .w_full()
        .p(px(24.0))
        .rounded(px(12.0))
        .bg(Theme::surface_base())
        .flex()
        .flex_wrap()
        .gap(px(24.0))
        .justify_center()
        .child(jubbio_ui::update_card("Güncelleme indiriliyor", Some("Sürüm 0.124.0".into()), Some(SegmentedProgress::new(Some(0.456))), Some("98/214 MB (%45,6)".into())))
        .child(jubbio_ui::update_card("Güncellemeler denetleniyor", None, Some(SegmentedProgress::new(None)), None))
}

impl Gallery {
    fn tour_example(&self, target: Option<&TourTarget>, cx: &mut Context<Self>) -> Div {
        let targets = [
            ("Sohbetler", "icons/solar-chat-round-dots-bold-duotone.svg"),
            ("Sunucular", "icons/solar-compass-bold-duotone.svg"),
            ("Bildirimler", "icons/solar-bell-bold-duotone.svg"),
        ];
        div()
            .w_full()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                h_flex()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(12.0))
                    .child(
                        v_flex()
                            .gap(px(4.0))
                            .child(div().font(inter(FontWeight::SEMIBOLD)).child("Uygulama turu"))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(Theme::text_tertiary())
                                    .child("Jubbio’nun temel alanlarını üç adımda keşfet."),
                            ),
                    )
                    .child(
                        Button::new("start-app-tour", "Turu başlat")
                            .size(ButtonSize::Sm)
                            .icon("icons/solar-compass-bold-duotone.svg")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.before_tour_focus = window.focused(cx);
                                this.tour_step = Some(0);
                                window.focus(&this.tour_focus);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(8.0))
                    .flex_wrap()
                    .children(targets.into_iter().enumerate().map(|(index, (label, glyph))| {
                        div()
                            .relative()
                            .min_w(px(128.0))
                            .flex_1()
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(Theme::surface_base())
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .py(px(9.0))
                            .px(px(12.0))
                            .text_size(px(13.0))
                            .child(icon(glyph, 18.0, Theme::accent_primary()))
                            .child(label)
                            .when_some(target.filter(|_| self.tour_step == Some(index)), |tile, target| {
                                tile.child(target.probe())
                            })
                    })),
            )
    }

    fn app_tour(&self, target: TourTarget, cx: &mut Context<Self>) -> Option<AppTour> {
        let steps = [
            (
                "icons/solar-chat-round-dots-bold-duotone.svg",
                0xfbbf24,
                "Sohbetlerini bul",
                "Bire bir mesajlarını ve grup konuşmalarını burada bulabilir, kaldığın yerden devam edebilirsin.",
            ),
            (
                "icons/solar-compass-bold-duotone.svg",
                0xf97316,
                "Sunucular arasında geç",
                "Topluluklarını bu alandan aç, ardından metin veya ses kanalını seç.",
            ),
            (
                "icons/solar-bell-bold-duotone.svg",
                0x60a5fa,
                "Kaçırdıklarını yakala",
                "Bahsetmeleri ve yeni bildirimleri tek bir yerden incele, ilgili konuşmaya git.",
            ),
        ];
        let index = self.tour_step?;
        let (glyph, color, title, description) = steps[index];
        Some(
            AppTour::new(
                "gallery-app-tour",
                TourStep::new(title, description)
                    .icon(glyph, gpui::rgb(color))
                    .target(target),
                index,
                steps.len(),
                self.tour_focus.clone(),
            )
            .labels(TourLabels {
                back: "Geri".into(),
                next: "İleri".into(),
                skip: "Atla".into(),
                finish: "Anladım".into(),
            })
            .on_action(cx.listener(move |this, action, window, cx| {
                this.tour_step = match action {
                    TourAction::Back => Some(index.saturating_sub(1)),
                    TourAction::Next => Some(index + 1),
                    TourAction::Skip | TourAction::Finish => {
                        if let Some(before) = this.before_tour_focus.take() {
                            window.focus(&before);
                        } else {
                            window.blur();
                        }
                        None
                    }
                };
                cx.notify();
            })),
        )
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .justify_between()
            .gap(px(16.0))
            .child(
                v_flex()
                    .gap(px(4.0))
                    .child(div().text_px(text::XL2).bold().child("Jubbio UI"))
                    .child(
                        div()
                            .text_color(Theme::text_tertiary())
                            .child("The GPUI twins of the web app's components/ui and components/shared."),
                    )
                    .child(div().mt(px(8.0)).child(self.desktop_notification_button(cx))),
            )
            .child(
                Tabs::new("theme", self.theme.clone())
                    .tab("dark", "Dark")
                    .tab("dark_v2", "Dark v2")
                    .tab("light", "Light")
                    .on_change(cx.listener(|this, key: &SharedString, window, cx| {
                        this.theme = key.clone();
                        apply_theme(key);
                        window.refresh();
                        cx.notify();
                    })),
            )
    }

    fn failed_message_notices(&self, cx: &mut Context<Self>) -> Div {
        use FailedMessageDemo::*;
        let retrying = self.failed_message == Retrying;
        let editing = self.failed_message == Editing;
        let notice = FailedMessageNotice::new("failed-message-standard",
            if retrying { "Gönderiliyor…" } else { "Mesaj gönderilemedi" },
            "@Ada, toplantı notlarını ekledim.", "Tekrar dene", "Sil")
            .retrying(retrying)
            .on_retry(cx.listener(|this, _, _, cx| {
                this.failed_message = Retrying;
                cx.notify();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
                    let _ = this.update(cx, |this, cx| {
                        this.failed_message = Failed;
                        cx.notify();
                    });
                }).detach();
            }))
            .edit("Düzenle", false, cx.listener(|this, _, _, cx| {
                this.failed_message = Editing;
                cx.notify();
            }))
            .on_discard(cx.listener(|this, _, _, cx| {
                this.failed_message = Dismissed;
                cx.notify();
            }));
        let composer = Input::new("failed-message-composer")
            .icon("icons/solar-paperclip-bold-duotone.svg")
            .right(icon("icons/lucide-send.svg", 16.0, Theme::text_muted()))
            .child(if editing {
                h_flex().gap(px(4.0))
                    .child(div().px(px(4.0)).rounded(px(3.0)).bg(Theme::accent_subtle())
                        .text_color(Theme::accent_primary_text()).child("@Ada"))
                    .child(", toplantı notlarını ekledim.")
            } else {
                div().text_color(Theme::text_muted()).child("#genel kanalına mesaj gönder")
            });
        section("Failed message notice", "chat/composer.rs → FailedMessageNotice")
            .child(row("Message composer").child(v_flex().w(px(540.0)).max_w_full().gap(px(8.0))
                .when(matches!(self.failed_message, Failed | Retrying), |body| body.child(notice))
                .when(editing, |body| body.child(h_flex().gap(px(8.0)).p(px(8.0)).rounded(px(8.0))
                    .bg(Theme::surface_overlay()).child(icon("icons/solar-file-bold-duotone.svg", 16.0, Theme::text_muted()))
                    .child(div().text_px(text::SM).child("toplanti-notlari.pdf"))))
                .child(composer)
                .when(matches!(self.failed_message, Editing | Dismissed), |body| {
                    body.child(Button::new("reset-failed-message", "Örneği sıfırla")
                        .variant(ButtonVariant::Ghost).size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| { this.failed_message = Failed; cx.notify(); })))
                })))
            .child(row("Narrow · retrying").child(div().w(px(270.0)).max_w_full().child(
                FailedMessageNotice::new("failed-message-narrow", "Gönderiliyor…",
                    "Uzun bir mesajın tamamı dar sohbet alanına sığmayabilir.", "Tekrar dene", "Sil")
                    .retrying(true).edit("Düzenle", true, |_, _, _| {}),
            )))
    }

    fn tokens(&self) -> Div {
        section("Tokens", "src/index.css -> theme::Theme, theme::tw, theme::radius, theme::text")
            .child(
                row("surface")
                    .child(swatch("surface_base", Theme::surface_base()))
                    .child(swatch("surface_raised", Theme::surface_raised()))
                    .child(swatch("surface_overlay", Theme::surface_overlay()))
                    .child(swatch("surface_inset", Theme::surface_inset())),
            )
            .child(
                row("text")
                    .child(swatch("text_primary", Theme::text_primary()))
                    .child(swatch("text_secondary", Theme::text_secondary()))
                    .child(swatch("text_tertiary", Theme::text_tertiary()))
                    .child(swatch("text_muted", Theme::text_muted()))
                    .child(swatch("text_link", Theme::text_link())),
            )
            .child(
                row("border")
                    .child(swatch("border_subtle", Theme::border_subtle()))
                    .child(swatch("border_default", Theme::border_default()))
                    .child(swatch("border_strong", Theme::border_strong())),
            )
            .child(
                row("accent")
                    .child(swatch("accent_primary", Theme::accent_primary()))
                    .child(swatch("accent_subtle", Theme::accent_subtle()))
                    .child(swatch("primary", Theme::primary()))
                    .child(swatch("accent", Theme::accent()))
                    .child(swatch("destructive", Theme::destructive())),
            )
            .child(
                row("status")
                    .child(swatch("status_success", Theme::status_success()))
                    .child(swatch("status_warning", Theme::status_warning()))
                    .child(swatch("status_error", Theme::status_error()))
                    .child(swatch("status_info", Theme::status_info())),
            )
            .child(
                row("radius").children(
                    [
                        ("BASE 4", radius::BASE),
                        ("SM 6", radius::SM),
                        ("MD 8", radius::MD),
                        ("LG 10", radius::LG),
                        ("XL 14", radius::XL),
                        ("XL2 16", radius::XL2),
                    ]
                    .map(|(name, r)| {
                        v_flex()
                            .gap(px(6.0))
                            .items_center()
                            .child(div().size(px(48.0)).radius(r).bg(Theme::surface_inset()))
                            .child(div().text_px(11.0).text_color(Theme::text_tertiary()).child(name))
                    }),
                ),
            )
            .child(
                row("text")
                    .items_end()
                    .child(div().text_px(text::XS).child("XS 12"))
                    .child(div().text_px(text::SM).child("SM 14"))
                    .child(div().text_px(text::BASE).child("BASE 16"))
                    .child(div().text_px(text::LG).child("LG 18"))
                    .child(div().text_px(text::XL).child("XL 20"))
                    .child(div().text_px(text::XL2).child("XL2 24")),
            )
            .child(
                row("weight")
                    .child(div().regular().child("regular"))
                    .child(div().medium().child("medium"))
                    .child(div().semibold().child("semibold"))
                    .child(div().bold().child("bold")),
            )
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let variants = [
            ("default", ButtonVariant::Default),
            ("destructive", ButtonVariant::Destructive),
            ("outline", ButtonVariant::Outline),
            ("secondary", ButtonVariant::Secondary),
            ("ghost", ButtonVariant::Ghost),
            ("link", ButtonVariant::Link),
        ];
        let mut block = section("Button", "components/ui/button.tsx -> Button, ButtonVariant, ButtonSize");
        for (name, variant) in variants {
            block = block.child(
                row(name)
                    .child(
                        Button::new(SharedString::from(format!("b-{name}-sm")), "Small")
                            .variant(variant)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(Self::count)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("b-{name}")), "Default")
                            .variant(variant)
                            .on_click(cx.listener(Self::count)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("b-{name}-lg")), "Large")
                            .variant(variant)
                            .size(ButtonSize::Lg)
                            .on_click(cx.listener(Self::count)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("b-{name}-icon")), "With icon")
                            .variant(variant)
                            .icon("icons/lucide-plus.svg")
                            .on_click(cx.listener(Self::count)),
                    )
                    .child(
                        Button::icon_only(SharedString::from(format!("b-{name}-only")), "icons/lucide-search.svg")
                            .variant(variant)
                            .on_click(cx.listener(Self::count)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("b-{name}-off")), "Disabled")
                            .variant(variant)
                            .disabled(true),
                    ),
            );
        }
        block
            .child(
                row("full width").child(
                    div().w(px(320.0)).child(
                        Button::new("b-full", "Continue")
                            .full_width()
                            .icon_right("icons/lucide-arrow-right.svg")
                            .on_click(cx.listener(Self::count)),
                    ),
                ),
            )
            .child(
                div()
                    .text_px(text::XS)
                    .text_color(Theme::text_muted())
                    .child(format!("clicks: {}", self.clicks)),
            )
    }

    fn icon_buttons(&self, cx: &mut Context<Self>) -> Div {
        section("IconButton", "components/ui/button.tsx -> IconButton").child(
            row("toolbar")
                .child(
                    IconButton::new("ib-search", "icons/lucide-search.svg")
                        .tooltip("Search")
                        .on_click(cx.listener(Self::count)),
                )
                .child(
                    IconButton::new("ib-bell", "icons/lucide-bell.svg")
                        .tooltip("Notifications")
                        .tooltip_side(Side::Top)
                        .on_click(cx.listener(Self::count)),
                )
                .child(
                    IconButton::new("ib-more", "icons/lucide-more-horizontal.svg")
                        .tooltip("More")
                        .tooltip_side(Side::Right)
                        .on_click(cx.listener(Self::count)),
                )
                .child(IconButton::new("ib-off", "icons/lucide-download.svg").disabled(true)),
        )
    }

    fn submit_buttons(&self, cx: &mut Context<Self>) -> Div {
        let kinds = [
            ("default", BtnKind::Default),
            ("secondary", BtnKind::Secondary),
            ("outline", BtnKind::Outline),
            ("danger", BtnKind::Danger),
            ("warning", BtnKind::Warning),
            ("google", BtnKind::Google),
        ];
        let mut block = section("Btn (SubmitButton)", "components/ui/submit-button.tsx -> Btn, BtnKind");
        for (name, kind) in kinds {
            block = block.child(
                row(name)
                    .child(
                        div().w(px(200.0)).child(
                            Btn::new(SharedString::from(format!("s-{name}")), "Submit")
                                .kind(kind)
                                .on_click(cx.listener(Self::count)),
                        ),
                    )
                    .child(
                        div().w(px(200.0)).child(
                            Btn::new(SharedString::from(format!("s-{name}-load")), "Submit")
                                .kind(kind)
                                .loading(true),
                        ),
                    )
                    .child(
                        div().w(px(200.0)).child(
                            Btn::new(SharedString::from(format!("s-{name}-off")), "Submit")
                                .kind(kind)
                                .disabled(true)
                                .disabled_reason("Fill in the form first"),
                        ),
                    ),
            );
        }
        block
            .child(
                row("form errors").child(
                    div().w(px(320.0)).child(Btn::new("s-errors", "Create account").disabled(true).errors(
                        "The form is not complete",
                        "Fix these to continue",
                        vec!["E-mail is required".into(), "Password is too short".into()],
                    )),
                ),
            )
            .child(
                row("toggle loading").child(
                    div().w(px(320.0)).child(
                        Btn::new("s-toggle", "Press to load")
                            .loading(self.submitting)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.submitting = true;
                                cx.notify();
                            })),
                    ),
                )
                .child(
                    Button::new("s-reset", "Reset")
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.submitting = false;
                            cx.notify();
                        })),
                ),
            )
    }

    fn badges(&self) -> Div {
        section("Badge", "components/ui/badge.tsx -> Badge, BadgeVariant").child(
            row("variants")
                .child(Badge::new("Default"))
                .child(Badge::new("Secondary").variant(BadgeVariant::Secondary))
                .child(Badge::new("Destructive").variant(BadgeVariant::Destructive))
                .child(Badge::new("Outline").variant(BadgeVariant::Outline))
                .child(
                    Badge::new("With icon")
                        .variant(BadgeVariant::Secondary)
                        .icon("icons/lucide-check.svg"),
                ),
        )
    }

    fn section_headers(&self) -> Div {
        section("SectionHeader", "settings pages -> SectionHeader (icon + title + description)")
            .child(
                row("icon, title, description")
                    .child(
                        SectionHeader::new("Connections")
                            .icon("icons/lucide-check.svg")
                            .description("Accounts linked to your profile"),
                    ),
            )
            .child(row("chip, notice").child(
                SectionHeader::new("Profile theme")
                    .icon("icons/lucide-check.svg")
                    .chip("NEXUS")
                    .description("A gradient for your profile card")
                    .notice("Not available while the preview is on"),
            ))
    }

    fn toggles(&self, cx: &mut Context<Self>) -> Div {
        section(
            "Checkbox, Switch, Label",
            "components/ui/checkbox.tsx, switch.tsx, label.tsx -> Checkbox, Switch, Label",
        )
        .child(
            row("checkbox")
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(Checkbox::new("c-agree", self.agree).on_change(cx.listener(
                            |this, on: &bool, _, cx| {
                                this.agree = *on;
                                cx.notify();
                            },
                        )))
                        .child(Label::new("Accept the terms")),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(Checkbox::new("c-news", self.newsletter).on_change(cx.listener(
                            |this, on: &bool, _, cx| {
                                this.newsletter = *on;
                                cx.notify();
                            },
                        )))
                        .child(Label::new("Newsletter")),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(Checkbox::new("c-off", true).disabled(true))
                        .child(Label::new("Disabled").disabled(true)),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(Checkbox::new("c-off-2", false).disabled(true))
                        .child(Label::new("Disabled").disabled(true)),
                ),
        )
        .child(
            row("switch")
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            Switch::new("sw-sounds", self.sounds).on_toggle(cx.listener(|this, _, _, cx| {
                                this.sounds = !this.sounds;
                                cx.notify();
                            })),
                        )
                        .child(Label::new("Sounds")),
                )
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(
                            Switch::new("sw-compact", self.compact)
                                .size(SwitchSize::Sm)
                                .on_toggle(cx.listener(|this, _, _, cx| {
                                    this.compact = !this.compact;
                                    cx.notify();
                                })),
                        )
                        .child(Label::new("Small")),
                )
                .child(Switch::new("sw-off", true).disabled(true))
                .child(Switch::new("sw-off-2", false).size(SwitchSize::Sm).disabled(true)),
        )
        .child(
            div().w_full().max_w(px(520.0)).child(
                jubbio_ui::SwitchCard::new("sw-card", "Show release notes after an update", self.sounds)
                    .description("When a new version ships, the notes open on their own.")
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.sounds = !this.sounds;
                        cx.notify();
                    })),
            ),
        )
    }

    fn sliders(&self, cx: &mut Context<Self>) -> Div {
        section("Slider", "components/ui/slider.tsx -> Slider")
            .child(
                row("0..100")
                    .child(
                        div().w(px(280.0)).child(Slider::new("sl-volume", self.volume).on_change(cx.listener(
                            |this, value: &f32, _, cx| {
                                this.volume = *value;
                                cx.notify();
                            },
                        ))),
                    )
                    .child(div().text_color(Theme::text_tertiary()).child(format!("{:.0}", self.volume))),
            )
            .child(
                row("1..5 step 1")
                    .child(
                        div().w(px(280.0)).child(
                            Slider::new("sl-quality", self.quality)
                                .range(1.0, 5.0)
                                .step(1.0)
                                .on_change(cx.listener(|this, value: &f32, _, cx| {
                                    this.quality = *value;
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(div().text_color(Theme::text_tertiary()).child(format!("{:.0}", self.quality))),
            )
            .child(row("disabled").child(div().w(px(280.0)).child(Slider::new("sl-off", 65.0).disabled(true))))
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let body = match self.tab.as_ref() {
            "account" => "Account settings go here.",
            "password" => "Password settings go here.",
            _ => "Notification settings go here.",
        };
        section("Tabs", "components/ui/tabs.tsx -> Tabs")
            .child(
                row("list").child(
                    Tabs::new("tabs-demo", self.tab.clone())
                        .tab("account", "Account")
                        .tab("password", "Password")
                        .tab_with_icon("notifications", "Notifications", "icons/lucide-bell.svg")
                        .tab("billing", "Billing")
                        .disabled()
                        .on_change(cx.listener(|this, key: &SharedString, _, cx| {
                            this.tab = key.clone();
                            cx.notify();
                        })),
                ),
            )
            .child(row("content").child(div().text_color(Theme::text_secondary()).child(body)))
    }

    fn selects(&self, cx: &mut Context<Self>) -> Div {
        section("Select", "components/ui/select.tsx -> Select").child(
            row("trigger")
                .child(
                    Select::new("sel-language", self.language.clone())
                        .placeholder("Language")
                        .width(180.0)
                        .option("tr", "Türkçe")
                        .option("en", "English")
                        .option("de", "Deutsch")
                        .option("ja", "日本語")
                        .option_disabled()
                        .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                            this.language = Some(value.clone());
                            cx.notify();
                        })),
                )
                .child(
                    Select::new("sel-region", self.region.clone())
                        .small()
                        .option("eu", "Europe")
                        .option("us", "United States")
                        .option("asia", "Asia")
                        .on_change(cx.listener(|this, value: &SharedString, _, cx| {
                            this.region = Some(value.clone());
                            cx.notify();
                        })),
                )
                .child(
                    Select::new("sel-detail", Some(SharedString::from("a")))
                        .width(300.0)
                        .option("a", "Off")
                        .option_details("No limit between messages", Some(("icons/solar-clock-circle-bold-duotone.svg", gpui::rgb(0x34d399))))
                        .option("b", "5 seconds")
                        .option_details("Members wait 5 seconds", Some(("icons/solar-clock-circle-bold-duotone.svg", gpui::rgb(0x38bdf8)))),
                )
                .child(
                    Select::new("sel-off", None)
                        .placeholder("Disabled")
                        .width(140.0)
                        .disabled(true),
                ),
        )
    }

    fn inputs(&self) -> Div {
        section(
            "Input, Textarea",
            "components/ui/input.tsx, textarea.tsx -> Input, Textarea (chrome only: the editor is the app's TextInput)",
        )
        .child(
            row("input")
                .child(div().w(px(260.0)).child(Input::new("in-rest").child(fake_text("Server name", true))))
                .child(
                    div().w(px(260.0)).child(
                        Input::new("in-focus")
                            .icon("icons/lucide-search.svg")
                            .focused(true)
                            .child(fake_text("focused, with icon", false)),
                    ),
                )
                .child(
                    div().w(px(260.0)).child(
                        Input::new("in-off")
                            .disabled(true)
                            .right(Badge::new("off").variant(BadgeVariant::Outline))
                            .child(fake_text("disabled", false)),
                    ),
                ),
        )
        .child(
            row("textarea")
                .items_start()
                .child(
                    div()
                        .w(px(260.0))
                        .child(Textarea::new("ta-rest").child(fake_text("Tell us more", true))),
                )
                .child(
                    div()
                        .w(px(260.0))
                        .child(Textarea::new("ta-focus").focused(true).child(fake_text("focused", false))),
                )
                .child(
                    div()
                        .w(px(260.0))
                        .child(Textarea::new("ta-bad").invalid(true).child(fake_text("invalid", false))),
                ),
        )
    }

    fn cards(&self, cx: &mut Context<Self>) -> Div {
        section("Card, Avatar, Separator", "components/ui/card.tsx, avatar.tsx, separator.tsx").child(
            h_flex()
                .items_start()
                .gap(px(16.0))
                .flex_wrap()
                .child(
                    card()
                        .w(px(340.0))
                        .child(
                            card_header()
                                .child(card_title("Members"))
                                .child(card_description("People who can see this server")),
                        )
                        .child(
                            card_content().child(
                                v_flex()
                                    .gap(px(12.0))
                                    .child(
                                        h_flex()
                                            .gap(px(12.0))
                                            .child(Avatar::new().size(40.0).image("icons/jubbio-logo.svg"))
                                            .child(div().flex_1().child("Jubbio"))
                                            .child(Badge::new("Owner")),
                                    )
                                    .child(Separator::horizontal())
                                    .child(
                                        h_flex()
                                            .gap(px(12.0))
                                            .child(Avatar::new().size(40.0).fallback("AB"))
                                            .child(div().flex_1().child("Ada B."))
                                            .child(Badge::new("Member").variant(BadgeVariant::Secondary)),
                                    ),
                            ),
                        )
                        .child(
                            card_footer().gap(px(8.0)).child(
                                Button::new("card-invite", "Invite")
                                    .size(ButtonSize::Sm)
                                    .on_click(cx.listener(Self::count)),
                            ),
                        ),
                )
                .child(
                    v_flex()
                        .gap(px(12.0))
                        .child(
                            h_flex()
                                .gap(px(12.0))
                                .child(Avatar::new().size(24.0).fallback("S"))
                                .child(Avatar::new().fallback("M"))
                                .child(Avatar::new().size(48.0).fallback("L"))
                                .child(Avatar::new().size(64.0).image("icons/jubbio-logo.svg")),
                        )
                        .child(
                            h_flex()
                                .h(px(20.0))
                                .gap(px(12.0))
                                .child("Blog")
                                .child(Separator::vertical())
                                .child("Docs")
                                .child(Separator::vertical())
                                .child("Source"),
                        )
                        .child(
                            h_flex().gap(px(16.0)).children([(1, false), (2, false), (3, false), (0, false), (1, true)].map(
                                |(status, mobile)| presence_badge(status, mobile, 16.0, 3.0, Theme::surface_raised()),
                            )),
                        ),
                ),
        )
    }

    fn small_things(&self, cx: &mut Context<Self>) -> Div {
        section("Kbd, Link, Tooltip", "components/shared/Kbd.tsx, SimpleTooltip.tsx -> Kbd, Link, SimpleTooltip")
            .child(
                row("kbd")
                    .child(Kbd::new("Ctrl+K"))
                    .child(Kbd::new("Ctrl+Shift+M"))
                    .child(Kbd::new("Esc")),
            )
            .child(row("link").child(Link::new("link-demo", "Forgot your password?").on_click(cx.listener(Self::count))))
            .child(
                row("tooltip").children(
                    [("top", Side::Top), ("bottom", Side::Bottom), ("right", Side::Right)].map(|(name, side)| {
                        div()
                            .id(name)
                            .relative()
                            .px(px(12.0))
                            .py(px(6.0))
                            .radius(radius::MD)
                            .border_1()
                            .border_color(Theme::border_default())
                            .child(name)
                            .simple_tooltip_at(
                                SharedString::from(format!("tip-{name}")),
                                ["Tooltip title", "a second, smaller line"],
                                side,
                            )
                    }),
                ),
            )
    }

    fn overlays(&self, cx: &mut Context<Self>) -> Div {
        let popover_position = anchor::bounds("popover-trigger")
            .map(|bounds| point(bounds.left(), bounds.bottom() + px(4.0)))
            .unwrap_or_default();
        section("Dialog, Popover", "components/ui/dialog.tsx, popover.tsx -> Dialog, popover()")
            .child(
                row("open")
                    .child(
                        Button::new("open-dialog", "Open dialog")
                            .variant(ButtonVariant::Outline)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.dialog_open = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                Button::new("open-popover", "Open popover")
                                    .variant(ButtonVariant::Outline)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.popover_open = !this.popover_open;
                                        cx.notify();
                                    })),
                            )
                            .child(anchor::surface_probe("popover-trigger")),
                    ),
            )
            .child(
                row("sheet").children(
                    [
                        ("right", SheetSide::Right),
                        ("left", SheetSide::Left),
                        ("top", SheetSide::Top),
                        ("bottom", SheetSide::Bottom),
                    ]
                    .map(|(name, side)| {
                        Button::new(
                            gpui::ElementId::Name(SharedString::from(format!("open-sheet-{name}"))),
                            name,
                        )
                            .variant(ButtonVariant::Outline)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sheet_side = side;
                                this.sheet_open = true;
                                cx.notify();
                            }))
                    }),
                ),
            )
            .when(self.popover_open, |block| {
                block.child(
                    popover(popover_position)
                        .width(px(288.0))
                        .on_dismiss({
                            let gallery = cx.entity();
                            move |_, cx| {
                                gallery.update(cx, |this, cx| {
                                    this.popover_open = false;
                                    cx.notify();
                                })
                            }
                        })
                        .child(
                            v_flex()
                                .gap(px(8.0))
                                .p(px(16.0))
                                .child(div().medium().child("Dimensions"))
                                .child(
                                    div()
                                        .text_color(Theme::text_tertiary())
                                        .child("A press outside closes the popover."),
                                ),
                        ),
                )
            })
    }

    fn data_display(&self, cx: &mut Context<Self>) -> Div {
        section(
            "Table, Pagination, UnreadBadge, JubitIcon",
            "components/ui/table.tsx, pagination.tsx, UnreadBadge.tsx, jubit-icon.tsx",
        )
        .child(
            row("table").child(
                div().w(px(540.0)).child(
                    Table::new()
                        .child(
                            TableRow::header()
                                .child(TableHead::new("Member"))
                                .child(TableHead::new("Role").width(120.0))
                                .child(TableHead::new("Joined").width(140.0)),
                        )
                        .child(
                            TableRow::new()
                                .child(TableCell::new().child("Ada Lovelace"))
                                .child(TableCell::new().width(120.0).child(Badge::new("Owner")))
                                .child(TableCell::new().width(140.0).child("Mar 2024")),
                        )
                        .child(
                            TableRow::new()
                                .selected(true)
                                .last(true)
                                .child(TableCell::new().child("Grace Hopper"))
                                .child(
                                    TableCell::new()
                                        .width(120.0)
                                        .child(Badge::new("Member").variant(BadgeVariant::Secondary)),
                                )
                                .child(TableCell::new().width(140.0).child("Jan 2025")),
                        )
                        .child(table_caption("Selected rows use bg-muted."))
                        .child(
                            table_footer().child(
                                TableRow::new()
                                    .last(true)
                                    .child(TableCell::new().child("2 members"))
                                    .child(TableCell::new().width(120.0))
                                    .child(TableCell::new().width(140.0)),
                            ),
                        ),
                ),
            ),
        )
        .child(
            row("pagination").child(
                div().w(px(540.0)).child(
                    Pagination::new("gallery-pagination", self.page, 12).on_change(
                        cx.listener(|this, page: &usize, _, cx| {
                            this.page = *page;
                            cx.notify();
                        }),
                    ),
                ),
            ),
        )
        .child(
            row("unread").child(
                h_flex()
                    .gap(px(12.0))
                    .child(UnreadBadge::new(0, 3).size(UnreadBadgeSize::Sm))
                    .child(UnreadBadge::new(12, 0))
                    .child(UnreadBadge::new(120, 0).size(UnreadBadgeSize::Lg))
                    .child(UnreadBadge::new(1, 0).dot())
                    .child(ChannelUnreadIndicator::new(4, 2))
                    .child(
                        div()
                            .relative()
                            .size(px(48.0))
                            .rounded(px(12.0))
                            .bg(Theme::surface_inset())
                            .child(GuildUnreadIndicator::new(true, true)),
                    ),
            ),
        )
        .child(
            row("jubit").child(
                h_flex()
                    .gap(px(6.0))
                    .child(JubitIcon::new())
                    .child(JubitIcon::new().size(32.0))
                    .child("1,250 Jubits"),
            ),
        )
    }

    fn visibility(&self, cx: &mut Context<Self>) -> Div {
        section(
            "VisibilitySwitch",
            "components/ui/VisibilitySwitch.tsx -> VisibilitySwitch, VisibilityVariant",
        )
        .child(
            div().w(px(460.0)).flex().flex_col().gap(px(8.0))
                .child(
                    VisibilitySwitch::new(
                        "visibility-default",
                        self.public_server,
                        "Server visibility",
                        "Anyone can find and join",
                        "Only invited people can join",
                    )
                    .on_change(cx.listener(|this, value: &bool, _, cx| {
                        this.public_server = *value;
                        cx.notify();
                    })),
                )
                .child(
                    VisibilitySwitch::new(
                        "visibility-nsfw",
                        self.nsfw,
                        "NSFW content",
                        "Visible to adults",
                        "Hidden until enabled",
                    )
                    .variant(VisibilityVariant::Nsfw)
                    .on_change(cx.listener(|this, value: &bool, _, cx| {
                        this.nsfw = *value;
                        cx.notify();
                    })),
                )
                .child(
                    VisibilitySwitch::new(
                        "visibility-offline",
                        self.hide_offline,
                        "Hide offline members",
                        "Offline members are hidden",
                        "Offline members are shown",
                    )
                    .variant(VisibilityVariant::HideOffline)
                    .on_change(cx.listener(|this, value: &bool, _, cx| {
                        this.hide_offline = *value;
                        cx.notify();
                    })),
                )
                .child(
                    VisibilitySwitch::new(
                        "visibility-community",
                        self.community,
                        "Community server",
                        "Listed in Discover",
                        "Not listed in Discover",
                    )
                    .variant(VisibilityVariant::Community)
                    .on_change(cx.listener(|this, value: &bool, _, cx| {
                        this.community = *value;
                        cx.notify();
                    })),
                ),
        )
    }

    fn hover_card(&self, _cx: &mut Context<Self>) -> Div {
        section("HoverCard", "components/ui/hover-card.tsx -> HoverCard")
            .child(
                row("hover").child(
                    HoverCard::new(
                        "gallery-hover",
                        Button::new("hover-trigger", "Hover me").variant(ButtonVariant::Outline),
                    )
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(div().medium().child("Slow mode"))
                            .child(
                                div()
                                    .text_color(Theme::text_muted())
                                    .child("Members can send one message every 10 seconds."),
                            ),
                    ),
                ),
            )
            .child(
                row("note").child(Button::new("hover-behind", "Behind the card").variant(ButtonVariant::Secondary)).child(
                    div()
                        .text_color(Theme::text_muted())
                        .child("The card is an overlay child of the trigger; keep it out of overflow-hidden parents."),
                ),
            )
    }

    fn calendar_section(&self, cx: &mut Context<Self>) -> Div {
        const MONTHS: [&str; 12] = [
            "January", "February", "March", "April", "May", "June", "July", "August", "September",
            "October", "November", "December",
        ];
        let label = format!(
            "{} {}",
            MONTHS[(self.calendar_month - 1) as usize],
            self.calendar_year
        );
        section("Calendar", "components/ui/calendar.tsx -> Calendar, CalendarDate")
            .child(
                row("month").child(div().rounded(px(14.0)).border_1().border_color(Theme::border_default()).bg(alpha(Theme::surface_overlay(), 0.4)).child(
                    Calendar::new(
                        "gallery-calendar",
                        self.calendar_year,
                        self.calendar_month,
                        label,
                    )
                    .weekdays(
                        ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                            .map(SharedString::from)
                            .to_vec(),
                    )
                    .selected(self.calendar_selected)
                    .today(Some(CalendarDate::new(2026, 11, 24)))
                    .min(Some(CalendarDate::new(2020, 1, 1)))
                    .max(Some(CalendarDate::new(2035, 12, 31)))
                    .on_month(cx.listener(|this, delta: &i32, _, cx| {
                        let index =
                            this.calendar_year * 12 + this.calendar_month as i32 - 1 + delta;
                        this.calendar_year = index.div_euclid(12);
                        this.calendar_month = index.rem_euclid(12) as u32 + 1;
                        cx.notify();
                    }))
                    .on_jump(cx.listener(|this, target: &(i32, u32), _, cx| {
                        this.calendar_year = target.0;
                        this.calendar_month = target.1;
                        cx.notify();
                    }))
                    .on_select(cx.listener(|this, date: &CalendarDate, _, cx| {
                        this.calendar_selected = Some(*date);
                        this.calendar_year = date.year;
                        this.calendar_month = date.month;
                        cx.notify();
                    })),
                )),
            )
            .child(
                row("selected").child(
                    div()
                        .text_color(Theme::text_muted())
                        .child(match self.calendar_selected {
                            Some(date) => format!("{}-{:02}-{:02}", date.year, date.month, date.day),
                            None => "None".to_string(),
                        }),
                ),
            )
    }

    fn toast_section(&self, cx: &mut Context<Self>) -> Div {
        section("Toast", "components/ui/sonner.tsx -> Toast, ToastKind")
            .child(
                div().w(px(420.0)).flex().flex_col().gap(px(12.0))
                    .child(
                        Toast::new("toast-success", ToastKind::Success, "Invite sent")
                            .description("Ada will receive it in her inbox.")
                            .action("Undo", cx.listener(Self::count)),
                    )
                    .child(
                        Toast::new("toast-error", ToastKind::Error, "Upload failed")
                            .description("The file is larger than 25 MB.")
                            .cancel("Dismiss", cx.listener(Self::count))
                            .action("Retry", cx.listener(Self::count)),
                    ),
            )
    }

    fn carousel_section(&self) -> Div {
        section("Carousel", "components/ui/carousel.tsx -> Carousel")
            .child(
                Carousel::new("gallery-carousel")
                    .item_width(300.0)
                    .gap(16.0)
                    .child(
                        div()
                            .h(px(120.0))
                            .rounded(px(12.0))
                            .bg(Theme::surface_inset())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child("Slide 1"),
                    )
                    .child(
                        div()
                            .h(px(120.0))
                            .rounded(px(12.0))
                            .bg(Theme::surface_overlay())
                            .flex()
                            .items_center()
                            .justify_center()
                            .child("Slide 2"),
                    )
                    .child(
                        div()
                            .h(px(120.0))
                            .rounded(px(12.0))
                            .bg(alpha(Theme::accent_primary(), 0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child("Slide 3"),
                    ),
            )
    }

    fn sheet(&self, cx: &mut Context<Self>) -> Sheet {
        let gallery = cx.entity();
        let mut sheet = Sheet::new("gallery-sheet")
            .side(self.sheet_side)
            .on_dismiss(move |_, cx| {
                gallery.update(cx, |this, cx| {
                    this.sheet_open = false;
                    cx.notify();
                });
            });
        if self.sheet_side == SheetSide::Bottom {
            sheet = sheet.child(drawer_handle());
        }
        sheet
            .child(
                sheet_header()
                    .child(sheet_title("Channel settings"))
                    .child(sheet_description("A side panel with a header, a body and a footer.")),
            )
            .child(
                div()
                    .px(px(16.0))
                    .text_color(Theme::text_secondary())
                    .child("The scrim closes the sheet. The close button is in the top-right corner."),
            )
            .child(
                sheet_footer()
                    .child(Button::new("sheet-save", "Save").on_click(cx.listener(Self::close_sheet)))
                    .child(
                        Button::new("sheet-cancel", "Cancel")
                            .variant(ButtonVariant::Outline)
                            .on_click(cx.listener(Self::close_sheet)),
                    ),
            )
    }

    fn close_sheet(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.sheet_open = false;
        cx.notify();
    }

    fn desktop_notification_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("preview-desktop-notification", "Show desktop notification")
            .variant(ButtonVariant::Outline)
            .icon("icons/solar-bell-bold-duotone.svg")
            .on_click(cx.listener(|this, _, _, cx| {
                let toasts = this.toasts.downgrade();
                cx.defer(move |cx| {
                    let card = jubbio_ui::DesktopNotification::new(
                        "Ada Lovelace",
                        "I left the updated mockups in the channel. Could you take a look?",
                        "#design · Jubbio Studio",
                    );
                    let on_open = std::rc::Rc::new(move |cx: &mut App| {
                        let _ = toasts.update(cx, |host, cx| {
                            host.push(ToastKind::Success, "Desktop notification clicked", None, Some(std::time::Duration::from_secs(3)), cx);
                        });
                    });
                    jubbio_ui::DesktopNotificationPopup::show(card, "Dismiss notification", Some(on_open), cx);
                });
            }))
    }

    fn notifications(&self) -> Div {
        section(
            "NotificationContainer, NotificationItem, MessageNotificationToast, PageProgressBar",
            "components/ui/NotificationContainer.tsx, NotificationItem.tsx, MessageNotificationToast.tsx, PageProgressBar.tsx",
        )
        .child(
            h_flex()
                .items_start()
                .gap(px(24.0))
                .flex_wrap()
                .child(
                    div()
                        .relative()
                        .w(px(420.0))
                        .h(px(220.0))
                        .radius(radius::LG)
                        .bg(Theme::surface_base())
                        .child(
                            NotificationContainer::new()
                                .child(
                                    NotificationItem::new(
                                        "demo-notification-friend",
                                        NotificationKind::FriendRequest,
                                        "New friend request",
                                    )
                                    .message("Ada wants to be your friend.")
                                    .progress(62.0)
                                    .on_close(|_, _, _| {}),
                                )
                                .child(
                                    NotificationItem::new(
                                        "demo-notification-default",
                                        NotificationKind::Default,
                                        "Server updated",
                                    )
                                    .message("The community rules channel changed.")
                                    .on_close(|_, _, _| {}),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .w(px(360.0))
                        .gap(px(16.0))
                        .child(
                            div()
                                .p(px(16.0))
                                .radius(radius::XL)
                                .border_1()
                                .border_color(Theme::border_subtle())
                                .bg(Theme::surface_raised())
                                .shadow_lg()
                                .child(
                                    MessageNotificationToast::new("Ada Lovelace", "ada", "See you at 18:00!")
                                        .server_name("Design"),
                                ),
                        )
                        .child(
                            div()
                                .relative()
                                .h(px(48.0))
                                .w_full()
                                .child(PageProgressBar::new(64.0)),
                        ),
                ),
        )
    }

    fn toast_host(&self, cx: &mut Context<Self>) -> Div {
        section("ToastHost (queue)", "components/ui/sonner.tsx -> ToastHost")
            .child(
                row("queue").child(
                    Button::new("push-toast", "Push a toast")
                        .variant(ButtonVariant::Outline)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toasts.update(cx, |host, cx| {
                                host.push(
                                    ToastKind::Success,
                                    "Saved",
                                    Some("The toast removes itself after four seconds.".into()),
                                    Some(std::time::Duration::from_secs(4)),
                                    cx,
                                );
                            });
                        })),
                ),
            )
    }

    fn states(&self, cx: &mut Context<Self>) -> Div {
        section(
            "EmptyState, ErrorState, PageLoader",
            "components/shared/EmptyState.tsx -> EmptyState, ErrorState, page_loader",
        )
        .child(
            h_flex()
                .items_start()
                .flex_wrap()
                .child(
                    div().flex_1().min_w(px(280.0)).child(
                        EmptyState::new("No friends yet")
                            .icon(icon("icons/lucide-heart.svg", 28.0, Theme::text_muted()))
                            .description("People you add show up here.")
                            .action(
                                Button::new("empty-add", "Add a friend")
                                    .variant(ButtonVariant::Secondary)
                                    .on_click(cx.listener(Self::count)),
                            ),
                    ),
                )
                .child(
                    div().flex_1().min_w(px(280.0)).child(
                        ErrorState::new("error-retry")
                            .description("The list could not be loaded.")
                            .on_retry(cx.listener(Self::count)),
                    ),
                )
                .child(div().flex_1().min_w(px(280.0)).child(page_loader("page-loader"))),
        )
    }

    fn dialog(&self, cx: &mut Context<Self>) -> Dialog {
        let gallery = cx.entity();
        Dialog::new("demo-dialog")
            .plain()
            .max_width(512.0)
            .on_dismiss(move |_, cx| {
                gallery.update(cx, |this, cx| {
                    this.dialog_open = false;
                    cx.notify();
                })
            })
            .child(
                dialog_header()
                    .gap(px(4.0))
                    .child(dialog_title("Delete channel", 18.0))
                    .child(dialog_description("This cannot be undone.", 14.0)),
            )
            .child(dialog_body().child(div().text_color(Theme::text_secondary()).child(
                "Dialog::new(id).plain() is the web's DialogContent; without plain() it is the auth card.",
            )).child(
                // a select inside a dialog: nested deferred draws
                Select::new("dialog-select", self.region.clone()).placeholder("Region").full_width()
                    .option("eu", "Europe").option("us", "United States")
                    .on_change(cx.listener(|this, value: &SharedString, _, cx| { this.region = Some(value.clone()); cx.notify(); })),
            ))
            .child(
                dialog_footer()
                    .child(DialogButton::new("dialog-cancel", "Cancel").on_click(cx.listener(Self::close_dialog)))
                    .child(DialogButton::new("dialog-ok", "Delete").primary().on_click(cx.listener(Self::close_dialog))),
            )
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tour_target = self.tour_step.map(|_| TourTarget::default());
        // `JUBBIO_UI_ONLY=release-notes`: only the release notes section (and its dialog), so it can be tried
        // and timed without the rest of the page's layout in every frame.
        if std::env::var("JUBBIO_UI_ONLY").is_ok_and(|only| only == "release-notes") {
            let page = v_flex().w_full().max_w(px(1100.0)).mx_auto().p(px(32.0)).child(self.release_notes_section(cx));
            let content = div()
                .size_full()
                .bg(Theme::surface_base())
                .text_color(Theme::text_primary())
                .font(inter(FontWeight::NORMAL))
                .child(div().id("gallery-scroll").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(page))
                .child(jubbio_ui::scrollbar::div_scrollbar("gallery-scrollbar", &self.scroll))
                .when(self.release_open, |content| content.child(self.release_dialog(window, cx)));
            return jubbio_ui::root(window, content).into_any_element();
        }
        let page = v_flex()
            .w_full()
            .max_w(px(1100.0))
            .mx_auto()
            .gap(px(24.0))
            .p(px(32.0))
            .child(self.header(cx))
            .child(self.microphone_test(cx))
            .child(self.failed_message_notices(cx))
            .child(self.tour_example(tour_target.as_ref(), cx))
            .child(update_cards())
            .child(self.release_notes_section(cx))
            .child(self.tokens())
            .child(self.buttons(cx))
            .child(self.icon_buttons(cx))
            .child(self.submit_buttons(cx))
            .child(self.badges())
            .child(self.section_headers())
            .child(self.toggles(cx))
            .child(self.sliders(cx))
            .child(self.tabs(cx))
            .child(self.selects(cx))
            .child(self.inputs())
            .child(self.cards(cx))
            .child(self.small_things(cx))
            .child(self.data_display(cx))
            .child(self.visibility(cx))
            .child(self.hover_card(cx))
            .child(self.calendar_section(cx))
            .child(self.toast_section(cx))
            .child(self.carousel_section())
            .child(self.notifications())
            .child(self.toast_host(cx))
            .child(self.overlays(cx))
            .child(self.states(cx));

        let content = div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("gallery-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(page),
            )
            .child(jubbio_ui::scrollbar::div_scrollbar("gallery-scrollbar", &self.scroll))
            .child(self.toasts.clone())
            .when(self.dialog_open, |content| content.child(self.dialog(cx)))
            .when(self.release_open, |content| content.child(self.release_dialog(window, cx)))
            .when(self.sheet_open, |content| content.child(self.sheet(cx)))
            .children(tour_target.and_then(|target| self.app_tour(target, cx)));

        jubbio_ui::root(window, content).into_any_element()
    }
}

fn main() {
    mic_loopback::Settings::default().apply_capture();
    webrtc_sys::audio_track::enable_microphone_noise_measurement();
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        jubbio_ui::init(cx);
        let bounds = Bounds::centered(None, size(px(1180.0), px(860.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Jubbio UI".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                // The same press feedback as the application window.
                window.enable_button_press_feedback();
                cx.new(Gallery::new)
            },
        )
        .expect("open window");
        cx.activate(true);
    });
}
