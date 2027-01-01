use super::policy::{self, Hit, Page, Results};
use crate::{
    app_api::{DMChannel, DMParticipant},
    home::HomeView,
    i18n::tr,
    theme::{inter, Theme},
    ui::{action_icons, icon, GifHover, SimpleTooltip},
};
use chrono::Datelike;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use std::time::Duration;

// The identity comes from the channel even when the current user sent the hit.
#[derive(Clone, Debug, PartialEq)]
struct Conversation {
    peer_id: Option<i64>,
    title: String,
    photo: Option<String>,
    group: bool,
    effects: bool,
}

fn display_name(person: &DMParticipant) -> &str {
    let display = person.display_name.trim();
    if display.is_empty() {
        person.username.trim()
    } else {
        display
    }
}

fn peer(dm: &DMChannel, me: i64) -> Option<&DMParticipant> {
    dm.participant
        .iter()
        .chain(&dm.participants)
        .find(|p| p.user_id > 0 && p.user_id != me)
}

fn conversation(dm: &DMChannel, me: i64) -> Conversation {
    if dm.is_group {
        let title = dm
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                dm.participants
                    .iter()
                    .filter(|person| person.user_id > 0 && person.user_id != me)
                    .map(display_name)
                    .filter(|name| !name.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            });
        return Conversation {
            title: if title.is_empty() {
                tr("sidebar.group").to_owned()
            } else {
                title
            },
            photo: dm.icon.clone(),
            peer_id: None,
            group: true,
            effects: false,
        };
    }
    let peer = peer(dm, me);
    let title = match peer {
        Some(p) if !display_name(p).is_empty() => display_name(p).to_owned(),
        _ => tr("server.unknownUser").to_owned(),
    };
    Conversation {
        title,
        photo: peer.and_then(|p| p.avatar_url.clone()),
        peer_id: peer.map(|p| p.user_id),
        group: false,
        effects: peer.is_some_and(|p| {
            !crate::chat::conversation_tools::bot(p)
                && ![p.is_blocked, p.is_blocked_by, p.is_blocked_by_me, p.is_blocking_me].contains(&Some(true))
        }),
    }
}

fn sender(dm: &DMChannel, author: i64, me: i64) -> Option<String> {
    if author == me {
        Some(tr("dm.you").to_owned())
    } else if dm.is_group {
        let label = person(dm, author)
            .map(display_name)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| tr("server.unknownUser"));
        Some(label.to_owned())
    } else {
        None
    }
}

struct Preview {
    id: String,
    chat: Conversation,
    sender: Option<String>,
    when: String,
    body: policy::Snippet,
    filename: Option<policy::Snippet>,
}

fn preview_text(snippet: policy::Snippet) -> gpui::StyledText {
    let text = gpui::StyledText::new(snippet.text);
    let Some(matched) = snippet.matched else {
        return text;
    };
    text.with_highlights([(
        matched,
        gpui::HighlightStyle {
            color: Some(Theme::accent_primary_text().into()),
            background_color: Some(crate::theme::alpha(Theme::accent_primary(), 0.25).into()),
            font_weight: Some(FontWeight::MEDIUM),
            ..Default::default()
        },
    )])
}

#[derive(Default)]
pub(crate) struct MessageSearch {
    pub active: bool,
    account: i64,
    scroll: gpui::ScrollHandle,
    results: Results,
    query: String,
    debounce: Option<gpui::Task<()>>,
    expiration: Option<gpui::Task<()>>,
}

