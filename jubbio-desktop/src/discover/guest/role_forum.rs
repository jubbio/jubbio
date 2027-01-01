//! The signed-in viewer can moderate private and archived topics that the
//! selected role cannot read. Keep a separate, read-only public projection.
use super::*;
use crate::{
    i18n::tr,
    theme::Theme,
    ui::{Button, ButtonSize, ButtonVariant},
};
use gpui::{div, prelude::*, AnyElement, FontWeight, ScrollHandle};

#[derive(Default)]
pub(super) struct Forum {
    rows: Vec<Post>,
    expanded: Option<String>,
    page: u32,
    more: bool,
    scroll: ScrollHandle,
}

#[derive(Deserialize)]
struct Response {
    data: Posts,
}

#[derive(Deserialize)]
struct Posts {
    posts: Option<Vec<Post>>,
    #[serde(default)]
    has_more: bool,
}

#[derive(Deserialize)]
struct Post {
    id: String,
    guild_id: String,
    channel_id: String,
    is_private: Option<bool>,
    #[serde(default)]
    is_archived: bool,
    #[serde(default)]
    status: String,
    title: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    view_count: i64,
    #[serde(default)]
    reply_count: i64,
}

impl Forum {
    fn apply(&mut self, data: Posts, guild: &str, channel: &str, page: u32) {
        if page == 1 {
            self.rows.clear();
        }
        for post in data.posts.unwrap_or_default() {
            if !valid_id(&post.id)
                || post.guild_id != guild
                || post.channel_id != channel
                || post.is_private != Some(false)
                || post.is_archived
                || post.status == "archived"
            {
                continue;
            }
            if let Some(current) = self.rows.iter_mut().find(|r| r.id == post.id) {
                *current = post;
            } else {
                self.rows.push(post);
            }
        }
        if self
            .expanded
            .as_ref()
            .is_some_and(|id| !self.rows.iter().any(|p| &p.id == id))
        {
            self.expanded = None;
        }
        self.page = page;
        self.more = data.has_more;
    }
}

impl HomeView {
    pub(super) fn load_preview_forum(&mut self, more: bool, cx: &mut Context<Self>) {
        if self.role_history_notice().is_some() {
            return;
        }
        let Some(view) = self.guild_suggestions.role.as_mut() else {
            return;
        };
        let Some(channel) = view.sidebar.selected.clone() else {
            return;
        };
        if !view
            .channels
            .iter()
            .any(|c| c.id == channel && c.role.as_ref().is_some_and(role::Visible::forum))
            || view.timeline.request.is_some()
            || (more && !view.timeline.forum.more)
        {
            return;
        }
        let page = if more {
            view.timeline.forum.page.saturating_add(1)
        } else {
            1
        };
        let guild = view.guild.id.clone();
        let path = format!("/api/v1/channels/{guild}/{channel}/forum/posts?page={page}&limit=20");
        let token = next_request_epoch();
        view.timeline.request = Some(token);
        view.timeline.failed = false;
        self.run_in_background(
            move |api| api.silent_json_with_timeout::<Response>(Method::GET, &path, None, Some(REQUEST_TIMEOUT)),
            move |this, response, cx| {
                let allowed = this.role_history_notice().is_none();
                let Some(view) = this
                    .guild_suggestions
                    .role
                    .as_mut()
                    .filter(|v| v.timeline.request == Some(token))
                else {
                    return;
                };
                view.timeline.request = None;
                match response {
                    Ok(reply) if allowed => view.timeline.forum.apply(reply.data, &guild, &channel, page),
                    Err(error) if matches!(error.status, Some(401 | 403 | 404)) => {
                        view.timeline = Timeline::default();
                        view.channels.clear();
                        view.sidebar.sync(&[]);
                        view.unavailable = true;
                    }
                    _ => {
                        view.timeline = Timeline {
                            failed: true,
                            ..Default::default()
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn preview_forum_posts(&self, guest: &Guest, cx: &mut Context<Self>) -> AnyElement {
        let forum = &guest.timeline.forum;
        let loading = guest.timeline.request.is_some();
        let failed = guest.timeline.failed;
        let mut list = div()
            .id("role-forum-list")
            .debug_selector(|| "role-forum-list".into())
            .flex_1()
            .min_w_0()
            .min_h(px(0.))
            .overflow_y_scroll()
            .track_scroll(&forum.scroll)
            .p(px(16.))
            .text_size(px(14.))
            .text_color(Theme::text_secondary());
        if forum.rows.is_empty() {
            list = list.child(div().py(px(18.)).text_center().child(tr(if failed {
                "common.error"
            } else if loading {
                "common.loading"
            } else {
                "forum.noPosts"
            })));
        }
        for post in &forum.rows {
            let expanded = forum.expanded.as_ref() == Some(&post.id);
            let id = post.id.clone();
            list = list.child(
                div()
                    .id(gpui::SharedString::from(format!("role-post-{id}")))
                    .min_w_0()
                    .mb(px(10.))
                    .p(px(14.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if expanded {
                        Theme::accent_primary()
                    } else {
                        Theme::border_default()
                    })
                    .bg(Theme::surface_raised())
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_overlay()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.role_history_notice().is_some() {
                            return;
                        }
                        let Some(view) = this.guild_suggestions.role.as_mut() else {
                            return;
                        };
                        let forum = &mut view.timeline.forum;
                        if forum.rows.iter().any(|p| p.id == id) {
                            forum.expanded = (forum.expanded.as_ref() != Some(&id)).then(|| id.clone());
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child(post.title.clone()),
                    )
                    .child(
                        div()
                            .my(px(6.))
                            .line_height(px(20.))
                            .when(!expanded, |d| d.truncate())
                            .child(post.content.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .text_color(Theme::text_tertiary())
                            .text_size(px(12.))
                            .child(crate::dates::timestamp(&post.created_at))
                            .child(crate::forum::post_stats(&post.id, post.reply_count, post.view_count)),
                    ),
            );
        }
        if failed || forum.more {
            list = list.child(
                Button::new(
                    "role-post-more",
                    tr(if failed { "common.retry" } else { "inbox.loadMore" }),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .disabled(loading)
                .on_click(cx.listener(move |this, _, _, cx| this.load_preview_forum(!failed, cx))),
            );
        }
        list.into_any_element()
    }
}

#[cfg(test)]
#[test]
fn public_forum_excludes_moderator_rows_and_preserves_only_the_open_channel() {
    use serde_json::json;
    let mut forum = Forum::default();
    let sample = json!({"id":"1","guild_id":"2","channel_id":"3","title":"ok","is_private":false});
    let mut rows = vec![sample.clone(), sample.clone()];
    for (index, (field, value)) in [
        ("guild_id", json!("99")),
        ("channel_id", json!("91")),
        ("is_private", json!(true)),
        ("is_private", json!(null)),
        ("is_archived", json!(true)),
        ("status", json!("archived")),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = sample.clone();
        row["id"] = (index + 2).to_string().into();
        row[field] = value;
        rows.push(row);
    }
    forum.apply(
        serde_json::from_value(json!({"posts":rows,"has_more":true})).unwrap(),
        "2",
        "3",
        1,
    );
    assert_eq!(forum.rows.len(), 1);
    assert_eq!(forum.rows[0].id, "1");
    assert!(forum.more);
    forum.expanded = Some("1".into());
    forum.apply(serde_json::from_value(json!({"posts":[]})).unwrap(), "2", "3", 1);
    assert!(forum.rows.is_empty() && forum.expanded.is_none() && !forum.more);
}
