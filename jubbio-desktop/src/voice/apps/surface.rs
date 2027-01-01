//! App surfaces live between the room and its dock. The in-room roster never
//! uses a profile or gateway cache to infer membership.
use super::*;
use gpui::relative;

#[derive(Default)]
struct Person {
    name: String,
    avatar: Option<String>,
}

#[cfg(test)]
#[gpui::test]
fn app_roster_requires_live_peers_in_the_same_activity(cx: &mut gpui::TestAppContext) {
    use crate::voice::engine::{Phase, RemoteMember};
    let view = cx.new(|cx| HomeView::create(cx, false));
    view.update(cx, |home, _| {
        home.voice.guild_id = Some("7".into());
        home.voice.channel_id = Some("10".into());
        let snapshot = &mut home.voice.snapshot;
        snapshot.phase = Phase::Connected;
        snapshot.identity = "1".into();
        snapshot.remote_members = Arc::new(
            ["2", "3", "4"]
                .into_iter()
                .map(|user| {
                    (
                        user.into(),
                        RemoteMember {
                            sid: format!("PA{user}"),
                            name: format!("Guest {user}"),
                            joined_at_ms: 1,
                        },
                    )
                })
                .collect(),
        );
        snapshot.remote_apps = Arc::new(
            [
                ("2".into(), App::Seyir),
                ("3".into(), App::Tuval),
                ("4".into(), App::Seyir),
                ("5".into(), App::Seyir),
            ]
            .into_iter()
            .collect(),
        );
        home.stores.end_voice_session("PA4");
        let viewers = home.app_people(App::Seyir, true);
        assert_eq!(viewers.len(), 2);
        assert_eq!(viewers[1].name, "Guest 2");
        assert_eq!(home.app_people(App::Tuval, true)[1].name, "Guest 3");
        assert_eq!(home.app_people(App::Tuval, false).len(), 1);
        home.voice.snapshot.phase = Phase::Connecting;
        assert_eq!(home.app_people(App::Seyir, true).len(), 1);
    });
}

impl HomeView {
    pub(in crate::voice) fn voice_app_expanded(&self) -> bool {
        #[cfg(debug_assertions)]
        if self.voice.panel.apps.preview_tuval.is_some() {
            return true;
        }
        self.guild_shared.is_some() || self.watch_expanded()
    }

    pub(in crate::voice) fn voice_app_stage(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.voice.status != VoiceStatus::Joined
            || self.voice.guild_id.as_ref().is_none_or(|g| g.starts_with("dm-call-"))
        {
            return None;
        }
        if self.watch_participating() {
            return self.watch_room_surface(cx);
        }
        #[cfg(debug_assertions)]
        if let Some(fixture) = self.voice.panel.apps.preview_tuval.clone() {
            let content = self.tuval_fixture(&fixture, cx);
            let ready = !matches!(fixture.as_str(), "loading" | "error");
            return Some(self.voice_app_surface(App::Tuval, ready, content, cx));
        }
        let content = self.shared_guild_layer(cx)?;
        let ready = self.tuval_ready();
        Some(self.voice_app_surface(App::Tuval, ready, content, cx))
    }

    pub(in crate::voice) fn app_area(&self) -> (f32, f32) {
        let (w, h) = self.voice.panel.viewport;
        if self.voice.panel.fullscreen && (w <= 0. || h <= 0.) {
            return (self.viewport_w, self.viewport_h);
        }
        (
            if w > 0. { w } else { (self.viewport_w - 340.).max(260.) },
            if h > 0. { h } else { (self.viewport_h - 64.).max(180.) },
        )
    }