impl HomeView {
    #[cfg(test)]
    pub(crate) fn dm_search_test_scroll(&self) -> gpui::ScrollHandle {
        self.start_chat
            .as_ref()
            .expect("active DM search")
            .messages
            .scroll
            .clone()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_dm_hits(&mut self, me: i64, long: bool, scrolled: bool, cx: &mut Context<Self>) {
        let mut dialog = crate::start_chat::StartChatState::new(cx);
        dialog.search.update(cx, |input, cx| {
            input.set_placeholder(tr("dmGlobalSearch.placeholder"), cx);
            input.set_text("plan", cx);
        });
        let mut hits: Vec<Hit> = [
            ("116", "42", me, "Yarınki toplantının planını seninle paylaşıyorum.", ""),
            (
                "114",
                "42",
                9,
                "Plan çok iyi olmuş. Başlangıcı yarım saat erkene çeksek nasıl olur?",
                "",
            ),
            ("113", "43", 8, "Güncel plan ve takvim ekte.", "haftalık-plan.pdf"),
            ("112", "43", me, "", "tasarım-planı.png"),
            ("110", "43", 9, "Sunumdan önce bir prova planlayalım mı?", ""),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (id, channel, author_id, content, filename))| Hit {
            id: id.into(),
            channel_id: channel.into(),
            author_id,
            content: content.into(),
            filename: filename.into(),
            created_at: format!("2026-12-{:02}T09:35:00Z", 26 - i),
            expires_at: None,
        })
        .collect();
        if long {
            for i in 0..14 {
                hits.push(Hit {
                    id: (90-i).to_string(), channel_id:"43".into(), author_id:if i%2==0 {9} else {me},
                    created_at:format!("2026-12-{:02}T11:20:00Z",20-i),
                    content:format!("Etkinlik planı için {}. öneri. Atölyeyi cumartesiye taşıyıp açık hava çekimlerini aynı gün tamamlayabiliriz.",14-i),
                    filename:if i%3==0 {"son-tasarım-planı-ve-etkinlik-takvimi-uzun-dosya-adı.pdf".into()} else {String::new()},
                    expires_at:None,
                });
            }
        }
        dialog.query = "plan".into();
        dialog.messages = MessageSearch {
            active: true,
            account: me,
            query: "plan".into(),
            results: Results {
                request: crate::navigation::next_request_epoch(),
                hits,
                ..Default::default()
            },
            ..Default::default()
        };
        if scrolled {
            dialog.messages.scroll.set_offset(gpui::point(px(0.), px(-350.)));
        }
        self.start_chat = Some(dialog);
    }

