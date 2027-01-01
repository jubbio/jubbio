//! Server identities are keyed by guild ID. Identical lettering is intentional.
mod api;
mod cache;
mod editor;
mod picker;
mod preview;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use api::Style as TagStyle;
pub(crate) use cache::{guild_style, guild_style_or, reset};
pub(crate) use editor::Editor;
pub(crate) use picker::Picker;

#[cfg(test)]
pub(crate) fn seed_test_tag(user: i64) {
    cache::set(user, Some(api::Tag {
        guild_id: "99".into(),
        name: "Studio".into(),
        style: TagStyle { tag: "JUB".into(), badge: "fox".into(), color: "#22d3ee".into() },
    }));
}

use crate::{
    auth::ToastKind,
    guild_preview::{PreviewPhase, TagAccess},
    home::HomeView,
    i18n::tr,
    theme::{alpha, inter, Theme},
    ui::{icon, SimpleTooltip},
};
use gpui::{div, prelude::*, px, rgb, AnyElement, Context, Div, FontWeight, MouseButton};
use serde_json::Value;

pub(crate) fn badge(style: &api::Style) -> Div {
    badge_with_tint(style, rgb(style.tint()))
}

fn badge_with_tint(style: &api::Style, tint: gpui::Rgba) -> Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .debug_selector(|| "server-tag-pill".into())
        .h(px(18.))
        .px(px(5.))
        .gap(px(3.))
        .rounded(px(5.))
        .bg(alpha(Theme::text_primary(), 0.10))
        .text_size(px(11.))
        .font(inter(FontWeight::BOLD))
        .text_color(Theme::text_primary())
        .line_height(px(18.))
        .child(icon(style.icon(), 13., tint))
        .child(
            div()
                .debug_selector(|| "server-tag-caption".into())
                .flex_none()
                .whitespace_nowrap()
                .child(style.tag.clone()),
        )
}

pub(crate) fn with_tag(user: i64, label: AnyElement) -> AnyElement {
    let Some(tag) = cache::lookup(user) else { return label };
    let guild = tag.guild_id;
    let pill = badge(&tag.style)
        .id(("server-tag", user as u64))
        .cursor_pointer()
        .hover(|s| s.bg(alpha(Theme::text_primary(), 0.20)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            if let Some(view) = window.root::<HomeView>().flatten() {
                view.update(cx, |this, cx| this.open_tag_preview(guild.clone(), cx));
            }
        })
        .simple_tooltip(format!("tag-guild-{user}"), tag.name);
    div()
        .flex()
        .items_center()
        .min_w_0()
        .max_w_full()
        .gap(px(6.))
        .child(div().min_w_0().truncate().child(label))
        .child(pill)
        .into_any_element()
}

impl api::Preview {
    fn into_guild(mut self) -> crate::rest::types::discovery::DiscoveryGuild {
        self.guild.member_count = self.member_count.unwrap_or_default();
        self.guild
    }

    fn access(&self) -> TagAccess {
        if self.is_member {
            TagAccess::Member
        } else if self.can_join {
            TagAccess::Join
        } else {
            TagAccess::InviteOnly
        }
    }
}

