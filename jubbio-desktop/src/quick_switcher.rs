//! `QuickSwitcher.tsx` (Ctrl+K): search servers, channels and conversations and jump to one.
use crate::{
    home::HomeView,
    input::{Edited, Submit, TextInput},
    navigation::Route,
    theme::{alpha, Theme},
    ui::{icon, Kbd},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};

pub(crate) struct Quick {
    input: Entity<TextInput>,
    selected: usize,
    scroll: gpui::ScrollHandle,
}

#[derive(Clone)]
enum Target {
    Server { guild: usize },
    Channel { guild: usize, channel: String },
    Dm { index: usize },
}

#[derive(Clone)]
struct Item {
    target: Target,
    name: String,
    subtitle: Option<String>,
    icon: &'static str,
    type_key: &'static str,
}

impl HomeView {
    pub(crate) fn toggle_quick_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick.take().is_some() {
            cx.notify();
            return;
        }
        let input = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("shortcuts.quickSwitcherPlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
                .with_text_size(14.0)
        });
        cx.subscribe(&input, |this, _, _: &Edited, cx| {
            if let Some(quick) = this.quick.as_mut() {
                quick.selected = 0;
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| {
            let selected = this.quick.as_ref().map_or(0, |q| q.selected);
            this.quick_select(selected, cx);
        })
        .detach();
        input.read(cx).focus(window);
        self.quick = Some(Quick { input, selected: 0, scroll: gpui::ScrollHandle::new() });
        cx.notify();
    }

    pub(crate) fn close_quick_switcher(&mut self, cx: &mut Context<Self>) -> bool {
        let was = self.quick.take().is_some();
        if was {
            cx.notify();
        }
        was
    }

    /// Up / Down while the switcher is open (the input would move its caret otherwise).
    pub(crate) fn quick_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.quick.is_none() {
            return false;
        }
        let count = self.quick_items(cx).len();
        let Some(quick) = self.quick.as_mut() else { return false };
        match key {
            "down" => quick.selected = (quick.selected + 1).min(count.saturating_sub(1)),
            "up" => quick.selected = quick.selected.saturating_sub(1),
            _ => return false,
        }
        quick.scroll.scroll_to_item(quick.selected);
        cx.notify();
        true
    }

    /// Every server, its channels and every conversation, filtered by the query (at most 20 rows).
    fn quick_items(&self, cx: &Context<Self>) -> Vec<Item> {
        let query = self.quick.as_ref().map(|q| q.input.read(cx).text().trim().to_lowercase()).unwrap_or_default();
        let Some(data) = self.data() else { return Vec::new() };
        let mut items = Vec::new();
        for (index, guild) in data.guilds.iter().enumerate() {
            items.push(Item {
                target: Target::Server { guild: index },
                name: guild.name.clone(),
                subtitle: None,
                icon: "icons/lucide-server.svg",
                type_key: "shortcuts.typeServer",
            });
            for category in self.known_channels(&guild.id).unwrap_or_default() {
                for channel in category.channels.into_iter().filter(|c| c.channel_type != "url") {
                    items.push(Item {
                        target: Target::Channel { guild: index, channel: channel.id.clone() },
                        name: channel.name.clone(),
                        subtitle: Some(guild.name.clone()),
                        icon: if channel.channel_type == "voice" {
                            "icons/lucide-volume-2.svg"
                        } else {
                            "icons/lucide-hash.svg"
                        },
                        type_key: "shortcuts.typeChannel",
                    });
                }
            }
        }
        for (index, dm) in data.dms.iter().enumerate() {
            let name = if dm.is_group {
                dm.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| {
                    let joined = dm
                        .participants
                        .iter()
                        .map(|p| if p.display_name.is_empty() { p.username.clone() } else { p.display_name.clone() })
                        .collect::<Vec<_>>()
                        .join(", ");
                    if joined.is_empty() { "Group".to_owned() } else { joined }
                })
            } else {
                dm.participant
                    .as_ref()
                    .map(|p| if p.display_name.is_empty() { p.username.clone() } else { p.display_name.clone() })
                    .unwrap_or_else(|| "DM".to_owned())
            };
            items.push(Item {
                target: Target::Dm { index },
                name,
                subtitle: None,
                icon: if dm.is_group { "icons/lucide-users.svg" } else { "icons/lucide-message-square.svg" },
                type_key: "shortcuts.typeDM",
            });
        }
        items
            .into_iter()
            .filter(|item| {
                query.is_empty()
                    || item.name.to_lowercase().contains(&query)
                    || item.subtitle.as_ref().is_some_and(|s| s.to_lowercase().contains(&query))
            })
            .take(20)
            .collect()
    }

    fn quick_select(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(item) = self.quick_items(cx).into_iter().nth(index) else { return };
        self.quick = None;
        match item.target {
            Target::Server { guild } => {
                // opening a server restores its last visited channel
                self.select_by_user(Some(guild), cx);
            }
            Target::Channel { guild, channel } => {
                let Some(id) = self.data().and_then(|d| d.guilds.get(guild)).map(|g| g.id.clone()) else { return };
                let open_here = self.server.as_ref().is_some_and(|s| s.guild == guild);
                if open_here {
                    self.open_channel_by_user(channel, cx);
                } else {
                    self.nav.pending_guild = Some((id.clone(), channel.clone()));
                    self.select(Some(guild), cx);
                    self.nav.record(Route::Guild(id, Some(channel)));
                }
            }
            Target::Dm { index } => self.open_dm_by_user(index, cx),
        }
        cx.notify();
    }

    pub(crate) fn quick_switcher_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let quick = self.quick.as_ref()?;
        let (input, selected, scroll) = (quick.input.clone(), quick.selected, quick.scroll.clone());
        let tr = crate::i18n::tr;
        let items = self.quick_items(cx);
        let mut list = div().id("quick-switcher-list").max_h(px(self.viewport_h * 0.5)).overflow_y_scroll().track_scroll(&scroll).p(px(8.0));
        if items.is_empty() {
            list = list.child(
                div()
                    .py(px(32.0))
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(Theme::text_muted())
                    .child(tr("shortcuts.quickSwitcherNoResults")),
            );
        }
        for (index, item) in items.iter().enumerate() {
            let active = index == selected;
            list = list.child(
                div()
                    .id(SharedString::from(format!("quick-item-{index}")))
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .when(active, |d| d.bg(Theme::interactive_muted()))
                    .when(!active, |d| d.hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.4))))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(10.0))
                            .bg(alpha(Theme::surface_overlay(), 0.6))
                            .child(icon(item.icon, 16.0, Theme::text_muted())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(item.name.clone())),
                            )
                            .children(item.subtitle.clone().map(|text| {
                                div().truncate().text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(text))
                            })),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(10.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(tr(item.type_key).to_uppercase())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.quick_select(index, cx))),
            );
        }
        let hint = |keys: &'static str, key: &'static str| {
            div().flex().items_center().gap(px(4.0)).child(Kbd::new(keys)).child(tr(key))
        };
        let card = div()
            .w(px(512.0))
            .max_w_full()
            .rounded(px(16.0))
            .bg(Theme::surface_raised())
            .border_1()
            .border_color(alpha(Theme::border_strong(), 0.4))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(Theme::border_subtle())
                    .child(icon("icons/lucide-search.svg", 20.0, Theme::text_muted()))
                    .child(div().flex_1().min_w_0().child(input))
                    .child(Kbd::new("Ctrl+K")),
            )
            .child(list)
            .child(
                div()
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(hint("↑↓", "shortcuts.navigate"))
                    .child(hint("Enter", "shortcuts.select"))
                    .child(hint("Esc", "shortcuts.close")),
            );
        Some(
            gpui::deferred(
                div()
                    .id("quick-switcher-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(alpha(crate::theme::tw::black(), 0.6))
                    .flex()
                    .justify_center()
                    .pt(px(self.viewport_h * 0.15))
                    .px(px(16.0))
                    .font(crate::theme::inter(FontWeight::NORMAL))
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.close_quick_switcher(cx);
                    }))
                    .child(card),
            )
            .with_priority(260)
            .into_any_element(),
        )
    }
}
