//! The stage uses the regular guild voice session, video tiles and floating chat.
//! Preview requests never connect a listener or publish media.
use super::*;
use crate::auth::ToastKind;
use crate::input::TextInput;
use crate::voice::stage::{Instance, Member, RoomState};
use gpui::{Entity, Task};
use reqwest::Method;
use serde_json::{json, Value};

#[derive(Default)]
pub(in crate::voice) struct StageUi {
    previews: std::collections::HashMap<String, Preview>,
    editor: Option<(bool, Entity<TextInput>)>,
    notify: bool,
    ending: bool,
    sending: Option<u64>,
}

#[derive(Default)]
struct Preview {
    live: Option<Instance>,
    request: Option<u64>,
    refresh: Option<Task<()>>,
}

fn endpoint(guild: &str, channel: &str) -> String {
    format!("/api/v1/voice/rooms/{guild}/{channel}/stage")
}

fn action_body(action: &str, user: Option<&str>, topic: Option<&str>) -> Option<Value> {
    let mut body = json!({"action":action});
    if let Some(id) = user {
        body["user_id"] = json!(id.parse::<u64>().ok().filter(|n| *n > 0)?);
    }
    if let Some(text) = topic {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > 120 {
            return None;
        }
        body["topic"] = json!(text);
    }
    Some(body)
}

mod controls;
mod tiles;

fn center(size: f32) -> gpui::Div {
    div().size(px(size)).flex_none().flex().items_center().justify_center()
}
fn title(text: impl Into<SharedString>, size: f32) -> gpui::Div {
    div()
        .max_w(px(672.))
        .text_center()
        .text_size(px(size))
        .line_height(px(size + 8.))
        .font(crate::theme::inter(FontWeight::BOLD))
        .text_color(Theme::text_primary())
        .child(text.into())
}
fn description(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .mt(px(8.))
        .text_center()
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(Theme::text_tertiary())
        .child(text.into())
}
fn mic_badge(size: f32, glyph: f32) -> gpui::Div {
    center(size)
        .rounded_full()
        .bg(linear_gradient(
            180.,
            linear_color_stop(tw::pink_500(), 0.),
            linear_color_stop(gpui::rgb(0xe11d48), 1.),
        ))
        .child(icon(crate::server::channel_type_icon("stage"), glyph, tw::white()))
}
fn emblem(active: bool) -> gpui::Div {
    let outer = div()
        .absolute()
        .inset_0()
        .rounded_full()
        .bg(alpha(tw::pink_500(), 0.05));
    let outer = if active {
        gpui::paint_animation(
            "stage-emblem-pulse",
            outer,
            gpui::PaintAnimation::Pulse {
                duration: Duration::from_secs(2),
                min_opacity: 0.5,
            },
        )
        .into_any_element()
    } else {
        outer.into_any_element()
    };
    center(112.).relative().child(outer).child(
        center(84.)
            .rounded_full()
            .bg(alpha(tw::pink_500(), 0.10))
            .child(mic_badge(56., 30.).shadow_lg()),
    )
}
fn elapsed(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 3600 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    }
}
fn live_pill(instance: &Instance) -> gpui::Div {
    use gpui::{Animation, AnimationExt};
    let time = chrono::DateTime::parse_from_rfc3339(&instance.started_at)
        .ok()
        .map(|start| elapsed(chrono::Utc::now().timestamp() - start.timestamp()));
    div()
        .h(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(10.))
        .rounded_full()
        .bg(tw::red_500())
        .font(crate::theme::inter(FontWeight::BOLD))
        .text_size(px(12.))
        .text_color(tw::white())
        .child(center(6.).relative().rounded_full().bg(tw::white()).child(
            div().absolute().rounded_full().bg(tw::white()).with_animation(
                "stage-ping",
                Animation::new(Duration::from_secs(1)).repeat(),
                |d, t| d.inset(px(-3. * t)).opacity(1. - t),
            ),
        ))
        .child(tr("stage.live"))
        .children(time.map(|time| {
            div()
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(alpha(tw::white(), 0.85))
                .child(time)
        }))
}

