use super::*;
#[test]
fn server_tag_wire_preview() {
    let preview: api::Preview = serde_json::from_value(
        serde_json::json!({"id":"12","name":"Test","is_member":false,"can_join":false,"member_count":null}),
    )
    .unwrap();
    assert!(preview.access() == TagAccess::InviteOnly);
    assert_eq!(preview.guild.id, "12");
    assert_eq!(preview.into_guild().member_count, 0);
    let public: api::Preview = serde_json::from_value(
        serde_json::json!({"id":"14","name":"Test","is_member":false,"can_join":true,"member_count":253}),
    )
    .unwrap();
    assert!(public.access() == TagAccess::Join);
    assert_eq!(public.into_guild().member_count, 253);
    let member: api::Preview = serde_json::from_value(
        serde_json::json!({"id":"14","name":"Test","is_member":true,"can_join":true,"member_count":253}),
    )
    .unwrap();
    assert!(member.access() == TagAccess::Member);
}

fn settings(tier: i64, revision: &str) -> api::Settings {
    serde_json::from_value(serde_json::json!({
        "tag":"JUB","badge":"fox","color":"#22d3ee","boost_tier":tier,"fuel_level":if tier<2{22}else{30},
        "thresholds":[10,30,90],"revision":revision
    }))
    .unwrap()
}

#[test]
fn valid_tags_match_web_unicode_and_badges() {
    let mut draft = settings(2, "1").draft();
    for name in ["İĞÇş", "猫", "._+!", "C-3", "𐐀字"] {
        draft.tag = name.into();
        assert!(draft.valid(), "{name}");
    }
    for name in ["", "ABCDE", " A", "💚", "B/", "A\n"] {
        draft.tag = name.into();
        assert!(!draft.valid(), "{name}");
    }
    draft.tag = "JUB".into();
    for (badge, path) in api::BADGES {
        draft.badge = badge.into();
        assert_eq!(draft.icon(), path);
        assert!(draft.valid());
        assert!(crate::embedded_asset(path).is_some(), "{path}");
    }
    draft.badge = "legacy".into();
    assert!(!draft.valid());
    assert_eq!(draft.icon(), api::BADGES[0].1);
}

#[gpui::test]
fn tier_gate_and_eight_badges_in_server_settings(cx: &mut gpui::TestAppContext) {
    use crate::home::{HomeData, Load};
    use gpui::{size, Modifiers};
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut home = HomeView::create(cx, false);
        home.realtime.snapshot_ready = true;
        home.nav = crate::navigation::History::starting_at(crate::navigation::Route::Friends);
        home.load = Load::Ready(HomeData {
            session: std::sync::Arc::new(crate::bench::OfflineSession),
            me: crate::app_api::CurrentUser {
                id: 1,
                username: "Jubbio".into(),
                ..Default::default()
            },
            guilds: vec![crate::app_api::GuildSummary {
                id: "qa-guild".into(),
                name: "Jubbio".into(),
                ..Default::default()
            }],
            dms: vec![],
            friends: vec![],
        });
        home.ss_fixture(cx);
        home.select_server_tab("server-tag", cx);
        let mut editor = Editor::default();
        editor.display(settings(1, "1"), cx);
        home.server_settings.as_mut().unwrap().server_tag = Some(editor);
        home
    });
    cx.simulate_resize(size(px(1320.), px(940.)));
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("tag-locked").is_some());
    assert!(cx.debug_bounds("tag-save").is_none());
    let pill = cx.debug_bounds("server-tag-pill").unwrap();
    let text = cx.debug_bounds("server-tag-caption").unwrap();
    assert_eq!(pill.size.height, px(18.));
    assert!(
        (pill.center().y - text.center().y).abs() <= px(0.5),
        "{pill:?} {text:?}"
    );
    let mut end = px(0.);
    for (name, path) in api::BADGES {
        let slot = cx.debug_bounds(path).unwrap();
        assert!(
            slot.left() >= end && slot.size.width >= px(40.) && slot.right() <= px(1320.),
            "{name}: {slot:?}"
        );
        end = slot.right();
        cx.simulate_click(slot.center(), Modifiers::none());
        cx.run_until_parked();
        view.update(cx, |home, _| {
            let editor = home.tag_editor_mut().unwrap();
            assert_eq!(editor.draft.badge, name);
            assert!(!editor.can_save());
        });
    }
    view.update(cx, |home, cx| {
        let editor = home.tag_editor_mut().unwrap();
        editor.display(settings(2, "1"), cx);
        assert_eq!(editor.draft.badge, "shuriken");
        assert!(editor.can_save());
        cx.notify();
    });
    cx.simulate_resize(size(px(820.), px(980.)));
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("tag-locked").is_none());
    let save = cx.debug_bounds("tag-save").expect("save when Tier 2");
    let first = cx.debug_bounds(api::BADGES[0].1).unwrap();
    let last = cx.debug_bounds(api::BADGES[7].1).unwrap();
    assert!(
        first.bottom() <= last.top() && last.right() <= px(820.) && save.top() >= last.bottom(),
        "{first:?} {last:?} {save:?}"
    );
    cx.simulate_click(save.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |home, cx| {
        let editor = home.tag_editor_mut().unwrap();
        assert!(editor.confirm == Some(super::editor::Action::Save));
        editor.display(settings(3, "2"), cx);
        assert!(editor.confirm.is_none());
        assert_eq!(editor.draft.badge, "fox");
        assert!(!editor.can_save());
    });
}

