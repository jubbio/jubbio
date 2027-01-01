use super::{
    active_filter, filter_prefix, partial_filter_prefix, suggestions::SelectedSearchFilter, SearchMessage,
    SearchResultItem,
};
use crate::{
    chat::text,
    dates::{self, DateStyle, Ymd},
    home::{Fetch, HomeView},
    i18n::tr,
    theme::{alpha, inter, tw, Theme},
    ui::icon,
};
use chrono::{Datelike, Months, NaiveDate};
use gpui::{
    div, linear_color_stop, linear_gradient, prelude::*, px, AnyElement, Context, Div, FontWeight, ObjectFit,
    SharedString,
};
use jubbio_ui::{Calendar, CalendarDate};

const SEARCH_ICON: &str = "icons/solar-magnifer-bold-duotone.svg";
const FILTER_ICON: &str = "icons/search-filter.svg";
const DATE_ICON: &str = "icons/solar-clock-square-bold-duotone.svg";

impl HomeView {
    pub(crate) fn search_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let scope = self.open_scope();
        let width = if scope.is_some_and(|(guild, _)| guild.is_none()) {
            self.dm_side_panel_width()
        } else {
            crate::server::CHANNEL_SIDE_PANEL_WIDTH
        };
        let input = self.message_search.search_input.read(cx).text();
        let editing = !self.message_search.submitted;
        let prefix = editing.then(|| filter_prefix(input)).flatten();
        let filtering = editing && (prefix.is_some() || partial_filter_prefix(input));
        let ready = match &self.message_search.search {
            Some(Fetch::Ready(results)) => {
                let visible = results.messages.iter().filter(|r| self.search_row_allowed(&r.message)).count();
                let count = if visible == results.messages.len() { results.total_count } else { visible as i64 };
                Some((count, visible == 0 && results.next_offset.is_none()))
            }
            _ => None,
        };
        let loading = self.message_search.loading;
        let show_menu = self.message_search.filters_open;
        let body = if let Some(kind @ ("before" | "after")) = prefix {
            self.search_calendar(kind, cx)
        } else if filtering {
            self.search_suggestions(cx)
        } else {
            let content = match (&self.message_search.search, ready) {
                (_, Some((_, false))) => self.search_results(cx),
                (_, Some((_, true))) if !loading => search_empty(),
                (Some(Fetch::Failed(error)), _) => search_error(error.clone()),
                _ if loading => search_skeletons(),
                _ if !show_menu => self.search_suggestions(cx),
                _ => div().into_any_element(),
            };
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .when(show_menu, |body| {
                    body.child(
                        div()
                            .min_h_0()
                            .max_h(px(260.0))
                            .flex()
                            .flex_col()
                            .border_b_1()
                            .border_color(alpha(Theme::border_default(), 0.3))
                            .child(self.search_suggestions(cx)),
                    )
                })
                .children(
                    self.message_search
                        .error
                        .as_ref()
                        .map(|error| search_error(error.clone())),
                )
                .child(content)
                .into_any_element()
        };

