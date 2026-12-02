use super::*;
use crate::rest::channels::{self, CategoryReorderPayload, ChannelReorderPayload};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Item {
    Channel(String),
    Category(String),
}

#[derive(Clone)]
struct Drag {
    guild: String,
    item: Item,
    name: String,
}

pub(crate) struct DragLabel(pub(crate) String);

pub(in crate::server) struct VoiceDrag {
    pub guild: String,
    pub source: String,
    pub user: String,
    pub name: String,
}

impl gpui::Render for DragLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .shadow_md()
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .text_sm()
            .text_color(Theme::text_primary())
            .child(self.0.clone())
    }
}

fn accepts(from: &Item, target: &Item) -> bool {
    from != target && !matches!((from, target), (Item::Category(_), Item::Channel(_)))
}

impl HomeView {
    pub(in crate::server) fn move_sidebar_voice_user(
        &mut self,
        drag: &VoiceDrag,
        target: &str,
        cx: &mut Context<Self>,
    ) {
        if target == drag.source
            || self.channel_sidebar_guild().as_deref() != Some(drag.guild.as_str())
            || !self
                .resolved_guild_access(&drag.guild)
                .has(crate::permissions::MOVE_MEMBERS)
        {
            return;
        }
        let (guild, source, user, target) = (
            drag.guild.clone(),
            drag.source.clone(),
            drag.user.clone(),
            target.to_owned(),
        );
        self.run_in_background(
            move |api| crate::rest::voice::move_participant(&api, &guild, &source, &user, &target),
            |_, _, _| {},
            cx,
        );
    }

    pub(super) fn sidebar_sortable(
        &self,
        item: Item,
        name: &str,
        child: impl IntoElement,
        manage: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = match &item {
            Item::Category(id) => format!("sort-category-{id}"),
            Item::Channel(id) => format!("sort-channel-{id}"),
        };
        let wrapper = div().id(SharedString::from(id)).flex_none().child(child);
        let Some(guild) = self.channel_sidebar_guild().filter(|_| manage) else {
            return wrapper;
        };
        let payload = Drag {
            guild: guild.clone(),
            item: item.clone(),
            name: name.to_owned(),
        };
        let target = item.clone();
        wrapper
            .when(!matches!(&item, Item::Category(id) if id == "0"), |el| {
                el.on_drag(payload, |drag, _, _, cx| cx.new(|_| DragLabel(drag.name.clone())))
            })
            .drag_over::<Drag>(move |style, drag, _, _| {
                if guild == drag.guild && accepts(&drag.item, &target) {
                    style.bg(alpha(Theme::accent_primary(), 0.14)).rounded_sm()
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, drag: &Drag, _, cx| {
                this.sidebar_drop(drag, &item, cx);
            }))
    }

    fn sidebar_drop(&mut self, drag: &Drag, target: &Item, cx: &mut Context<Self>) {
        if !accepts(&drag.item, target)
            || self.channel_sidebar_guild().as_deref() != Some(drag.guild.as_str())
            || !self.resolved_guild_access(&drag.guild).has(MANAGE_CHANNELS)
        {
            return;
        }
        let Some(state) = self.server.as_ref() else { return };
        let Fetch::Ready(categories) = &state.channels else {
            return;
        };
        let guild = drag.guild.clone();
        let index = state.guild;
        match &drag.item {
            Item::Category(id) => {
                let Item::Category(over) = target else { return };
                let ids: Vec<_> = categories
                    .iter()
                    .filter(|c| c.category_id != "0")
                    .map(|c| c.category_id.as_str())
                    .collect();
                let Some(old) = ids.iter().position(|item| item == id) else {
                    return;
                };
                let Some(new) = ids.iter().position(|item| item == over) else {
                    return;
                };
                let mut siblings = ids;
                siblings.remove(old);
                let (prev, next) = neighbors(&siblings, new);
                let payload = CategoryReorderPayload {
                    prev_category_id: prev,
                    next_category_id: next,
                };
                let id = id.clone();
                let request_guild = guild.clone();
                self.run_in_background(
                    move |api| channels::reorder_category(&api, &request_guild, &id, &payload),
                    move |this, result, cx| {
                        if result.is_ok() {
                            this.refresh_sidebar_order(index, &guild, cx);
                        }
                    },
                    cx,
                );
            }
            Item::Channel(id) => {
                let Some(source) = categories.iter().find(|c| c.channels.iter().any(|ch| ch.id == *id)) else {
                    return;
                };
                let destination = match target {
                    Item::Channel(over) => categories.iter().find(|c| c.channels.iter().any(|ch| ch.id == *over)),
                    Item::Category(over) => categories.iter().find(|c| c.category_id == *over),
                };
                let target_id = match target {
                    Item::Category(id) => id,
                    Item::Channel(_) => &source.category_id,
                };
                let (siblings, category) = match destination {
                    Some(category) => (&category.channels[..], category.category_id.as_str()),
                    None if target_id == "0" => (&[][..], "0"),
                    None => return,
                };
                let old = siblings.iter().position(|ch| ch.id == *id);
                let new = match target {
                    Item::Channel(over) => {
                        let Some(position) = siblings.iter().position(|ch| ch.id == *over) else {
                            return;
                        };
                        position
                    }
                    Item::Category(_) => siblings.len() - usize::from(old.is_some()),
                };
                if old == Some(new) {
                    return;
                }
                let siblings: Vec<_> = siblings
                    .iter()
                    .filter(|ch| ch.id != *id)
                    .map(|ch| ch.id.as_str())
                    .collect();
                let (prev, next) = neighbors(&siblings, new);
                let payload = ChannelReorderPayload {
                    prev_channel_id: prev,
                    next_channel_id: next,
                    new_category_id: Some(category.to_owned()),
                };
                let id = id.clone();
                let request_guild = guild.clone();
                self.run_in_background(
                    move |api| channels::reorder_channel(&api, &request_guild, &id, &payload),
                    move |this, result, cx| {
                        if result.is_ok() {
                            this.refresh_sidebar_order(index, &guild, cx);
                        }
                    },
                    cx,
                );
            }
        }
    }

    fn refresh_sidebar_order(&mut self, index: usize, guild: &str, cx: &mut Context<Self>) {
        self.channel_sync.mark_stale(guild);
        if self.channel_sidebar_guild().as_deref() == Some(guild) {
            self.show_guild_channels(index, crate::guild_channels::Trigger::Event { revalidate: true }, cx);
        }
    }
}

fn neighbors(siblings: &[&str], insert_at: usize) -> (Option<String>, Option<String>) {
    let before = insert_at.checked_sub(1).and_then(|i| siblings.get(i));
    (
        before.map(|id| (*id).to_owned()),
        siblings.get(insert_at).map(|id| (*id).to_owned()),
    )
}