impl HomeView {
    pub(in crate::voice) fn is_stage_channel(&self, channel: &str) -> bool {
        self.active_guild_channel()
            .is_some_and(|row| row.id == channel && row.channel_type == "stage")
    }

    /// Poll occupied rows and the open lobby only. The rendered channel decides
    /// whether another request is necessary after each timer expires.
    pub(crate) fn stage_live_topic(
        &mut self,
        guild: &str,
        channel: &str,
        occupied: bool,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        self.stage_preview(guild, channel, occupied, cx)
            .map(|instance| instance.topic)
            .filter(|topic| !topic.is_empty())
    }

    fn stage_preview(
        &mut self,
        guild: &str,
        channel: &str,
        occupied: bool,
        cx: &mut Context<Self>,
    ) -> Option<Instance> {
        if self.voice.is_in(channel) && self.voice.status == VoiceStatus::Joined {
            return self.voice.snapshot.stage.stage.clone();
        }
        let lobby = self.is_stage_channel(channel);
        if !occupied && !lobby {
            self.voice.stage_ui.previews.remove(channel);
            return None;
        }
        let preview = self.voice.stage_ui.previews.entry(channel.into()).or_default();
        let previous = preview.live.clone();
        if preview.request.is_some() {
            return previous;
        }
        let request = self.guild_access_sync.instance();
        preview.request = Some(request);
        let path = endpoint(guild, channel);
        let channel = channel.to_owned();
        self.run_in_background(
            move |api| api.silent_json::<RoomState>(Method::GET, &path, None),
            move |this, result, cx| {
                let Some(preview) = this
                    .voice
                    .stage_ui
                    .previews
                    .get_mut(&channel)
                    .filter(|p| p.request == Some(request))
                else {
                    return;
                };
                if let Ok(room) = result {
                    preview.live = room.stage;
                }
                preview.refresh = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_secs(if lobby { 15 } else { 30 }))
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(p) = this
                            .voice
                            .stage_ui
                            .previews
                            .get_mut(&channel)
                            .filter(|p| p.request == Some(request))
                        {
                            p.request = None;
                            cx.notify();
                        }
                    });
                }));
                cx.notify();
            },
            cx,
        );
        previous
    }

    pub(super) fn stage_width(&self) -> f32 {
        let measured = self.voice.panel.viewport.0;
        if measured > 0. {
            measured
        } else {
            (self.viewport_w - 360.).max(320.)
        }
    }

    fn stage_surface(&self, lit: bool, cx: &Context<Self>) -> gpui::Div {
        let view = cx.entity().downgrade();
        let measure = gpui::canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| {
                        let old = this.voice.panel.viewport;
                        if (old.0 - size.0).abs() > 0.5 || (old.1 - size.1).abs() > 0.5 {
                            this.voice.panel.viewport = size;
                            cx.notify();
                        }
                    });
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        // CSS ellipse at 50% 0%. Stretch a single alpha mask with the room.
        static GLOW: std::sync::OnceLock<Arc<RenderImage>> = std::sync::OnceLock::new();
        let glow = GLOW.get_or_init(|| {
            let mask = image::RgbaImage::from_fn(256, 160, |x, y| {
                let distance = ((x as f32 - 127.5) / 140.8).hypot(y as f32 / 160.);
                // RenderImage consumes BGRA.
                image::Rgba([0x99, 0x48, 0xec, ((1. - distance).max(0.) * 255.) as u8])
            });
            Arc::new(RenderImage::new(vec![image::Frame::new(mask)]))
        });
        div()
            .relative()
            .m(px(12.))
            .min_h_0()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .overflow_hidden()
            .bg(Theme::surface_raised())
            .child(measure)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(320.))
                    .opacity(if lit { 0.16 } else { 0.06 })
                    .child(
                        img(glow.clone())
                            .size_full()
                            .rounded_t(px(8.))
                            .object_fit(ObjectFit::Fill),
                    ),
            )
    }

    fn stage_page(
        &self,
        guild: &str,
        name: &str,
        live: Option<&Instance>,
        joined: bool,
        moderator: bool,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let topic = self
            .active_guild_channel()
            .and_then(|c| c.topic.clone())
            .filter(|s| !s.is_empty() && self.stage_width() >= 576.);
        let mut header = div()
            .flex_none()
            .h(px(57.))
            .mx(px(12.))
            .mt(px(12.))
            .px(px(12.))
            .rounded(px(8.))
            .bg(Theme::surface_raised())
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                center(30.)
                    .rounded(px(4.))
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .child(icon(
                        crate::server::channel_type_icon("stage"),
                        16.,
                        Theme::text_tertiary(),
                    )),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(16.))
                            .text_color(Theme::text_secondary())
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .when(topic.is_some(), |d| d.max_w(gpui::relative(0.65)))
                            .child(name.to_owned()),
                    )
                    .when_some(topic, |d, topic| {
                        d.child(div().size(px(6.)).flex_none().rounded_full().bg(Theme::surface_inset()))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(14.))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_muted())
                                    .child(topic),
                            )
                    }),
            );
        if joined {
            let mut actions = div().flex_none().flex().items_center().gap(px(2.));
            if let Some(instance) = live.filter(|_| moderator) {
                let topic = instance.topic.clone();
                actions =
                    actions
                        .child(
                            crate::ui::IconButton::new("stage-topic", "icons/solar-pen-bold.svg")
                                .icon_size(18.)
                                .tooltip(tr("stage.editTopic"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_stage_editor(Some(&topic), window, cx)
                                })),
                        )
                        .child(
                            div()
                                .debug_selector(|| "stage-end-button".into())
                                .id("stage-end-button")
                                .h(px(32.))
                                .mx(px(6.))
                                .px(px(12.))
                                .rounded(px(8.))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .text_size(px(14.))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .bg(alpha(tw::red_500(), 0.15))
                                .hover(|s| s.bg(alpha(tw::red_500(), 0.25)))
                                .text_color(Theme::text_danger())
                                .child(tr("stage.end"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.voice.stage_ui.ending = true;
                                    this.voice.stage_ui.editor = None;
                                    cx.notify();
                                })),
                        );
            }
            if self
                .resolved_guild_access(guild)
                .has(crate::permissions::CREATE_INSTANT_INVITE)
            {
                let guild = guild.to_owned();
                actions = actions.child(
                    crate::ui::IconButton::new("stage-invite-friends", "icons/lucide-user-plus.svg")
                        .icon_size(18.)
                        .tooltip(tr("stage.invite"))
                        .on_click(cx.listener(move |this, _, _, cx| this.open_guild_invite(guild.clone(), cx))),
                );
            }
            let open = self.voice.panel.chat_open;
            header = header.child(
                actions.child(
                    div()
                        .id("stage-chat")
                        .size(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.))
                        .cursor_pointer()
                        .when(open, |d| d.bg(Theme::accent_subtle()))
                        .hover(|s| s.bg(Theme::interactive_hover()))
                        .child(icon(
                            "icons/solar-chat-round-dots-bold.svg",
                            20.,
                            if open {
                                Theme::accent_primary_text()
                            } else {
                                Theme::text_tertiary()
                            },
                        ))
                        .simple_tooltip("stage-chat-tip", tr("stage.chat"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.voice.panel.chat_open ^= true;
                            cx.notify();
                        })),
                ),
            );
        }
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(Theme::surface_base())
            .child(header)
    }

    pub(super) fn stage_lobby(&mut self, guild: &str, channel: &str, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let preview = self.stage_preview(guild, channel, false, cx);
        if preview.is_some() {
            self.voice_sidebar_clock(cx);
        }
        let joining = self.voice.is_in(channel) && self.voice.status == VoiceStatus::Joining;
        let topic = self
            .active_guild_channel()
            .and_then(|c| c.topic.clone())
            .filter(|s| !s.is_empty());
        let people = self.voice_participants(guild, channel);
        let mut card = div()
            .debug_selector(|| "stage-lobby".into())
            .id("stage-lobby")
            .flex_none()
            .w_full()
            .max_w(px(512.))
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .child(emblem(preview.is_some()))
            .children(
                preview
                    .as_ref()
                    .map(|instance| div().mt(px(20.)).child(live_pill(instance))),
            )
            .child(
                title(
                    preview
                        .as_ref()
                        .map_or_else(|| tr("stage.notLive").to_string(), |s| s.topic.clone()),
                    24.,
                )
                .mt(px(12.)),
            )
            .children(topic.map(|topic| description(topic).max_h(px(60.)).overflow_hidden()));
        if !people.is_empty() {
            let mut faces = div().flex().items_center();
            for (i, p) in people.iter().take(5).enumerate() {
                faces = faces.child(
                    center(36.)
                        .rounded_full()
                        .bg(Theme::surface_raised())
                        .when(i != 0, |d| d.ml(px(-12.)))
                        .child(crate::profile_effects::avatar(p.user_id.parse().unwrap_or_default(), 32., self.avatar(p.avatar_url.as_deref(), &p.name, 32., 12., cx), false)),
                );
            }
            card = card.child(
                div()
                    .mt(px(24.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .text_size(px(14.))
                    .text_color(Theme::text_secondary())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .child(faces)
                    .child(crate::i18n::format(
                        "stage.inside",
                        &[("count", &people.len().to_string())],
                    )),
            );
        }
        let (g, c, n) = (guild.to_owned(), channel.to_owned(), name.to_owned());
        card = card
            .child(
                // Give the full-width submit button a definite flex parent, even in a wide lobby.
                div()
                    .mt(px(28.))
                    .flex()
                    .flex_col()
                    .flex_none()
                    .min_w_0()
                    .w(px(256.))
                    .max_w(gpui::relative(1.))
                    .child(
                        crate::ui::Btn::new("stage-join", tr("stage.join"))
                            .disabled(joining)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sidebar_join_voice(g.clone(), c.clone(), n.clone(), cx)
                            })),
                    ),
            )
            .child(
                div()
                    .mt(px(12.))
                    .text_size(px(12.))
                    .text_color(Theme::text_muted())
                    .child(tr("stage.joinHint")),
            );
        self.stage_page(guild, name, preview.as_ref(), false, false, cx)
            .child(
                self.stage_surface(preview.is_some(), cx).child(
                    div()
                        .debug_selector(|| "stage-lobby-scroll".into())
                        .id("stage-lobby-scroll")
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .p(px(24.))
                        .overflow_y_scroll()
                        .child(card.my_auto()),
                ),
            )
            .into_any_element()
    }

    fn may_announce_stage(&self) -> bool {
        self.message_channel_permission(crate::chat::message_policy::SEND_MESSAGES)
            && self.message_channel_permission(1 << 19)
            && self
                .active_guild_channel()
                .is_some_and(|row| Some(&row.id) == self.voice.channel_id.as_ref())
    }

    fn send_stage(&mut self, action: &'static str, target: Option<&str>, topic: Option<&str>, cx: &mut Context<Self>) {
        if self.voice.status != VoiceStatus::Joined || self.voice.stage_ui.sending.is_some() {
            return;
        }
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else {
            return;
        };
        let Some(body) = action_body(action, target, topic) else {
            self.toast(ToastKind::Error, tr("stage.failed"), "", cx);
            return;
        };
        let notify = action == "start" && self.voice.stage_ui.notify && self.may_announce_stage();
        let id = self.guild_access_sync.instance();
        self.voice.stage_ui.sending = Some(id);
        cx.notify();
        self.run_in_background(
            move |api| {
                api.silent_json::<Value>(Method::POST, &endpoint(&guild, &channel), Some(&body))?;
                if !notify {
                    return Ok(true);
                }
                // Sending the optional announcement is independent of the successful start.
                let all = crate::rest::guilds::get_guild_roles(&api, &guild)
                    .ok()
                    .and_then(|r| r.roles.into_iter().find(|r| r.name == "all"));
                let Some(role) = all else { return Ok(false) };
                let text = crate::i18n::format(
                    "stage.announcement",
                    &[("topic", body["topic"].as_str().unwrap_or_default())],
                );
                Ok(api
                    .send_message(
                        &guild,
                        &channel,
                        &crate::app_api::SendMessageBody {
                            content: format!("<@&{}> {text}", role.id),
                            mentions: Some(json!({"roles":[role.id]})),
                            ..Default::default()
                        },
                    )
                    .is_ok())
            },
            move |this, result, cx| {
                let ui = &mut this.voice.stage_ui;
                if ui.sending != Some(id) {
                    return;
                }
                ui.sending = None;
                match result {
                    Ok(sent) => {
                        if matches!(action, "start" | "set_topic") {
                            ui.editor = None;
                            ui.notify = false;
                        }
                        if action == "end" {
                            ui.ending = false;
                        }
                        if !sent {
                            this.toast(ToastKind::Error, tr("stage.notifyFailed"), "", cx);
                        }
                    }
                    Err(_) => this.toast(ToastKind::Error, tr("stage.failed"), "", cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn stage_conference(
        &mut self,
        guild: &str,
        channel: &str,
        name: &str,
        _fullscreen: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let room = self.voice.snapshot.stage.clone();
        let me = room
            .members
            .get(&self.voice.snapshot.identity)
            .cloned()
            .unwrap_or_default();
        let live = room.stage.is_some();
        let moderator = me.stage_moderator && self.voice.status == VoiceStatus::Joined;
        let width = self.stage_width();
        let pad = if width >= 640. { 24. } else { 16. };
        let available = (width - 2. * pad).max(1.);
        let mut people = self.voice_tiles(guild, channel);
        people.retain(|p| room.members.contains_key(&p.user_id));
        let mut main = div()
            .debug_selector(|| "stage-scroll".into())
            .id("stage-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .pt(px(24.))
            .pb(px(if me.stage_invited { 192. } else { 112. }))
            .px(px(pad))
            .gap(px(24.))
            .text_size(px(14.))
            .text_color(Theme::text_tertiary());
        if let Some(instance) = &room.stage {
            main = main.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.))
                    .child(live_pill(instance))
                    .child(title(instance.topic.clone(), if width >= 640. { 24. } else { 20. })),
            );
            let screens: Vec<_> = people
                .iter()
                .filter(|p| p.screen && room.members[&p.user_id].speaker())
                .collect();
            let speakers: Vec<_> = people
                .iter()
                .filter(|p| !p.screen && room.members[&p.user_id].speaker())
                .collect();
            for screen in &screens {
                main = main.child(self.stage_screen(screen, available, cx));
            }
            let mut tiles = div()
                .id("stage-speakers")
                .w_full()
                .flex_none()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(px(12.));
            for person in &speakers {
                let member = &room.members[&person.user_id];
                tiles = tiles.child(self.stage_speaker(
                    person,
                    member,
                    moderator,
                    available,
                    speakers.len(),
                    !screens.is_empty(),
                    cx,
                ));
            }
            if speakers.is_empty() {
                tiles = tiles.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .py(px(16.))
                        .gap(px(12.))
                        .child(emblem(false))
                        .child(tr("stage.noSpeakers")),
                );
            }
            main = main.child(tiles);
        } else {
            main = main.child(
                div()
                    .flex_shrink_0()
                    .flex_grow()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .py(px(24.))
                    .text_center()
                    .child(emblem(false))
                    .child(title(tr("stage.notLive"), 24.).mt(px(16.)))
                    .child(description(tr(if moderator { "stage.startHint" } else { "stage.waiting" })).max_w(px(384.)))
                    .when(moderator, |d| {
                        d.child(
                            div()
                                .debug_selector(|| "stage-topic".into())
                                .id("stage-topic")
                                .mt(px(24.))
                                .h(px(44.))
                                .rounded(px(12.))
                                .px(px(28.))
                                .flex()
                                .items_center()
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_size(px(14.))
                                .bg(Theme::accent_primary())
                                .text_color(Theme::text_on_accent())
                                .cursor_pointer()
                                .hover(|s| s.bg(Theme::accent_primary_hover()))
                                .child(tr("stage.start"))
                                .on_click(cx.listener(|this, _, window, cx| this.open_stage_editor(None, window, cx))),
                        )
                    }),
            );
        }
        let mut audience: Vec<_> = people
            .iter()
            .filter(|p| !p.screen && !room.members[&p.user_id].speaker())
            .collect();
        audience.sort_by_key(|p| {
            let raised = room.members[&p.user_id].hand_raised_at.as_ref();
            (raised.is_none(), raised)
        });
        if moderator && live {
            let requests: Vec<_> = audience
                .iter()
                .copied()
                .filter(|p| !p.mine && room.members[&p.user_id].hand_raised_at.is_some())
                .collect();
            if !requests.is_empty() {
                main = main.child(self.stage_requests(&requests, available, cx));
            }
        }
        main = main.child(self.stage_audience(&audience, &room, moderator && live, available, cx));
        let page = self.stage_page(guild, name, room.stage.as_ref(), true, moderator, cx);
        let surface = self
            .stage_surface(live, cx)
            .child(main)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(80.))
                    .bg(linear_gradient(
                        0.,
                        linear_color_stop(Theme::surface_raised(), 0.),
                        linear_color_stop(alpha(Theme::surface_raised(), 0.), 1.),
                    )),
            )
            .when(me.stage_invited && live && !me.speaker(), |d| {
                d.child(Self::stage_invitation(cx))
            })
            .children(self.voice_app_stage(cx))
            .child(self.stage_dock(&me, live, cx));
        let ui = &mut self.voice.stage_ui;
        if !moderator || !live {
            ui.ending = false;
        }
        if !moderator || ui.editor.as_ref().is_some_and(|(start, _)| *start == live) {
            ui.editor = None;
        }
        page.child(surface).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stage_home(cx: &mut Context<HomeView>) -> HomeView {
        use crate::home::Fetch;
        let mut home = HomeView::create(cx, false);
        home.bench_start("chat-search".into(), cx);
        home.bench = None;
        home.message_search.search_open = false;
        let state = home.server.as_mut().unwrap();
        state.set_channels(Fetch::Ready(vec![crate::app_api::ChannelCategory {
            channels: vec![crate::app_api::Channel {
                id: "12".into(),
                name: "Live".into(),
                channel_type: "stage".into(),
                effective_permissions: Some(u64::MAX),
                ..Default::default()
            }],
            ..Default::default()
        }]));
        state.channel = Some("12".into());
        state.messages = Fetch::Ready(Vec::<crate::app_api::Message>::new().into());
        home
    }

    #[gpui::test]
    fn stage_lobby_centers_live_preview_in_the_room(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (home, cx) = cx.add_window_view(|_, cx| {
            let mut home = stage_home(cx);
            home.voice.stage_ui.previews.insert(
                "12".into(),
                Preview {
                    live: Some(Instance {
                        topic: "Live demo".to_owned(),
                        started_at: "2026-12-22T19:00:00Z".into(),
                    }),
                    request: Some(42),
                    refresh: None,
                },
            );
            home
        });
        for (width, live) in [(1280., true), (1173., false), (740., false)] {
            if !live {
                home.update(cx, |home, cx| {
                    home.voice.stage_ui.previews.get_mut("12").unwrap().live = None;
                    cx.notify();
                });
            }
            cx.simulate_resize(gpui::size(px(width), px(760.)));
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear()
            });
            let room = cx.debug_bounds("stage-lobby-scroll").unwrap();
            let card = cx.debug_bounds("stage-lobby").unwrap();
            assert!(
                (f32::from(card.center().x - room.center().x)).abs() <= 1.,
                "{card:?} {room:?}"
            );
            assert!(
                (f32::from(card.center().y - room.center().y)).abs() <= 1.,
                "{card:?} {room:?}"
            );
            assert!(card.size.width <= px(512.) && card.size.width <= room.size.width);
            let join = cx.debug_bounds("submit-stage-join").unwrap();
            assert!((f32::from(join.center().x - room.center().x)).abs() <= 1., "{join:?} {room:?}");
            assert_eq!(join.size.width, card.size.width.min(px(256.)));
            assert_eq!(join.size.height, px(44.));
            assert!(cx.debug_bounds("stage-audience-dock").is_none());
        }
        home.update(cx, |home, _| assert_eq!(home.voice.status, VoiceStatus::Idle));
    }

    #[gpui::test]
    fn stage_panel_tracks_roles_and_invites(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (home, cx) = cx.add_window_view(|_, cx| {
            let mut home = stage_home(cx);
            home.voice_prepare_join("qa-guild".into(), "12".into(), "Stage".into());
            home.voice.status = VoiceStatus::Joined;
            home.voice.snapshot.identity = home.me_id().unwrap();
            home
        });
        cx.simulate_resize(gpui::size(px(1280.), px(800.)));
        for (role, show, hide) in [
            (
                json!({"stage":true,"stage_can_request":true}),
                "stage-request-me",
                "stage-mic",
            ),
            (
                json!({"stage":true,"stage_invited":true}),
                "stage-accept-me",
                "stage-request-me",
            ),
            (
                json!({"stage":true,"stage_speaker":true}),
                "stage-mic",
                "stage-request-me",
            ),
            (
                json!({"stage":true,"stage_moderator":true}),
                "stage-end-button",
                "stage-mic",
            ),
        ] {
            home.update(cx, |home, cx| {
                let snapshot = &mut home.voice.snapshot;
                let state = Arc::make_mut(&mut snapshot.stage);
                state.stage = Some(Instance {
                    topic: "Music".to_owned(),
                    started_at: String::new(),
                });
                state
                    .members
                    .insert(snapshot.identity.clone(), Member::read(&role.to_string()));
                cx.notify();
            });
            cx.run_until_parked();
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear()
            });
            assert!(cx.debug_bounds(show).is_some(), "{show}");
            assert!(cx.debug_bounds(hide).is_none(), "{hide}");
            if show == "stage-mic" {
                assert!(cx.debug_bounds("stage-step-down").is_some());
                assert!(cx.debug_bounds("stage-audience-dock").is_none());
            } else {
                let dock = cx.debug_bounds("stage-audience-dock").unwrap();
                let main = cx.debug_bounds("stage-scroll").unwrap();
                assert!((f32::from(dock.center().x - main.center().x)).abs() < 2.);
                assert!((f32::from(main.bottom() - dock.bottom()) - 24.).abs() < 2.);
                if show == "stage-accept-me" {
                    assert!(cx.debug_bounds("stage-request-disabled").is_some());
                    assert!(cx.debug_bounds(show).unwrap().bottom() < dock.top());
                }
            }
        }
        home.update(cx, |home, cx| {
            home.stores.voice_states.entry("qa-guild".into()).or_default().insert(
                "98765".into(),
                json!({"user_id":"98765","channel_id":"12","display_name":"Listener"}),
            );
            Arc::make_mut(&mut home.voice.snapshot.stage).members.insert(
                "98765".into(),
                Member::read(r#"{"stage":true,"hand_raised_at":"2026-01-01T09:00:00Z"}"#),
            );
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
        let approve = cx.debug_bounds("stage-approve-98765").expect("raised hand");
        assert_eq!(approve.size.height, px(32.));
        assert!(approve.center().y < cx.debug_bounds("stage-user-98765").unwrap().center().y);
        let end = cx.debug_bounds("stage-end-button").unwrap();
        cx.simulate_click(end.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
        assert!(cx.debug_bounds("stage-end-confirm").is_some());
        home.update(cx, |home, cx| {
            Arc::make_mut(&mut home.voice.snapshot.stage).stage = None;
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
        assert!(cx.debug_bounds("stage-end-confirm").is_none());
        let start = cx.debug_bounds("stage-topic").expect("moderator start");
        assert_eq!(start.size.height, px(44.));
        cx.simulate_click(start.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
        let modal = cx.debug_bounds("stage-topic-dialog").expect("topic modal");
        assert!((f32::from(modal.size.width) - 448.).abs() <= 2.);
        assert!((f32::from(modal.center().x) - 640.).abs() < 3.);
        cx.simulate_input("Music");
        home.update(cx, |home, cx| {
            assert_eq!(home.voice.stage_ui.editor.as_ref().unwrap().1.read(cx).text(), "Music")
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        home.update(cx, |home, _| assert!(home.voice.stage_ui.editor.is_none()));
    }

    #[test]
    fn stage_duration_uses_hour_after_sixty_minutes() {
        assert_eq!(elapsed(-1), "0:00");
        assert_eq!(elapsed(3599), "59:59");
        assert_eq!(elapsed(3601), "1:00:01");
    }

    #[gpui::test]
    fn stage_preview_and_actions_do_not_grant_speaker_locally(cx: &mut gpui::TestAppContext) {
        use crate::home::Fetch;
        cx.update(jubbio_ui::init);
        let (session, requests) = crate::app_api::fixture_session(vec![
            json!({"stage":{"topic":"Music","started_by":1}}),
            json!({"success":true}),
        ]);
        let home = cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.data_mut().unwrap().session = session;
            let state = home.server.as_mut().unwrap();
            state.set_channels(Fetch::Ready(vec![crate::app_api::ChannelCategory {
                channels: vec![crate::app_api::Channel {
                    id: "12".into(),
                    channel_type: "stage".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }]));
            state.channel = Some("12".into());
            home
        });
        home.update(cx, |home, cx| {
            assert_eq!(home.open_voice_scope().unwrap().1, "12");
            assert!(home.stage_preview("qa-guild", "12", false, cx).is_none());
        });
        cx.run_until_parked();
        home.update(cx, |home, cx| {
            assert_eq!(home.stage_preview("qa-guild", "12", true, cx).unwrap().topic, "Music");
            home.voice_prepare_join("qa-guild".into(), "12".into(), "Stage".into());
            home.voice.status = VoiceStatus::Joined;
            home.send_stage("accept", None, None, cx);
            home.send_stage("accept", None, None, cx);
        });
        cx.run_until_parked();
        home.update(cx, |home, _| {
            assert!(home.voice.stage_ui.sending.is_none());
            assert!(home.voice.self_mute && !home.voice.can_speak);
        });
        let calls = requests();
        assert_eq!(
            calls.iter().map(|s| s.trim_end()).collect::<Vec<_>>(),
            [
                "GET /api/v1/voice/rooms/qa-guild/12/stage HTTP/1.1",
                "POST /api/v1/voice/rooms/qa-guild/12/stage HTTP/1.1"
            ]
        );
    }

    #[test]
    fn stage_action_targets_and_unicode_topic() {
        assert_eq!(
            action_body("invite", Some("52"), None),
            Some(json!({"action":"invite","user_id":52}))
        );
        assert!(action_body("to_audience", Some("screen:52"), None).is_none());
        assert!(action_body("start", None, Some("  ")).is_none());
        assert!(action_body("set_topic", None, Some(&"ş".repeat(121))).is_none());
        assert_eq!(
            action_body("start", None, Some("  Çalışma  ")),
            Some(json!({"action":"start","topic":"Çalışma"}))
        );
        assert_eq!(action_body("request", None, None), Some(json!({"action":"request"})));
    }

    #[test]
    fn stage_listening_preserves_mic_preference() {
        for muted in [true, false] {
            let mut voice = crate::voice::VoiceUi::default();
            voice.self_mute = muted;
            voice.begin_stage();
            assert!(voice.self_mute && !voice.can_speak && !voice.can_video && !voice.can_stream);
            voice.restore_stage_mute();
            assert_eq!(voice.self_mute, muted);
        }
    }
}
