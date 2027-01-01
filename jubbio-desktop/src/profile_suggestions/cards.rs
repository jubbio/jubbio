use super::*;
use crate::theme::{alpha, inter, mix};
use crate::ui::icon;
use chrono::Datelike;
use gpui::{FontWeight, rgb};

const HISTORY_PREVIEW: usize = 3;

#[derive(Default)]
pub(crate) struct ProfileSections {
    pub(crate) last_seen: Option<&'static str>,
    pub(crate) showcase: Option<AnyElement>,
    pub(crate) sites: Vec<PublicSite>,
    pub(crate) created: Option<String>,
}

pub(super) struct Slot {
    scope: Scope,
    request: u64,
    pending: bool,
    next: Instant,
    card: Option<Card>,
}

fn caption(text: impl Into<SharedString>, color: gpui::Rgba) -> gpui::Div {
    div()
        .min_w_0()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .whitespace_normal()
        .text_color(color)
        .child(text.into())
}

fn activity_row(kind: ActivityKind, title: &str, palette: &Palette) -> gpui::Div {
    let (path, tint, label) = match kind {
        ActivityKind::Playing => ("icons/solar-gamepad-bold.svg", rgb(0x8b5cf6), "discover.categoryKeys.GAMING"),
        ActivityKind::Listening => ("icons/solar-music-note-bold.svg", rgb(0x10b981), "discover.categoryKeys.MUSIC"),
    };
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(px(10.0))
        .font(inter(FontWeight::MEDIUM))
        .line_height(px(18.0))
        .child(
            div()
                .flex_none()
                .size(px(28.0))
                .rounded(px(8.0))
                .bg(alpha(tint, 0.15))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(path, 17.0, mix(tint, palette.ink, 0.35))),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_size(px(13.0))
                .text_color(palette.ink)
                .child(title.to_owned()),
        )
        .child(
            div()
                .max_w(gpui::relative(0.4))
                .truncate()
                .text_size(px(11.0))
                .text_color(palette.tertiary())
                .child(tr(label)),
        )
}

fn account_date(date: chrono::NaiveDate) -> String {
    crate::dates::label(
        crate::dates::Ymd {
            y: date.year(),
            m: date.month(),
            d: date.day(),
        },
        crate::dates::DateStyle::Medium,
    )
}

impl HomeView {
    fn card_scope(&self, target: i64) -> Option<Scope> {
        if !self.profile_online() {
            return None;
        }
        Some(Scope {
            target,
            viewer: self.data()?.me.id,
            generation: self.realtime.generation,
        })
    }

    fn profile_card_visible(&self, target: i64) -> bool {
        self.profile_modal.as_ref().is_some_and(|s| s.user_id == target)
            || self.user_popover.as_ref().is_some_and(|s| s.user_id == target)
            || (self.dm_profile_open
                && !self.search_visible()
                && self.dm.as_ref().is_some_and(|s| s.profile.user_id == target))
    }

    pub(crate) fn forget_profile_card(&mut self, target: i64) {
        self.profile_suggestions.cards.remove(&target);
    }

