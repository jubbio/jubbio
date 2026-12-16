//! Read-only rows while credentials and membership are unconfirmed. The only
//! deferred action is a navigation intent, resolved by ID against the new READY.
use super::*;
use crate::{home::dm_title, i18n::tr, navigation::Route, theme::Theme, ui};
use gpui::{div, prelude::*, px, AnyElement, FontWeight};

fn placeholder(width: f32, height: f32) -> gpui::Div {
    div()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(6.))
        .bg(Theme::surface_overlay())
}

impl HomeView {
    pub(super) fn show_startup_logo(&self) -> bool {
        self.startup.slow
            && self.startup.preview.is_none()
            && !self.startup.hydrated
            && self.realtime.error.is_none()
            && !matches!(self.load, Load::Failed(_))
    }

    fn startup_status(&self, error: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(8.))
            .p(px(12.))
            .bg(Theme::surface_raised())
            .text_size(px(14.))
            .text_color(Theme::text_secondary());
        if let Some(message) = error {
            row = row.child(message).child(
                ui::Button::new("startup-retry", tr("common.retry"))
                    .variant(ui::ButtonVariant::Secondary)
                    .on_click(cx.listener(|view, _, _, cx| {
                        if matches!(view.load, Load::Failed(_)) {
                            view.start_restore(restore(Instant::now()), cx);
                        } else if view.realtime.error.is_some() {
                            view.delay_logo(Instant::now(), cx);
                            view.start_gateway(cx);
                        }
                        cx.notify();
                    })),
            );
        } else {
            row = row.child(tr("dm.connecting"));
        }
        row.into_any_element()
    }

    pub(crate) fn startup_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let error = match &self.load {
            Load::Failed(message) => Some(message.clone()),
            _ => self.realtime.error.clone(),
        };
        let cached = self.startup.preview.is_some() || self.startup.hydrated;
        if self.show_startup_logo() {
            return div()
                .size_full()
                .debug_selector(|| "startup-logo".into())
                .child(ui::LoadingSpinner::new())
                .into_any_element();
        }
        let mut root = div()
            .debug_selector(move || {
                if cached {
                    "startup-cache".into()
                } else {
                    "startup-placeholder".into()
                }
            })
            .relative()
            .size_full()
            .flex()
            .bg(Theme::surface_base())
            .text_color(Theme::text_primary())
            .text_size(px(14.));
        let mut rail = div()
            .w(px(72.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .pt(px(10.))
            .overflow_hidden();
        let mut list = div().flex_1().min_h_0().flex().flex_col().gap(px(5.)).overflow_hidden();
        let mut people = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .p(px(20.))
            .gap(px(12.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(tr("nav.friends")));
        let rows = self
            .startup
            .preview
            .as_ref()
            .map(|s| (&s.me, &s.guilds, &s.dms, &s.friends, &s.unread, &s.stores))
            .or_else(|| {
                self.data()
                    .map(|d| (&d.me, &d.guilds, &d.dms, &d.friends, &self.unread, &self.stores))
            });
        let mut panel = div()
            .w(px(264.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(12.))
            .rounded_tl(px(12.))
            .bg(Theme::surface_inset())
            .child(
                div()
                    .truncate()
                    .text_color(Theme::text_secondary())
                    .child(tr("nav.messages")),
            );
        if let Some((me, guilds, dms, friends, unread, stores)) = rows {
            let count = (self.viewport_h / 42.).ceil().clamp(1., 64.) as usize;
            let name = me
                .display_name
                .as_deref()
                .filter(|n| !n.is_empty())
                .unwrap_or(&me.username)
                .to_owned();
            let avatar = me.avatar_url.clone();
            let icons: Vec<_> = crate::rail::startup_order(stores, guilds)
                .take(count)
                .map(|g| (g.name.clone(), g.avatar_url.clone(), Route::Guild(g.id.clone(), None)))
                .collect();
            let chats: Vec<_> = crate::dm_cards::sidebar_order(dms)
                .into_iter()
                .map(|i| &dms[i])
                .filter(|dm| dm.is_group || dm.participant.is_some())
                .take(count)
                .map(|d| {
                    (
                        dm_title(d),
                        d.icon.clone().or_else(|| d.participant.as_ref()?.avatar_url.clone()),
                        Route::Dm(d.channel_id.clone()),
                        unread.channel(&d.channel_id).unread > 0,
                    )
                })
                .collect();
            let friends: Vec<_> = friends
                .iter()
                .filter(|f| !f.is_blocked && !f.is_blocked_by)
                .take(count)
                .map(|f| {
                    let p = &f.friend_metadata;
                    (
                        if p.display_name.is_empty() {
                            p.username.clone()
                        } else {
                            p.display_name.clone()
                        },
                        p.avatar_url.clone(),
                    )
                })
                .collect();
            for (i, (title, url, route)) in icons.into_iter().enumerate() {
                rail = rail.child(
                    div()
                        .id(("startup-guild", i))
                        .cursor_pointer()
                        .rounded(px(12.))
                        .when(self.startup.selection.as_ref() == Some(&route), |d| {
                            d.bg(Theme::accent_primary())
                        })
                        .child(self.avatar_shaped(url.as_deref(), &title, 44., 15., Some(12.), cx))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.startup.selection = Some(route.clone());
                            cx.notify();
                        })),
                );
            }
            for (i, (title, url, route, unread)) in chats.into_iter().enumerate() {
                list = list.child(
                    div()
                        .id(("startup-dm", i))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .h(px(44.))
                        .px(px(6.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(self.startup.selection.as_ref() == Some(&route), |d| {
                            d.bg(Theme::surface_overlay())
                        })
                        .when(unread, |d| d.font_weight(FontWeight::BOLD))
                        .child(self.avatar(url.as_deref(), &title, 32., 13., cx))
                        .child(div().truncate().child(title))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.startup.selection = Some(route.clone());
                            cx.notify();
                        })),
                );
            }
            for (title, url) in friends {
                people = people.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .h(px(48.))
                        .gap(px(12.))
                        .child(self.avatar(url.as_deref(), &title, 36., 14., cx))
                        .child(div().truncate().child(title)),
                );
            }
            panel = panel.child(list).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .h(px(52.))
                    .flex_none()
                    .child(self.avatar(avatar.as_deref(), &name, 36., 14., cx))
                    .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(name)),
            );
        } else {
            for _ in 0..6 {
                rail = rail.child(placeholder(44., 44.));
                list = list.child(
                    div()
                        .h(px(44.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(placeholder(32., 32.).rounded_full())
                        .child(placeholder(112., 12.)),
                );
                people = people.child(placeholder(200., 36.));
            }
            panel = panel.child(list);
            if let Some(account) = self.startup.account.as_ref() {
                let (avatar, name) = (account.avatar_url.clone(), account.title());
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .h(px(52.))
                        .flex_none()
                        .child(self.avatar(avatar.as_deref(), &name, 36., 14., cx))
                        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(name)),
                );
            }
        }
        root = root.child(rail).child(panel).child(people);
        if error.is_some() || self.startup.slow {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(16.))
                    .right(px(16.))
                    .max_w_full()
                    .child(self.startup_status(error, cx)),
            );
        }
        root.into_any_element()
    }
}
