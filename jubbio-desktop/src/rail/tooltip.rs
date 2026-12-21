//! ServerButton.tsx tooltip: identity, moderation timeout, voice avatars and both media badges.
use super::*;
use crate::{
    theme::tw,
    ui::{
        icon,
        tooltip::{text_width, RichLabel},
    },
};
use gpui::SharedString;
use std::{rc::Rc, sync::Arc};

#[derive(Clone)]
struct Person {
    id: String,
    name: String,
    image: Option<Arc<gpui::RenderImage>>,
}
struct Label {
    guild_id: String,
    name: String,
    verified: bool,
    creator: bool,
    live: bool,
    members: Option<String>,
    people: Vec<Person>,
    total: usize,
    stream: bool,
    video: bool,
    timeout: Option<(u64, String)>,
}

#[derive(Default)]
struct TimeoutTick {
    pending: bool,
}
impl gpui::Global for TimeoutTick {}
fn timeout_tick() -> impl gpui::IntoElement {
    gpui::canvas(
        |_, _, _| (),
        |_, _, _, cx| {
            if cx.default_global::<TimeoutTick>().pending {
                return;
            }
            cx.default_global::<TimeoutTick>().pending = true;
            cx.spawn(async move |cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                let _ = cx.update(|cx| {
                    cx.default_global::<TimeoutTick>().pending = false;
                    cx.refresh_windows();
                });
            })
            .detach();
        },
    )
    .absolute()
    .size(px(0.0))
}
fn count_label(count: i64) -> String {
    let short = if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1000 {
        format!("{:.1}K", count as f64 / 1000.0)
    } else {
        count.to_string()
    };
    format!("{short} {}", crate::i18n::tr("discover.members"))
}
impl HomeView {
    pub(super) fn visible_voice_users(&self, guild: &str) -> Vec<&Value> {
        let Some(rows) = self.stores.voice_states.get(guild).filter(|rows| !rows.is_empty()) else {
            return Vec::new();
        };
        let access = self.resolved_guild_access(guild);
        let channels = if access.has(crate::permissions::ADMINISTRATOR) {
            None
        } else {
            self.known_channels(guild)
        };
        let mut users: Vec<_> = rows
            .values()
            .filter(|user| {
                channels.as_ref().is_none_or(|groups| {
                    let channel = crate::wire::id(&user["channel_id"]);
                    groups
                        .iter()
                        .flat_map(|group| &group.channels)
                        .find(|row| Some(&row.id) == channel.as_ref())
                        .is_some_and(|row| {
                            row.effective_permissions.map_or(!row.is_private, |mask| {
                                crate::permissions::has(mask, crate::permissions::VIEW_CHANNEL)
                            })
                        })
                })
            })
            .collect();
        let order = self.stores.voice_order.get(guild);
        users.sort_by_key(|row| {
            order
                .and_then(|ids| {
                    ids.iter()
                        .position(|id| Some(id) == crate::wire::id(&row["user_id"]).as_ref())
                })
                .unwrap_or(usize::MAX)
        });
        users
    }
    pub(crate) fn server_tooltip(
        &mut self,
        index: usize,
        slot: usize,
        cx: &mut Context<Self>,
    ) -> Option<(String, RichLabel)> {
        let guild = self.data()?.guilds.get(index)?.clone();
        let users: Vec<_> = self.visible_voice_users(&guild.id).into_iter().cloned().collect();
        let timeout = self
            .stores
            .member_timeouts
            .get(&guild.id)
            .filter(|t| t.until > chrono::Utc::now().timestamp().max(0) as u64)
            .map(|t| (t.until, t.reason.clone().unwrap_or_default()));
        let mut people = Vec::new();
        for user in users.iter().take(4) {
            let id = crate::wire::id(&user["user_id"]).unwrap_or_default();
            let participant = id.parse::<i64>().ok().and_then(|id| self.participant_from_any(id));
            let stored = self.stores.users.get(&id);
            let name = user["display_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| user["username"].as_str().filter(|s| !s.is_empty()))
                .or_else(|| stored?.get("display_name")?.as_str().filter(|s| !s.is_empty()))
                .or_else(|| {
                    participant
                        .as_ref()
                        .map(|p| p.display_name.as_str())
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| stored?.get("username")?.as_str())
                .unwrap_or("")
                .to_owned();
            let avatar = user["avatar_url"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| stored?.get("avatar_url")?.as_str().filter(|s| !s.is_empty()))
                .or_else(|| participant.as_ref()?.avatar_url.as_deref());
            let image = avatar.and_then(|url| {
                self.images
                    .get_playing(url, 24, crate::ui::gif::hovered(&format!("rail-tile-{slot}")), cx)
            });
            people.push(Person { id, name, image });
        }
        let label = Label {
            guild_id: guild.id.clone(),
            name: guild.name.clone(),
            verified: guild.is_verified == Some(true),
            creator: guild.is_creator == Some(true),
            live: guild.is_live == Some(true),
            members: guild.member_count.filter(|n| *n > 0).map(count_label),
            people,
            total: users.len(),
            stream: users.iter().any(|u| u["is_streaming"] == true),
            video: users.iter().any(|u| u["is_video_enabled"] == true),
            timeout,
        };
        Some((guild.name, Rc::new(move |window| label.render(window))))
    }
}
impl Label {
    fn render(&self, window: &Window) -> (AnyElement, f32, f32) {
        let voiced = self.total > 0;
        let glyph = if voiced { 14.0 } else { 16.0 };
        let extra = (self.verified as u8 + self.creator as u8) as f32 * (glyph + 6.0)
            + if self.live { 43.0 } else { 0.0 }
            + if self.stream { 43.0 } else { 0.0 };
        // The hover callback can outlive the rail tile. Read the latest design on
        // each draw so an open tooltip updates without another mouse movement.
        let tag = crate::server_tag::guild_style(&self.guild_id);
        let tag_width = tag.as_ref().map_or(0.0, |style| {
            // Two 5px insets, a 13px glyph, 3px inside and 6px before the pill.
            32.0 + text_width(window, &style.tag, 11.0, FontWeight::BOLD).ceil()
        });
        let title_width = text_width(window, &self.name, 13.0, FontWeight::MEDIUM) + extra + tag_width;
        let avatars_width = self.people.len() as f32 * 18.0
            + 6.0
            + if self.total > 4 { 42.0 } else { 0.0 }
            + if self.stream { 30.0 } else { 0.0 }
            + if self.video { 24.0 } else { 0.0 };
        let width = (title_width
            .max(
                self.members
                    .as_deref()
                    .map_or(0.0, |m| text_width(window, m, 11.0, FontWeight::NORMAL)),
            )
            .max(if voiced { avatars_width } else { 0.0 })
            .max(if self.timeout.is_some() { 192.0 } else { 0.0 })
            + 24.0)
            .min((f32::from(window.viewport_size().width) - 16.0).max(1.0));
        let height = 12.0
            + 20.0
            + if self.members.is_some() {
                if voiced {
                    20.0
                } else {
                    18.0
                }
            } else {
                0.0
            }
            + if voiced { 32.0 } else { 0.0 }
            + if self.timeout.is_some() {
                if voiced {
                    50.0
                } else {
                    48.0
                }
            } else {
                0.0
            };
        let mut title = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .min_w_0()
            .child(div().min_w_0().truncate().child(SharedString::from(self.name.clone())));
        if let Some(style) = tag {
            title = title.child(crate::server_tag::badge(&style)
                .debug_selector(|| format!("rail-server-tag-{}", style.tag)));
        }
        if self.verified {
            title = title.child(icon(
                "icons/solar-verified-check-bold.svg",
                glyph,
                Theme::accent_primary_text(),
            ));
        }
        if self.creator {
            title = title.child(icon(
                "icons/solar-clapperboard-play-bold-duotone.svg",
                glyph,
                tw::red_400(),
            ));
        }
        if self.live {
            title = title.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(gpui::rgb(0xdc2626))
                    .child(div().size(px(4.0)).rounded_full().bg(tw::white()))
                    .child(
                        div()
                            .text_size(px(if voiced { 8.0 } else { 9.0 }))
                            .line_height(px(12.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .child(crate::i18n::tr("creatorPanel.liveBadge")),
                    ),
            );
        }
        if self.stream {
            title = title.child(
                div()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(tw::red_500())
                    .text_size(px(9.0))
                    .line_height(px(12.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .child(crate::i18n::tr("server.live")),
            );
        }
        let mut bubble = div()
            .w(px(width))
            .h(px(height))
            .px(px(12.0))
            .py(px(if voiced { 8.0 } else { 6.0 }))
            .rounded(px(6.0))
            .bg(crate::theme::popup_surface())
            .shadow_lg()
            .text_size(px(13.0))
            .line_height(px(20.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_primary())
            .flex()
            .flex_col()
            .gap(px(if voiced { 4.0 } else { 2.0 }))
            .child(title);
        if let Some(members) = &self.members {
            bubble = bubble.child(
                div()
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::NORMAL))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(members.clone())),
            );
        }
        if let Some((until, reason)) = &self.timeout {
            bubble = bubble.child(timeout_tick());
            let seconds = until.saturating_sub(chrono::Utc::now().timestamp().max(0) as u64);
            let time = if seconds >= 86400 {
                format!(
                    "{}{} {}{}",
                    seconds / 86400,
                    crate::i18n::tr("time.daysShort"),
                    seconds % 86400 / 3600,
                    crate::i18n::tr("time.hoursShort")
                )
            } else if seconds >= 3600 {
                format!(
                    "{}{} {}{}",
                    seconds / 3600,
                    crate::i18n::tr("time.hoursShort"),
                    seconds % 3600 / 60,
                    crate::i18n::tr("time.minutesShort")
                )
            } else if seconds >= 60 {
                format!(
                    "{}{} {}{}",
                    seconds / 60,
                    crate::i18n::tr("time.minutesShort"),
                    seconds % 60,
                    crate::i18n::tr("time.secondsShort")
                )
            } else {
                format!("{seconds}{}", crate::i18n::tr("time.secondsShort"))
            };
            let detail = format!(
                "{time} {}{}",
                crate::i18n::tr("server.remaining"),
                if reason.is_empty() {
                    String::new()
                } else {
                    format!(" · {reason}")
                }
            );
            bubble = bubble.child(
                div()
                    .h(px(46.0))
                    .flex_none()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(crate::theme::alpha(
                        if voiced {
                            Theme::surface_overlay()
                        } else {
                            tw::red_500()
                        },
                        if voiced { 0.5 } else { 0.1 },
                    ))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(30.0))
                            .flex_none()
                            .rounded(px(8.0))
                            .bg(crate::theme::alpha(tw::red_500(), 0.2))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("icons/lucide-clock-tooltip.svg", 16.0, tw::red_400())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .child(crate::i18n::tr("server.timedOut")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .truncate()
                                    .child(detail),
                            ),
                    ),
            );
        }
        if voiced {
            let mut row = div().h(px(24.0)).flex_none().flex().items_center().gap(px(6.0));
            let mut faces = div().flex().items_center();
            for (i, person) in self.people.iter().enumerate() {
                faces = faces.child(
                    div()
                        .size(px(24.0))
                        .flex_none()
                        .when(i > 0, |face| face.ml(px(-6.0)))
                        .rounded_full()
                        .shadow(vec![gpui::BoxShadow {
                            color: Theme::border_default().into(),
                            offset: gpui::point(px(0.0), px(0.0)),
                            blur_radius: px(0.0),
                            spread_radius: px(2.0),
                        }])
                        .overflow_hidden()
                        .bg(Theme::surface_inset())
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(person.image.clone().map(|image| {
                            crate::media::picture(image, format!("voice-tip-avatar-{}", person.id))
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .rounded_full()
                        }))
                        .when(person.image.is_none(), |face| {
                            face.child(
                                div()
                                    .text_size(px(9.0))
                                    .line_height(px(12.0))
                                    .font(crate::theme::inter(FontWeight::BOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(crate::home::initial(&person.name)),
                            )
                        }),
                );
            }
            row = row.child(faces);
            if self.total > 4 {
                row = row.child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .child(format!("+{}", self.total - 4)),
                );
            }
            let mut badges = div().ml_auto().flex();
            for (show, path, color, ink) in [
                (
                    self.stream,
                    "icons/lucide-monitor-filled.svg",
                    tw::red_500(),
                    Theme::text_primary(),
                ),
                (
                    self.video,
                    "icons/lucide-video-filled.svg",
                    Theme::accent_primary(),
                    Theme::surface_base(),
                ),
            ] {
                if show {
                    badges = badges.child(
                        div()
                            .size(px(24.0))
                            .ml(px(-8.0))
                            .rounded_full()
                            .shadow(vec![gpui::BoxShadow {
                                color: Theme::border_default().into(),
                                offset: gpui::point(px(0.0), px(0.0)),
                                blur_radius: px(0.0),
                                spread_radius: px(2.0),
                            }])
                            .bg(color)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(path, 12.0, ink)),
                    );
                }
            }
            bubble = bubble.child(row.child(badges));
        }
        (bubble.into_any_element(), width, height)
    }
}
