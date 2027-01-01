//! Announcement messages and follower destinations. The source guild and channel
//! travel with each request so changing rooms cannot apply an old result.
use crate::app_api::{Channel, Message};
use crate::auth::ToastKind;
use crate::chat::message_policy::{channel_has_permission, message_author_id, SEND_MESSAGES};
use crate::home::{Fetch, HomeView};
use crate::i18n::{format as localized, tr};
use crate::permissions::ADMINISTRATOR;
use crate::theme::{alpha, tw, Theme};
use crate::ui::tooltip::SimpleTooltip;
use crate::ui::{icon, Select};
use gpui::FontWeight;
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) const PUBLISHED: i64 = 1;
pub(super) const COPY: i64 = 2;
pub(super) const SOURCE_DELETED: i64 = 8;
const MANAGE_WEBHOOKS: u64 = 1 << 46;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) source: Option<(String, String)>,
    followers: Option<u64>,
    header_width: f32,
    picker: Option<Picker>,
    publishing: HashSet<String>,
}

#[derive(Default)]
struct Picker {
    focus: Option<gpui::FocusHandle>,
    guild: String,
    channel: String,
    targets: Vec<Channel>,
    loading: bool,
    failed: bool,
    busy: bool,
    request: u64,
}

fn can_publish(message: &Message, user: &str, send: bool, manage: bool) -> bool {
    let own = message.webhook_id.is_none() && !user.is_empty() && message_author_id(message) == user;
    (if own { send } else { manage })
        && message.flags & (PUBLISHED | COPY | SOURCE_DELETED | 64 | 32768) == 0
        && !message.ephemeral
        && message.deleted_at.is_none()
        && message.expires_at.is_none()
        && message.poll.is_none()
        && matches!(
            message.message_type.as_str(),
            "" | "default" | "reply" | "bot" | "webhook"
        )
        && !message.id.is_empty()
        && message.id.bytes().all(|c| c.is_ascii_digit())
}

fn target_allowed(target: &Channel, source: &str, admin: bool) -> bool {
    target.channel_type == "text"
        && target.id != source
        && (admin || channel_has_permission(target.effective_permissions, MANAGE_WEBHOOKS))
}

fn followers_path(guild: &str, channel: &str) -> String {
    format!("/api/v1/channels/{guild}/{channel}/followers")
}

impl HomeView {
    pub(super) fn current_announcement(&self) -> Option<(String, String)> {
        let channel = self
            .active_guild_channel()
            .filter(|c| c.channel_type == "announcement")?;
        let (guild, id) = self.open_scope()?;
        (id == channel.id).then_some((guild?, id))
    }