    // Timers only request a redraw. Only an actual rendered panel can issue the next request.
    fn wake_card(&mut self, scope: Scope, after: Duration, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            let _ = this.update(cx, |this, cx| {
                if this.card_scope(scope.target) == Some(scope)
                    && this.profile_card_visible(scope.target)
                    && this.profile_suggestions.cards.contains_key(&scope.target)
                {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // Tick only for the currently displayed response. A new request or hidden
    // profile invalidates the loop without extending its lease or polling faster.
    fn tick_game(&self, scope: Scope, request: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep = this.update(cx, |this, cx| {
                    let current = this
                        .profile_suggestions
                        .cards
                        .get(&scope.target)
                        .filter(|s| s.request == request && s.scope == scope)
                        .and_then(|s| s.card.as_ref())
                        .is_some_and(|c| c.started.elapsed() < c.game_lifetime());
                    if current
                        && this.profile_card_visible(scope.target)
                        && this.card_scope(scope.target) == Some(scope)
                    {
                        cx.notify();
                        return true;
                    }
                    false
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn current_card(&mut self, target: i64, cx: &mut Context<Self>) -> Option<Card> {
        let scope = self.card_scope(target)?;
        if !accepts(
            scope,
            Some(scope),
            self.profile_blocked(target),
            self.profile_card_visible(target),
        ) {
            self.forget_profile_card(target);
            return None;
        }
        let dm = self.dm.as_ref().map(|s| s.profile.user_id);
        let modal = self.profile_modal.as_ref().map(|s| s.user_id);
        let popover = self.user_popover.as_ref().map(|s| s.user_id);
        self.profile_suggestions.cards.retain(|id, slot| {
            (Some(*id) == dm || Some(*id) == modal || Some(*id) == popover)
                && slot.scope.viewer == scope.viewer
                && slot.scope.generation == scope.generation
        });
        let started = Instant::now();
        if let Some(slot) = self.profile_suggestions.cards.get(&target) {
            if slot.pending || slot.next > started {
                return slot.card.clone();
            }
        }
        let request = self.profile_suggestions.next();
        let slot = self.profile_suggestions.cards.entry(target).or_insert_with(|| Slot {
            scope,
            request,
            pending: false,
            next: started,
            card: None,
        });
        slot.request = request;
        slot.pending = true;
        let previous = slot.card.clone();
        self.run_in_background(
            move |api| {
                api.silent_json::<Value>(Method::GET, &format!("/api/v1/auth/users/{target}/profile-card"), None)
            },
            move |this, result, cx| {
                if !accepts(
                    scope,
                    this.card_scope(target),
                    this.profile_blocked(target),
                    this.profile_card_visible(target),
                ) {
                    if this
                        .profile_suggestions
                        .cards
                        .get(&target)
                        .is_some_and(|slot| slot.scope == scope && slot.request == request)
                    {
                        this.forget_profile_card(target);
                    }
                    return;
                }
                let Some(slot) = this
                    .profile_suggestions
                    .cards
                    .get_mut(&target)
                    .filter(|s| s.request == request)
                else {
                    return;
                };
                slot.pending = false;
                slot.card = result.ok().and_then(|v| Card::read(started, v));
                let now = Instant::now();
                let elapsed = now.duration_since(started);
                let refresh = slot.card.as_ref().map_or(NORMAL, |card| card.refresh_in(elapsed));
                let game = slot.card.as_ref().map_or(Duration::ZERO, Card::game_lifetime);
                slot.next = now + refresh;
                this.wake_card(scope, refresh, cx);
                if game > elapsed { this.tick_game(scope, request, cx); }
                // A stalled or failed request never extends the original disclosure window.
                if refresh <= REFRESH && elapsed < FRESH {
                    this.wake_card(scope, FRESH - elapsed, cx);
                    if game > elapsed && game < FRESH {
                        this.wake_card(scope, game - elapsed, cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        previous
    }

    pub(crate) fn popover_card_details(
        &mut self,
        target: i64,
        friend: bool,
        offline: bool,
        show_date: bool,
        cx: &mut Context<Self>,
    ) -> (Option<&'static str>, Option<String>) {
        if !show_date && (!friend || !offline) {
            return (None, None);
        }
        let Some(card) = self.current_card(target, cx) else { return (None, None) };
        (card.seen(Instant::now(), friend, offline), show_date.then(|| account_date(card.date)))
    }

    pub(crate) fn profile_account_date(raw: &str) -> Option<String> {
        joined_day(raw).map(account_date)
    }

    pub(crate) fn profile_sections(
        &mut self,
        person: &crate::app_api::DMParticipant,
        palette: &Palette,
        surface: ProfileSurface,
        cx: &mut Context<Self>,
    ) -> ProfileSections {
        if person.is_bot == Some(true) || !self.profile_card_allowed(person) {
            self.forget_profile_card(person.user_id);
            return ProfileSections::default();
        }
        let Some(card) = self.current_card(person.user_id, cx) else {
            return ProfileSections::default();
        };
        let id = person.user_id;
        let friend = self.data().is_some_and(|data| {
            data.friends.iter().any(|f| f.friend_id == id && !f.is_blocked && !f.is_blocked_by)
        });
        let status = self
            .stores
            .presence
            .get(&id.to_string())
            .and_then(|v| v["status"].as_str())
            .or_else(|| person.presence.as_ref().map(|p| p.status.as_str()));
        let offline = matches!(status, None | Some("offline"));
        let active = matches!(status, Some("online" | "idle" | "dnd" | "streaming" | "mobile"));
        ProfileSections {
            last_seen: card.seen(Instant::now(), friend, offline),
            showcase: self.profile_showcase(active, status != Some("invisible"), palette, &card, surface, cx),
            sites: sites::public_sites(&card),
            created: Some(account_date(card.date)),
        }
    }

    pub(crate) fn profile_card_allowed(&self, person: &crate::app_api::DMParticipant) -> bool {
        ![person.is_blocked, person.is_blocked_by, person.is_blocked_by_me, person.is_blocking_me]
            .contains(&Some(true))
            && !self.profile_blocked(person.user_id)
            && !self.data().is_some_and(|data| {
                data.friends.iter().any(|f| f.friend_id == person.user_id && f.is_blocked_by)
            })
    }

    pub(crate) fn profile_header_status(
        &mut self,
        person: &crate::app_api::DMParticipant,
        offline: bool,
        last_seen: Option<&'static str>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.profile_card_allowed(person) {
            return None;
        }
        let background = palette.status_background();
        if !offline {
            let custom = person.custom_status.as_ref();
            if !crate::profile_store::has_status_text(custom) {
                return None;
            }
            return Some(self.profile_status_bubble(
                crate::user_settings_profile_preview::StatusSurface::ReadOnly,
                custom,
                None,
                background,
                palette.themed,
                cx,
            ));
        }
        let key = last_seen?;
        let tint = rgb(0x818cf8);
        let ink = if palette.themed {
            rgb(0xffffff)
        } else {
            Theme::text_secondary()
        };
        Some(
            div()
                .id("profile-last-seen")
                .debug_selector(|| "profile-last-seen".into())
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .pl(px(8.0))
                .pr(px(12.0))
                .py(px(6.0))
                .rounded(px(12.0))
                .bg(background)
                .border_1()
                .border_color(alpha(tint, 0.20))
                .child(
                    div()
                        .flex_none()
                        .size(px(24.0))
                        .rounded_full()
                        .bg(alpha(tint, 0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            "icons/solar-clock-circle-linear.svg",
                            16.0,
                            alpha(mix(tint, ink, 0.45), 0.8),
                        )),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .font(inter(FontWeight::MEDIUM))
                        .child(
                            caption(tr("profileShare.lastSeenTitle"), alpha(ink, 0.65))
                                .text_size(px(10.0))
                                .line_height(px(13.0)),
                        )
                        .child(
                            caption(tr(key), alpha(ink, 0.8))
                                .text_size(px(12.0))
                                .line_height(px(16.0)),
                        ),
                )
                .into_any_element(),
        )
    }

    fn launcher_activity_card(
        &self,
        game: &Value,
        palette: &Palette,
        surface: ProfileSurface,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use crate::ui::tooltip::SimpleTooltip;
        let title = game["title"].as_str()?;
        let publisher = game["publisher"].as_str()?;
        let mode = game["mode"].as_str()?;
        let state = game["state"].as_str()?;
        let rich = &game["rich"];
        let prefix = match surface {
            ProfileSurface::Dm => "dm-activity",
            ProfileSurface::Modal => "modal-activity",
        };
        let body = palette.soft_body();
        let art = |field: &str| -> Option<SharedString> {
            let path = rich[field].as_str()?;
            let rest = path.strip_prefix("/api/v1/applications/")?;
            let (id, rev) = rest.split_once("/activity-assets/")?;
            if id.is_empty()
                || !id.bytes().all(|c| c.is_ascii_digit())
                || rev.len() != 36
                || !rev.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
            {
                return None;
            }
            Some(format!("{}{path}", crate::api::base_url()).into())
        };
        let white = rgb(0xffffff);
        let shade = rgb(0x15161f);
        let party = rich["party"]["size"]
            .as_u64()
            .zip(rich["party"]["max"].as_u64());
        let full = party.is_some_and(|(size, max)| size >= max);
        let join = rich["joinUrl"]
            .as_str()
            .filter(|url| !full && url.starts_with("https://"));
        let links: Vec<_> = rich["buttons"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|link| {
                let url = link["url"].as_str().filter(|s| s.starts_with("https://"))?;
                Some((link["label"].as_str()?, url))
            })
            .take(2)
            .collect();
        let has_actions = join.is_some() || !links.is_empty();
        let bottom = if has_actions { px(0.0) } else { px(15.0) };
        let mut scene = div()
            .relative()
            .min_w_0()
            .overflow_hidden()
            .bg(shade)
            .rounded_tl(px(15.0))
            .rounded_tr(px(15.0))
            .rounded_bl(bottom)
            .rounded_br(bottom);
        if let Some(url) = art("largeImage") {
            let key = format!("{prefix}-cover");
            let framing = || {
                div()
                    .absolute()
                    .inset_0()
                    .rounded_tr(px(15.0))
                    .rounded_br(bottom)
            };
            scene = scene.child(
                div()
                    .id(SharedString::from(key.clone()))
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(gpui::relative(0.56))
                    .overflow_hidden()
                    .simple_tooltip(key, rich["largeText"].as_str().unwrap_or(title).to_owned())
                    .child(
                        gpui::img(url)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(gpui::ObjectFit::Cover)
                            .rounded_tr(px(15.0))
                            .rounded_br(bottom),
                    )
                    .child(framing().bg(gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(shade, 0.14),
                        gpui::linear_color_stop(alpha(shade, 0.0), 0.83),
                    )))
                    .child(framing().bg(gpui::linear_gradient(
                        180.0,
                        gpui::linear_color_stop(alpha(rgb(0x080a13), 0.7), 0.0),
                        gpui::linear_color_stop(alpha(rgb(0x080a13), 0.0), 0.42),
                    ))),
            );
        } else {
            scene = scene.child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(gpui::relative(0.4))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_tr(px(15.0))
                    .rounded_br(bottom)
                    .bg(gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(alpha(palette.accent(), 0.0), 0.0),
                        gpui::linear_color_stop(alpha(palette.accent(), 0.1), 1.0),
                    ))
                    .child(icon(
                        "icons/solar-gamepad-bold-duotone.svg",
                        64.0,
                        alpha(white, 0.15),
                    )),
            );
        }
        let mut stats = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .text_size(px(11.0))
            .line_height(px(16.0))
            .font(inter(FontWeight::SEMIBOLD))
            .text_color(white);
        if let Some(start) = game["startedAt"].as_i64() {
            let now = chrono::Utc::now().timestamp();
            let end = rich["endsAt"].as_i64();
            let s = end
                .map_or_else(|| now.saturating_sub(start), |e| e.saturating_sub(now))
                .max(0);
            let timer = if s >= 3600 {
                format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
            } else {
                format!("{:02}:{:02}", s / 60, s % 60)
            };
            let green = rgb(0x6ee7b7);
            let glyph = if end.is_some() {
                "icons/solar-hourglass-bold.svg"
            } else {
                "icons/solar-stopwatch-bold-duotone.svg"
            };
            stats = stats
                .child(icon(glyph, 14.0, green))
                .child(div().text_color(green).child(timer));
        }
        if let Some((size, max)) = party {
            if game["startedAt"].is_i64() {
                stats = stats.child(
                    div()
                        .mx(px(6.0))
                        .h(px(16.0))
                        .w(px(1.0))
                        .bg(alpha(white, 0.2)),
                );
            }
            stats = stats
                .child(icon(
                    "icons/solar-users-group-rounded-bold.svg",
                    14.0,
                    alpha(white, 0.8),
                ))
                .child(format!("{size}/{max}"));
        }
        let mut details = div()
            .relative()
            .flex()
            .flex_col()
            .min_w_0()
            .px(px(14.0))
            .py(px(12.0))
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(6.0))
                    .w(gpui::relative(0.88))
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .font(inter(FontWeight::MEDIUM))
                    .child(icon("icons/solar-gamepad-bold.svg", 16.0, rgb(0xbef264)))
                    .child(
                        div()
                            .flex_none()
                            .max_w(gpui::relative(0.62))
                            .truncate()
                            .text_color(alpha(white, 0.95))
                            .child(tr("settings.currentlyPlaying")),
                    )
                    .child(div().text_color(alpha(white, 0.4)).child("·"))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(alpha(white, 0.8))
                            .child(publisher.to_owned()),
                    ),
            )
            .child(
                div()
                    .mt(px(12.0))
                    .w(gpui::relative(0.65))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .truncate()
                            .font(inter(FontWeight::BOLD))
                            .text_color(white)
                            .text_size(px(17.0))
                            .line_height(px(22.0))
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .font(inter(FontWeight::MEDIUM))
                            .text_color(alpha(white, 0.85))
                            .child(format!("{mode} · {state}")),
                    ),
            );
        if game["startedAt"].is_i64() || party.is_some() {
            details = details.child(stats.mt(px(10.0)).pr(px(36.0)).flex_wrap());
        }
        scene = scene.child(details);
        if let Some(url) = art("smallImage") {
            let key = format!("{prefix}-small");
            scene = scene.child(
                div()
                    .id(SharedString::from(key.clone()))
                    .absolute()
                    .bottom(px(10.0))
                    .right(px(10.0))
                    .size(px(32.0))
                    .rounded_full()
                    .bg(alpha(rgb(0), 0.5))
                    .flex()
                    .items_center()
                    .justify_center()
                    .simple_tooltip(key, rich["smallText"].as_str().unwrap_or(mode).to_owned())
                    .child(
                        gpui::img(url)
                            .size(px(28.0))
                            .rounded_full()
                            .object_fit(gpui::ObjectFit::Cover),
                    ),
            );
        }
        let layer = div()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(16.0))
            .border_1()
            .border_color(palette.line_soft)
            .bg(palette.overlay)
            .child(scene);
        if !has_actions {
            return Some(layer.into_any_element());
        }
        let action = |idx: usize, label: String, url: &str| {
            let key = format!("{prefix}-button-{idx}");
            let dest = url.to_owned();
            let primary = idx == 0;
            let hover = if primary {
                palette.hover_from(palette.accent())
            } else {
                palette.line_soft
            };
            let button = div()
                .id(SharedString::from(key.clone()))
                .flex()
                .min_w_0()
                .items_center()
                .justify_center()
                .h(px(if primary { 34.0 } else { 32.0 }))
                .px(px(8.0))
                .rounded(px(10.0))
                .gap(px(5.0))
                .text_size(px(12.0))
                .font(inter(FontWeight::SEMIBOLD))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .simple_tooltip(key, label.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.confirm_external_url(dest.clone(), cx);
                }));
            let label = div().min_w_0().truncate().child(label);
            if primary {
                button
                    .bg(palette.accent())
                    .text_color(palette.on_accent())
                    .child(icon("icons/solar-play-bold.svg", 14.0, palette.on_accent()))
                    .child(label)
            } else {
                button
                    .flex_1()
                    .border_1()
                    .border_color(palette.line_soft)
                    .bg(palette.inset)
                    .text_color(body)
                    .child(label)
                    .child(icon(
                        "icons/solar-square-arrow-right-up-bold-duotone.svg",
                        14.0,
                        alpha(body, 0.8),
                    ))
            }
        };
        let mut footer = div().min_w_0().flex().flex_col().p(px(10.0)).gap(px(8.0));
        if let Some(url) = join {
            footer = footer.child(action(0, tr("richActivity.join").to_string(), url));
        }
        if !links.is_empty() {
            let mut row = div().min_w_0().flex().gap(px(8.0));
            for (i, (label, url)) in links.into_iter().enumerate() {
                row = row.child(action(i + 1, label.to_owned(), url));
            }
            footer = footer.child(row);
        }
        Some(layer.child(footer).into_any_element())
    }

    fn profile_showcase(
        &self,
        active: bool,
        show_history: bool,
        palette: &Palette,
        card: &Card,
        surface: ProfileSurface,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        let mut items = Vec::<AnyElement>::new();
        if active && now.duration_since(card.started) < card.game_lifetime() {
            if let Some(item) = self.launcher_activity_card(&card.raw["gameActivity"], palette, surface, cx) {
                items.push(item);
            }
        }
        for (field, key, glyph, color) in [
            ("collector", "profileRewards.collector", "icons/solar-medal-ribbons-star-bold-duotone.svg", rgb(0xf59e0b)),
            ("verified", "profileShare.verifiedPerson", "icons/solar-verified-check-bold.svg", rgb(0x0ea5e9)),
        ] {
            if card.raw[field] == true {
                items.push(div().flex().items_center().gap(px(4.)).child(icon(glyph, 16., color))
                    .child(caption(tr(key), color)).into_any_element());
            }
        }
        let history = card.history(now, show_history);
        if !history.is_empty() {
            items.push(self.recent_activities(&history, palette, surface, cx));
        }
        (!items.is_empty()).then(|| {
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(items)
                .into_any_element()
        })
    }

    fn recent_activities(
        &self,
        history: &[(ActivityKind, &str)],
        palette: &Palette,
        surface: ProfileSurface,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, expanded) = match surface {
            ProfileSurface::Dm => ("dm-profile-history", self.dm.as_ref().is_some_and(|s| s.profile.history_expanded)),
            ProfileSurface::Modal => ("pm-history", self.profile_modal.as_ref().is_some_and(|s| s.history_expanded)),
        };
        let count = history.len();
        let shown = if expanded { count } else { count.min(HISTORY_PREVIEW) };
        let heading = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(px(12.0))
            .line_height(px(18.0))
            .font(inter(FontWeight::SEMIBOLD))
            .text_color(palette.ink)
            .child(icon("icons/solar-history-bold-duotone.svg", 16.0, palette.soft))
            .child(tr("profileShare.historyTitle"))
            .child(
                div()
                    .rounded(px(6.0))
                    .px(px(6.0))
                    .bg(palette.overlay)
                    .font(inter(FontWeight::MEDIUM))
                    .text_size(px(11.0))
                    .text_color(palette.soft)
                    .child(count.to_string()),
            );
        let mut list = div()
            .min_w_0()
            .overflow_hidden()
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.line_soft)
            .bg(alpha(palette.inset, 0.5))
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(history[..shown].iter().map(|&(kind, title)| activity_row(kind, title, palette))),
            );
        if count > HISTORY_PREVIEW {
            let (label, arrow) = if expanded {
                ("userDetailsPopover.showLess", "icons/lucide-chevron-up.svg")
            } else {
                ("userDetailsPopover.showMore", "icons/lucide-chevron-down.svg")
            };
            let hover = palette.hover;
            let ink = palette.ink;
            list = list.child(
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .cursor_pointer()
                    .min_h(px(32.0))
                    .px(px(8.0))
                    .border_t_1()
                    .border_color(palette.line_soft)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .text_size(px(12.0))
                    .font(inter(FontWeight::MEDIUM))
                    .text_color(palette.soft)
                    .hover(move |style| style.bg(hover).text_color(ink))
                    .child(tr(label))
                    .child(icon(arrow, 14.0, palette.soft))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        match surface {
                            ProfileSurface::Dm => {
                                if let Some(state) = this.dm.as_mut() {
                                    state.profile.history_expanded = !state.profile.history_expanded;
                                }
                            }
                            ProfileSurface::Modal => {
                                if let Some(state) = this.profile_modal.as_mut() {
                                    state.history_expanded = !state.history_expanded;
                                }
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(heading)
            .child(list)
            .into_any_element()
    }
}

#[cfg(debug_assertions)]
impl HomeView {
    pub(super) fn bench_profile_card(&mut self, target: i64, payload: Value, cx: &mut Context<Self>) {
        let Some(scope) = self.card_scope(target) else { return };
        let started = Instant::now();
        let request = self.profile_suggestions.next();
        self.profile_suggestions.cards.insert(target, Slot {
            scope, request, pending: false, next: started + NORMAL, card: Card::read(started, payload),
        });
        self.wake_card(scope, FRESH, cx);
        cx.notify();
    }
}