        let panel = div()
            .id("message-search-panel")
            .debug_selector(|| "message-search-panel".into())
            .min_h_0()
            .flex_1()
            .flex()
            .flex_col()
            .rounded(px(8.0))
            .bg(Theme::surface_raised())
            .overflow_hidden()
            .child(self.search_header(cx))
            .children(
                ready
                    .filter(|_| !filtering)
                    .map(|(count, _)| self.search_filter_bar(count, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .border_t_1()
                    .border_color(alpha(Theme::border_default(), 0.3))
                    .child(body),
            )
            .child(search_keyboard_footer());
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .min_h_0()
            .py(px(12.0))
            .pr(px(12.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .p(px(1.0))
                    .rounded(px(8.0))
                    .bg(linear_gradient(
                        135.0,
                        linear_color_stop(alpha(Theme::border_strong(), 0.4), 0.0),
                        linear_color_stop(alpha(Theme::border_default(), 0.2), 1.0),
                    ))
                    .child(panel),
            )
            .into_any_element()
    }

    fn search_header(&self, cx: &mut Context<Self>) -> Div {
        let input = self.message_search.search_input.clone();
        let focus = input.clone();
        let tagged = self.message_search.has_selected_filters();
        let can_clear = tagged || !input.read(cx).text().is_empty();
        let row = div()
            .id("search-input-box")
            .min_w_0()
            .min_h(px(42.0))
            .py(px(6.0))
            .px(px(if tagged { 6.0 } else { 10.0 }))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .rounded(px(8.0))
            .bg(alpha(Theme::surface_inset(), 0.4))
            .border_1()
            .border_color(Theme::border_subtle())
            .track_focus(&gpui::Focusable::focus_handle(input.read(cx), cx))
            .focus(|style| {
                style
                    .bg(alpha(Theme::surface_inset(), 0.6))
                    .border_color(Theme::accent_border())
            })
            .cursor_text()
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                focus.read(cx).focus(window)
            })
            .when(!tagged, |row| {
                row.child(icon(SEARCH_ICON, 16.0, Theme::text_muted()).flex_none())
            })
            .children(self.selected_search_chips(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(60.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .child(input),
            )
            .when(can_clear, |row| {
                row.child(
                    div()
                        .id("search-clear")
                        .size(px(20.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|button| button.bg(alpha(Theme::surface_overlay(), 0.5)))
                        .child(icon("icons/lucide-x.svg", 12.0, Theme::text_muted()))
                        .on_click(cx.listener(|this, _, window, cx| {
                            let state = &mut this.message_search;
                            state.selected_filters.clear();
                            state.raw_search = false;
                            state.calendar_month = None;
                            state.suggestion_index = 0;
                            state.search_input.update(cx, |input, cx| input.clear(cx));
                            state.search_input.read(cx).focus(window);
                            this.refresh_search_members(cx);
                            this.update_search_placeholder(cx);
                            this.run_search(cx);
                        })),
                )
            });
        div()
            .flex_none()
            .px(px(10.0))
            .pt(px(10.0))
            .pb(px(6.0))
            .child(row)
            .when(self.message_search.loading, |header| {
                header.child(
                    div()
                        .mx(px(4.0))
                        .mt(px(4.0))
                        .h(px(2.0))
                        .rounded_full()
                        .bg(alpha(Theme::surface_inset(), 0.5))
                        .child(
                            div()
                                .w(px(72.0))
                                .h_full()
                                .rounded_full()
                                .bg(alpha(Theme::accent_primary(), 0.6)),
                        ),
                )
            })
    }

    fn search_filter_bar(&self, count: i64, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.message_search.filters_open;
        let ink = if open {
            Theme::accent_primary_text()
        } else {
            Theme::text_muted()
        };
        div()
            .flex_none()
            .px(px(12.0))
            .pb(px(4.0))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(11.0))
            .line_height(px(16.0))
            .text_color(Theme::text_muted())
            .child(
                div()
                    .id("search-filters-toggle")
                    .debug_selector(|| "search-filters-toggle".into())
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink)
                    .cursor_pointer()
                    .hover(|button| button.text_color(Theme::text_secondary()))
                    .child(icon(FILTER_ICON, 12.0, ink))
                    .child(tr("search.headerFilters"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.message_search.filters_open = !this.message_search.filters_open;
                        this.message_search.suggestion_index = 0;
                        this.message_search.search_input.read(cx).focus(window);
                        cx.notify();
                    })),
            )
            .child(crate::i18n::format(
                "search.resultCount",
                &[("count", &count.to_string())],
            ))
    }