#[gpui::test]
fn user_mention_stays_plain_and_opens_the_profile(cx: &mut gpui::TestAppContext) {
    use crate::chat::text;
    use gpui::{Entity, Window};

    struct MentionRow(Entity<HomeView>);
    impl Render for MentionRow {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mentions = text::Mentions {
                users: vec![("8".into(), "Mira".into()), ("9".into(), "Ada".into())],
                ..Default::default()
            };
            div().flex().items_start().children(self.0.update(cx, |home, cx| {
                text::render(home, cx, "123456", "<@8> <@!9>", &mentions)
            }))
        }
    }

    cx.update(jubbio_ui::init);
    reset();
    let (row, cx) = cx.add_window_view(|_, cx| {
        MentionRow(cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("shell".into(), cx);
            home.bench = None;
            home
        }))
    });
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        cx.debug_bounds("message-user-mention-@Mira").unwrap()
    };
    let plain = draw(cx);
    crate::name_style::set(8, Some("pixel-bit"));
    cache::set(8, Some(api::Tag {
        guild_id: "99".into(),
        name: "One".into(),
        style: settings(2, "1").style,
    }));
    let mention = draw(cx);
    assert_eq!(mention.size, plain.size);
    assert!(cx.debug_bounds("server-tag-pill").is_none());
    assert!(cx.debug_bounds("message-user-mention-@Ada").unwrap().left() >= mention.right());
    cx.simulate_click(mention.center(), gpui::Modifiers::none());
    row.update(cx, |row, cx| {
        assert_eq!(row.0.read(cx).user_popover.as_ref().map(|p| p.user_id), Some(8));
    });
    crate::name_style::set(8, None);
    reset();
}

