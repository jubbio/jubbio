//! The update screen of the start-up check (`splash.html` / `splash-renderer.js`) and the header's update key
//! (`ElectronUpdateButton`).
use super::{Asked, Status};
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, point, prelude::*, px, AnyElement, BoxShadow, Context, FontWeight, SharedString};
use jubbio_ui::{Dialog, DialogButton, SegmentedProgress};
use std::sync::atomic::Ordering;

/// "98/214 MB (%45,6)"
fn progress_text(done: u64, total: u64) -> String {
    let mb = |bytes: u64| (bytes as f64 / 1_048_576.0).round() as u64;
    let percent = format!("{:.1}", done as f64 / total.max(1) as f64 * 100.0);
    let percent = match crate::i18n::language() {
        "en" => format!("{percent}%"),
        "tr" => format!("%{}", percent.replace('.', ",")),
        "de" | "es" | "fr" | "ru" | "uk" => format!("{}\u{a0}%", percent.replace('.', ",")),
        _ => format!("{}%", percent.replace('.', ",")),
    };
    format!("{}/{} MB ({percent})", mb(done), mb(total))
}

impl HomeView {
    fn updater_percent(&self) -> u32 {
        let total = self.updater.progress.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0;
        }
        ((self.updater.progress.transferred.load(Ordering::Relaxed) as f64 / total as f64) * 100.0).round().min(100.0) as u32
    }

    /// `ElectronUpdateButton`: "Güncelleme Mevcut", "İndiriliyor %n", "Yeniden Başlat".
    pub(crate) fn updater_header_button(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.updater.gate {
            return None;
        }
        let tr = crate::i18n::tr;
        let (label, glyph, urgent, busy) = match &self.updater.status {
            Status::Available => (SharedString::from(tr("app.updateAvailable")), Some("icons/solar-download-bold-duotone.svg"), false, false),
            Status::Downloading => (crate::i18n::format("app.downloading", &[("progress", &self.updater_percent().to_string())]).into(), None, false, true),
            Status::Downloaded => (SharedString::from(tr("app.restart")), Some("icons/solar-refresh-bold-duotone.svg"), true, false),
            _ => return None,
        };
        let (fg, bg) = if urgent { (tw::red_400(), alpha(tw::red_500(), 0.2)) } else { (Theme::accent_primary_text(), Theme::accent_subtle()) };
        let key = div()
            .id("updater-button")
            .h(px(24.0))
            .px(px(8.0))
            .mr(px(8.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(4.0))
            .bg(bg)
            .text_color(fg)
            .text_size(px(12.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(match (busy, glyph) {
                (true, _) => crate::ui::spinner("updater-spin", 12.0, fg).into_any_element(),
                (false, Some(path)) => icon(path, 12.0, fg).into_any_element(),
                _ => div().into_any_element(),
            })
            .child(label);
        Some(if busy { key.into_any_element() } else { key.cursor_pointer().hover(move |s| s.bg(alpha(fg, 0.3))).on_click(cx.listener(|this, _, _, cx| this.updater_click(cx))).into_any_element() })
    }

    /// The tray's "check for updates", in the middle of the window.
    pub(crate) fn updater_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tr = crate::i18n::tr;
        let (status, version) = match self.updater.dialog.as_ref()? {
            Asked::Live => (self.updater.status.clone(), self.updater.release.as_ref().map(|release| release.version.clone())),
            Asked::Look(status, version) => (status.clone(), version.clone()),
        };
        let accent = Theme::accent_primary();
        let (title, glyph, tone) = match &status {
            Status::Idle | Status::Checking => (tr("updater.checking"), "icons/solar-refresh-bold-duotone.svg", accent),
            Status::NotAvailable => (tr("updater.upToDate"), "icons/solar-check-circle-bold-duotone.svg", accent),
            Status::Available => (tr("app.updateAvailable"), "icons/solar-download-bold-duotone.svg", accent),
            Status::Downloading => (tr("updater.downloading"), "icons/solar-download-bold-duotone.svg", accent),
            Status::Downloaded => (tr("updater.downloaded"), "icons/solar-check-circle-bold-duotone.svg", accent),
            Status::Installing => (tr("updater.installing"), "icons/solar-refresh-bold-duotone.svg", accent),
            Status::Error(_) => (tr("updater.error"), "icons/solar-danger-circle-bold-duotone.svg", tw::red_400()),
        };
        let installed = env!("CARGO_PKG_VERSION");
        let detail = match &status {
            Status::Error(message) => message.clone(),
            Status::Available | Status::Downloading | Status::Downloaded | Status::Installing => match &version {
                Some(version) => format!("{} {installed} → {version}", tr("apps.version")),
                None => String::new(),
            },
            _ => format!("{} {installed}", tr("apps.version")),
        };
        let (done, total) = (self.updater.progress.transferred.load(Ordering::Relaxed), self.updater.progress.total.load(Ordering::Relaxed));
        let progress = match &status {
            Status::Checking => Some((None, None)),
            Status::Downloading if total > 0 => Some((Some(done as f32 / total as f32), Some(progress_text(done, total)))),
            Status::Downloading => Some((None, None)),
            _ => None,
        };

        let home = cx.entity();
        let close = move |cx: &mut gpui::App| {
            home.update(cx, |this, cx| {
                this.updater.dialog = None;
                cx.notify();
            })
        };
        let action = match &status {
            #[cfg(target_os = "linux")]
            Status::Available if !crate::platform::flatpak() && !super::self_updating() && version.as_deref().and_then(super::feed::release_page).is_some() =>
                Some(tr("header.download")),
            Status::Downloaded => Some(tr("app.restart")),
            Status::Error(_) => Some(tr("common.retry")),
            _ => None,
        };
        let dismiss = close.clone();
        let mut buttons = div().w_full().mt(px(24.0)).flex().gap(px(12.0)).child(
            DialogButton::new("update-dialog-close", tr("common.close")).on_click(move |_, _, cx| dismiss(cx)),
        );
        if let Some(label) = action {
            let home = cx.entity();
            #[cfg(target_os = "linux")]
            let manual_page = matches!(status, Status::Available)
                .then(|| version.as_deref().and_then(super::feed::release_page)).flatten();
            let failed = matches!(status, Status::Error(_));
            buttons = buttons.child(DialogButton::new("update-dialog-action", label).primary().on_click(move |_, _, cx| {
                home.update(cx, |this, cx| {
                    #[cfg(target_os = "linux")]
                    if let Some(url) = &manual_page {
                        crate::platform::open_url(url);
                        return;
                    }
                    if failed {
                        this.updater_check_by_user(cx);
                    } else {
                        this.updater_click(cx);
                    }
                })
            }));
        }

        let body = div()
            .w_full()
            .p(px(24.0))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .size(px(64.0))
                    .rounded_full()
                    .bg(alpha(tone, 0.14))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph, 32.0, tone)),
            )
            .child(
                div()
                    .mt(px(16.0))
                    .w_full()
                    .text_center()
                    .text_size(px(18.0))
                    .line_height(px(24.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    // the title has no trailing ellipsis: the progress bar says it is working
                    .child(title.trim_end_matches("...").trim_end_matches('…')),
            )
            .when(!detail.is_empty(), |body| {
                body.child(
                    div()
                        .mt(px(6.0))
                        .w_full()
                        .text_center()
                        .text_size(px(13.0))
                        .line_height(px(19.0))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(detail)),
                )
            })
            .when_some(progress, |body, (fraction, text)| {
                body.child(div().mt(px(20.0)).w_full().flex().justify_center().child(SegmentedProgress::new(fraction)))
                    .when_some(text, |body, text| {
                        body.child(div().mt(px(8.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(SharedString::from(text)))
                    })
            })
            .child(buttons);

        Some(
            Dialog::new("update-dialog")
                .priority(240)
                .max_width(380.0)
                .on_dismiss(move |_, cx| close(cx))
                .child(body)
                .into_any_element(),
        )
    }

    /// The start-up screen: what the check is doing, the progress, "Tekrar Dene" / "Atla" after an error.
    pub(crate) fn updater_gate(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.updater.gate {
            return None;
        }
        let status = self.updater.status.clone();
        let version = self.updater.release.as_ref().map(|release| release.version.clone());
        let text = match &status {
            Status::Idle | Status::Checking => crate::i18n::tr("updater.checking"),
            Status::NotAvailable => crate::i18n::tr("updater.upToDate"),
            Status::Available | Status::Downloading => crate::i18n::tr("updater.downloading"),
            Status::Downloaded => crate::i18n::tr("updater.downloaded"),
            Status::Installing => crate::i18n::tr("updater.installing"),
            Status::Error(_) => crate::i18n::tr("updater.error"),
        };
        // the card title has no trailing ellipsis
        let text = text.trim_end_matches("...").trim_end_matches('…');
        let downloading = matches!(status, Status::Downloading | Status::Available);
        let (done, total) = (self.updater.progress.transferred.load(Ordering::Relaxed), self.updater.progress.total.load(Ordering::Relaxed));
        let sized = downloading && total > 0;
        let key = |id: &'static str, label: &'static str, primary: bool| {
            div()
                .id(id)
                .h(px(36.0))
                .px(px(16.0))
                .flex()
                .items_center()
                .rounded(px(8.0))
                .cursor_pointer()
                .text_size(px(13.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .when(primary, |key| key.bg(Theme::accent_primary()).text_color(Theme::text_on_accent()))
                .when(!primary, |key| key.bg(alpha(tw::white(), 0.08)).text_color(Theme::text_secondary()).hover(|s| s.bg(alpha(tw::white(), 0.14))))
                .child(label)
        };
        let error = matches!(status, Status::Error(_));
        let version = version.filter(|_| !matches!(status, Status::Checking | Status::NotAvailable | Status::Idle))
            .map(|version| SharedString::from(format!("{} {version}", crate::i18n::tr("apps.version"))));
        let progress = (!error).then(|| SegmentedProgress::new(sized.then(|| done as f32 / total as f32)));
        let detail = sized.then(|| SharedString::from(progress_text(done, total)));
        let mut column = jubbio_ui::update_card(text, version, progress, detail)
            .shadow(vec![BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.55),
                offset: point(px(0.0), px(18.0)),
                blur_radius: px(60.0),
                spread_radius: px(0.0),
            }]);

        if let Status::Error(message) = &status {
            column = column
                .child(div().mt(px(14.0)).text_center().text_size(px(12.0)).line_height(px(18.0)).text_color(tw::red_400()).child(SharedString::from(message.clone())))
                .child(
                    div()
                        .mt(px(20.0))
                        .flex()
                        .gap(px(8.0))
                        .child(key("updater-retry", crate::i18n::tr("common.retry"), true).on_click(cx.listener(|this, _, _, cx| {
                            this.updater.status = Status::Idle;
                            this.updater_check(cx);
                        })))
                        .child(key("updater-skip", crate::i18n::tr("changelog.skip"), false).on_click(cx.listener(|this, _, _, cx| this.updater_skip(cx)))),
                );
        }
        Some(
            div()
                .id("updater-gate")
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(column)
                .into_any_element(),
        )
    }
}