    fn search_calendar(&self, kind: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let today = dates::today();
        let view = self.message_search.calendar_month.unwrap_or((today.y, today.m));
        let min = (2020, 1);
        let max = (today.y, today.m);
        let ink = if kind == "before" {
            tw::orange_400()
        } else {
            gpui::rgb(0x2dd4bf)
        };
        let calendar = Calendar::new("search-calendar", view.0, view.1, dates::caption(view.0, view.1))
            .weekdays((0..7).map(|day| dates::weekday_label(day).into()).collect())
            .month_names(
                (1..=12)
                    .map(|month| {
                        dates::label(
                            Ymd {
                                y: 2024,
                                m: month,
                                d: 1,
                            },
                            DateStyle::MonthShort,
                        )
                        .into()
                    })
                    .collect(),
            )
            .cell_size(30.0)
            .min(Some(CalendarDate::new(min.0, min.1, 1)))
            .max(Some(CalendarDate::new(today.y, today.m, today.d)))
            .today(Some(CalendarDate::new(today.y, today.m, today.d)))
            .on_month(cx.listener(move |this, delta: &i32, _, cx| {
                if let Some(month) = NaiveDate::from_ymd_opt(view.0, view.1, 1).and_then(|month| {
                    if *delta < 0 {
                        month.checked_sub_months(Months::new(1))
                    } else {
                        month.checked_add_months(Months::new(1))
                    }
                }) {
                    this.message_search.calendar_month = Some((month.year(), month.month()).clamp(min, max));
                    cx.notify();
                }
            }))
            .on_jump(cx.listener(move |this, target: &(i32, u32), _, cx| {
                this.message_search.calendar_month = Some((*target).clamp(min, max));
                cx.notify();
            }))
            .on_select(cx.listener(move |this, date: &CalendarDate, window, cx| {
                let Some(midnight) = NaiveDate::from_ymd_opt(date.year, date.month, date.day)
                    .and_then(|date| date.and_hms_opt(0, 0, 0))
                    .and_then(|date| date.and_local_timezone(chrono::Local).earliest())
                else {
                    return;
                };
                let input = this.message_search.search_input.clone();
                let text = input.read(cx).text();
                let prefix = active_filter(text)
                    .map_or("", |(_, start, _)| &text[..start])
                    .to_owned();
                input.read(cx).focus(window);
                this.select_search_filter(
                    SelectedSearchFilter {
                        value: format!("{kind}:{}", midnight.timestamp_millis()),
                        label: dates::label(
                            Ymd {
                                y: date.year,
                                m: date.month,
                                d: date.day,
                            },
                            DateStyle::Medium,
                        ),
                        icon: DATE_ICON,
                        color: ink,
                    },
                    &prefix,
                    cx,
                );
            }));
        div()
            .id("message-search-calendar")
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .px(px(12.0))
                    .pt(px(8.0))
                    .pb(px(6.0))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_muted())
                    .child(tr(if kind == "before" {
                        "search.headerBeforeDate"
                    } else {
                        "search.headerAfterDate"
                    })),
            )
            .child(calendar)
            .into_any_element()
    }

    fn search_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let list_state = self.message_search.search_list.clone();
        let list = gpui::list(list_state.clone(), move |index, _, cx| {
            view.update(cx, |view, cx| {
                let Some(Fetch::Ready(results)) = &view.message_search.search else {
                    return div().into_any_element();
                };
                match results.messages.get(index) {
                    Some(result) if !view.search_row_allowed(&result.message) => div().into_any_element(),
                    Some(result) => {
                        let active = view.message_search.active_result == Some(index);
                        let result = result.clone();
                        div()
                            .px(px(8.0))
                            .pt(px(if index == 0 { 8.0 } else { 6.0 }))
                            .child(view.search_result_card(result, active, cx))
                            .into_any_element()
                    }
                    None if results.next_offset.is_some() => view.search_more_row(cx),
                    None => div().into_any_element(),
                }
            })
        })
        .flex_1()
        .min_h_0();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(list)
            .child(crate::ui::scrollbar(
                "search-results-scrollbar",
                crate::ui::ScrollMetrics::from_list(&list_state),
                crate::ui::ScrollTarget::List(list_state),
            ))
            .into_any_element()
    }

    fn search_more_row(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .px(px(8.0))
            .pt(px(6.0))
            .pb(px(12.0))
            .child(if self.message_search.loading_more {
                div()
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::ui::spinner("search-more-spinner", 16.0, Theme::accent_primary()))
                    .into_any_element()
            } else {
                div()
                    .id("search-load-more")
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .text_center()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(Theme::text_secondary())
                    .bg(alpha(Theme::surface_overlay(), 0.3))
                    .hover(|row| row.bg(alpha(Theme::surface_overlay(), 0.5)))
                    .cursor_pointer()
                    .child(tr("search.loadMore"))
                    .on_click(cx.listener(|this, _, _, cx| this.search_more(cx)))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn search_result_card(&mut self, result: SearchResultItem, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let message = &result.message;
        let jump_id = message.id.clone();
        let channel_id = message.channel_id.clone();
        let channel = self.search_channel_name(&channel_id);
        let header = div()
            .px(px(10.0))
            .py(px(6.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(4.0))
            .bg(alpha(Theme::surface_overlay(), 0.25))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(icon("icons/search-channel.svg", 14.0, Theme::text_muted()).flex_none())
                    .child(
                        div()
                            .truncate()
                            .min_w_0()
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_secondary())
                            .child(channel),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .opacity(0.0)
                    .group_hover("search-result", |label| label.opacity(1.0))
                    .text_size(px(10.0))
                    .text_color(Theme::text_muted())
                    .child(tr("search.jumpToMessage"))
                    .child(icon("icons/lucide-arrow-right.svg", 10.0, Theme::text_muted())),
            );
        let rows = result
            .before
            .iter()
            .map(|message| (message, false))
            .chain(std::iter::once((message, true)))
            .chain(result.after.iter().map(|message| (message, false)))
            .enumerate()
            .map(|(index, (row, highlighted))| self.search_message_preview(row, &jump_id, index, highlighted, cx))
            .collect::<Vec<_>>();
        div()
            .id(SharedString::from(format!("search-row-{jump_id}")))
            .debug_selector(|| format!("search-result-{jump_id}"))
            .group("search-result")
            .rounded(px(8.0))
            .overflow_hidden()
            .border_1()
            .cursor_pointer()
            .border_color(if active {
                alpha(Theme::accent_primary(), 0.6)
            } else {
                alpha(Theme::border_default(), 0.4)
            })
            .bg(if active {
                alpha(Theme::accent_primary(), 0.08)
            } else {
                alpha(Theme::surface_overlay(), 0.25)
            })
            .when(!active, |card| {
                card.hover(|card| {
                    card.border_color(alpha(Theme::border_default(), 0.7))
                        .bg(alpha(Theme::surface_overlay(), 0.7))
                })
            })
            .child(header)
            .children(rows)
            .on_click(
                cx.listener(move |this, _, window, cx| this.open_search_result(&channel_id, &jump_id, window, cx)),
            )
            .into_any_element()
    }

    fn search_channel_name(&self, id: &str) -> String {
        let scan = |groups: &[crate::app_api::ChannelCategory]| {
            groups
                .iter()
                .flat_map(|group| &group.channels)
                .find(|channel| channel.id == id)
                .map(|channel| channel.name.clone())
        };
        let local = self.server.as_ref().and_then(|state| match &state.channels {
            Fetch::Ready(groups) => scan(groups),
            _ => None,
        });
        local
            .or_else(|| {
                let guild = self.message_search.scope.as_ref()?.0.as_deref()?;
                self.channel_sync
                    .list(guild)
                    .and_then(|groups| scan(groups))
                    .or_else(|| self.known_channels(guild).and_then(|groups| scan(&groups)))
            })
            .unwrap_or_else(|| tr("mention.unknownChannel").to_owned())
    }

    fn search_message_preview(
        &mut self,
        message: &SearchMessage,
        result_id: &str,
        index: usize,
        highlighted: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.search_row_allowed(message) {
            return div().into_any_element();
        }
        let author = &message.author;
        let name = author
            .display_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .or_else(|| (!author.username.is_empty()).then_some(author.username.as_str()))
            .unwrap_or("?");
        let avatar = self.avatar(author.avatar_url.as_deref(), name, 20.0, 9.0, cx);
        let avatar = crate::profile_effects::avatar(author.id, 20., avatar, false);
        let time = chrono::DateTime::parse_from_rfc3339(&message.created_at)
            .ok()
            .map(|time| dates::date_time(&time.with_timezone(&chrono::Local), DateStyle::Medium))
            .unwrap_or_default();
        let key = format!("search-preview-{result_id}-{index}");
        let ink = if highlighted {
            Theme::text_secondary()
        } else {
            Theme::text_muted()
        };
        let mut body = div().min_w_0().flex_1().flex().flex_col().child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.0))
                        .line_height(px(15.0))
                        .font(inter(FontWeight::SEMIBOLD))
                        .text_color(if highlighted {
                            Theme::text_primary()
                        } else {
                            Theme::text_tertiary()
                        })
                        .child(crate::name_style::name(
                            Some(author.id).filter(|id| *id > 0),
                            name.to_owned(),
                        )),
                )
                .when(message.r#type != "webhook" && (author.is_bot == Some(true) || message.r#type == "bot"), |line| {
                    line.children(self.bot_name_mark(author.id, &key, 12.0, cx)).child(
                        div()
                            .flex_none()
                            .rounded(px(3.0))
                            .px(px(4.0))
                            .text_size(px(10.0))
                            .line_height(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(tw::blue_400())
                            .bg(alpha(tw::blue_400(), 0.15))
                            .child("BOT"),
                    )
                })
                .when(message.is_pinned == Some(true), |line| {
                    line.child(icon("icons/solar-pin-bold-duotone.svg", 12.0, alpha(tw::amber_400(), 0.7)).flex_none())
                })
                .child(
                    div()
                        .flex_none()
                        .text_size(px(10.0))
                        .line_height(px(14.0))
                        .text_color(Theme::text_muted())
                        .child(time),
                ),
        );
        if let Some(label) = match message.r#type.as_str() {
            "poll" => Some(tr("search.poll")),
            "forward" => Some(tr("search.forwarded")),
            _ => None,
        } {
            body = body.child(
                div()
                    .text_size(px(11.0))
                    .italic()
                    .text_color(Theme::text_muted())
                    .child(label),
            );
        }
        let forwarded = message.forwarded_from.as_ref();
        let content = if message.content.is_empty() {
            forwarded
                .and_then(|message| message.content.as_deref())
                .unwrap_or_default()
        } else {
            message.content.as_str()
        };
        let attachments = message
            .attachments
            .as_deref()
            .or_else(|| forwarded.and_then(|message| message.attachments.as_deref()))
            .unwrap_or_default();
        let embeds = message.embeds.as_deref().unwrap_or_default();
        if !content.is_empty() {
            let lines = if highlighted { 4 } else { 1 };
            let mentions = message
                .mentions
                .as_ref()
                .and_then(|mentions| serde_json::to_value(mentions).ok())
                .map(|raw| text::mentions_of(&raw))
                .unwrap_or_default();
            body = body.child(text::search_preview(self, cx, &key, content, &mentions, ink, lines));
        } else if attachments.is_empty() && embeds.is_empty() && message.r#type != "poll" {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .italic()
                    .text_color(ink)
                    .child(tr("search.media")),
            );
        }
        if highlighted {
            for (index, embed) in embeds.iter().enumerate() {
                if let Ok(raw) = serde_json::to_value(embed) {
                    body = body.child(self.embed_card(&raw, &format!("{key}-embed-{index}"), true, cx));
                }
            }
            for attachment in attachments
                .iter()
                .filter(|item| item.content_type.starts_with("image/"))
                .take(3)
            {
                let url = &attachment.url;
                if let Some(picture) = self.images.get_fit(url, 260, cx) {
                    let size = picture.size(0);
                    let ratio = size.width.0 as f32 / size.height.0.max(1) as f32;
                    let mut image = div()
                        .relative()
                        .mt(px(6.0))
                        .w_full()
                        .max_h(px(140.0))
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .border_1()
                        .border_color(alpha(Theme::border_default(), 0.3))
                        .child(
                            crate::media::picture(picture, format!("{key}-attachment-{}", attachment.id))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        );
                    image.style().aspect_ratio = Some(ratio);
                    body = body.child(image);
                }
            }
        } else if !attachments.is_empty() {
            body = body.child(
                div()
                    .mt(px(2.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(icon(
                        "icons/solar-paperclip-bold-duotone.svg",
                        12.0,
                        Theme::text_muted(),
                    ))
                    .child(crate::i18n::format(
                        "search.filesCount",
                        &[("count", &attachments.len().to_string())],
                    )),
            );
        }
        div()
            .debug_selector(|| key)
            .px(px(10.0))
            .py(px(4.0))
            .flex()
            .items_start()
            .gap(px(8.0))
            .when(index != 0, |row| {
                row.border_t_1().border_color(alpha(Theme::border_default(), 0.2))
            })
            .when(highlighted, |row| row.bg(alpha(Theme::accent_primary(), 0.07)))
            .child(div().mt(px(2.0)).flex_none().child(avatar))
            .child(body)
            .into_any_element()
    }
}

