//! The What's new page (React `WhatsNewSettings.tsx`): the release history. The list on the left grouped by
//! month (older pages on demand), the selected release on the right as the post-update notes' timeline, and
//! the switch for opening those notes automatically.
use super::*;
use crate::home::Fetch;
use crate::rest::changelog::{ChangelogEntryData, ChangelogSummaryData};
use gpui::FontWeight;

#[derive(Default)]
pub struct WhatsNewUi {
    pub list: Option<Fetch<Vec<ChangelogSummaryData>>>,
    /// Cursor of the next (older) page; `None` on the last page.
    pub next_before: Option<i64>,
    pub loading_more: bool,
    pub selected: Option<i64>,
    pub entry: Option<Fetch<ChangelogEntryData>>,
}

fn tr(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key))
}

/// `monthLabel`: "Kasım 2026".
fn month_label(stamp: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(stamp)
        .map(|date| crate::dates::date(&date.with_timezone(&chrono::Local), crate::dates::DateStyle::MonthYear))
        .unwrap_or_default()
}

impl HomeView {
    /// `loadList` (and `loadMore` with `before`).
    pub(super) fn settings_fetch_whats_new(&mut self, before: Option<i64>, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let epoch = match self.settings.as_mut() {
            Some(state) => {
                if before.is_some() {
                    state.whats_new_ui.loading_more = true;
                } else {
                    state.whats_new_ui.list = Some(Fetch::Loading);
                }
                state.fetch_epoch
            }
            None => return,
        };
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::changelog::fetch_changelog_history(&api, before)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.settings.as_mut() else { return };
                if state.fetch_epoch != epoch {
                    return;
                }
                let ui = &mut state.whats_new_ui;
                let mut select = None;
                match (result, before) {
                    (Ok(page), None) => {
                        select = ui.selected.or_else(|| page.entries.first().map(|row| row.version));
                        ui.next_before = page.next_before;
                        ui.list = Some(Fetch::Ready(page.entries));
                    }
                    (Ok(page), Some(_)) => {
                        ui.loading_more = false;
                        ui.next_before = page.next_before;
                        if let Some(Fetch::Ready(rows)) = ui.list.as_mut() {
                            rows.extend(page.entries);
                        }
                    }
                    (Err(error), None) => ui.list = Some(Fetch::Failed(error.message)),
                    (Err(_), Some(_)) => ui.loading_more = false,
                }
                if let Some(version) = select {
                    this.whats_new_select(version, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Selects a release and loads it (`loadEntry`).
    fn whats_new_select(&mut self, version: i64, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.settings.as_mut() else { return };
        state.whats_new_ui.selected = Some(version);
        state.whats_new_ui.entry = Some(Fetch::Loading);
        let epoch = state.fetch_epoch;
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::changelog::fetch_changelog_entry(&api, version).map(|response| response.entry)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.settings.as_mut() else { return };
                // a newer selection (or a reopened panel) wins
                if state.fetch_epoch != epoch || state.whats_new_ui.selected != Some(version) {
                    return;
                }
                state.whats_new_ui.entry = Some(match result {
                    Ok(entry) => Fetch::Ready(entry),
                    Err(error) => Fetch::Failed(error.message),
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn settings_whats_new_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let auto_open = self
            .data()
            .is_none_or(|data| data.me.settings["changelog_auto_open"].as_bool() != Some(false));
        let (list, next_before, loading_more, selected, entry) = {
            let ui = &self.settings.as_ref().unwrap().whats_new_ui;
            let list = match &ui.list {
                Some(Fetch::Ready(rows)) => Some(Ok(rows.clone())),
                Some(Fetch::Failed(_)) => Some(Err(())),
                _ => None,
            };
            let entry = match &ui.entry {
                Some(Fetch::Ready(entry)) => Some(Ok(entry.clone())),
                Some(Fetch::Failed(_)) => Some(Err(())),
                _ => None,
            };
            (list, ui.next_before, ui.loading_more, ui.selected, entry)
        };

        let spinner = || div().py(px(64.0)).flex().justify_center().child(crate::ui::spinner("whats-new-spin", 28.0, Theme::accent_primary()));
        let failed = |id: &'static str, retry: Box<dyn Fn(&mut HomeView, &mut Context<HomeView>)>, cx: &mut Context<Self>| {
            div()
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(div().text_size(px(14.0)).text_color(Theme::text_tertiary()).child(tr("changelog.loadFailed")))
                .child(
                    div()
                        .id(id)
                        .h(px(32.0))
                        .px(px(16.0))
                        .flex()
                        .items_center()
                        .rounded(px(8.0))
                        .bg(alpha(Theme::surface_inset(), 0.6))
                        .hover(|s| s.bg(Theme::interactive_muted()))
                        .cursor_pointer()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(tr("changelog.retry"))
                        .on_click(cx.listener(move |this, _, _, cx| retry(this, cx))),
                )
                .into_any_element()
        };

        let switch_row = div()
            .id("whats-new-auto-open")
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .p(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(tr("changelog.showAfterUpdate")),
                    )
                    .child(div().text_size(px(13.0)).text_color(Theme::text_muted()).child(tr("changelog.showAfterUpdateDescription"))),
            )
            .child({
                let listener = cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.set_changelog_auto_open(!auto_open, cx);
                });
                IosSwitch::new("whats-new-auto-open-switch", auto_open).on_toggle(move |e, w, c| listener(e, w, c))
            });

        let mut page = super::page::page().gap(24.0).child(
            crate::ui::SectionHeader::new(tr("changelog.whatsNew"))
                .icon("icons/solar-stars-bold-duotone.svg")
                .description(tr("changelog.historyDescription")),
        );
        page = page.child(switch_row);

        let rows = match list {
            None => return page.child(spinner()).into_any_element(),
            Some(Err(())) => {
                return page
                    .child(failed("whats-new-retry-list", Box::new(|this, cx| this.settings_fetch_whats_new(None, cx)), cx))
                    .into_any_element()
            }
            Some(Ok(rows)) => rows,
        };
        if rows.is_empty() {
            return page
                .child(div().py(px(64.0)).flex().justify_center().text_size(px(14.0)).text_color(Theme::text_tertiary()).child(tr("changelog.empty")))
                .into_any_element();
        }

        // the release list, a heading per month
        let mut nav = crate::ui::ReleaseList::new(
            "whats-new-list",
            rows.iter()
                .map(|row| crate::ui::ReleaseRow {
                    id: row.version,
                    title: SharedString::from(row.title.clone()),
                    month: SharedString::from(month_label(&row.published_at)),
                })
                .collect(),
        )
        .selected(selected)
        .on_select(cx.listener(|this, version: &i64, _, cx| this.whats_new_select(*version, cx)));
        if let Some(before) = next_before {
            nav = nav.more(
                tr("changelog.loadMore"),
                loading_more,
                {
                    let more = cx.listener(move |this, _: &(), _, cx| this.settings_fetch_whats_new(Some(before), cx));
                    move |window: &mut Window, cx: &mut gpui::App| more(&(), window, cx)
                },
            );
        }

        let detail = match entry {
            Some(Ok(entry)) => {
                let key = format!("whats-new-{}", entry.version);
                self.changelog_timeline(&entry, &key, cx)
            }
            Some(Err(())) => failed(
                "whats-new-retry-entry",
                Box::new(move |this, cx| {
                    if let Some(version) = selected {
                        this.whats_new_select(version, cx);
                    }
                }),
                cx,
            ),
            None => spinner().into_any_element(),
        };

        page.child(
            div()
                .flex()
                .gap(px(24.0))
                .min_h(px(420.0))
                .child(nav)
                .child(div().flex_1().min_w_0().child(detail)),
        )
        .into_any_element()
    }
}
