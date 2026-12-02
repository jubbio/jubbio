//! Shared ActivityCard: the same content, typography and natural height as React's card.
//! One window-level tick serves all visible activity timers; image corners are applied
//! to the painted image itself, as in the discover/store cards.
mod model;
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme, ThemeKind};
use crate::ui::icon;
use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, ObjectFit, SharedString};
use model::elapsed_label;
pub(crate) use model::Activity;

impl HomeView {
    pub(crate) fn activity_of(&self, user_id: i64) -> Option<Activity> {
        Activity::from_presence(self.stores.presence.get(&user_id.to_string())?)
    }

    pub(crate) fn activity_card(&mut self, activity: &Activity, cx: &mut Context<Self>) -> AnyElement {
        let cover = activity.image.as_deref().and_then(|url| self.images.get(url, 64, cx));
        let elapsed = activity.start.map(|start| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis() as i64)
                .unwrap_or_default();
            elapsed_label(now, start)
        });
        if elapsed.is_some() && !self.activity_tick {
            self.activity_tick = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                let _ = this.update(cx, |this, cx| {
                    this.activity_tick = false;
                    cx.notify();
                });
            })
            .detach();
        }

        // A percentage-height normal-flow image cannot resolve against an auto-height row.
        // Stretch the cover slot with the text and pin the image to its four edges instead.
        let cover_content = match cover {
            Some(picture) => img(picture)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded_tl(px(8.0))
                .rounded_tr(px(8.0))
                .rounded_bl(px(8.0))
                .rounded_br(px(8.0))
                .into_any_element(),
            None => div()
                .absolute()
                .inset_0()
                .size_full()
                .rounded(px(8.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(tw::emerald_950(), 0.3))
                .child(icon(
                    "icons/solar-gamepad-bold.svg",
                    24.0,
                    alpha(tw::emerald_600(), 0.4),
                ))
                .into_any_element(),
        };

        div()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .map(|mut row| { row.style().align_items = Some(gpui::AlignItems::Stretch); row })
            .overflow_hidden()
            .rounded(px(8.0))
            .border_1()
            .border_color(alpha(tw::white(), 0.04))
            .bg(alpha(
                Theme::surface_overlay(),
                if Theme::kind() == ThemeKind::Light { 0.6 } else { 0.4 },
            ))
            .child(
                div()
                    .relative()
                    .w(px(64.0))
                    .flex_none()
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .child(cover_content),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .px(px(10.0))
                    .py(px(8.0))
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .line_height(px(16.25))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(activity.name.clone())),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(11.0))
                            .line_height(px(13.75))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(crate::i18n::tr("member.playingLabel"))),
                    )
                    .children(elapsed.map(|elapsed| {
                        div()
                            .mt(px(2.0))
                            .h(px(16.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon("icons/solar-gamepad-bold.svg", 12.0, tw::emerald_500()))
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font_family("Consolas")
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tw::emerald_400())
                                    .child(SharedString::from(elapsed)),
                            )
                    })),
            )
            .into_any_element()
    }
}