    pub(crate) fn restart_dm_search(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.data().map(|d| d.me.id).filter(|id| *id > 0) else {
            return;
        };
        let Some(dialog) = self.start_chat.as_mut().filter(|s| s.messages.active) else {
            return;
        };
        let query = dialog.search.read(cx).text().trim().to_owned();
        if dialog.messages.account == account && dialog.messages.query == query {
            return;
        }
        let request = crate::navigation::next_request_epoch();
        let busy = policy::query_ok(&query);
        dialog.messages = MessageSearch {
            active: true,
            account,
            query,
            results: Results {
                request,
                busy,
                ..Default::default()
            },
            ..Default::default()
        };
        if busy {
            dialog.messages.debounce = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let _ = this.update(cx, |view, cx| view.fetch_dm_search(request, cx));
            }));
        }
        cx.notify();
    }

    fn fetch_dm_search(&mut self, request: u64, cx: &mut Context<Self>) {
        let Some(account) = self.data().map(|d| d.me.id) else {
            return;
        };
        let Some(state) = self.start_chat.as_mut().map(|d| &mut d.messages).filter(|state| {
            state.active
                && state.account == account
                && state.results.request == request
                && policy::query_ok(&state.query)
        }) else {
            return;
        };
        state.results.busy = true;
        state.results.failed = false;
        let mut params = vec![("content", state.query.clone())];
        if !state.results.cursor.is_empty() {
            params.push(("cursor", state.results.cursor.clone()));
        }
        self.run_in_background(
            move |api| api.get::<Page>("/api/v1/dm/search", params),
            move |this, page, cx| {
                if this.data().is_none_or(|d| d.me.id != account) {
                    return;
                }
                let Some(state) = this
                    .start_chat
                    .as_mut()
                    .map(|d| &mut d.messages)
                    .filter(|s| s.active && s.results.request == request)
                else {
                    return;
                };
                state.results.finish(request, page.ok(), policy::now());
                if state.results.hits.iter().any(|h| h.expires_at.is_some()) && state.expiration.is_none() {
                    state.expiration = Some(cx.spawn(async move |this, cx| loop {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        let keep = this
                            .update(cx, |view, cx| {
                                let Some(state) = view
                                    .start_chat
                                    .as_mut()
                                    .map(|d| &mut d.messages)
                                    .filter(|s| s.account == account && s.results.request == request)
                                else {
                                    return false;
                                };
                                let now = policy::now();
                                let n = state.results.hits.len();
                                state
                                    .results
                                    .hits
                                    .retain(|h| policy::live(h.expires_at.as_deref(), now));
                                if state.results.hits.len() != n {
                                    cx.notify();
                                }
                                let keep = state.results.hits.iter().any(|h| h.expires_at.is_some());
                                if !keep {
                                    state.expiration = None;
                                }
                                keep
                            })
                            .unwrap_or(false);
                        if !keep {
                            break;
                        }
                    }));
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn dm_search_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.start_chat.as_ref().is_some_and(|d| d.messages.active);
        let mut tabs = div()
            .flex()
            .gap(px(3.))
            .mx(px(16.))
            .p(px(3.))
            .rounded(px(8.))
            .bg(Theme::surface_inset());
        for (active, key) in [(false, "dmGlobalSearch.chats"), (true, "dmGlobalSearch.messages")] {
            tabs = tabs.child(
                div()
                    .id(key)
                    .debug_selector(move || key.into())
                    .rounded(px(6.))
                    .flex_1()
                    .min_w_0()
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(8.))
                    .cursor_pointer()
                    .text_size(px(14.))
                    .font(inter(FontWeight::MEDIUM))
                    .text_color(if Theme::is_dark() { Theme::text_muted() } else { Theme::text_primary() })
                    .when(active == current, |s| {
                        s.text_color(Theme::text_primary()).shadow_sm().map(|s| {
                            if Theme::is_dark() {
                                s.bg(crate::theme::alpha(Theme::input(), 0.3)).border_1().border_color(Theme::input())
                            } else {
                                s.bg(Theme::surface_overlay())
                            }
                        })
                    })
                    .child(tr(key))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        let Some(dialog) = view.start_chat.as_mut().filter(|d| d.messages.active != active) else {
                            return;
                        };
                        dialog.messages = MessageSearch {
                            active,
                            ..Default::default()
                        };
                        dialog.pending = None;
                        dialog.search.update(cx, |input, cx| {
                            input.set_placeholder(
                                tr(if active {
                                    "dmGlobalSearch.placeholder"
                                } else {
                                    "sidebar.searchPlaceholder"
                                }),
                                cx,
                            );
                            input.focus(window);
                        });
                        view.restart_dm_search(cx);
                        cx.notify();
                    })),
            );
        }
        tabs.into_any_element()
    }

    fn visible_hit(&self, hit: &Hit) -> Option<&DMChannel> {
        if self.stores.blocked_users.contains_key(&hit.author_id.to_string()) {
            return None;
        }
        let data = self.data()?;
        let dm = data.dms.iter().find(|dm| dm.channel_id == hit.channel_id)?;
        if !dm.is_group && peer(dm, data.me.id).is_none() {
            return None;
        }
        if person(dm, hit.author_id).is_some_and(|p| p.is_blocked_by_me == Some(true) || p.is_blocked == Some(true)) {
            return None;
        }
        Some(dm)
    }

    pub(crate) fn dm_search_results(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = &self.start_chat.as_ref()?.messages;
        let results = &state.results;
        let request = results.request;
        let me = self.data()?.me.id;
        if state.account != me {
            return None;
        }
        let scroll = state.scroll.clone();
        let groups = results.groups(policy::now(), |hit| self.visible_hit(hit).is_some());
        let mut previews = Vec::new();
        for group in groups {
            let Some(dm) = self.visible_hit(group[0]) else {
                continue;
            };
            let chat = conversation(dm, me);
            for hit in group {
                let when = chrono::DateTime::parse_from_rfc3339(&hit.created_at)
                    .ok()
                    .map(|at| {
                        let local = at.with_timezone(&chrono::Local);
                        if local.year() == chrono::Local::now().year() {
                            crate::dates::date_time(&local, crate::dates::DateStyle::DayMonth)
                        } else {
                            crate::dates::date(&local, crate::dates::DateStyle::Medium)
                        }
                    })
                    .unwrap_or_default();
                previews.push(Preview {
                    id: hit.id.clone(),
                    chat: chat.clone(),
                    sender: sender(dm, hit.author_id, me),
                    when,
                    body: policy::snippet(&hit.content, &state.query),
                    filename: (!hit.filename.is_empty()).then(|| policy::snippet(&hit.filename, &state.query)),
                });
            }
        }
        let empty = previews.is_empty();
        let height = (self.viewport_h * 0.52).clamp(120., 400.);
        let mut list = div()
            .id("chat-search-matches")
            .debug_selector(|| "chat-search-matches".into())
            .track_scroll(&scroll)
            .h(px(height))
            .overflow_y_scroll()
            .px(px(8.))
            .py(px(8.))
            .text_color(Theme::text_secondary())
            .text_size(px(13.));
        let message = if !policy::query_ok(&state.query) {
            Some("dmGlobalSearch.hint")
        } else if results.busy {
            Some("common.loading")
        } else if results.failed {
            Some("dmGlobalSearch.error")
        } else if empty && results.cursor.is_empty() {
            Some("common.noResults")
        } else {
            None
        };
        let more = !results.busy && (results.failed || !results.cursor.is_empty());
        let failed = results.failed;
        for item in previews {
            list = list.child(self.dm_result(item, request, cx));
        }
        if let Some(key) = message {
            let empty_search = matches!(key, "dmGlobalSearch.hint" | "common.noResults");
            list = list.child(
                div()
                    .debug_selector(move || format!("dm-search-status-{key}"))
                    .p(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .text_center()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(Theme::text_secondary())
                    .when(empty_search, |el| {
                        el.h(px(height - 16.)).flex_col().child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(48.))
                                .rounded_full()
                                .bg(Theme::surface_overlay())
                                .child(icon(
                                    "icons/solar-magnifer-bold-duotone.svg",
                                    24.,
                                    Theme::text_secondary(),
                                )),
                        )
                    })
                    .when(key == "common.loading", |el| {
                        el.child(crate::ui::spinner("dm-search-progress", 16., Theme::text_muted()))
                    })
                    .child(div().min_w_0().max_w(px(256.)).child(tr(key))),
            );
        }
        if more {
            list = list.child(
                div()
                    .id("dm-hit-more")
                    .debug_selector(|| "dm-hit-more".into())
                    .rounded(px(8.))
                    .p(px(10.))
                    .cursor_pointer()
                    .text_center()
                    .text_color(Theme::accent_primary_text())
                    .hover(|s| s.bg(Theme::interactive_hover()))
                    .child(tr(if failed { "common.retry" } else { "dmGlobalSearch.more" }))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if view
                            .start_chat
                            .as_ref()
                            .is_some_and(|d| !d.messages.results.busy && d.messages.results.request == request)
                        {
                            view.fetch_dm_search(request, cx);
                        }
                    })),
            );
        }
        Some(
            div()
                .relative()
                .child(list)
                .child(crate::ui::scrollbar::div_scrollbar("dm-results-scroll", &scroll))
                .into_any_element(),
        )
    }
    fn dm_result(&mut self, item: Preview, request: u64, cx: &mut Context<Self>) -> AnyElement {
        let Preview {
            id,
            chat,
            sender,
            when,
            body,
            filename,
        } = item;
        let key = format!("jump-hit-{id}");
        let avatar = if chat.group {
            let source = chat
                .photo
                .as_deref()
                .filter(|url| !url.is_empty())
                .and_then(|url| self.images.get_fit(url, 36, cx));
            let tile = div()
                .size(px(36.))
                .rounded(px(8.))
                .bg(Theme::surface_overlay())
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden();
            match source {
                Some(image) => tile.child(gpui::img(image).size(px(36.)).object_fit(gpui::ObjectFit::Cover)),
                None => tile.child(icon(action_icons::MEMBERS, 20., Theme::text_secondary())),
            }
            .into_any_element()
        } else {
            let face = self.avatar_in_row(&key, chat.photo.as_deref(), &chat.title, 36., 14., None, cx);
            crate::profile_effects::avatar(
                chat.peer_id.filter(|_| chat.effects).unwrap_or_default(),
                36.,
                face,
                crate::ui::gif::hovered(&key),
            )
        };
        let header = div()
            .id(SharedString::from(format!("dm-hit-title-{id}")))
            .simple_tooltip(format!("dm-hit-jump-{id}"), tr("search.jumpToMessage"))
            .debug_selector(|| format!("dm-hit-heading-{id}"))
            .line_height(px(20.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font(inter(FontWeight::SEMIBOLD))
                    .text_size(px(14.))
                    .text_color(Theme::text_primary())
                    .child(crate::name_style::name(
                        chat.peer_id.filter(|_| chat.effects),
                        chat.title,
                    )),
            )
            .when(self.viewport_w >= 640., |line| {
                line.child(
                    div()
                        .flex_none()
                        .opacity(0.)
                        .group_hover("dm-search-result", |s| s.opacity(1.))
                        .child(icon(
                            if crate::i18n::rtl() {
                                "icons/lucide-arrow-left.svg"
                            } else {
                                "icons/lucide-arrow-right.svg"
                            },
                            14.,
                            Theme::text_secondary(),
                        )),
                )
            })
            .child(
                div()
                    .flex_none()
                    .text_color(Theme::text_tertiary())
                    .text_size(px(11.))
                    .child(when),
            );

        let mut detail = div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(header);
        let has_body = !body.text.is_empty();
        let mut label = sender.map(|who| {
            div()
                .flex_none()
                .max_w(gpui::relative(0.45))
                .truncate()
                .text_color(Theme::text_primary())
                .font(inter(FontWeight::MEDIUM))
                .child(format!("{who}:"))
        });
        let preview = || {
            div()
                .flex()
                .items_start()
                .gap(px(4.))
                .min_w_0()
                .text_size(px(13.))
                .line_height(px(19.))
        };
        if has_body {
            let text = div()
                .flex_1()
                .min_w_0()
                .line_clamp(if filename.is_some() { 1 } else { 2 })
                .text_ellipsis()
                .child(preview_text(body));
            detail = detail.child(
                preview()
                    .debug_selector(|| format!("dm-hit-body-{id}"))
                    .children(label.take())
                    .child(text),
            );
        }
        if let Some(file) = filename {
            detail = detail.child(
                preview()
                    .debug_selector(|| format!("dm-hit-file-{id}"))
                    .items_center()
                    .children(label)
                    .child(icon("icons/solar-file-bold-duotone.svg", 14., Theme::text_tertiary()))
                    .child(div().flex_1().min_w_0().truncate().child(preview_text(file))),
            );
        }
        div()
            .id(SharedString::from(key.clone()))
            .debug_selector(|| key.clone())
            .gif_hover(key)
            .group("dm-search-result")
            .w_full()
            .min_w_0()
            .mb(px(2.))
            .rounded(px(8.))
            .p(px(12.))
            .flex()
            .items_start()
            .gap(px(12.))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(
                div()
                    .debug_selector(|| format!("dm-hit-avatar-{id}"))
                    .flex_none()
                    .mt(px(2.))
                    .child(avatar),
            )
            .child(detail)
            .on_click(cx.listener(move |view, _, _, cx| {
                let Some(hit) = view
                    .start_chat
                    .as_ref()
                    .filter(|d| {
                        d.messages.active
                            && d.messages.results.request == request
                            && view.data().is_some_and(|data| data.me.id == d.messages.account)
                    })
                    .and_then(|d| d.messages.results.hits.iter().find(|h| h.id == id))
                else {
                    return;
                };
                if !policy::live(hit.expires_at.as_deref(), policy::now()) || view.visible_hit(hit).is_none() {
                    return;
                }
                let channel = hit.channel_id.clone();
                view.close_start_chat(cx);
                view.open_message_destination(None, channel, Some(id.clone()), cx);
            }))
            .into_any_element()
    }
}