fn search_keyboard_footer() -> Div {
    let key = || {
        div()
            .size(px(20.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.0))
            .bg(alpha(Theme::surface_overlay(), 0.6))
            .border_1()
            .border_color(alpha(Theme::border_default(), 0.4))
    };
    let ink = Theme::text_tertiary();
    div()
        .flex_none()
        .px(px(12.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .justify_between()
        .border_t_1()
        .border_color(Theme::border_subtle())
        .bg(alpha(Theme::surface_base(), 0.5))
        .text_size(px(11.0))
        .text_color(ink)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(key().child(icon("icons/lucide-arrow-up.svg", 12.0, ink)))
                .child(key().child(icon("icons/lucide-arrow-down.svg", 12.0, ink)))
                .child(div().ml(px(2.0)).child(tr("search.navigate"))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(key().child(icon("icons/search-enter.svg", 12.0, ink)))
                .child(div().ml(px(2.0)).child(tr("search.select"))),
        )
}

fn search_skeletons() -> AnyElement {
    let fill = || div().rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.5));
    div()
        .px(px(8.0))
        .pt(px(8.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .children((0..3).map(|_| {
            div()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(alpha(Theme::surface_overlay(), 0.2))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(fill().size(px(12.0)))
                        .child(fill().w(px(64.0)).h(px(10.0))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(fill().size(px(24.0)).rounded_full())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(fill().w(px(96.0)).h(px(12.0)))
                                .child(fill().w_full().h(px(10.0))),
                        ),
                )
        }))
        .into_any_element()
}

fn search_empty() -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px(px(16.0))
        .text_center()
        .child(
            div()
                .size(px(40.0))
                .rounded(px(12.0))
                .mb(px(8.0))
                .bg(alpha(Theme::surface_overlay(), 0.5))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(SEARCH_ICON, 16.0, Theme::text_muted())),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(Theme::text_tertiary())
                .child(tr("search.noResults")),
        )
        .child(
            div()
                .mt(px(2.0))
                .text_size(px(11.0))
                .text_color(Theme::text_muted())
                .child(tr("search.noResultsHint")),
        )
        .into_any_element()
}

fn search_error(message: String) -> AnyElement {
    div()
        .mx(px(10.0))
        .mt(px(8.0))
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(alpha(Theme::danger(), 0.08))
        .border_1()
        .border_color(alpha(Theme::danger(), 0.15))
        .text_size(px(12.0))
        .text_color(tw::red_400())
        .child(message)
        .into_any_element()
}