    pub(in crate::voice) fn voice_app_surface(
        &mut self,
        app: App,
        ready: bool,
        body: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (w, h) = self.app_area();
        let close = div()
            .id("voice-app-close-surface")
            .debug_selector(|| "voice-app-close-surface".into())
            .size(px(40.))
            .flex_none()
            .rounded_full()
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_raised())
            .hover(|s| s.bg(Theme::surface_overlay()))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .child(icon("icons/lucide-x.svg", 20., Theme::text_secondary()))
            .simple_tooltip("voice-app-close-surface-tip", tr("common.close"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.voice.panel.apps.roster = None;
                if app == App::Tuval {
                    if !this.close_tuval_preview(cx) {
                        this.close_shared(cx);
                    }
                } else {
                    this.dismiss_watch(cx);
                }
            }));
        div()
            .id("voice-app-surface")
            .debug_selector(move || format!("voice-app-surface-{}", app.id()))
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .occlude()
            .overflow_hidden()
            .bg(Theme::surface_base())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(super::stage::stage(
                (w, h),
                app == App::Tuval && ready,
                self.voice_app_people(app, ready, w, None, cx),
                close.into_any_element(),
                body,
            ))
            .into_any_element()
    }

    fn app_people(&self, app: App, ready: bool) -> Vec<Person> {
        let local = if cfg!(debug_assertions) && self.voice.guild_id.as_deref() == Some("preview") {
            Person {
                name: "Deniz".into(),
                avatar: None,
            }
        } else {
            self.data()
                .map(|data| Person {
                    name: data.me.display_name.clone().unwrap_or_else(|| data.me.username.clone()),
                    avatar: data.me.avatar_url.clone(),
                })
                .unwrap_or_else(|| Person {
                    name: tr("common.you").to_string(),
                    avatar: None,
                })
        };
        let mut people = vec![local];
        let snapshot = &self.voice.snapshot;
        if !ready || snapshot.phase != super::super::engine::Phase::Connected {
            return people;
        }
        let Some(guild) = self.voice.guild_id.as_deref() else {
            return people;
        };
        let rows = self.stores.voice_states.get(guild);
        for (id, which) in snapshot.remote_apps.iter() {
            let Some(member) = snapshot.remote_members.get(id) else {
                continue;
            };
            if *which != app || self.stores.voice_session_ended(&member.sid) || id == &snapshot.identity {
                continue;
            }
            let row = rows.and_then(|rows| rows.get(id)).filter(|row| {
                crate::gw_stores::voice::channel_id(row).as_ref() == self.voice.channel_id.as_ref()
                    && crate::gw_stores::voice::participant_sid(row).is_none_or(|sid| sid == member.sid)
            });
            let user = self.stores.users.get(id);
            let field = |key: &str| {
                row.and_then(|r| r[key].as_str())
                    .or_else(|| user.and_then(|v| v[key].as_str()))
                    .filter(|v| !v.is_empty())
            };
            let name = field("display_name")
                .or_else(|| field("username"))
                .unwrap_or(if member.name.is_empty() { id } else { &member.name });
            people.push(Person {
                name: name.to_owned(),
                avatar: field("avatar_url").map(str::to_owned),
            });
        }
        people
    }

    pub(in crate::voice) fn voice_app_people(
        &mut self,
        app: App,
        ready: bool,
        width: f32,
        manager: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let people = self.app_people(app, ready);
        let count = crate::i18n::format("dm.participantCount", &[("count", &people.len().to_string())]);
        let tiny = width < 372.;
        let short = width < 820.;
        let open = self.voice.panel.apps.roster == Some(app);
        let mut button = div()
            .id("voice-app-participants")
            .debug_selector(|| "voice-app-participants".into())
            .relative()
            .flex()
            .min_w_0()
            // Preserve a slot for projection even with a translated count.
            .max_w(px(if short { 152. } else { 260. }))
            .flex_none()
            .items_center()
            .h(px(40.))
            .px(px(if tiny { 8. } else { 12. }))
            .gap(px(if tiny { 4. } else { 8. }))
            .rounded_full()
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(if open {
                Theme::surface_overlay()
            } else {
                Theme::surface_raised()
            })
            .hover(|s| s.bg(Theme::surface_overlay()))
            .cursor_pointer()
            .text_size(px(if tiny { 12. } else { 14. }))
            .font_weight(FontWeight::MEDIUM)
            .text_color(Theme::text_primary())
            .child(crate::ui::anchor::probe("voice-app-participants"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.voice.panel.apps.roster = (!open).then_some(app);
                cx.notify();
            }));
        if tiny {
            button = button
                .child(icon(
                    "icons/solar-users-group-rounded-bold-duotone.svg",
                    16.,
                    Theme::text_secondary(),
                ))
                .child(people.len().to_string());
        } else {
            let mut stack = div().flex().flex_none().items_center();
            for (index, person) in people.iter().take(if short { 1 } else { 3 }).enumerate() {
                let face = self.avatar(person.avatar.as_deref(), &person.name, 24., 12., cx);
                stack = stack.child(
                    div()
                        .size(px(28.))
                        .rounded_full()
                        .border_2()
                        .border_color(Theme::surface_raised())
                        .when(index > 0, |d| d.ml(px(-8.)))
                        .child(face),
                );
            }
            button = button.child(stack).child(
                div()
                    .min_w_0()
                    .truncate()
                    .max_w(px(if short { 86. } else { 160. }))
                    .child(if short {
                        count.clone()
                    } else {
                        format!("{} · {count}", app.name())
                    }),
            );
        }
        button = button.child(icon(
            if open {
                "icons/lucide-chevron-up.svg"
            } else {
                "icons/lucide-chevron-down.svg"
            },
            14.,
            Theme::text_tertiary(),
        ));
        let mut root = div().relative().flex_none().child(button);
        if let Some(anchor) = crate::ui::anchor::bounds("voice-app-participants").filter(|_| open) {
            let mut list = div()
                .id("voice-app-participant-list")
                .overflow_y_scroll()
                .max_h(px(320.).min(px((self.viewport_h - 202.).max(56.))))
                .flex()
                .flex_col()
                .min_h_0();
            for (index, person) in people.iter().enumerate() {
                let face = self.avatar(person.avatar.as_deref(), &person.name, 32., 13., cx);
                list = list.child(
                    div()
                        .debug_selector(move || format!("voice-app-participant-{index}"))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(10.))
                        .px(px(8.))
                        .py(px(6.))
                        .text_size(px(14.))
                        .child(face)
                        .child(div().min_w_0().flex_1().truncate().child(person.name.clone()))
                        .when(index == 0, |d| {
                            d.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(Theme::text_tertiary())
                                    .child(tr("common.you")),
                            )
                        }),
                );
            }
            let weak = cx.entity().downgrade();
            let popover = crate::ui::popover(gpui::point(anchor.left(), anchor.bottom() + px(8.)))
                .width(px(256.).min(px((self.viewport_w - 24.).max(150.))))
                .bare()
                .priority(210)
                .on_dismiss(move |window, cx| {
                    if anchor.contains(&window.mouse_position()) {
                        return;
                    }
                    let _ = weak.update(cx, |this, cx| {
                        this.voice.panel.apps.roster = None;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .w_full()
                        .max_h(relative(1.))
                        .flex()
                        .flex_col()
                        .rounded(px(16.))
                        .bg(Theme::surface_raised())
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .shadow_xl()
                        .p(px(6.))
                        .text_color(Theme::text_primary())
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(8.))
                                .px(px(8.))
                                .py(px(10.))
                                .mb(px(4.))
                                .border_b_1()
                                .border_color(Theme::border_subtle())
                                .child(
                                    img(app.image())
                                        .size(px(24.))
                                        .rounded(px(6.))
                                        .object_fit(ObjectFit::Cover),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(app.name())
                                        .children(manager.map(|label| {
                                            div()
                                                .text_size(px(12.))
                                                .font_weight(FontWeight::NORMAL)
                                                .text_color(Theme::text_secondary())
                                                .line_clamp(3)
                                                .child(label)
                                        })),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(Theme::text_secondary())
                                        .child(count),
                                ),
                        )
                        .child(list),
                );
            root = root.child(popover);
        }
        root.into_any_element()
    }
}