#[gpui::test]
fn cached_dm_sidebar_and_preview_follow_tier_events(cx: &mut gpui::TestAppContext) {
    use crate::{
        app_api::{DMChannel, DMParticipant},
        gateway::GatewayEvent,
    };
    use gpui::size;
    use serde_json::json;
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    reset();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("shell".into(), cx);
        home.bench = None;
        home.data_mut().unwrap().dms = vec![DMChannel {
            id: "dm-8".into(),
            channel_id: "108".into(),
            last_message_at: Some("2026-11-23T10:00:00Z".into()),
            participant: Some(DMParticipant {
                user_id: 8,
                username: "example".into(),
                display_name: "A very long display name for DM".into(),
                ..Default::default()
            }),
            ..Default::default()
        }];
        cache::set(
            8,
            Some(api::Tag {
                guild_id: "99".into(),
                name: "One".into(),
                style: settings(2, "1").style,
            }),
        );
        cache::set(
            9,
            Some(api::Tag {
                guild_id: "100".into(),
                name: "Two".into(),
                style: settings(2, "1").style,
            }),
        );
        home
    });
    cx.simulate_resize(size(px(1280.), px(1200.)));
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    let row = cx.debug_bounds("dm-card-108-preview").expect("DM card");
    let pill = cx.debug_bounds("server-tag-pill").expect("DM tag");
    assert!(
        pill.size.width > px(32.) && pill.right() <= row.right() + px(1.),
        "{pill:?}"
    );
    let (session, requests) = crate::app_api::fixture_session(vec![
        json!({"id":"99","name":"One","is_member":false,"can_join":true,"member_count":128}),
        json!({"application_required":true,"application_pending":true}),
    ]);
    view.update(cx, |home, _| home.data_mut().unwrap().session = session);
    cx.simulate_click(pill.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |home, cx| {
        assert!(home
            .guild_preview
            .as_ref()
            .is_some_and(|state| state.tag_access == Some(TagAccess::Join)));
        home.guild_preview_join(cx);
    });
    cx.run_until_parked();
    let calls = requests();
    assert!(calls[0].starts_with("GET /api/v1/guilds/99/server-tag/preview "));
    assert!(calls[1].starts_with("POST /api/v1/guilds/99/join "));
    view.update(cx, |home, cx| {
        assert!(matches!(
            home.guild_preview.as_ref().map(|p| &p.phase),
            Some(crate::guild_preview::PreviewPhase::ApplicationPending)
        ));
        home.data_mut().unwrap().session = std::sync::Arc::new(crate::bench::OfflineSession);
        home.open_guild_preview(
            crate::rest::types::discovery::DiscoveryGuild {
                id: "99".into(),
                ..Default::default()
            },
            cx,
        );
        home.apply(
            vec![GatewayEvent::Dispatch {
                event_type: "GUILD_SERVER_TAG_UPDATED".into(),
                data: json!({"guild_id":"99","style":{"tag":"LIVE","badge":"lotus","color":"#fbbf24"},"revision":"2"}),
            }],
            cx,
        );
        assert_eq!(cache::lookup(8).unwrap().style.tag, "LIVE");
        assert!(home.guild_preview.is_some());
        home.guild_preview.as_mut().unwrap().tag_access = Some(TagAccess::InviteOnly);
        home.guild_preview_join(cx);
        assert!(!home.guild_preview.as_ref().unwrap().loading);
        home.apply(
            vec![GatewayEvent::Dispatch {
                event_type: "GUILD_BOOST_TIER_CHANGE".into(),
                data: json!({"guild_id":"99","old_tier":2,"new_tier":1}),
            }],
            cx,
        );
        assert!(home.guild_preview.is_none());
        assert_eq!(cache::lookup(8), None);
        assert_eq!(cache::lookup(9).unwrap().guild_id, "100");
    });
    // The update just painted the invalidated pane. A second draw reuses the
    // cached layer and no longer records its individual debug selectors.
    assert!(cx.debug_bounds("dm-card-108-preview").is_some());
    assert!(cx.debug_bounds("server-tag-pill").is_none());
    reset();
}

#[test]
fn guild_tag_stale_read_cannot_override_a_new_design_or_tier_drop() {
    reset();
    let old = cache::begin_guilds(false).unwrap();
    assert!(cache::begin_guilds(false).is_none());
    let mut saved = settings(2, "2");
    saved.style.tag = "NEW".into();
    cache::saved_design("99", &saved);
    assert_eq!(cache::finish_guilds(old, Some(&[])), None);
    assert_eq!(guild_style("99").unwrap().tag, "NEW");
    let next = cache::begin_guilds(false).unwrap();
    cache::hide_guild("99");
    assert_eq!(cache::finish_guilds(next, Some(&[])), None);
    assert_eq!(guild_style("99"), None);
    reset();
}

