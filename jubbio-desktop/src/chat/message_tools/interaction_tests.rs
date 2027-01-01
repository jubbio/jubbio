//! Exercises the normal HomeView routes with local chat-history data only.
use super::*;
use crate::chat::emoji_picker::Mode;
use gpui::{px, size, Modifiers};
use serde_json::json;

fn setup(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
}

fn fixture(cx: &mut Context<HomeView>) -> HomeView {
    let mut view = HomeView::create(cx, false);
    view.bench_start("chat-history".into(), cx);
    view.bench = None;
    view.stores.guild_emojis.entry("qa-guild".into()).or_default();
    if let Some(Fetch::Ready(groups)) = view.server.as_mut().map(|s| &mut s.channels) {
        for channel in groups.iter_mut().flat_map(|g| &mut g.channels) {
            channel.effective_permissions = Some(u64::MAX);
        }
    }
    view
}

#[gpui::test]
fn sidebar_mention_uses_current_name_and_caret_only_in_its_source_chat(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| fixture(cx));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let member = crate::server::member_of(
                &json!({
                    "user_id":77, "nickname":"Güneş", "display_name":"Eski", "username":"gunes_7"
                }),
                "online",
                0,
            );
            view.server.as_mut().unwrap().members = Fetch::Ready(vec![crate::server::Line::Member(member)]);
            let labels = mention_labels(&json!([{"id":77, "display_name":"Eski"}]));
            assert_eq!(view.selected_mention_label("77", "gunes_7", &labels), "Güneş");
            view.composer.update(cx, |input, cx| {
                input.set_text("a.b", cx);
                input.replace_completion(1..2, " ", cx);
            });
            view.mention_sidebar_member(Some("qa-guild".into()), 77, "qa-chat", window, cx);
            view.mention_sidebar_member(Some("qa-guild".into()), 90, "qa-lobby", window, cx);
            assert_eq!(view.composer.read(cx).text(), "a b");
            view.mention_sidebar_member(Some("qa-guild".into()), 77, "qa-lobby", window, cx);
            assert_eq!(view.composer.read(cx).text(), "a <@77> b");
            assert!(view.composer.read(cx).is_focused(window));
        })
    });
}

#[gpui::test]
fn shift_keeps_composer_picker_open_without_leaking_into_another_chat(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| fixture(cx));
    view.update(cx, |view, cx| {
        view.toggle_composer_picker(Mode::Emoji, cx);
        for emoji in ["🌍", "🎉"] {
            view.emoji_picker_select(emoji.into(), true, cx);
            assert!(view.message_ui.emoji_picker.is_some());
        }
        view.emoji_picker_select("👍".into(), false, cx);
        assert!(view.message_ui.emoji_picker.is_none());
        assert_eq!(view.composer.read(cx).text(), "🌍🎉👍");
        view.toggle_composer_picker(Mode::Emoji, cx);
        view.server.as_mut().unwrap().channel = Some("qa-chat".into());
        view.emoji_picker_select("🎁".into(), true, cx);
        assert!(view.message_ui.emoji_picker.is_none());
        assert_eq!(view.composer.read(cx).text(), "🌍🎉👍");
    });
}

#[gpui::test]
fn plain_up_skips_deleted_and_private_messages_and_protects_drafts(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| fixture(cx));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let me = view.data().unwrap().me.id;
            let rows = view.open_rows_mut().unwrap();
            for row in rows.iter_mut().rev().take(3) {
                row.author_id = me.to_string();
                row.author.as_mut().unwrap().id = me;
                row.content = "Düzelt".into();
            }
            let mut last = rows.iter_mut().rev();
            last.next().unwrap().deleted_at = Some("2026-12-12T12:00:00Z".into());
            last.next().unwrap().flags = 1 << 24;
            let expected = last.next().unwrap().id.clone();
            view.composer.read(cx).focus(window);
            let up = gpui::Keystroke::parse("up").unwrap();
            let shifted = gpui::Keystroke::parse("shift-up").unwrap();
            assert!(!view.edit_last_authored(&shifted, window, cx));
            view.composer.update(cx, |input, cx| input.set_text("Taslak", cx));
            assert!(!view.edit_last_authored(&up, window, cx));
            assert_eq!(view.composer.read(cx).text(), "Taslak");
            view.composer.update(cx, |input, cx| input.set_text("", cx));
            assert!(view.composer_autocomplete_key(&up, window, cx));
            assert_eq!(view.editing.as_ref(), Some(&expected));
            assert_eq!(view.composer.read(cx).text(), "Düzelt");
        })
    });
}

