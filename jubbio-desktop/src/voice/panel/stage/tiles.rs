//! StageTiles and StageRequests. Use the measured surface, not the window width:
//! the floating room chat can change the available space independently.
use super::*;
use crate::ui::MenuEntry;

fn speaker_size(width: f32, available: f32, count: usize, strip: bool) -> (f32, f32, f32) {
    let tile = if strip {
        if width >= 768. {
            192.
        } else {
            160.
        }
    } else if count == 1 {
        448.
    } else {
        let cols = if count == 2 || width < 704. {
            2.
        } else if count <= 6 {
            3.
        } else {
            4.
        };
        let max = if count == 2 {
            384.
        } else if count <= 6 {
            288.
        } else {
            240.
        };
        ((available + 12.) / cols - 12.).min(max)
    }
    .min(available)
    .max(1.);
    let (avatar, font) = if strip {
        if width >= 768. {
            (48., 18.)
        } else {
            (40., 16.)
        }
    } else if count == 1 {
        if width >= 544. {
            (112., 36.)
        } else {
            (80., 24.)
        }
    } else if count <= 6 && width >= 544. {
        (if width >= 832. { 80. } else { 64. }, 24.)
    } else if count > 6 && width >= 832. {
        (56., 20.)
    } else {
        (44., 18.)
    };
    (tile, avatar, font)
}
fn cell_width(available: f32, min: f32, gap: f32) -> f32 {
    let cols = ((available + gap) / (min + gap)).floor().max(1.);
    ((available + gap) / cols - gap).floor().max(1.)
}

fn caption(pad: f32) -> gpui::Div {
    div()
        .absolute()
        .bottom(px(pad))
        .left(px(pad))
        .max_w(gpui::relative(0.91))
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(alpha(tw::white(), 0.10))
        .bg(alpha(tw::black(), 0.55))
        .px(px(8.))
        .py(px(4.))
        .text_size(px(12.))
        .line_height(px(16.))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(tw::white())
}
fn count(n: usize, requests: bool) -> gpui::Div {
    div()
        .flex_none()
        .px(px(8.))
        .rounded_full()
        .line_height(px(20.))
        .text_size(px(12.))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .bg(if requests {
            alpha(tw::amber_500(), 0.15)
        } else {
            Theme::surface_overlay()
        })
        .text_color(if requests {
            Theme::text_secondary()
        } else {
            Theme::text_tertiary()
        })
        .child(n.to_string())
}

impl HomeView {
    fn stage_commands(&self, user: &str) -> Vec<(&'static str, &'static str)> {
        let state = &self.voice.snapshot.stage;
        let me = &self.voice.snapshot.identity;
        if user == me || state.stage.is_none() || !state.members.get(me).is_some_and(|p| p.stage_moderator) {
            return vec![];
        }
        let Some(member) = state.members.get(user) else {
            return vec![];
        };
        if member.speaker() {
            vec![("to_audience", "stage.moveToAudience")]
        } else if member.hand_raised_at.is_some() {
            vec![("invite", "stage.approve"), ("cancel_request", "stage.decline")]
        } else {
            vec![("invite", "stage.inviteToSpeak")]
        }
    }

    pub(crate) fn stage_member_picked(&mut self, channel: &str, user: &str, action: &str, cx: &mut Context<Self>) {
        if !self.voice.is_in(channel) {
            return;
        }
        if let Some((command, _)) = self.stage_commands(user).into_iter().find(|(cmd, _)| *cmd == action) {
            self.send_stage(command, Some(user), None, cx);
        }
    }

