//! Message polls share the same controls in server channels and group conversations.
use crate::{
    app_api::Message,
    home::HomeView,
    i18n::tr,
    theme::{alpha, inter, tabular, tw, Theme},
    ui::{action_icons as icons, icon, SimpleTooltip},
};
use gpui::{div, img, prelude::*, px, relative, AnyElement, Context, Div, FontWeight, ObjectFit};
use serde_json::Value;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use super::suggestions::{
    answer_picture,
    poll_wire::{self, Results},
};

struct Choice<'a> {
    answer: &'a Value,
    // Keep an invalid inline JPEG's place in the layout and display its alt text.
    image: Option<Result<Arc<gpui::Image>, ()>>,
    votes: i64,
}

#[derive(Default)]
pub(super) struct PollCards {
    // The same message can be rendered in chat and in a narrower preview.
    compact: HashMap<(String, bool), Rc<Cell<bool>>>,
    thumbnails: HashMap<String, Option<Arc<gpui::Image>>>,
    pub(super) verifying: HashSet<String>,
}

impl PollCards {
    fn thumbnail(&mut self, answer: &Value) -> Option<Result<Arc<gpui::Image>, ()>> {
        let data = poll_wire::picture_source(answer)?;
        if let Some(image) = self.thumbnails.get(data) {
            return Some(image.clone().ok_or(()));
        }
        // Clock repaints must not base64-decode the same 48 KiB thumbnail every second.
        if self.thumbnails.len() >= 32 {
            self.thumbnails.clear();
        }
        let image = answer_picture(answer);
        self.thumbnails.insert(data.to_owned(), image.clone());
        Some(image.ok_or(()))
    }

    fn compact_state(&mut self, id: &str, preview: bool) -> Rc<Cell<bool>> {
        if self.compact.len() >= 128 {
            self.compact.clear();
        }
        self.compact.entry((id.to_owned(), preview)).or_default().clone()
    }
}

fn missing_picture(alt: String) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(6.))
        .child(icon("icons/solar-gallery-bold-duotone.svg", 16., Theme::text_tertiary()).flex_none())
        .child(
            div()
                .min_w_0()
                .text_color(Theme::text_secondary())
                .text_size(px(12.))
                .line_height(px(16.))
                .line_clamp(2)
                .child(alt),
        )
        .into_any_element()
}

fn header(poll: &Value, results: &Results) -> Div {
    let meta = |path, label: String, ink| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(icon(path, 14., ink))
            .child(div().text_color(ink).child(label))
    };
    let muted = Theme::text_tertiary();
    let mut line = div()
        .flex()
        .items_center()
        .flex_wrap()
        // Use item margins with the trailing auto margin so the timer stays flush right.
        .gap_y(px(4.))
        .font(inter(FontWeight::MEDIUM))
        .text_size(px(12.))
        .line_height(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .flex_none()
                .mr(px(12.))
                .text_color(Theme::text_secondary())
                .child(icon(icons::POLL, 17., if results.finished { muted } else { Theme::accent_primary_text() }))
                .child(tr("search.poll")),
        )
        .when(results.multi, |row| {
            row.child(meta(icons::CHECKLIST, tr("poll.multiselect").to_string(), muted).mr(px(12.)))
        })
        .when(results.anonymous, |row| {
            row.child(meta(icons::LOCK, tr("poll.anonymous").to_string(), muted).mr(px(12.)))
        });
    if results.finished {
        let ink = Theme::text_primary();
        line = line.child(
            meta(icons::END_POLL, tr("poll.finalized").to_string(), ink)
                .debug_selector(|| "poll-ended".into())
                .px(px(8.))
                .py(px(3.))
                .rounded_full()
                .bg(alpha(ink, 0.1))
                .font(inter(FontWeight::SEMIBOLD))
                .ml_auto(),
        );
    } else if let Some((urgent, remaining)) = poll_time_remaining(poll["expires_at"].as_str().unwrap_or_default()) {
        line = line.child(meta(icons::DURATION, remaining, if urgent { tw::red_400() } else { muted }).ml_auto());
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .px(px(14.))
        .py(px(12.))
        .child(line)
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(16.))
                .line_height(px(22.))
                .font(inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(poll["question"].as_str().unwrap_or_default().to_owned()),
        )
}

