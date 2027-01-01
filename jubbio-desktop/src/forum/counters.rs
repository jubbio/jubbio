use super::{
    lengths::{full_count, Title},
    ForumSettings, HomeView,
};
use crate::{
    i18n::{format as translate, language, tr},
    theme::{alpha, inter, tabular, Theme},
    ui::{action_icons, icon, SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, FontWeight, SharedString};

fn title_ring(progress: f32, ink: gpui::Rgba) -> AnyElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = px(5.25);
            let point_at = |fraction: f32| {
                let angle = fraction * std::f32::consts::TAU;
                gpui::point(center.x + radius * angle.sin(), center.y - radius * angle.cos())
            };
            let mut arc = |fraction: f32, color: gpui::Rgba| {
                let mut path = gpui::PathBuilder::stroke(px(1.75));
                let radii = gpui::point(radius, radius);
                path.move_to(point_at(0.));
                // Two arcs give full circles distinct endpoints.
                path.arc_to(radii, px(0.), false, true, point_at(fraction / 2.));
                path.arc_to(radii, px(0.), false, true, point_at(fraction));
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            arc(1., alpha(Theme::text_muted(), 0.35));
            if progress > 0. {
                arc(progress, ink);
            }
        },
    )
    .size(px(14.))
    .flex_none()
    .into_any_element()
}

impl HomeView {
    #[cfg(debug_assertions)]
    pub(crate) fn bench_forum_counters(&mut self, case: &str, cx: &mut gpui::Context<Self>) {
        let Some(forum) = self.server.as_mut().and_then(|s| s.forum.as_mut()) else {
            return;
        };
        let super::Fetch::Ready(posts) = &mut forum.posts else {
            return;
        };
        for (post, (title, replies, views)) in posts.iter_mut().zip([
            ("Bu haftanın buluşma takvimi", 23, 2140),
            ("Başlangıç rehberi", 7, 841),
            ("En sevdiğiniz oyunlar", 103, 18571),
            ("Sesli oda önerileri", 0, 0),
            ("Tasarım atölyesi", 2, 154),
        ]) {
            post.title = title.into();
            post.content =
                "Fikirlerinizi ve katılmak istediğiniz etkinlikleri bu konunun altında paylaşabilirsiniz.".into();
            post.reply_count = replies;
            post.view_count = views;
            // Pinned posts always render as list rows, even in the gallery.
            if case == "forum-gallery" {
                post.is_pinned = false;
            }
        }
        if case == "forum-empty" {
            posts.clear();
            forum.has_more = false;
        } else if case == "forum-edit" {
            let Some(post) = posts.first().cloned() else { return };
            self.open_forum_edit(&post, cx);
        } else if case.starts_with("forum-create") {
            let title = match case {
                "forum-create-over" => "Haftalık buluşmalar için bir sonraki etkinlikte hangi gün ve saatte bir araya gelmek istediğinizi paylaşın".to_owned(),
                "forum-create-near" => "Haftalık buluşma için yeni öneriler ve ilginizi çeken konular hakkında görüşlerinizi paylaşın".to_owned(),
                _ => "Oyun".to_owned(),
            };
            let saved = crate::drafts::ForumDraft {
                title,
                content: "Önerilerinizi bekliyorum.".into(),
            };
            self.forum_create = Some(super::ForumCreateState::new(
                forum.channel.clone(),
                String::new(),
                Some(saved),
                cx,
            ));
        }
        cx.notify();
    }

    fn forum_limits(&self) -> Option<&ForumSettings> {
        self.server.as_ref()?.forum.as_ref()?.settings.as_ref()
    }

    fn forum_title_state(&self, title: &str) -> Title {
        Title::new(
            title,
            self.forum_limits().map(|s| (s.min_title_length, s.max_title_length)),
        )
    }

    pub(super) fn forum_post_valid(&self, title: &str, content: &str, tagged: bool) -> bool {
        let settings = self.forum_limits();
        self.forum_title_state(title).valid()
            && content.trim().chars().count() >= settings.map_or(1, |s| s.min_content_length.max(1) as usize)
            && content.chars().count() <= 2000
            && (tagged || !settings.is_some_and(|s| s.require_tag))
    }