    pub(super) fn announcement_footer(&self, m: &Message, cx: &Context<Self>) -> Option<AnyElement> {
        let (guild, channel) = self.current_announcement()?;
        if channel != m.channel_id || (!m.guild_id.is_empty() && guild != m.guild_id) {
            return None;
        }
        if m.flags & PUBLISHED != 0 {
            return Some(
                div()
                    .flex()
                    .gap(px(5.))
                    .items_center()
                    .mt(px(4.))
                    .text_color(Theme::text_muted())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_size(px(11.))
                    .child(icon("icons/solar-check-circle-bold-duotone.svg", 14., tw::green_400()))
                    .child(tr("announcement.published"))
                    .into_any_element(),
            );
        }
        let user = self.me_id()?;
        if !can_publish(
            m,
            &user,
            self.message_channel_permission(SEND_MESSAGES),
            self.can_manage_messages(),
        ) {
            return None;
        }
        let id = m.id.clone();
        let busy = self.announcements.publishing.contains(&id);
        Some(
            div()
                .flex()
                .mt(px(6.))
                .child(
                    div()
                        .id(SharedString::from(format!("publish-{id}")))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(alpha(tw::orange_500(), 0.25))
                        .bg(alpha(tw::orange_500(), 0.1))
                        .px(px(10.))
                        .py(px(4.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(tw::orange_500())
                        .child(icon("icons/solar-share-bold-duotone.svg", 14., tw::orange_500()))
                        .child(tr(if busy {
                            "announcement.publishing"
                        } else {
                            "announcement.publish"
                        }))
                        .when(busy, |d| d.opacity(0.6))
                        .when(!busy, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(alpha(tw::orange_500(), 0.2)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.publish_announcement(&guild, &channel, &id, cx);
                                }))
                        }),
                )
                .into_any_element(),
        )
    }

    fn publish_announcement(&mut self, guild: &str, channel: &str, id: &str, cx: &mut Context<Self>) {
        let source = (guild.to_owned(), channel.to_owned());
        if self.current_announcement().as_ref() != Some(&source) {
            return;
        }
        let Some(Fetch::Ready(rows)) = self.server.as_ref().map(|s| &s.messages) else {
            return;
        };
        let Some(message) = rows.iter().find(|m| m.id == id && m.channel_id == channel) else {
            return;
        };
        if !can_publish(
            message,
            &self.me_id().unwrap_or_default(),
            self.message_channel_permission(SEND_MESSAGES),
            self.can_manage_messages(),
        ) || !self.announcements.publishing.insert(id.to_owned())
        {
            return;
        }
        let path = format!("/api/v1/guilds/{guild}/channels/{channel}/messages/{id}/publish");
        let id = id.to_owned();
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Value>(Method::POST, &path, None),
            move |this, result, cx| {
                this.announcements.publishing.remove(&id);
                if this.current_announcement().as_ref() != Some(&source) {
                    return;
                }
                match result {
                    Ok(response) => {
                        if let Some(Fetch::Ready(rows)) = this.server.as_mut().map(|s| &mut s.messages) {
                            if let Some(m) = rows.edit().iter_mut().find(|m| m.id == id) {
                                m.flags |= PUBLISHED;
                            }
                        }
                        let count = crate::wire::uint(&response["followers"]).unwrap_or_default();
                        this.toast(
                            ToastKind::Success,
                            &localized("announcement.publishedTo", &[("count", &count.to_string())]),
                            "",
                            cx,
                        );
                    }
                    Err(_) => this.toast(ToastKind::Error, tr("announcement.publishFailed"), "", cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    fn refresh_followers(&mut self, source: (String, String), cx: &mut Context<Self>) {
        let path = followers_path(&source.0, &source.1);
        self.run_in_background(
            move |api| api.silent_json::<Value>(Method::GET, &path, None),
            move |this, result, cx| {
                if this.announcements.source.as_ref() != Some(&source) {
                    return;
                }
                if let Ok(response) = result {
                    this.announcements.followers = crate::wire::uint(&response["count"]);
                    cx.notify();
                }
            },
            cx,
        );
    }

    fn choose_follow_guild(&mut self, target: String, cx: &mut Context<Self>) {
        let Some(source) = self.current_announcement() else {
            return;
        };
        if !self.resolved_guild_access(&target).has(MANAGE_WEBHOOKS) {
            return;
        }
        let request = self.guild_access_sync.instance();
        let Some(p) = self.announcements.picker.as_mut().filter(|p| !p.busy) else {
            return;
        };
        *p = Picker {
            focus: p.focus.take(),
            guild: target.clone(),
            loading: true,
            request,
            ..Default::default()
        };
        cx.notify();
        let guild = target.clone();
        self.run_in_background(
            move |api| api.list_channels(&guild),
            move |this, result, cx| {
                if this.current_announcement().as_ref() != Some(&source) {
                    return;
                }
                let admin = this.resolved_guild_access(&target).has(ADMINISTRATOR);
                let Some(p) = this.announcements.picker.as_mut().filter(|p| p.request == request) else {
                    return;
                };
                p.loading = false;
                match result {
                    Ok(groups) => {
                        p.targets = groups
                            .into_iter()
                            .flat_map(|g| g.channels)
                            .filter(|c| target_allowed(c, &source.1, admin))
                            .collect()
                    }
                    Err(_) => p.failed = true,
                }
                cx.notify();
            },
            cx,
        );
    }

    fn follow_announcement(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.current_announcement() else {
            return;
        };
        if self.announcements.source.as_ref() != Some(&source) {
            return;
        }
        let Some(p) = self.announcements.picker.as_ref() else {
            return;
        };
        let access = self.resolved_guild_access(&p.guild);
        if p.busy
            || !access.has(MANAGE_WEBHOOKS)
            || !p
                .targets
                .iter()
                .any(|t| t.id == p.channel && target_allowed(t, &source.1, access.has(ADMINISTRATOR)))
        {
            return;
        }
        let body = json!({"guild_id":p.guild,"channel_id":p.channel});
        let request = p.request;
        let path = followers_path(&source.0, &source.1);
        if let Some(p) = &mut self.announcements.picker {
            p.busy = true;
        }
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Value>(Method::POST, &path, Some(&body)),
            move |this, result, cx| {
                if this.announcements.source.as_ref() != Some(&source) {
                    return;
                }
                let Some(p) = this.announcements.picker.as_mut().filter(|p| p.request == request) else {
                    return;
                };
                p.busy = false;
                if result.is_ok() {
                    this.announcements.picker = None;
                    this.toast(ToastKind::Success, tr("announcement.followed"), "", cx);
                    this.refresh_followers(source, cx);
                } else {
                    this.toast(ToastKind::Error, tr("announcement.followFailed"), "", cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn sync_announcement(&mut self, cx: &mut Context<Self>) {
        let source = self.current_announcement();
        if self.announcements.source != source {
            self.announcements.picker = None;
            self.announcements.followers = None;
            self.announcements.source = source.clone();
            if let Some(pair) = source {
                self.refresh_followers(pair, cx);
            }
        }
    }

    pub(super) fn announcement_follow(&self, welcome: bool, cx: &Context<Self>) -> Option<AnyElement> {
        let source = self.current_announcement()?;
        let count = self.announcements.followers;
        let wide = self.announcements.header_width >= 512.;
        let mut hint = vec![tr("announcement.barText").to_owned()];
        if let Some(n) = count {
            hint.push(localized("announcement.followerCount", &[("count", &n.to_string())]));
        }
        let opacity = if welcome { 0.2 } else { 0.1 };
        let button = div()
            .debug_selector(move || {
                if welcome {
                    "announcement-welcome-follow".into()
                } else {
                    "announcement-follow".into()
                }
            })
            .id(if welcome {
                "announcement-welcome-follow"
            } else {
                "announcement-follow"
            })
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .h(px(if welcome { 36. } else { 32. }))
            .px(px(if welcome { 14. } else { 10. }))
            .cursor_pointer()
            .bg(alpha(tw::orange_500(), opacity))
            .hover(move |s| s.bg(alpha(tw::orange_500(), opacity + 0.1)))
            .text_size(px(14.))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_primary())
            .child(icon("icons/lucide-plus.svg", 16., tw::orange_500()))
            .child(tr("announcement.follow"))
            .children(count.filter(|n| *n > 0 && (welcome || wide)).map(|n| {
                div()
                    .debug_selector(move || {
                        if welcome {
                            "welcome-follow-count".into()
                        } else {
                            "header-follow-count".into()
                        }
                    })
                    .ml(px(4.))
                    .pl(px(10.))
                    .border_l_1()
                    .border_color(alpha(tw::orange_500(), 0.25))
                    .text_color(Theme::text_tertiary())
                    .child(compact_count(n, crate::i18n::language()))
            }))
            .when(!welcome, |d| {
                d.simple_tooltip_at("announcement-follow-tip", hint, crate::ui::tooltip::Side::Bottom)
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.current_announcement().as_ref() == Some(&source) {
                    // Move focus immediately so Escape cannot reach the chat before the dialog's first frame.
                    let focus = cx.focus_handle();
                    window.focus(&focus);
                    this.announcements.picker = Some(Picker {
                        focus: Some(focus),
                        ..Default::default()
                    });
                    cx.notify();
                }
            }));
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .when(welcome, |d| d.mt(px(8.)))
                .child(button)
                .when(!welcome && wide, |d| {
                    d.child(div().w(px(1.)).h(px(20.)).bg(Theme::border_subtle()))
                })
                .into_any_element(),
        )
    }

    pub(super) fn announcement_width(&self, cx: &Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        gpui::canvas(
            move |bounds, _, cx| {
                let width = f32::from(bounds.size.width);
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| {
                        let prev = std::mem::replace(&mut this.announcements.header_width, width);
                        if (prev >= 512.) != (width >= 512.) {
                            cx.notify();
                        }
                    });
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    pub(crate) fn announcement_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.announcements.picker.is_none() {
            return None;
        }
        if self.current_announcement() != self.announcements.source || self.announcements.source.is_none() {
            self.announcements.picker = None;
            return None;
        }
        let name = self.active_guild_channel()?.name.clone();
        let guilds: Vec<_> = self
            .data()?
            .guilds
            .iter()
            .filter(|g| self.resolved_guild_access(&g.id).has(MANAGE_WEBHOOKS))
            .map(|g| (g.id.clone(), g.name.clone(), g.avatar_url.clone()))
            .collect();
        let selected = guilds
            .iter()
            .find(|(id, _, _)| self.announcements.picker.as_ref().is_some_and(|p| &p.guild == id));
        let avatar = selected.map(|(_, name, url)| self.avatar_shaped(url.as_deref(), name, 36., 14., Some(8.), cx));
        let p = self.announcements.picker.as_ref()?;
        let title = localized("announcement.followTitle", &[("channel", &name)]);
        let label = |key| {
            div()
                .text_size(px(12.))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_muted())
                .child(tr(key).to_uppercase())
        };
        let hint = |key| {
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(Theme::text_muted())
                .child(tr(key))
        };
        let mut content = div()
            .debug_selector(|| "announcement-follow-content".into())
            .id("announcement-follow-content")
            .when_some(p.focus.as_ref(), |d, focus| d.track_focus(focus))
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .size(px(44.))
                            .rounded(px(12.))
                            .mb(px(8.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(alpha(tw::orange_500(), 0.15))
                            .child(icon(
                                crate::server::channel_type_icon("announcement"),
                                24.,
                                tw::orange_500(),
                            )),
                    )
                    .child(crate::ui::dialog::dialog_title(title, 18.))
                    .child(crate::ui::dialog::dialog_description(
                        tr("announcement.followDescription"),
                        14.,
                    )),
            );
        if guilds.is_empty() {
            content = content.child(hint("announcement.noEligibleServer"));
        } else {
            let mut servers = Select::new("follow-guild", selected.map(|g| SharedString::from(g.0.clone())))
                .placeholder(tr("announcement.selectServer"))
                .disabled(p.busy)
                .height(40.)
                .full_width();
            for (id, name, _) in &guilds {
                servers = servers.option(id.clone(), name.clone());
            }
            let mut channels = Select::new(
                "follow-target",
                (!p.channel.is_empty()).then(|| SharedString::from(p.channel.clone())),
            )
            .placeholder(tr(if p.loading {
                "common.loading"
            } else {
                "announcement.selectChannel"
            }))
            .disabled(p.busy || selected.is_none() || p.targets.is_empty())
            .height(40.)
            .full_width();
            for c in &p.targets {
                channels = channels.option(c.id.clone(), format!("# {}", c.name));
            }
            let mut form = div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(label("announcement.server"))
                        .child(div().flex().items_center().gap(px(8.)).children(avatar).child(
                            div().flex_1().min_w_0().child(servers.on_change(cx.listener(
                                |this, id: &SharedString, _, cx| this.choose_follow_guild(id.to_string(), cx),
                            ))),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(label("announcement.channel"))
                        .child(channels.on_change(cx.listener(|this, id: &SharedString, _, cx| {
                            if let Some(p) = this.announcements.picker.as_mut().filter(|p| !p.busy) {
                                p.channel = id.to_string();
                                cx.notify();
                            }
                        }))),
                );
            if p.failed {
                let guild = p.guild.clone();
                form = form.child(
                    crate::ui::Button::new("follow-retry", tr("common.retry"))
                        .variant(crate::ui::ButtonVariant::Outline)
                        .on_click(cx.listener(move |this, _, _, cx| this.choose_follow_guild(guild.clone(), cx))),
                );
            } else if !p.loading && selected.is_some() && p.targets.is_empty() {
                form = form.child(hint("announcement.noTarget"));
            }
            let ready = selected.is_some() && p.targets.iter().any(|t| t.id == p.channel);
            content = content.child(
                form.child(
                    crate::ui::Button::new("follow-confirm", tr("announcement.follow"))
                        .full_width()
                        .disabled(p.busy || !ready)
                        .on_click(cx.listener(|this, _, _, cx| this.follow_announcement(cx))),
                ),
            );
        }
        let view = cx.entity();
        Some(
            crate::ui::Dialog::new("announcement-dialog")
                .plain()
                .max_width(448.)
                .show_close(!p.busy)
                .on_dismiss(move |window, cx| {
                    view.update(cx, |this, cx| {
                        if this.announcements.picker.as_ref().is_some_and(|p| !p.busy) {
                            this.announcements.picker = None;
                            window.focus(&this.focus_handle);
                            cx.notify();
                        }
                    })
                })
                .child(content)
                .into_any_element(),
        )
    }
}

// Match the short forms used by Intl.NumberFormat for the supported languages.
pub(crate) fn compact_count(count: u64, lang: &str) -> String {
    let units = match lang {
        "tr" => [" B", " Mn", " Mr"],
        "ar" => [" ألف", " مليون", " مليار"],
        "az" => ["K", " mln", " mlrd"],
        "uz" => [" ming", " mln", " mlrd"],
        "ru" => [" тыс.", " млн", " млрд"],
        "uk" => [" тис.", " млн", " млрд"],
        "es" => [" mil", " M", " M"],
        "nl" => ["K", " mln.", " mld."],
        "fr" => [" k", " M", " Md"],
        "de" => ["", " Mio.", " Mrd."],
        "pt" => [" mil", " mi", " bi"],
        "pl" => [" tys.", " mln", " mld"],
        "el" => [" χιλ.", " εκ.", " δισ."],
        _ => ["K", "M", "B"],
    };
    if lang == "de" && (10_000..1_000_000).contains(&count) {
        return format!("{}.{:03}", count / 1000, count % 1000);
    }
    if count < 1000 || (lang == "de" && count < 1_000_000) {
        return count.to_string();
    }
    let (index, scale) = if count >= 999_500_000 && lang != "es" {
        (2, 1e9)
    } else if count >= 999_500 {
        (1, 1e6)
    } else {
        (0, 1e3)
    };
    let n = count as f64 / scale;
    let mut number = if n < 10. {
        ((n * 10.).round() / 10.).to_string()
    } else {
        n.round().to_string()
    };
    if !matches!(lang, "en" | "ar") {
        number = number.replace('.', ",");
    }
    format!("{number}{}", units[index])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn announcement_count_matches_compact_badge() {
        assert_eq!(compact_count(0, "tr"), "0");
        assert_eq!(compact_count(2100, "tr"), "2,1 B");
        assert_eq!(compact_count(1_000_000, "en"), "1M");
        assert_eq!(compact_count(1000, "de"), "1000");
        assert_eq!(compact_count(12_345, "de"), "12.345");
        assert_eq!(compact_count(999_500, "de"), "999.500");
        assert_eq!(compact_count(1234, "ar"), "1.2 ألف");
        assert_eq!(compact_count(1_234_567, "ar"), "1.2 مليون");
        assert_eq!(compact_count(1_200_000_000, "ar"), "1.2 مليار");
    }

    #[gpui::test]
    fn announcement_layout_opens_follow_modal_from_both_buttons(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (home, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.bench = None;
            home.message_search.search_open = false;
            let state = home.server.as_mut().unwrap();
            state.set_channels(Fetch::Ready(vec![crate::app_api::ChannelCategory {
                channels: vec![Channel {
                    id: "12".into(),
                    name: "Updates".into(),
                    channel_type: "announcement".into(),
                    effective_permissions: Some(u64::MAX),
                    ..Default::default()
                }],
                ..Default::default()
            }]));
            state.channel = Some("12".into());
            state.messages = Fetch::Ready(Vec::<Message>::new().into());
            home.announcements.source = home.current_announcement();
            home.announcements.followers = Some(2100);
            home
        });
        cx.simulate_resize(gpui::size(px(1280.), px(800.)));
        for (key, height) in [("announcement-follow", 32.), ("announcement-welcome-follow", 36.)] {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear()
            });
            assert!(cx.debug_bounds("header-follow-count").is_some());
            let bounds = cx.debug_bounds(key).expect(key);
            assert_eq!(bounds.size.height, px(height));
            cx.simulate_click(bounds.center(), gpui::Modifiers::none());
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear()
            });
            let modal = cx.debug_bounds("announcement-follow-content").expect("follow modal");
            assert!((f32::from(modal.size.width) - 448.).abs() <= 2.);
            assert!((f32::from(modal.center().x) - 640.).abs() < 3.);
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            home.update(cx, |home, _| assert!(home.announcements.picker.is_none()));
        }
        cx.simulate_resize(gpui::size(px(740.), px(800.)));
        for _ in 0..2 {
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear()
            });
        }
        assert!(cx.debug_bounds("announcement-follow").is_some());
        assert!(cx.debug_bounds("header-follow-count").is_none());
        assert!(cx.debug_bounds("welcome-follow-count").is_some());
    }

    #[gpui::test]
    fn announcement_publish_and_follow_use_the_open_channel(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        cx.update(jubbio_ui::init);
        let (session, requests) = crate::app_api::fixture_session(vec![
            json!({"followers":2}),
            json!([{"category_id":"0","channels":[{"id":"15","type":"text","name":"News"},{"id":"16","type":"stage"}]}]),
            json!({"id":"99"}),
            json!({"count":3}),
        ]);
        let home = cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.data_mut().unwrap().session = session;
            let me = home.me_id().unwrap();
            let state = home.server.as_mut().unwrap();
            state.set_channels(Fetch::Ready(vec![crate::app_api::ChannelCategory {
                channels: vec![Channel {
                    id: "12".into(),
                    channel_type: "announcement".into(),
                    effective_permissions: Some(u64::MAX),
                    ..Default::default()
                }],
                ..Default::default()
            }]));
            state.channel = Some("12".into());
            state.messages = Fetch::Ready(
                vec![Message {
                    id: "22".into(),
                    channel_id: "12".into(),
                    author_id: me,
                    ..Default::default()
                }]
                .into(),
            );
            home.announcements.source = home.current_announcement();
            home
        });
        home.update(cx, |home, cx| {
            home.publish_announcement("qa-guild", "12", "22", cx);
            home.publish_announcement("qa-guild", "12", "22", cx);
        });
        cx.run_until_parked();
        home.update(cx, |home, cx| {
            let Fetch::Ready(rows) = &home.server.as_ref().unwrap().messages else {
                panic!()
            };
            assert_eq!(rows[0].flags & PUBLISHED, PUBLISHED);
            home.announcements.picker = Some(Picker::default());
            home.choose_follow_guild("qa-guild".into(), cx);
        });
        cx.run_until_parked();
        home.update(cx, |home, cx| {
            let p = home.announcements.picker.as_mut().unwrap();
            assert_eq!(p.targets.len(), 1);
            p.channel = p.targets[0].id.clone();
            home.follow_announcement(cx);
        });
        cx.run_until_parked();
        home.update(cx, |home, _| {
            assert!(home.announcements.picker.is_none());
            assert_eq!(home.announcements.followers, Some(3));
        });
        let calls = requests();
        assert_eq!(
            calls.iter().map(|s| s.trim_end()).collect::<Vec<_>>(),
            [
                "POST /api/v1/guilds/qa-guild/channels/12/messages/22/publish HTTP/1.1",
                "GET /api/v1/guilds/qa-guild/channels HTTP/1.1",
                "POST /api/v1/channels/qa-guild/12/followers HTTP/1.1",
                "GET /api/v1/channels/qa-guild/12/followers HTTP/1.1",
            ]
        );
    }

    #[test]
    fn announcement_publishing_respects_message_and_permissions() {
        let mut m = Message {
            id: "12".into(),
            author_id: "9".into(),
            ..Default::default()
        };
        assert!(can_publish(&m, "9", true, false));
        assert!(!can_publish(&m, "9", false, true));
        assert!(!can_publish(&m, "10", true, false));
        assert!(can_publish(&m, "10", false, true));
        m.webhook_id = Some("123".into());
        assert!(!can_publish(&m, "9", true, false));
        assert!(can_publish(&m, "9", false, true));
        for flags in [COPY, PUBLISHED, SOURCE_DELETED, 64, 32768] {
            m.flags = flags;
            assert!(!can_publish(&m, "9", true, true));
        }
        m.flags = 0;
        m.poll = Some(json!({}));
        assert!(!can_publish(&m, "9", true, true));
        m.poll = None;
        m.id = "temp-1".into();
        assert!(!can_publish(&m, "9", true, true));
    }

    #[test]
    fn announcement_only_follows_visible_text_channels() {
        let mut c = Channel {
            id: "12".into(),
            channel_type: "text".into(),
            effective_permissions: Some(MANAGE_WEBHOOKS),
            ..Default::default()
        };
        assert!(!target_allowed(&c, "11", false));
        c.effective_permissions = Some(MANAGE_WEBHOOKS | crate::permissions::VIEW_CHANNEL);
        assert!(target_allowed(&c, "11", false));
        assert!(!target_allowed(&c, "12", true));
        c.channel_type = "announcement".into();
        assert!(!target_allowed(&c, "11", true));
        c.channel_type = "stage".into();
        assert!(!target_allowed(&c, "11", true));
    }
}