fn vote_mark(mine: bool, results: &Results, busy: bool, key: &str) -> Div {
    let mark = div()
        .size(px(if results.tiles { 21. } else { 19. }))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .map(|d| {
            if results.multi {
                d.rounded(px(6.))
            } else {
                d.rounded_full()
            }
        })
        .when(results.tiles, |d| d.absolute().right(px(8.)).top(px(8.)));
    let mark = if mine {
        mark.border_color(Theme::accent_primary())
            .bg(Theme::accent_primary())
            .when(!busy, |mark| {
                mark.child(icon(icons::CHECK, 14., Theme::on_accent_button()))
            })
    } else if results.tiles {
        mark.border_color(alpha(tw::white(), 0.85)).bg(alpha(tw::black(), 0.45))
    } else {
        mark.border_color(alpha(Theme::text_muted(), 0.6))
    };
    mark.when(busy, |mark| {
        let ink = if mine {
            Theme::on_accent_button()
        } else if results.tiles {
            tw::white()
        } else {
            Theme::text_secondary()
        };
        mark.debug_selector(|| format!("poll-voting-{key}"))
            .child(crate::ui::spinner(format!("poll-voting-spinner-{key}"), 12., ink))
    })
}

fn result_bar(key: &str, votes: i64, share: u8, mine: bool, winner: bool) -> Div {
    let ink = if mine {
        Theme::accent_primary_text()
    } else {
        Theme::text_secondary()
    };
    let fill = if mine || winner {
        Theme::accent_primary()
    } else {
        Theme::text_tertiary()
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .w_full()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x(px(4.))
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(Theme::text_tertiary())
                .child(format!("{votes} {}", tr("poll.totalVotes")))
                .child(
                    div()
                        .text_color(ink)
                        .font(tabular(inter(FontWeight::SEMIBOLD)))
                        .child(format!("{share}%")),
                ),
        )
        .child(
            div()
                .debug_selector(|| format!("poll-track-{key}"))
                .w_full()
                .h(px(3.))
                .rounded_full()
                .overflow_hidden()
                .bg(Theme::border_default())
                .child(
                    div()
                        .debug_selector(|| format!("poll-fill-{key}"))
                        .w(relative(f32::from(share) / 100.))
                        .h_full()
                        .rounded_full()
                        .bg(fill),
                ),
        )
}