    fn stage_tile(
        &self,
        card: gpui::Div,
        person: &Tile,
        moderator: bool,
        speaker: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let user = person.user_id.clone();
        let key = format!("stage-user-{user}");
        let can_manage = moderator && !person.mine;
        let user_menu = user.clone();
        use crate::ui::GifHover;
        card.id(SharedString::from(key.clone())).gif_hover(key.clone())
            .debug_selector(move || key.clone())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    this.open_voice_tile_menu(user_menu.clone(), false, event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .when(can_manage, |d| {
                d.group("stage-tile")
                    .cursor_pointer()
                    .when(speaker, |d| {
                        d.child(
                            center(28.)
                                .absolute()
                                .top(px(8.))
                                .right(px(8.))
                                .rounded(px(8.))
                                .bg(alpha(tw::black(), 0.55))
                                .opacity(0.)
                                .group_hover("stage-tile", |s| s.opacity(1.))
                                .child(icon("icons/solar-menu-dots-bold.svg", 16., tw::white())),
                        )
                    })
                    .when(!speaker, |d| d.hover(|s| s.bg(Theme::interactive_hover())))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let Some(channel) = this.voice.channel_id.clone() else {
                            return;
                        };
                        let entries: Vec<_> = this
                            .stage_commands(&user)
                            .into_iter()
                            .map(|(action, label)| MenuEntry::item(action, tr(label)))
                            .collect();
                        if !entries.is_empty() {
                            this.show_menu(
                                crate::menus::Owner::StageMember(channel, user.clone()),
                                entries,
                                Vec::new(),
                                window.mouse_position(),
                                window,
                                cx,
                            );
                        }
                    }))
            })
            .into_any_element()
    }

    pub(super) fn stage_screen(&mut self, tile: &Tile, available: f32, cx: &mut Context<Self>) -> gpui::Div {
        let width = available.min(self.viewport_h * 0.48 * 16. / 9.);
        let mut screen = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(width * 9. / 16.))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(tw::black())
            .shadow_lg();
        if let Some(frame) = tile.frame.clone() {
            screen = screen.child(
                img(frame)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(12.))
                    .object_fit(ObjectFit::Contain),
            );
        } else {
            // Keep the existing explicit watch action until the remote stream is subscribed.
            screen = screen.child(self.voice_tile(tile, Size::Lg, true, 12., cx));
        }
        div().flex_none().w_full().flex().justify_center().child(
            screen.child(
                caption(10.)
                    .child(icon("icons/solar-screencast-bold.svg", 14., tw::white()))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(crate::i18n::format("stage.sharing", &[("name", &tile.name)])),
                    ),
            ),
        )
    }

    pub(super) fn stage_speaker(
        &mut self,
        tile: &Tile,
        member: &Member,
        moderator: bool,
        available: f32,
        n: usize,
        strip: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (width, avatar, font) = speaker_size(self.stage_width(), available, n, strip);
        let speaking = tile.speaking && !tile.muted;
        let animate = speaking || crate::ui::gif::hovered(&format!("stage-user-{}", tile.user_id));
        let mut card = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(width * 9. / 16.))
            .rounded(px(12.))
            .overflow_hidden()
            .flex()
            .justify_center()
            .items_center()
            .bg(Theme::surface_overlay())
            .when(speaking, |d| d.border_2().border_color(Theme::accent_primary()))
            .when(!speaking, |d| d.border_1().border_color(Theme::border_default()));
        if let Some(frame) = tile.frame.clone() {
            card = card.child(
                img(frame)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(11.)),
            );
        } else {
            // Upsample a tiny crop for the diffuse backdrop without a full-size blur on every voice frame.
            if let Some(image) = tile
                .avatar_url
                .as_deref()
                .and_then(|url| self.images.get_cover(url, 6, 4, cx))
            {
                card = card.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(0.25)
                        .child(img(image).size_full().rounded(px(11.)).object_fit(ObjectFit::Fill)),
                );
            }
            card = card.child(
                center(avatar + 12.)
                    .relative()
                    .rounded_full()
                    .when(self.stage_width() < 544., |d| d.bottom(px(8.)))
                    .when(speaking, |d| {
                        d.bg(Theme::surface_base())
                            .border(px(3.))
                            .border_color(Theme::accent_primary())
                    })
                    .child(crate::profile_effects::avatar(tile.user_id.parse().unwrap_or_default(), avatar, self.voice_avatar(tile.avatar_url.as_deref(), &tile.name, avatar, font, animate, cx), self.voice.prefs.avatar_animation.playing(animate))),
            );
        }
        let label = caption(8.)
            .child(icon(
                if tile.muted {
                    "icons/jubbio-microphone-off.svg"
                } else {
                    "icons/solar-microphone-bold.svg"
                },
                14.,
                if tile.muted { tw::red_400() } else { tw::white() },
            ))
            .child(div().min_w_0().truncate().child(tile.name.clone()))
            .when(member.stage_moderator, |d| {
                d.child(icon("icons/solar-shield-check-bold.svg", 14., tw::pink_400()))
            });
        self.stage_tile(card.child(label), tile, moderator, true, cx)
    }

    pub(super) fn stage_audience(
        &mut self,
        people: &[&Tile],
        room: &RoomState,
        moderator: bool,
        available: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let width = cell_width(available, 88., 4.);
        let mut grid = div().w_full().flex().flex_wrap().gap(px(4.));
        for person in people {
            let member = &room.members[&person.user_id];
            let raised = member.hand_raised_at.is_some();
            let animate = crate::ui::gif::hovered(&format!("stage-user-{}", person.user_id));
            let face = center(52.)
                .relative()
                .rounded_full()
                .when(raised, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset(px(-4.))
                            .rounded_full()
                            .border_2()
                            .border_color(tw::amber_400()),
                    )
                })
                .child(crate::profile_effects::avatar(person.user_id.parse().unwrap_or_default(), 52., self.voice_avatar(person.avatar_url.as_deref(), &person.name, 52., 18., animate, cx), self.voice.prefs.avatar_animation.playing(animate)))
                .when(raised, |d| {
                    d.child(
                        center(22.)
                            .absolute()
                            .right(px(-4.))
                            .bottom(px(-4.))
                            .rounded_full()
                            .bg(tw::amber_400())
                            .border_2()
                            .border_color(Theme::surface_raised())
                            .child(icon("icons/solar-hand-shake-bold-duotone.svg", 14., tw::black())),
                    )
                });
            let label = div()
                .flex()
                .w_full()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .text_size(px(12.))
                .line_height(px(16.))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(div().min_w_0().truncate().child(person.name.clone()))
                .when(member.stage_moderator, |d| {
                    d.child(icon("icons/solar-shield-check-bold.svg", 12., tw::pink_500()))
                });
            let card = div()
                .w(px(width))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .rounded(px(12.))
                .px(px(4.))
                .py(px(8.))
                .child(face)
                .child(label);
            grid = grid.child(self.stage_tile(card, person, moderator, false, cx));
        }
        div()
            .flex_none()
            .w_full()
            .child(
                div()
                    .mb(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .pt(px(16.))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(tr("stage.audience"))
                    .child(count(people.len(), false)),
            )
            .when(people.is_empty(), |d| {
                d.child(
                    div()
                        .py(px(12.))
                        .text_color(Theme::text_muted())
                        .child(tr("stage.noAudience")),
                )
            })
            .child(grid)
    }

    pub(super) fn stage_requests(&mut self, requests: &[&Tile], available: f32, cx: &mut Context<Self>) -> gpui::Div {
        let width = cell_width(available - 26., 264., 8.);
        let mut list = div()
            .id("stage-request-list")
            .max_h(px(240.))
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap(px(8.));
        for person in requests {
            let user = person.user_id.clone();
            let target = user.clone();
            let key = format!("stage-approve-{user}");
            list = list.child(
                div()
                    .w(px(width))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(8.))
                    .bg(Theme::surface_overlay())
                    .p(px(8.))
                    .child(crate::profile_effects::avatar(person.user_id.parse().unwrap_or_default(), 32., self.avatar(person.avatar_url.as_deref(), &person.name, 32., 14., cx), false))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(person.name.clone()),
                    )
                    .child(
                        div()
                            .id(SharedString::from(key.clone()))
                            .debug_selector(move || key.clone())
                            .cursor_pointer()
                            .h(px(32.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .px(px(12.))
                            .rounded(px(8.))
                            .text_size(px(12.))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .bg(Theme::accent_primary())
                            .text_color(Theme::text_on_accent())
                            .hover(|s| s.bg(Theme::accent_primary_hover()))
                            .child(tr("stage.approve"))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.send_stage("invite", Some(&target), None, cx)),
                            ),
                    )
                    .child(
                        center(32.)
                            .id(SharedString::from(format!("stage-reject-{user}")))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|s| s.bg(alpha(tw::red_500(), 0.15)))
                            .child(icon("icons/lucide-x.svg", 16., Theme::text_tertiary()))
                            .simple_tooltip(format!("stage-decline-{user}"), tr("stage.decline"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send_stage("cancel_request", Some(&user), None, cx)
                            })),
                    ),
            );
        }
        div()
            .w_full()
            .flex_none()
            .rounded(px(12.))
            .border_1()
            .border_color(alpha(tw::amber_500(), 0.2))
            .bg(alpha(tw::amber_500(), 0.05))
            .p(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(4.))
                    .pb(px(10.))
                    .child(icon("icons/solar-hand-shake-bold-duotone.svg", 18., tw::amber_500()))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(Theme::text_primary())
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .child(tr("stage.requests")),
                    )
                    .child(count(requests.len(), true))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("stage-lower-all")
                            .cursor_pointer()
                            .rounded(px(6.))
                            .px(px(8.))
                            .py(px(4.))
                            .text_size(px(12.))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_primary()))
                            .child(tr("stage.lowerAll"))
                            .on_click(cx.listener(|this, _, _, cx| this.send_stage("lower_all", None, None, cx))),
                    ),
            )
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_sizing_follows_surface_breakpoints() {
        assert_eq!(speaker_size(900., 852., 1, false), (448., 112., 36.));
        assert_eq!(speaker_size(900., 852., 2, false).0, 384.);
        assert_eq!(speaker_size(700., 652., 3, false).0, 288.);
        assert_eq!(speaker_size(704., 656., 3, false).0, 632. / 3.);
        assert_eq!(speaker_size(900., 852., 8, false).0, 204.);
        assert_eq!(speaker_size(700., 652., 2, true), (160., 40., 16.));
        assert_eq!(speaker_size(768., 720., 1, true), (192., 48., 18.));
        assert_eq!(cell_width(180., 88., 4.), 88.);
        assert_eq!(cell_width(200., 264., 8.), 200.);
    }
}