impl HomeView {
    fn open_tag_preview(&mut self, guild: String, cx: &mut Context<Self>) {
        let token = crate::navigation::next_request_epoch();
        self.tag_preview_request = Some((token, guild.clone()));
        self.run_in_background(
            move |client| api::preview(&client, &guild),
            move |this, result, cx| {
                if !this.tag_preview_request.as_ref().is_some_and(|r| r.0 == token) {
                    return;
                }
                let Some((_, guild)) = this.tag_preview_request.take() else {
                    return;
                };
                match result {
                    Ok(preview) if preview.guild.id == guild => {
                        let access = preview.access();
                        if let Some(state) = this.guild_preview.as_mut().filter(|p| {
                            p.tag_access.is_some() && p.guild.id == guild
                        }) {
                            // A tier refresh must not restart a join or replace an application form.
                            state.guild = preview.into_guild();
                        } else {
                            this.close_user_popover(cx);
                            this.open_guild_preview(preview.into_guild(), cx);
                        }
                        if let Some(state) = this.guild_preview.as_mut() {
                            state.tag_access = Some(access);
                        }
                    }
                    err => {
                        if err.err().is_some_and(|e| e.status == Some(404)) {
                            cache::hide_guild(&guild);
                            if this.guild_preview.as_ref().is_some_and(|p| p.tag_access.is_some() && p.guild.id == guild) {
                                this.close_guild_preview(cx);
                            }
                            this.invalidate_home_panes(cx);
                        }
                        this.toast(ToastKind::Error, tr("serverTag.unavailable"), "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn server_tag_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) -> bool {
        if kind == "server_tag_updated"
            || (kind == "user_updated" && data["changes"].get("server_tag_updated").is_some())
        {
            let Some(user) = crate::wire::id(&data["userId"])
                .or_else(|| crate::wire::id(&data["user_id"]))
                .and_then(|s| s.parse().ok())
            else {
                return false;
            };
            cache::invalidate(user);
            self.invalidate_dm_sidebar(cx);
            if self.data().is_some_and(|d| d.me.id == user) {
                self.refresh_tag_choices(cx);
            }
            return true;
        }
        if matches!(
            kind,
            "guild_create" | "guild_created" | "guild_restored" | "app_resumed"
        ) {
            self.load_guild_tags(true, cx);
            return false;
        }
        if !matches!(
            kind,
            "guild_server_tag_updated" | "guild_deleted" | "guild_fuel_update" | "guild_boost_tier_change"
        ) {
            return false;
        }
        let Some(guild) = crate::wire::id(&data["guild_id"]) else {
            return false;
        };
        if kind == "guild_boost_tier_change"
            && data["new_tier"].as_i64().is_some_and(|n| n >= api::TIER)
        {
            if data["old_tier"].as_i64().is_none_or(|n| n < api::TIER) {
                cache::restore_guild();
                self.invalidate_dm_sidebar(cx);
            }
            // The preview API resolves media against the current tier, even when the tag stays active.
            let preview_id = self.tag_preview_request.as_ref().map(|(_, id)| id).or_else(|| {
                self.guild_preview.as_ref()
                    .filter(|p| p.tag_access.is_some() && !p.loading && matches!(p.phase, PreviewPhase::Preview))
                    .map(|p| &p.guild.id)
            });
            if preview_id == Some(&guild) {
                self.open_tag_preview(guild.clone(), cx);
            }
        }
        let design = (kind == "guild_server_tag_updated")
            .then(|| serde_json::from_value::<api::Style>(data["style"].clone()).ok())
            .flatten()
            .filter(api::Style::valid);
        if let Some(style) = design {
            cache::apply_design(&guild, &style);
            if let Some(picker) = self.settings.as_mut().map(|s| &mut s.tag_picker) {
                picker.update_design(&guild, &style, data["revision"].as_str());
            }
            self.invalidate_home_panes(cx);
        } else if matches!(kind, "guild_server_tag_updated" | "guild_deleted")
            || (kind == "guild_boost_tier_change" && data["new_tier"].as_i64().is_some_and(|n| n < api::TIER))
        {
            cache::hide_guild(&guild);
            if let Some(settings) = self.settings.as_mut() {
                settings.tag_picker.remove_design(&guild);
            }
            self.invalidate_home_panes(cx);
            if self.tag_preview_request.as_ref().is_some_and(|r| r.1 == guild) {
                self.tag_preview_request = None;
            }
            if self
                .guild_preview
                .as_ref()
                .is_some_and(|p| p.tag_access.is_some() && p.guild.id == guild)
            {
                self.close_guild_preview(cx);
            }
        }
        if kind != "guild_fuel_update" {
            self.load_guild_tags(true, cx);
        }
        if kind != "guild_deleted"
            && self
                .server_settings
                .as_ref()
                .is_some_and(|s| s.active == "server-tag" && s.guild_id == guild)
        {
            self.reload_server_tag(cx);
            return true;
        }
        kind != "guild_fuel_update"
    }
}
