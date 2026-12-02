//! The update screen of the start-up check (`splash.html` / `splash-renderer.js`) and the header's update key
//! (`ElectronUpdateButton`).
use super::Status;
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, point, prelude::*, px, AnyElement, BoxShadow, Context, FontWeight, SharedString};
use jubbio_ui::SegmentedProgress;
use std::sync::atomic::Ordering;

/// "98/214 MB (%45,6)"
fn progress_text(done: u64, total: u64) -> String {
    let mb = |bytes: u64| (bytes as f64 / 1_048_576.0).round() as u64;
    let percent = format!("{:.1}", done as f64 / total.max(1) as f64 * 100.0).replace('.', ",");
    format!("{}/{} MB (%{percent})", mb(done), mb(total))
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
        // Card: logo, title, version, segmented bar, size line.
        let mut column = div()
            .w(px(360.0))
            .pt(px(38.0))
            .pb(px(40.0))
            .px(px(28.0))
            .flex()
            .flex_col()
            .items_center()
            .rounded(px(14.0))
            .border_1()
            .border_color(alpha(tw::white(), 0.09))
            .bg(Theme::surface_raised())
            .shadow(vec![BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.55),
                offset: point(px(0.0), px(18.0)),
                blur_radius: px(60.0),
                spread_radius: px(0.0),
            }])
            .child(gpui::img("icons/jubbio-logo-white.svg").size(px(46.0)).object_fit(gpui::ObjectFit::Contain))
            .child(
                div()
                    .mt(px(26.0))
                    .text_center()
                    .text_size(px(15.0))
                    .line_height(px(21.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(text),
            );
        if let Some(version) = version.filter(|_| !matches!(status, Status::Checking | Status::NotAvailable | Status::Idle)) {
            column = column.child(
                div()
                    .mt(px(6.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(format!("{} {version}", crate::i18n::tr("apps.version")))),
            );
        }
        if !error {
            column = column.child(div().mt(px(20.0)).child(SegmentedProgress::new(sized.then(|| done as f32 / total as f32))));
        }
        if sized {
            column = column.child(
                div()
                    .mt(px(20.0))
                    .text_size(px(13.0))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(progress_text(done, total))),
            );
        }
        if let Status::Error(message) = &status {
            column = column
                .child(div().mt(px(14.0)).text_center().text_size(px(12.0)).line_height(px(18.0)).text_color(tw::red_400()).child(SharedString::from(message.clone())))
                .child(
                    div()
                        .mt(px(20.0))
                        .flex()
                        .gap(px(8.0))
                        .child(key("updater-retry", "Tekrar Dene", true).on_click(cx.listener(|this, _, _, cx| {
                            this.updater.status = Status::Idle;
                            this.updater_check(cx);
                        })))
                        .child(key("updater-skip", "Atla", false).on_click(cx.listener(|this, _, _, cx| this.updater_skip(cx)))),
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