fn person(dm: &DMChannel, id: i64) -> Option<&crate::app_api::DMParticipant> {
    dm.participant.iter().chain(&dm.participants).find(|p| p.user_id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(user_id: i64, display_name: &str, photo: &str) -> DMParticipant {
        DMParticipant {
            user_id,
            display_name: display_name.into(),
            username: format!("member{user_id}"),
            avatar_url: Some(photo.into()),
            ..Default::default()
        }
    }

    #[test]
    fn legacy_channels_require_a_real_peer_and_do_not_decorate_blocked_or_bot_avatars() {
        let mut dm = DMChannel {
            participant: Some(user(7, "Me", "my-photo")),
            participants: vec![user(0, "", "invalid")],
            ..Default::default()
        };
        assert!(peer(&dm, 7).is_none());
        dm.participants.push(user(8, "Jules", "jules.png"));
        assert!(conversation(&dm, 7).effects);
        dm.participants[1].is_blocked_by_me = Some(true);
        assert!(!conversation(&dm, 7).effects);
        dm.participants[1].is_blocked_by_me = None;
        dm.participants[1].application_id = Some("17".into());
        assert!(!conversation(&dm, 7).effects);
    }

    #[test]
    fn current_api_rejects_a_self_only_dm_but_preserves_a_recipient_in_the_roster() {
        let own = user(7, "Me", "my-photo");
        let mut dm = DMChannel {
            participant: Some(own.clone()),
            participants: vec![own.clone()],
            ..Default::default()
        };
        assert!(!dm.resolve_peer(7));
        assert!(peer(&dm, 7).is_none());
        assert_eq!(dm.participants.len(), 1);
        dm.participants.push(user(8, "Ece", "peer-photo"));
        assert!(dm.resolve_peer(7));
        assert_eq!(conversation(&dm, 7).peer_id, Some(8));
        assert_eq!(dm.participants.len(), 2);
        dm.is_group = true;
        dm.participants = vec![own];
        dm.participant = None;
        assert!(dm.resolve_peer(7));
        assert!(conversation(&dm, 7).group);
    }

    #[test]
    fn dm_hit_identity_follows_the_channel_and_preview_follows_the_sender() {
        let me = user(7, "Me", "my-photo");
        let peer = user(8, " Ece ", "peer-photo");
        let mut dm = DMChannel {
            participant: Some(peer.clone()),
            ..Default::default()
        };
        let chat = conversation(&dm, 7);
        assert_eq!(chat.title, "Ece");
        assert_eq!(chat.photo.as_deref(), Some("peer-photo"));
        assert!(!chat.group);
        assert_eq!(sender(&dm, 7, 7).as_deref(), Some(tr("dm.you")));
        assert_eq!(sender(&dm, 8, 7), None);
        dm.participant = Some(me.clone());
        dm.participants = vec![me, peer, user(9, "", "another")];
        assert_eq!(conversation(&dm, 7), chat);
        dm.is_group = true;
        dm.icon = Some("group-photo".into());
        let group = conversation(&dm, 7);
        assert_eq!(group.title, "Ece, member9");
        assert_eq!(group.photo.as_deref(), Some("group-photo"));
        assert!(group.group);
        assert_eq!(sender(&dm, 8, 7).as_deref(), Some("Ece"));
        assert_eq!(sender(&dm, 9, 7).as_deref(), Some("member9"));
        dm.name = Some("Design".into());
        assert_eq!(conversation(&dm, 7).title, "Design");
    }
}