    pub(super) fn forum_title_feedback(&self, title: &str) -> AnyElement {
        let limits = self.forum_title_state(title);
        let Title { min, max, length } = limits;
        let over = length > max;
        let hint = if over {
            Some(translate("forum.titleMaxHint", &[("max", &max.to_string())]))
        } else if length < min {
            Some(translate("forum.titleMinHint", &[("min", &min.to_string())]))
        } else {
            None
        };
        let color = if over {
            Some(Theme::status_error())
        } else if limits.progress() >= 0.9 {
            Some(Theme::status_warning())
        } else {
            None
        };
        let label = translate(
            "guildTools.titleLimit",
            &[
                ("length", &length.to_string()),
                ("min", &min.to_string()),
                ("max", &max.to_string()),
            ],
        );
        div()
            .debug_selector(|| "forum-title-feedback".into())
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(16.))
            .pt(px(6.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(Theme::text_tertiary())
            .children(hint.map(|hint| {
                div()
                    .debug_selector(|| {
                        if over {
                            "forum-title-long".into()
                        } else {
                            "forum-title-short".into()
                        }
                    })
                    .min_w_0()
                    .when(over, |text| text.text_color(Theme::status_error()))
                    .child(hint)
            }))
            .child(div().flex_1().h(px(1.)).bg(Theme::border_default()))
            .child(
                div()
                    .id("forum-title-limit")
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .font(tabular(inter(FontWeight::MEDIUM)))
                    .when_some(color, |count, color| count.text_color(color))
                    .child(title_ring(
                        limits.progress(),
                        color.unwrap_or_else(Theme::accent_primary_text),
                    ))
                    .child(format!("{length} / {max}"))
                    .simple_tooltip("forum-title-limit-tip", label),
            )
            .into_any_element()
    }
}

pub(crate) fn post_stats(id: &str, reply_count: i64, view_count: i64) -> AnyElement {
    let lang = language();
    let replies = reply_count.max(0).to_string();
    let views = crate::chat::announcement::compact_count(view_count.max(0) as u64, lang);
    let label = translate("guildTools.views", &[("views", &full_count(view_count, lang))]);
    let stat = |name: &str, path, text: String, hint: String| {
        let key = format!("forum-{name}-{id}");
        div()
            .id(SharedString::from(key.clone()))
            .debug_selector(|| key.clone())
            .h_full()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(8.))
            .child(icon(path, 16., Theme::text_tertiary()))
            .child(text)
            .simple_tooltip(format!("{key}-tip"), hint)
    };
    div()
        .debug_selector(|| format!("forum-stats-{id}"))
        .h(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .whitespace_nowrap()
        .rounded_full()
        .bg(alpha(Theme::surface_inset(), 0.5))
        .border_1()
        .border_color(alpha(Theme::border_default(), 0.6))
        .text_size(px(12.))
        .text_color(Theme::text_secondary())
        .font(tabular(inter(FontWeight::SEMIBOLD)))
        .child(stat(
            "replies",
            "icons/solar-chat-round-dots-bold-duotone.svg",
            replies,
            tr("forum.replies").to_owned(),
        ))
        .child(div().w(px(1.)).h(px(12.)).bg(alpha(Theme::border_strong(), 0.6)))
        .child(stat("views", action_icons::PREVIEW, views, label))
        .into_any_element()
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    fn fixture<'a>(
        cx: &'a mut gpui::TestAppContext,
        screen: &'static str,
    ) -> (gpui::Entity<HomeView>, &'a mut gpui::VisualTestContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start(screen.into(), cx);
            view.bench = None;
            view.bench_forum_counters(screen, cx);
            view
        });
        cx.simulate_resize(gpui::size(px(1280.), px(900.)));
        (view, cx)
    }

    fn redraw(cx: &mut gpui::VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear());
    }

    #[gpui::test]
    fn forum_titles_use_the_same_limits_in_create_and_edit(cx: &mut gpui::TestAppContext) {
        let (view, cx) = fixture(cx, "forum-list");
        for (case, short, long) in [
            ("forum-create", true, false),
            ("forum-create-near", false, false),
            ("forum-create-over", false, true),
        ] {
            cx.update(|_, cx| {
                view.update(cx, |view, cx| {
                    view.bench_forum_counters(case, cx);
                    let form = view.forum_create.as_ref().unwrap();
                    assert_eq!(form.title.read(cx).text(), form.title_text);
                    assert_eq!(view.forum_create_valid(), !(short || long));
                })
            });
            redraw(cx);
            let feedback = cx.debug_bounds("forum-title-feedback").unwrap();
            let close = cx.debug_bounds("dialog-close").unwrap();
            assert!(feedback.top() >= close.bottom(), "the counter stays clear of the close button");
            assert_eq!(cx.debug_bounds("forum-title-short").is_some(), short);
            assert_eq!(cx.debug_bounds("forum-title-long").is_some(), long);
        }
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.forum_create = None;
                view.bench_forum_counters("forum-edit", cx);
                assert!(view.forum_edit_valid());
                view.forum_edit.as_mut().unwrap().title_text.push_str("  ");
                assert!(!view.forum_edit_dirty());
                view.forum_edit.as_mut().unwrap().title_text = "Ğ".repeat(101);
                assert!(view.forum_edit_dirty());
                assert!(!view.forum_edit_valid());
            })
        });
        redraw(cx);
        assert!(cx.debug_bounds("forum-title-long").is_some());
    }

    #[gpui::test]
    fn empty_forum_shows_a_compact_create_button(cx: &mut gpui::TestAppContext) {
        let (view, cx) = fixture(cx, "forum-list");
        cx.update(|_, cx| view.update(cx, |view, cx| view.bench_forum_counters("forum-empty", cx)));
        redraw(cx);
        redraw(cx);
        let button = cx.debug_bounds("forum-create-first").expect("create button");
        assert_eq!(button.size.height, px(32.));
        assert!(button.size.width > px(100.) && button.size.width < px(260.));
    }

    fn assert_counts(cx: &mut gpui::VisualTestContext) {
        redraw(cx);
        let replies = cx.debug_bounds("forum-replies-1000").expect("replies");
        let views = cx.debug_bounds("forum-views-1000").expect("views");
        let stats = cx.debug_bounds("forum-stats-1000").expect("chip");
        assert!(replies.left() >= stats.left());
        assert!(replies.right() < views.left());
        assert_eq!(replies.top(), views.top());
        assert!(views.right() <= stats.right());
    }

    #[gpui::test]
    fn forum_list_pairs_replies_with_views(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = fixture(cx, "forum-list");
        assert_counts(cx);
    }

    #[gpui::test]
    fn forum_gallery_pairs_replies_with_views(cx: &mut gpui::TestAppContext) {
        let (_view, cx) = fixture(cx, "forum-gallery");
        assert_counts(cx);
    }
}