#[gpui::test]
fn guild_tag_updates_header_and_already_open_rail_label(cx: &mut gpui::TestAppContext) {
    use crate::{
        app_api::{CurrentUser, GuildSummary},
        home::{HomeData, Load},
    };
    use gpui::{size, Entity, Window};
    use serde_json::json;
    // The headless window reports is_hovered() == false. Hold the very same
    // RichLabel across frames, as the tooltip host does while the pointer stays put.
    struct Surfaces(Entity<HomeView>, crate::ui::tooltip::RichLabel);
    impl Render for Surfaces {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let header = self.0.update(cx, |home, cx| home.server_header_card(0, cx));
            let (label, _, _) = (self.1)(window);
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(div().w(px(280.)).child(header))
                .child(label)
        }
    }
    let list = |tag: &str| {
        json!([
            {"identity":{"guild_id":"99","name":"One","tag":tag,"badge":"lotus","color":"#a78bfa"},"revision":"2","selected":false},
            {"identity":{"guild_id":"100","name":"Two","tag":"SELF","badge":"fox","color":"#22d3ee"},"revision":"1","selected":true}
        ])
    };
    let (session, requests) =
        crate::app_api::fixture_session(vec![list("JUB"), list("NEXT"), json!([]), list("BACK"), json!([])]);
    cx.update(jubbio_ui::init);
    reset();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let home = cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.realtime.snapshot_ready = true;
            home.load = Load::Ready(HomeData {
                session,
                me: CurrentUser {
                    id: 1,
                    ..Default::default()
                },
                guilds: vec![GuildSummary {
                    id: "99".into(),
                    name: "An exceptionally long guild name".into(),
                    member_count: Some(1200),
                    is_verified: Some(true),
                    is_creator: Some(true),
                    ..Default::default()
                }],
                dms: vec![],
                friends: vec![],
            });
            home
        });
        let label = home.update(cx, |home, cx| home.server_tooltip(0, 1, cx).unwrap().1);
        Surfaces(home, label)
    });
    let home = view.read_with(cx, |view, _| view.0.clone());
    cx.simulate_resize(size(px(720.), px(420.)));
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
    };
    home.update(cx, |home, cx| home.load_guild_tags(false, cx));
    draw(cx);
    assert_eq!(guild_style("100").unwrap().tag, "SELF");
    let badge = cx.debug_bounds("header-server-tag-JUB").unwrap();
    assert!(badge.right() <= px(280.) && badge.size.height == px(18.), "{badge:?}");
    assert!(cx.debug_bounds("rail-server-tag-JUB").is_some());
    for (id, guild) in [(7, "99"), (8, "99"), (9, "100")] {
        cache::set(
            id,
            Some(api::Tag {
                guild_id: guild.into(),
                name: format!("Server {guild}"),
                style: settings(2, "1").style,
            }),
        );
    }
    for (event, data, header, rail, show) in [
        (
            "guild_server_tag_updated",
            json!({"guild_id":"99","style":{"tag":"NEXT","color":"#a78bfa","badge":"lotus"},"revision":"2"}),
            "header-server-tag-NEXT",
            "rail-server-tag-NEXT",
            true,
        ),
        (
            "guild_boost_tier_change",
            json!({"guild_id":"99","old_tier":2,"new_tier":1}),
            "header-server-tag-NEXT",
            "rail-server-tag-NEXT",
            false,
        ),
        (
            "guild_boost_tier_change",
            json!({"guild_id":"99","old_tier":1,"new_tier":2}),
            "header-server-tag-BACK",
            "rail-server-tag-BACK",
            true,
        ),
        (
            "guild_server_tag_updated",
            json!({"guild_id":"99"}),
            "header-server-tag-BACK",
            "rail-server-tag-BACK",
            false,
        ),
    ] {
        home.update(cx, |home, cx| {
            assert!(home.server_tag_event(event, &data, cx));
            if data["style"].is_object() {
                let style = guild_style("99").unwrap();
                assert_eq!(serde_json::to_value(&style).unwrap(), data["style"]);
                for id in [7, 8] {
                    let tag = cache::lookup(id).unwrap();
                    assert_eq!(tag.guild_id, "99");
                    assert_eq!(tag.style, style);
                }
                assert_eq!(cache::lookup(9).unwrap().style.tag, "JUB");
            }
            if !show {
                assert!(guild_style("99").is_none());
                assert!(cache::lookup(8).is_none());
            }
        });
        draw(cx);
        assert_eq!(cx.debug_bounds(header).is_some(), show, "{header}");
        assert_eq!(cx.debug_bounds(rail).is_some(), show, "{rail}");
    }
    let calls = requests();
    assert_eq!(calls.len(), 5);
    assert!(calls
        .iter()
        .all(|line| line.starts_with("GET /api/v1/users/@me/server-tags ")));
    reset();
}

