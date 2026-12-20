//! Entry points from an active membership. The sticker gallery never has a message target.
use super::*;
use crate::app_api::stickers::Sticker;
use crate::user_settings::Tab;

#[derive(Clone, Copy)]
enum Destination {
    Settings(Tab),
    Quality(bool),
    Stickers,
    Characters,
}

const SHORTCUTS: &[(&str, &str, Destination)] = &[
    ("profileTheme", "settings.profile", Destination::Settings(Tab::Profile)),
    (
        "customTheme",
        "settings.appearance",
        Destination::Settings(Tab::Appearance),
    ),
    (
        "serverProfile",
        "settings.serverProfiles",
        Destination::Settings(Tab::ServerProfiles),
    ),
    (
        "screenShareQuality",
        "voice.streamQuality.title",
        Destination::Quality(true),
    ),
    (
        "cameraQuality",
        "voice.cameraQuality.title",
        Destination::Quality(false),
    ),
    (
        "nexusStickers",
        "subscription.feature.nexusStickers",
        Destination::Stickers,
    ),
    ("fuelAmount", "fuel.management.title", Destination::Settings(Tab::Fuel)),
    (
        "companionDiscountPercent",
        "characters.dialog.title",
        Destination::Characters,
    ),
];

pub(super) fn official(sticker: &Sticker) -> bool {
    sticker.standard && sticker.nexus_only && sticker.available != Some(false) && !sticker.pack_id.starts_with("u:")
}

impl HomeView {
    pub(super) fn nexus_shortcuts(&self, plan: &SubscriptionPlan, cx: &mut Context<Self>) -> AnyElement {
        let links = SHORTCUTS.iter().filter_map(|&(key, title, destination)| {
            if !plan.features.iter().any(|f| f.key == key && benefits::visible(f)) {
                return None;
            }
            Some(
                div()
                    .id(SharedString::from(format!("nexus-link-{key}")))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(11.))
                    .py(px(8.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(Theme::border_default())
                    .text_size(px(12.))
                    .text_color(Theme::text_secondary())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_overlay()))
                    .child(tr(title))
                    .child(icon("icons/lucide-arrow-right.svg", 13., Theme::text_secondary()))
                    .on_click(cx.listener(move |this, _, _, cx| this.nexus_navigate(destination, cx))),
            )
        });
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(links)
            .into_any_element()
    }

    fn nexus_navigate(&mut self, destination: Destination, cx: &mut Context<Self>) {
        match destination {
            Destination::Stickers => {
                if let Some(state) = self.nexus.as_mut() {
                    if state.sticker_gallery.take().is_some() {
                        cx.notify();
                        return;
                    }
                }
                self.load_nexus_stickers(cx);
            }
            Destination::Settings(tab) => {
                self.close_upload_nexus(cx);
                if self.settings.is_none() {
                    self.open_settings(cx);
                }
                self.settings_select_tab(tab, cx);
            }
            Destination::Characters => {
                self.close_upload_nexus(cx);
                if self.settings.is_some() {
                    self.settings_try_close(cx);
                }
                if self.settings.is_none() {
                    self.tasks_open_characters(cx);
                }
            }
            Destination::Quality(screen) => {
                self.close_upload_nexus(cx);
                if self.settings.is_some() {
                    self.settings_try_close(cx);
                }
                if self.settings.is_none() {
                    self.nexus_quality_preferences(screen, cx);
                }
            }
        }
    }

    fn load_nexus_stickers(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.nexus.as_mut() else { return };
        let epoch = state.epoch;
        state.sticker_gallery = Some(Fetch::Loading);
        self.ensure_sticker_preferences(true, cx);
        self.run_in_background(
            |api| {
                api.stickers()
                    .map(|(items, _, _)| items.into_iter().filter(official).collect::<Vec<_>>())
            },
            move |this, result, cx| {
                if let Some(state) = this
                    .nexus
                    .as_mut()
                    .filter(|s| s.epoch == epoch && s.sticker_gallery.is_some())
                {
                    state.sticker_gallery = Some(match result {
                        Ok(items) => Fetch::Ready(items),
                        Err(error) => Fetch::Failed(error.message),
                    });
                    cx.notify();
                }
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn nexus_sticker_gallery(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let gallery = self.nexus.as_ref()?.sticker_gallery.as_ref()?;
        let mut body = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(12.))
            .rounded(px(12.))
            .bg(Theme::surface_raised())
            .child(benefits::heading(tr("subscription.feature.nexusStickers")));
        match gallery {
            Fetch::Loading => body = body.child(tr("common.loading")),
            Fetch::Failed(_) => {
                body = body.child(
                    div()
                        .id("nexus-retry-stickers")
                        .cursor_pointer()
                        .child(tr("stickers.failed"))
                        .child(tr("stickers.retry"))
                        .on_click(cx.listener(|this, _, _, cx| this.load_nexus_stickers(cx))),
                );
            }
            Fetch::Ready(items) if items.is_empty() => body = body.child(tr("stickers.empty")),
            Fetch::Ready(items) => {
                let mut groups = std::collections::BTreeMap::<_, Vec<_>>::new();
                for item in items {
                    groups.entry(item.pack_name.clone()).or_default().push(item.clone());
                }
                for (name, items) in groups {
                    let mut grid = div().w_full().flex().flex_wrap().gap(px(8.));
                    for item in items {
                        let saved = self.message_ui.sticker_prefs.saved(&item.id);
                        let art = self.sticker_art(&item, 60, "nexus", cx);
                        grid = grid.child(
                            div()
                                .id(SharedString::from(format!("nexus-sticker-{}", item.id)))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(5.))
                                .w(px(88.))
                                .p(px(5.))
                                .rounded(px(9.))
                                .bg(Theme::surface_overlay())
                                .cursor_pointer()
                                .child(art)
                                .child(
                                    div()
                                        .text_center()
                                        .text_size(px(11.))
                                        .whitespace_normal()
                                        .text_color(Theme::text_secondary())
                                        .child(tr(if saved {
                                            "stickers.favoriteRemove"
                                        } else {
                                            "stickers.favoriteAdd"
                                        })),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.favorite_sticker(item.clone(), cx))),
                        );
                    }
                    body = body.child(div().text_size(px(14.)).child(name)).child(grid);
                }
            }
        }
        Some(body.into_any_element())
    }
}