/// Poll countdown label (React `PollRenderer` timer): `(urgent, text)` or `None` when expired.
/// The shared chat expiry clock refreshes the countdown while polls are open.
fn poll_time_remaining(expires_at: &str) -> Option<(bool, String)> {
    let expires = chrono::DateTime::parse_from_rfc3339(expires_at).ok()?;
    let total_secs = (expires.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_seconds();
    if total_secs <= 0 {
        return None;
    }
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    let text = if hours > 24 {
        format!("{}{}", hours / 24, crate::i18n::tr("poll.daysShort"))
    } else if hours > 0 {
        format!(
            "{hours}{} {minutes}{}",
            crate::i18n::tr("poll.hoursShort"),
            crate::i18n::tr("poll.minutesShort")
        )
    } else if total_secs >= 300 {
        format!("{minutes}{}", crate::i18n::tr("poll.minutesShort"))
    } else {
        format!("{minutes}:{seconds:02}")
    };
    Some((total_secs < 300, text))
}

impl HomeView {
    pub(super) fn poll_card(&mut self, message: &Message, poll: &Value, cx: &mut Context<Self>) -> AnyElement {
        if matches!(message.guild_id.as_str(), "" | "0") && !self.group_poll_channel(&message.channel_id) {
            return div().into_any_element();
        }
        if self.message_ui.poll_cards.verifying.contains(&message.id) {
            return div()
                .flex()
                .items_center()
                .py(px(12.))
                .gap(px(8.))
                .text_size(px(12.))
                .text_color(Theme::text_tertiary())
                .child(crate::ui::spinner(
                    format!("poll-check-{}", message.id),
                    14.,
                    Theme::text_muted(),
                ))
                .child(tr("common.loading"))
                .into_any_element();
        }
        let mut choices: Vec<_> = poll["answers"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|answer| Choice {
                answer,
                image: self.message_ui.poll_cards.thumbnail(answer),
                votes: answer["vote_count"].as_i64().unwrap_or_default().max(0),
            })
            .collect();
        choices.sort_by_key(|choice| choice.answer["position"].as_i64().unwrap_or_default());
        let pictures = choices.iter().filter(|c| c.image.is_some()).count();
        let illustrated = pictures != 0;
        let state = self
            .message_ui
            .poll_cards
            .compact_state(&message.id, self.message_ui.read_only);
        let compact = state.get();
        let results = Results::for_poll(poll, pictures, compact, chrono::Utc::now().timestamp_millis());
        let can_act = self.poll_in_scope(message) && !self.message_ui.read_only;
        let pending = self.message_ui.polls_voting.get(&message.id);
        let can_vote = can_act && !results.finished && pending.is_none() && !self.poll_ending(&message.id);
        let mut options = div().px(px(12.)).pb(px(12.)).w_full().flex().gap(px(8.)).map(|d| {
            if results.tiles {
                d.flex_wrap()
            } else {
                d.flex_col()
            }
        });
        for choice in choices {
            let answer = choice.answer;
            let answer_id = answer["id"].as_str().unwrap_or_default().to_owned();
            let key = format!("{}-{answer_id}", message.id);
            let mine = poll["my_votes"]
                .as_array()
                .is_some_and(|items| items.contains(&answer["id"]));
            let winner = results.winning_count == Some(choice.votes);
            // A closed poll looks like a result: what did not win steps back and nothing asks for a vote.
            let faded = results.finished && !winner;
            let mut button = div()
                .id(gpui::SharedString::from(format!("poll-{key}")))
                .debug_selector(|| format!("poll-answer-{key}"))
                .relative()
                .flex()
                .min_w_0()
                .overflow_hidden()
                .rounded(px(12.))
                .border_1()
                .border_color(if mine {
                    alpha(Theme::accent_primary(), 0.8)
                } else {
                    Theme::border_default()
                })
                .bg(if mine {
                    Theme::accent_subtle()
                } else {
                    alpha(Theme::surface_overlay(), 0.4)
                })
                .map(|d| {
                    if results.tiles {
                        d.w(px(143.)).flex_grow().flex_col()
                    } else {
                        d.w_full().items_center().gap(px(10.)).p(px(8.))
                    }
                });

            if let Some(image) = choice.image {
                let alt = answer["image_alt"].as_str().unwrap_or_default().trim().to_owned();
                let photo = match image {
                    Ok(image) => {
                        let fallback = alt.clone();
                        img(image)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .when(faded, |photo| photo.grayscale(true).opacity(0.5))
                            .with_fallback(move || missing_picture(fallback.clone()))
                            .map(|photo| {
                                if results.tiles {
                                    photo.rounded_t(px(11.))
                                } else {
                                    photo.rounded(px(8.))
                                }
                            })
                            .into_any_element()
                    }
                    Err(()) => missing_picture(alt.clone()),
                };
                let media = div()
                    .id(gpui::SharedString::from(format!("poll-picture-{key}")))
                    .debug_selector(|| format!("poll-alt-{answer_id}"))
                    .relative()
                    .flex_none()
                    .bg(Theme::surface_inset())
                    .overflow_hidden()
                    .map(|mut area| {
                        if results.tiles {
                            area.style().aspect_ratio = Some(2.);
                            area.w_full().rounded_t(px(11.))
                        } else if compact {
                            area.w(px(64.)).h(px(48.)).rounded(px(8.))
                        } else {
                            area.w(px(92.)).h(px(56.)).rounded(px(8.))
                        }
                    })
                    .simple_tooltip(format!("poll-alt-tip-{key}"), alt)
                    .child(photo);
                button = button.child(media);
            }
            let text = answer["text"].as_str().unwrap_or_default();
            let emoji = answer["emoji_name"].as_str().unwrap_or_default();
            let label = if emoji.is_empty() {
                text.to_owned()
            } else {
                format!("{emoji} {text}")
            };
            let mut caption = div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .map(|d| {
                    if results.tiles {
                        d.flex_grow().w_full().px(px(10.)).py(px(8.)).justify_between()
                    } else {
                        d.flex_1().justify_center()
                    }
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .whitespace_normal()
                                .text_size(px(14.))
                                .line_height(px(19.))
                                .font(inter(FontWeight::MEDIUM))
                                .text_color(if faded && !mine { Theme::text_secondary() } else { Theme::text_primary() })
                                .child(label),
                        )
                        .when(winner, |row| {
                            row.child(
                                div()
                                    .id(gpui::SharedString::from(format!("poll-winner-{key}")))
                                    .debug_selector(|| format!("poll-winner-{key}"))
                                    .flex_none()
                                    .child(icon(icons::TROPHY, 17., tw::amber_500()))
                                    .simple_tooltip(format!("poll-winner-tip-{key}"), tr("poll.winner")),
                            )
                        }),
                );
            let unvoted = results.finished && results.visible && results.total == 0;
            if let Some(share) = results.share(choice.votes).or(unvoted.then_some(0)) {
                caption = caption.child(result_bar(&key, choice.votes, share, mine, winner));
            }
            button = button.child(caption).when(mine || !results.finished, |button| {
                button.child(
                    vote_mark(mine, &results, pending == Some(&answer_id), &key)
                        .debug_selector(|| format!("poll-mark-{key}")),
                )
            });
            if can_vote && !answer_id.is_empty() {
                let id = message.id.clone();
                button = button
                    .cursor_pointer()
                    .tab_index(0)
                    .focus(|s| s.border_color(Theme::accent_primary()))
                    .hover(move |s| {
                        if mine {
                            s.border_color(Theme::accent_primary())
                        } else {
                            s.bg(Theme::interactive_muted()).border_color(Theme::border_strong())
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.vote_poll(id.clone(), answer_id.clone(), mine, cx);
                    }));
            }
            options = options.child(button);
        }

        let show_voters =
            results.visible && results.total > 0 && !results.anonymous && can_act && self.poll_voters_allowed(message);
        let label = if results.visible {
            format!("{} {}", results.total, tr("poll.totalVotes"))
        } else if results.prompt {
            tr("poll.voteToSeeResults").to_string()
        } else {
            tr("poll.votesHidden").to_string()
        };
        let total = div()
            .id(gpui::SharedString::from(format!("poll-total-votes-{}", message.id)))
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(6.))
            .py(px(5.))
            .child(icon(
                if results.visible { icons::MEMBERS } else { icons::HIDDEN },
                16.,
                Theme::text_tertiary(),
            ))
            .child(div().min_w_0().whitespace_normal().child(label))
            .when(show_voters, |d| {
                let target = message.id.clone();
                d.debug_selector(|| format!("poll-show-voters-{}", message.id))
                    .cursor_pointer()
                    .tab_index(0)
                    .focus(|s| s.underline().text_color(Theme::text_primary()))
                    .simple_tooltip(format!("poll-voters-tip-{}", message.id), tr("poll.voters"))
                    .hover(|s| s.underline().text_color(Theme::text_primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(row) = this
                            .open_rows()
                            .and_then(|rows| rows.iter().find(|m| m.id == target))
                            .cloned()
                        {
                            this.show_poll_voters(row, cx);
                        }
                    }))
            });
        let footer = div()
            .flex()
            .items_center()
            .flex_wrap()
            .justify_between()
            .gap_y(px(4.))
            .min_h(px(44.))
            .px(px(14.))
            .py(px(7.))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .text_size(px(12.))
            .line_height(px(16.))
            .font(inter(FontWeight::MEDIUM))
            .text_color(Theme::text_tertiary())
            .child(total.mr(px(8.)))
            .when(can_vote && self.message_own(message), |d| {
                let target = message.id.clone();
                d.child(
                    div()
                        .id(gpui::SharedString::from(format!("poll-end-button-{}", message.id)))
                        .debug_selector(|| format!("poll-end-{}", message.id))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .ml_auto()
                        .mr(px(-6.))
                        .py(px(5.))
                        .px(px(6.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .tab_index(0)
                        .focus(|s| s.bg(alpha(tw::red_500(), 0.1)))
                        .hover(|s| s.bg(alpha(tw::red_500(), 0.1)).text_color(Theme::destructive()))
                        .child(icon(icons::END_POLL, 16., Theme::text_tertiary()))
                        .child(tr("poll.endPoll"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(row) = this
                                .open_rows()
                                .and_then(|rows| rows.iter().find(|m| m.id == target))
                                .cloned()
                            {
                                this.confirm_poll_end(row, cx);
                            }
                        })),
                )
            });
        div()
            .relative()
            .debug_selector(|| format!("poll-card-{}", message.id))
            .mt(px(6.))
            .w(px(if illustrated { 420. } else { 380. }))
            .max_w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .rounded(px(16.))
            .overflow_hidden()
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .when(illustrated, |card| {
                card.child(
                    gpui::canvas(
                        move |bounds, window, _| {
                            let narrow = bounds.size.width < px(320.);
                            if state.replace(narrow) != narrow {
                                window.request_animation_frame();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .child(header(poll, &results))
            .child(options)
            .child(footer)
            .into_any_element()
    }
}