#[gpui::test]
fn tag_picker_keeps_the_avatar_name_and_right_aligned_badge_separate(cx: &mut gpui::TestAppContext) {
    use crate::{
        app_api::{CurrentUser, GuildSummary},
        home::{HomeData, Load},
    };
    use gpui::{size, Entity, Modifiers, Window};
    use serde_json::json;
    struct Profile(Entity<HomeView>);
    impl Render for Profile {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |home, cx| home.server_tag_picker(cx))
        }
    }
    let options = json!([
        {"identity":{"guild_id":"99","name":"One","tag":"SAME","badge":"fox","color":"#a78bfa"},"revision":"1","selected":true},
        {"identity":{"guild_id":"100","name":"Another studio","tag":"SAME","badge":"lotus","color":"#22d3ee"},"revision":"2","selected":false}
    ]);
    let (session, requests) = crate::app_api::fixture_session(vec![options.clone(), options[1]["identity"].clone()]);
    cx.update(jubbio_ui::init);
    reset();
    let (view, cx) = cx.add_window_view(|_, cx| {
        Profile(cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.realtime.snapshot_ready = true;
            home.load = Load::Ready(HomeData {
                session,
                me: CurrentUser {
                    id: 1,
                    ..Default::default()
                },
                guilds: vec![GuildSummary {
                    id: "99".into(),
                    name: "A long server name that should be truncated".into(),
                    ..Default::default()
                }],
                dms: vec![],
                friends: vec![],
            });
            home.settings = Some(crate::user_settings::SettingsState::new());
            home
        }))
    });
    cx.simulate_resize(size(px(278.), px(530.)));
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
    };
    draw(cx);
    let trigger = cx.debug_bounds("tag-choice").unwrap().center();
    cx.simulate_click(trigger, Modifiers::none());
    draw(cx);
    let mut edge = None;
    for (avatar, name, badge) in [
        ("tag-option-avatar-99", "tag-option-name-99", "tag-option-badge-99"),
        ("tag-option-avatar-100", "tag-option-name-100", "tag-option-badge-100"),
    ] {
        let avatar = cx.debug_bounds(avatar).unwrap();
        let name = cx.debug_bounds(name).unwrap();
        let badge = cx.debug_bounds(badge).unwrap();
        assert_eq!(avatar.size, size(px(28.), px(28.)));
        assert!(avatar.right() < name.left() && name.right() < badge.left() && badge.right() < px(278.));
        assert_eq!(avatar.center().y, badge.center().y);
        assert_eq!(*edge.get_or_insert(badge.right()), badge.right());
    }
    let target = cx.debug_bounds("tag-option-badge-100").unwrap().center();
    cx.simulate_click(target, Modifiers::none());
    draw(cx);
    assert_eq!(cache::lookup(1).unwrap().guild_id, "100");
    assert!(cx.debug_bounds("tag-option-name-100").is_none());
    let calls = requests();
    assert_eq!(calls.len(), 2);
    assert!(calls[1].starts_with("PUT /api/v1/users/@me/server-tag "));
    drop(view);
    reset();
}