#[gpui::test]
fn hovering_message_text_activates_its_author_row(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| fixture(cx));
    cx.simulate_resize(size(px(1280.), px(960.)));
    view.read_with(cx, |home, _| {
        home.server.as_ref().unwrap().messages_list.scroll_to_bottom()
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let body = cx.debug_bounds("message-body-495").unwrap();
    cx.simulate_mouse_move(body.center(), None, Modifiers::none());
    view.read_with(cx, |home, _| {
        assert_eq!(home.message_ui.hovered_message.as_deref(), Some("495"))
    });
    cx.simulate_mouse_move(gpui::point(px(2.), px(2.)), None, Modifiers::none());
    view.read_with(cx, |home, _| assert!(home.message_ui.hovered_message.is_none()));
}

#[gpui::test]
fn voice_note_moves_between_the_virtual_row_and_floating_controls(cx: &mut gpui::TestAppContext) {
    // TestWindow has no OS handle, so no sound starts: the reports of the engine are played back by hand.
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = fixture(cx);
        let server = view.server.as_mut().unwrap();
        server.pagination.has_more = false;
        let row = view
            .open_rows_mut()
            .unwrap()
            .iter_mut()
            .find(|row| row.id == "497")
            .unwrap();
        row.content.clear();
        row.attachments = vec![crate::app_api::Attachment {
            id: "771".into(),
            message_id: row.id.clone(),
            content_type: "audio/ogg".into(),
            filename: "voice.ogg".into(),
            url: "https://example.invalid/voice.ogg".into(),
            ..Default::default()
        }];
        view
    });
    let draw = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..3 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
        }
    };
    cx.simulate_resize(size(px(1280.), px(960.)));
    let list = view.read_with(cx, |home, _| home.server.as_ref().unwrap().messages_list.clone());
    list.scroll_to_bottom();
    draw(cx);
    let play = cx.debug_bounds("audio-play-771").expect("voice attachment");
    let wave = cx.debug_bounds("audio-wave-771").expect("waveform");
    cx.simulate_click(play.center(), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("audio-inline").is_some());
    assert!(cx.debug_bounds("conversation.stop").is_none());
    // the player is the same pill in the same place, before and while it plays
    assert_eq!(cx.debug_bounds("audio-play-771"), Some(play));
    assert_eq!(cx.debug_bounds("audio-wave-771"), Some(wave));
    let look = |cx: &mut gpui::VisualTestContext| {
        view.read_with(cx, |home, _| {
            let row = home.open_rows().unwrap().iter().find(|row| row.id == "497").unwrap();
            let look = home.audio_look(row, &row.attachments[0]);
            (look.playing, look.filled, look.remaining)
        })
    };
    use crate::video::audio::{report_for_test as report, Event};
    assert_eq!(look(cx), (true, 0, "0:00".into()));
    report(Event::Time, 4., 8.);
    cx.run_until_parked();
    assert_eq!(look(cx), (true, 16, "0:04".into()));
    // pause holds the place, a click on the waveform moves it, the same button goes on
    cx.simulate_click(play.center(), Modifiers::none());
    assert_eq!(look(cx), (false, 16, "0:04".into()));
    draw(cx);
    cx.simulate_click(gpui::point(wave.left() + wave.size.width / 4., wave.center().y), Modifiers::none());
    assert_eq!((look(cx).0, look(cx).2), (false, "0:06".into()));
    assert!(view.read_with(cx, |home, _| home.gallery.is_none()));
    cx.simulate_click(play.center(), Modifiers::none());
    assert!(look(cx).0);
    // the end rewinds it and leaves the length on the pill
    report(Event::Ended, 0., 8.);
    cx.run_until_parked();
    draw(cx);
    assert_eq!(look(cx), (false, 0, "0:08".into()));
    cx.simulate_click(play.center(), Modifiers::none());
    assert!(look(cx).0);
    list.scroll_to_reveal_item(0);
    draw(cx);
    let jump = cx.debug_bounds("conversation.audioJump").expect("floating return");
    assert!(cx.debug_bounds("conversation.stop").is_some());
    view.read_with(cx, |home, _| assert!(home.audio_floating()));
    cx.simulate_click(jump.center(), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("audio-inline").is_some());
    assert!(cx.debug_bounds("conversation.stop").is_none());
    list.scroll_to_reveal_item(0);
    draw(cx);
    let stop = cx.debug_bounds("conversation.stop").expect("floating stop");
    cx.simulate_click(stop.center(), Modifiers::none());
    draw(cx);
    view.read_with(cx, |home, _| assert!(home.message_ui.tools.playing.is_none()));
    assert!(cx.debug_bounds("conversation.audioJump").is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn pin_banner_uses_real_deadlines_and_picker_cancellation(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| fixture(cx));
    view.update(cx, |view, cx| {
        for (case, shown) in [("pin", true), ("pin-permanent", true), ("pin-expired", false)] {
            view.bench_message_extra(case, cx);
            assert_eq!(view.pin_banner(true, px(0.), cx).is_some(), shown, "{case}");
            assert!(view.pin_banner(false, px(0.), cx).is_none());
        }
        for case in ["pin-picker", "pin-custom"] {
            view.bench_message_extra(case, cx);
            assert!(view.pin_duration_dialog(cx).is_some(), "{case}");
            assert!(view.cancel_pin_duration(cx));
            assert!(view.pin_duration_dialog(cx).is_none());
        }
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn archive_restores_reads_without_changing_the_inbox_badge(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| fixture(cx));
    view.update(cx, |view, cx| {
        view.bench_message_extra("mentions", cx);
        assert!(!view.inbox.mentions.all);
        assert_eq!(view.inbox.mentions.rows.len(), 2);
        assert!(view.inbox.mentions.rows.iter().all(|row| !row.read));
        let badge = view.inbox.rows.len();
        view.bench_message_extra("mentions-all", cx);
        assert_eq!(view.inbox.mentions.rows.len(), 4);
        assert_eq!(view.inbox.rows.len(), badge);
        view.inbox_clear_channel("qa-lobby");
        assert_eq!(view.inbox.mentions.rows.len(), 4);
        assert!(view.inbox.mentions.rows.iter().all(|row| row.read));
        view.bench_message_extra("mentions", cx);
        view.inbox_clear_channel("qa-lobby");
        assert!(view.inbox.mentions.rows.is_empty());
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn cached_mention_previews_fit_the_popup_and_hide_after_disconnect(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = fixture(cx);
        view.bench_message_extra("mentions-all", cx);
        view
    });
    cx.simulate_resize(size(px(840.), px(630.)));
    let draw = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..3 {
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear();
            });
        }
    };
    draw(cx);
    view.read_with(cx, |view, _| {
        let first = &view.inbox.mentions.rows[0];
        assert!(view.inbox_history_allowed(first, None));
        assert_eq!(first.id, "mention:498");
    });
    let panel = cx.debug_bounds("inbox-panel").unwrap();
    let preview = cx.debug_bounds("inbox-preview-body-mention:498").expect("readable mention preview");
    assert!(preview.left() > panel.left() && preview.right() < panel.right());
    assert!(preview.size.height > px(16.) && panel.contains(&preview.center()));
    view.update(cx, |view, cx| {
        view.realtime.status = crate::gateway::ConnectionStatus::Disconnected;
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("inbox-preview-body-mention:498").is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn thread_preserves_membership_hit_area_and_folds_only_the_parent(cx: &mut gpui::TestAppContext) {
    setup(cx);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = fixture(cx);
        view.seed_message_thread_preview(true, "locked", cx);
        view
    });
    cx.simulate_resize(size(px(1640.), px(920.)));
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear());
    }
    for id in [
        "channel-chat-card",
        "thread-resize",
        "thread-header",
        "thread-back",
        "thread-actions",
        "thread-source",
        "thread-label-conversation.joined",
    ] {
        assert!(cx.debug_bounds(id).is_some(), "missing {id}");
    }
    let check_source = |cx: &mut gpui::VisualTestContext| {
        let head = cx.debug_bounds("thread-header").unwrap();
        let source = cx.debug_bounds("thread-source").unwrap();
        let arrow = cx.debug_bounds("thread-source-jump").unwrap();
        assert!(source.left() >= head.left() && source.right() <= head.right());
        assert!(arrow.left() > source.left() && arrow.right() < source.right());
        assert!(source.contains(&arrow.center()));
    };
    check_source(cx);
    let parent = cx.debug_bounds("channel-chat-card").unwrap();
    assert!(parent.right() <= cx.debug_bounds("thread-header").unwrap().left());
    let bounds = cx.debug_bounds("thread-membership").unwrap();
    cx.simulate_mouse_move(bounds.center(), None, Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("thread-label-conversation.leave").is_some());
    assert_eq!(cx.debug_bounds("thread-membership"), Some(bounds));
    // Settle the reveal before checking that a narrow window hides the parent.
    // The transition advances by at most 45 ms per rendered frame.
    for _ in 0..4 {
        cx.executor().advance_clock(std::time::Duration::from_millis(45));
        cx.update(|window, cx| window.draw(cx).clear());
    }
    cx.simulate_resize(size(px(820.), px(820.)));
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear());
    }
    assert!(cx.debug_bounds("channel-chat-card").is_none());
    assert!(cx.debug_bounds("thread-source").is_some());
    check_source(cx);
    view.read_with(cx, |view, _| {
        assert!(view.message_thread_reply_denied("81273454733"));
        assert!(!view.message_thread_reply_denied("qa-lobby"));
    });
}