#[gpui::test]
fn server_header_spacing_keeps_the_tag_and_member_row_clear(cx: &mut gpui::TestAppContext) {
    use crate::{
        app_api::{CurrentUser, GuildSummary},
        home::{HomeData, Load},
    };
    use gpui::{size, Entity, Window};

    struct Header(Entity<HomeView>);
    impl Render for Header {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let card = self.0.update(cx, |home, cx| home.server_header_card(0, cx));
            div().size_full().flex().flex_col().child(card)
        }
    }

    cx.update(jubbio_ui::init);
    reset();
    let (view, cx) = cx.add_window_view(|_, cx| {
        Header(cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.realtime.snapshot_ready = true;
            home.load = Load::Ready(HomeData {
                session: std::sync::Arc::new(crate::bench::OfflineSession),
                me: CurrentUser {
                    id: 1,
                    ..Default::default()
                },
                guilds: vec![GuildSummary {
                    id: "99".into(),
                    name: "Jubbio".into(),
                    member_count: Some(6184),
                    is_verified: Some(true),
                    ..Default::default()
                }],
                dms: vec![],
                friends: vec![],
            });
            home
        }))
    });
    let home = view.read_with(cx, |view, _| view.0.clone());
    for width in [208., 272., 400.] {
        for (banner, tagged) in [(true, true), (true, false), (false, true), (false, false)] {
            if tagged {
                cache::saved_design("99", &settings(2, "1"));
            } else {
                cache::hide_guild("99");
            }
            home.update(cx, |home, _| {
                home.viewport_w = if width < 248. { 560. } else { 1280. };
                let guild = &mut home.data_mut().unwrap().guilds[0];
                guild.banner_url = banner.then(|| "about:blank".into());
                guild.is_verified = Some(tagged);
            });
            cx.simulate_resize(size(px(width), px(350.)));
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear()
            });
            let surface = cx.debug_bounds("server-header-surface").unwrap();
            let avatar = cx.debug_bounds("server-header-avatar").unwrap();
            let title = cx.debug_bounds("server-header-title").unwrap();
            let name = cx.debug_bounds("server-header-name").unwrap();
            let tag = cx.debug_bounds("header-server-tag-JUB");
            let meta = cx.debug_bounds("server-header-meta").unwrap();
            let top = cx
                .debug_bounds("server-header-banner")
                .map_or(surface.top(), |b| b.bottom());
            assert!(title.top() - top >= px(9.) && surface.bottom() - meta.bottom() >= px(9.));
            assert_eq!(meta.top() - title.bottom(), px(4.), "width={width}, banner={banner}, tagged={tagged}");
            assert!(name.left() - avatar.right() >= px(10.) && name.size.width > px(12.));
            assert_eq!(tag.is_some(), tagged);
            if let Some(tag) = tag {
                assert!(tag.left() - name.right() >= px(6.) && tag.right() <= title.right());
                assert!((tag.center().y - name.center().y).abs() <= px(0.5));
            }
        }
    }
    reset();
}

#[gpui::test]
fn title_bar_tag_tracks_current_server_and_tier(cx: &mut gpui::TestAppContext) {
    use crate::{
        app_api::{CurrentUser, GuildSummary},
        home::{HomeData, Load},
    };
    use gpui::{size, Entity, Window};

    struct TopBar(Entity<HomeView>);
    impl Render for TopBar {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |home, cx| home.title_bar(true, window, cx))
        }
    }

    cx.update(jubbio_ui::init);
    reset();
    let (view, cx) = cx.add_window_view(|_, cx| {
        TopBar(cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.realtime.snapshot_ready = true;
            home.load = Load::Ready(HomeData {
                session: std::sync::Arc::new(crate::bench::OfflineSession),
                me: CurrentUser {
                    id: 1,
                    ..Default::default()
                },
                guilds: ["99", "100"]
                    .into_iter()
                    .map(|id| GuildSummary {
                        id: id.into(),
                        name: "Shared server name long enough to truncate in the title bar".into(),
                        ..Default::default()
                    })
                    .collect(),
                dms: vec![],
                friends: vec![],
            });
            home
        }))
    });
    let home = view.read_with(cx, |view, _| view.0.clone());
    let mut design = settings(2, "1");
    cache::saved_design("99", &design);
    design.style.tag = "NEXT".into();
    cache::saved_design("100", &design);
    cx.simulate_resize(size(px(620.), px(320.)));
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
    };
    home.update(cx, |home, cx| home.select(Some(0), cx));
    draw(cx);
    let tag = cx.debug_bounds("title-bar-server-tag-JUB").unwrap();
    let name = cx.debug_bounds("title-bar-page-name").unwrap();
    let inbox = cx.debug_bounds("inbox-button").unwrap();
    assert!(name.right() < tag.left() && tag.right() < inbox.left());
    assert!((name.center().y - tag.center().y).abs() <= px(1.));
    home.update(cx, |home, cx| home.select(Some(1), cx));
    draw(cx);
    assert!(cx.debug_bounds("title-bar-server-tag-JUB").is_none());
    assert!(cx.debug_bounds("title-bar-server-tag-NEXT").is_some());
    home.update(cx, |home, cx| {
        home.server_tag_event(
            "guild_boost_tier_change",
            &serde_json::json!({"guild_id":"100","old_tier":2,"new_tier":1}),
            cx,
        );
    });
    draw(cx);
    assert!(cx.debug_bounds("title-bar-server-tag-NEXT").is_none());
    home.update(cx, |home, cx| home.select(None, cx));
    draw(cx);
    assert!(cx.debug_bounds("server-tag-caption").is_none());
    reset();
}
