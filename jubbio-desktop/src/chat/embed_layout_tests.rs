use crate::{app_api::Message, home::HomeView};
use gpui::{
    div, list, prelude::*, px, size, AppContext, Context, Entity, IntoElement, ListAlignment, ListState, Render,
    TestAppContext, VisualTestContext, Window,
};
use serde_json::json;

struct EmbedFixture {
    home: Entity<HomeView>,
    message: Message,
    list: ListState,
}

#[gpui::test]
fn copying_collapsed_code_copies_every_line_and_restarts_confirmation(cx: &mut TestAppContext) {
    use std::time::Duration;

    let code = (1..=16).map(|line| format!("line {line}")).collect::<Vec<_>>().join("\n");
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(), flags: 32768,
        components: Some(vec![json!({"type": 10, "content": format!("```js\n{code}\n```")})]),
        ..Default::default()
    });
    draw(&view, cx, 550.0);
    let button = cx.debug_bounds("code-copy-button").unwrap();
    let copied = |cx: &mut VisualTestContext| view.read_with(cx, |fixture, cx| {
        !fixture.home.read(cx).message_ui.code_copy_feedback.is_empty()
    });
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(copied(cx));
    let clipboard = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()).unwrap());
    assert_eq!(clipboard.trim_end_matches('\n'), code);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(1100));
    cx.run_until_parked();
    assert!(copied(cx));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!copied(cx));
}
impl Render for EmbedFixture {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let home = self.home.clone();
        let message = self.message.clone();
        div()
            .size_full()
            .children(self.home.update(cx, |home, cx| home.message_component_popup(cx)))
            .child(
                list(self.list.clone(), move |index, _, cx| {
                    if index == 1 {
                        return div()
                            .h(px(300.0))
                            .debug_selector(|| "after-embed".into())
                            .into_any_element();
                    }
                    home.update(cx, |home, cx| {
                        div()
                            .w_full()
                            .debug_selector(|| "embed-message-row".into())
                            .child(home.message_row(&message, false, cx))
                            .into_any_element()
                    })
                })
                .size_full(),
            )
    }
}

#[gpui::test]
fn markdown_depth_keeps_excess_markup_literal_and_resets_for_siblings(cx: &mut TestAppContext) {
    use super::text::MAX_MARKDOWN_DEPTH;

    let excess = "> ".repeat(32);
    let content = format!(
        "{}{excess}**metin**\n> **sonraki**\n>>> # -# **{}> son**",
        "> ".repeat(MAX_MARKDOWN_DEPTH),
        "> ".repeat(MAX_MARKDOWN_DEPTH - 4),
    );
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(),
        content,
        ..Default::default()
    });
    view.update(cx, |fixture, cx| {
        fixture.home.update(cx, |home, _| home.message_ui.selection.key = fixture.message.id.clone());
    });
    draw(&view, cx, 550.0);
    assert_inside_row(cx, "message-text-123456-0");
    view.read_with(cx, |fixture, cx| {
        let text = &fixture.home.read(cx).message_ui.selection.text;
        assert_eq!(text, &format!("{excess}**metin**sonraki> son"));
    });
}

#[gpui::test]
fn hidden_spoiler_words_reveal_on_the_first_click_without_selecting_them(cx: &mut TestAppContext) {
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(), content: "||hidden|| ||**another**||".into(), ..Default::default()
    });
    draw(&view, cx, 420.);
    let first = cx.debug_bounds("spoiler-123456:0").unwrap();
    assert!(first.size.width > px(10.) && first.size.height > px(0.));
    cx.simulate_click(first.center(), gpui::Modifiers::none());
    draw(&view, cx, 420.);
    view.read_with(cx, |fixture, cx| {
        let home = fixture.home.read(cx);
        assert!(home.revealed.contains("123456:0"));
        assert!(!home.revealed.contains("123456:1"));
        assert!(home.message_ui.selection.key.is_empty());
    });
    assert!(cx.debug_bounds("message-text-123456-0").is_some());
    let second = cx.debug_bounds("spoiler-123456:1").unwrap();
    cx.simulate_click(second.center(), gpui::Modifiers::none());
    view.read_with(cx, |fixture, cx| assert!(fixture.home.read(cx).revealed.contains("123456:1")));
}

#[gpui::test]
fn channel_mentions_show_their_type_icon_in_chat(cx: &mut TestAppContext) {
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(),
        content: "<#100> <#101> <#102> <#103>".into(),
        ..Default::default()
    });
    view.update(cx, |fixture, cx| {
        fixture.home.update(cx, |home, cx| {
            home.bench_start("chat-history".into(), cx);
            home.bench = None;
            let channels = ["url", "announcement", "stage", "text"]
                .into_iter()
                .enumerate()
                .map(|(i, kind)| crate::app_api::Channel {
                    id: (100 + i).to_string(),
                    name: kind.into(),
                    channel_type: kind.into(),
                    effective_permissions: Some(u64::MAX),
                    ..Default::default()
                })
                .collect();
            home.server.as_mut().unwrap().set_channels(crate::home::Fetch::Ready(vec![
                crate::app_api::ChannelCategory { channels, ..Default::default() },
            ]));
        });
    });
    draw(&view, cx, 420.);
    for selector in ["mention-icon-url", "mention-icon-announcement", "mention-icon-stage"] {
        assert_inside_row(cx, selector);
    }
    assert!(cx.debug_bounds("mention-icon-text").is_none());
}

#[gpui::test]
fn announcement_copy_shows_channel_icon(cx: &mut TestAppContext) {
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(), content: "update".into(), webhook_id: Some("43".into()),
        flags: super::announcement::COPY, ..Default::default()
    });
    draw(&view, cx, 375.0);
    assert!(cx.debug_bounds("message-badge-HOOK").is_none());
    assert_eq!(cx.debug_bounds("msg-123456-copy").unwrap().size, gpui::size(px(18.), px(18.)));
}

#[gpui::test]
fn slash_header_renders_above_private_and_public_replies(cx: &mut TestAppContext) {
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(), content: "ok".into(), ephemeral: true, flags: 64,
        application_id: Some("42".into()),
        interaction_id: Some("101".into()),
        interaction_metadata: Some(json!({"type":2, "name":"play","command_id":"9007199254740993",
            "user":{"id":"55","username":"Ada"}})),
        ..Default::default()
    });
    draw(&view, cx, 375.0);
    let header = cx.debug_bounds("slash-attribution").unwrap();
    let card = cx.debug_bounds("private-message-card").unwrap();
    assert!(header.bottom() <= card.top() && header.size.width > px(0.0));
    let command_height = cx.debug_bounds("slash-command-label").unwrap().size.height;
    assert_eq!(cx.debug_bounds("message-badge-BOT").unwrap().size.height, command_height);
    view.update(cx, |fixture, cx| {
        fixture.message.ephemeral = false;
        fixture.message.flags = 0;
        fixture.list.reset(2);
        cx.notify();
    });
    draw(&view, cx, 375.0);
    assert!(cx.debug_bounds("slash-attribution").is_some());
    assert!(cx.debug_bounds("private-message-card").is_none());
    assert_eq!(cx.debug_bounds("message-badge-BOT").unwrap().size.height, command_height);
    view.update(cx, |fixture, cx| {
        fixture.message.webhook_id = Some("43".into());
        fixture.list.reset(2);
        cx.notify();
    });
    draw(&view, cx, 375.0);
    assert_eq!(cx.debug_bounds("message-badge-HOOK").unwrap().size.height, command_height);
}

#[gpui::test]
fn ephemeral_help_renders_command_labels_in_wrapped_markdown(cx: &mut TestAppContext) {
    let (view, cx) = fixture(cx, Message {
        id: "ephemeral-101".into(),
        ephemeral: true,
        flags: 64,
        interaction_id: Some("101".into()),
        content: concat!(
            "**Jubbio Müzik**\nBir ses kanalına katıl. </play:657745075136110592> ile şarkı ekle.\n",
            "**Keşfet**  </search:657745075731701760> · </preview:657745076058857472> · ",
            "</playnext:657745075438100480> · </nowplaying:657745076348264448>\n",
            "**Konum ve ses**  </seek:657745078202146816> `1:30` · </volume:657745078491553792> `75`\n",
            "Yardım için </help:657745074787983360> kullan.",
        ).into(),
        ..Default::default()
    });
    view.update(cx, |fixture, cx| {
        fixture.home.update(cx, |home, _| home.message_ui.selection.key = fixture.message.id.clone());
    });
    draw(&view, cx, 375.0);
    let card = cx.debug_bounds("private-message-card").unwrap();
    for selector in [
        "message-command-mention-/play", "message-command-mention-/search",
        "message-command-mention-/preview", "message-command-mention-/playnext",
        "message-command-mention-/nowplaying", "message-command-mention-/seek",
        "message-command-mention-/volume", "message-command-mention-/help",
    ] {
        let label = cx.debug_bounds(selector).unwrap_or_else(|| panic!("missing {selector}"));
        assert!(label.left() >= card.left() && label.right() <= card.right() && label.size.width > px(0.0));
    }
    view.read_with(cx, |fixture, cx| {
        let text = &fixture.home.read(cx).message_ui.selection.text;
        assert!(text.contains("/play") && text.contains("/help"));
        assert!(!text.contains("</") && !text.contains("657745"));
    });
}

#[gpui::test]
fn lab_limits_text_wraps_inside_the_message_column(cx: &mut TestAppContext) {
    let message = Message {
        id: "123456".into(),
        flags: 32768,
        components: Some(
            std::iter::once(json!({"type": 10, "content": "x".repeat(4000)}))
                .chain((0..39).map(|_| json!({"type": 14})))
                .collect(),
        ),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    draw(&view, cx, 550.0);
    let row = cx.debug_bounds("embed-message-row").unwrap();
    let text = cx.debug_bounds("message-text-123456:component:0-0").unwrap();
    assert!(text.right() <= row.right() && text.size.height > px(100.0));
    assert!(text.bottom() <= row.bottom());
}

#[gpui::test]
fn component_only_edit_resolves_a_cached_user_and_omits_the_edited_label(cx: &mut TestAppContext) {
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(),
        flags: 32768,
        is_edited: true,
        edited_at: Some("2026-12-03T14:28:00Z".into()),
        components: Some(vec![json!({"type": 10, "content": "Local SDK · <@64019563271947879>"})]),
        ..Default::default()
    });
    view.update(cx, |fixture, cx| {
        fixture.home.update(cx, |home, _| {
            home.stores.users.insert("64019563271947879".into(), json!({"username": "polatalemdars"}));
        });
    });
    draw(&view, cx, 550.0);
    assert!(cx.debug_bounds("message-user-mention-@polatalemdars").is_some());
    assert!(cx.debug_bounds("message-edited-label").is_none());

    view.update(cx, |fixture, _| {
        fixture.message.flags = 0;
        fixture.message.components = None;
        super::message_policy::patch_message_content(&mut fixture.message, &json!({
            "content": "Updated message <@64019563271947880>",
            "mentions": {"users": [{"id": "64019563271947880", "username": "edit-target"}]}
        }));
    });
    draw(&view, cx, 550.0);
    let label = cx.debug_bounds("message-edited-label").unwrap();
    let mention = cx.debug_bounds("message-user-mention-@edit-target").unwrap();
    assert!(label.left() >= mention.right());
    assert!((label.center().y - mention.center().y).abs() <= px(1.0));
}

#[gpui::test]
fn edited_label_follows_the_last_line_of_a_wrapped_message(cx: &mut TestAppContext) {
    let content = format!("{}\nson", "uzun ".repeat(12));
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(),
        content,
        edited_at: Some("2026-12-03T14:28:00Z".into()),
        ..Default::default()
    });
    draw(&view, cx, 300.0);
    let first = cx.debug_bounds("message-text-123456-0").unwrap();
    let last = cx.debug_bounds("message-text-123456-61").unwrap();
    let label = cx.debug_bounds("message-edited-label").unwrap();
    assert!(last.top() > first.top());
    assert!(label.left() >= last.right());
    assert!((label.center().y - last.center().y).abs() <= px(1.0));
}

#[gpui::test]
fn component_select_popup_matches_the_trigger_and_flips_below_near_top(cx: &mut TestAppContext) {
    let message = Message {
        id: "123456".into(),
        components: Some(vec![json!({"type": 3, "custom_id": "sample", "options": [
            {"label": "First", "value": "first", "default": true},
            {"label": "Second", "value": "second", "description": "A second line"}
        ]})]),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    draw(&view, cx, 550.0);
    let trigger = cx.debug_bounds("component-select-trigger-123456:component:0").unwrap();
    cx.simulate_click(trigger.center(), gpui::Modifiers::none());
    cx.update(|window, cx| {
        window.draw(cx).clear();
    });
    let popup = cx.debug_bounds("component-select-popup").unwrap();
    assert!((popup.left() - trigger.left()).abs() <= px(1.0));
    assert!((popup.size.width - trigger.size.width).abs() <= px(1.0));
    assert!((popup.top() - trigger.bottom() - px(4.0)).abs() <= px(1.0));
}

#[gpui::test]
fn component_select_popup_moves_with_the_trigger_in_the_same_frame(cx: &mut TestAppContext) {
    let message = Message {
        id: "123456".into(),
        components: Some(vec![
            json!({"type": 10, "content": "hello\n".repeat(10)}),
            json!({"type": 3, "custom_id": "sample", "options": [{"label": "First", "value": "first"}]}),
        ]),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    cx.simulate_resize(size(px(550.0), px(400.0)));
    cx.update(|window, cx| window.draw(cx).clear());
    let selector = "component-select-trigger-123456:component:1";
    let trigger = cx.debug_bounds(selector).unwrap();
    assert!(trigger.bottom() < px(400.0), "trigger outside the test viewport: {trigger:?}");
    cx.simulate_click(trigger.center(), gpui::Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    let popup = cx.debug_bounds("component-select-popup").unwrap();
    assert!((trigger.top() - popup.bottom() - px(4.0)).abs() <= px(1.0));

    view.update(cx, |fixture, cx| {
        fixture.list.scroll_by(px(25.0));
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let moved_trigger = cx.debug_bounds(selector).unwrap();
    let moved_popup = cx.debug_bounds("component-select-popup").unwrap();
    assert!(moved_trigger.top() < trigger.top() - px(10.0));
    assert!((moved_trigger.top() - moved_popup.bottom() - px(4.0)).abs() <= px(1.0));
}

fn fixture(cx: &mut TestAppContext, message: Message) -> (Entity<EmbedFixture>, &mut VisualTestContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    cx.add_window_view(|_, cx| {
        let key = format!("component-layout-{}", message.id);
        let home = cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.revealed.insert(key);
            home
        });
        EmbedFixture {
            home,
            message,
            list: ListState::new(2, ListAlignment::Top, px(0.0)),
        }
    })
}

fn draw(view: &Entity<EmbedFixture>, cx: &mut VisualTestContext, width: f32) {
    // Keep the following row visible after a resize, even when several embeds wrap.
    cx.simulate_resize(size(px(width), px(1600.0)));
    view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| {
        window.draw(cx).clear();
    });
}

fn assert_inside_row(cx: &mut VisualTestContext, selector: &'static str) {
    let row = cx.debug_bounds("embed-message-row").expect("message row");
    let content = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    let body = cx.debug_bounds("message-body-123456");
    let container = cx.debug_bounds("component-container-123456:component:0");
    let inner = cx.debug_bounds("component-content-123456:component:0");
    assert!(content.bottom() <= row.bottom() + px(1.0), "{selector} extends beyond measured row: row={row:?}, content={content:?}, body={body:?}, container={container:?}, inner={inner:?}");
    assert!(
        content.left() >= row.left() && content.right() <= row.right() + px(1.0),
        "{selector} overflows horizontally: row={row:?}, content={content:?}"
    );
    let after = cx
        .debug_bounds("after-embed")
        .expect("next message in the test viewport");
    assert!(
        after.top() >= row.bottom() - px(1.0),
        "the next message overlaps {selector}: row={row:?}, next={after:?}"
    );
}

#[gpui::test]
fn jubeat_progress_survives_gateway_numbers_resizing_hover_and_edits(cx: &mut TestAppContext) {
    let packet = json!({
        "id": "123456", "channel_id": "42", "application_id": "3", "flags": 32768,
        "components": [{"type": 17.0, "accent_color": 16751214.0, "components": [
            {"type": 12.0, "items": [{"media": {"url": "attachment://player.png", "width": 1200, "height": 440}}]},
            {"type": 100.0, "duration": 211.0, "position": 123.0, "updated_at": 1700000000000.0,
             "playing": false, "seekable": true, "custom_id": "song:42:seek"},
            {"type": 10.0, "content": "**Çalıyor** · YouTube"},
            {"type": 10.0, "content": "Ses %75 · Sıra boş"},
            {"type": 1.0, "components": [{"type": 2.0, "label": "Duraklat", "style": 1, "custom_id": "pause"}]}
        ]}]
    });
    let raw = rmp_serde::from_slice(&rmp_serde::to_vec(&packet).unwrap()).unwrap();
    let message = crate::realtime::parse_realtime_message(&raw).unwrap();
    let (view, cx) = fixture(cx, message);
    let selector = "message-progress-123456:component:0/1";
    let track_id = "progress-track-123456:component:0/1";
    let fill_id = "progress-fill-123456:component:0/1";
    for width in [320.0, 550.0, 850.0] {
        draw(&view, cx, width);
        assert_inside_row(cx, selector);
        let image = cx.debug_bounds("component-media-123456:component:0/0/media/0/0").unwrap();
        let status = cx.debug_bounds("message-component-123456:component:0/2").unwrap();
        let bar = cx.debug_bounds(selector).unwrap();
        let track = cx.debug_bounds(track_id).unwrap();
        let fill = cx.debug_bounds(fill_id).unwrap();
        assert_eq!(bar.size.height, px(24.0));
        assert!((bar.left() - image.left()).abs() <= px(1.) && (bar.right() - image.right()).abs() <= px(1.));
        assert!((bar.top() - image.bottom() - px(8.0)).abs() <= px(1.0));
        assert!((status.top() - bar.bottom() - px(8.0)).abs() <= px(1.0));
        assert!(track.size.width > px(80.0) && track.left() > bar.left() && track.right() < bar.right());
        assert_eq!(fill.size.height, px(6.0));
        assert!((fill.size.width - track.size.width * (123.0 / 211.0)).abs() <= px(1.0));
    }
    let track = cx.debug_bounds(track_id).unwrap();
    cx.simulate_mouse_move(track.center(), None, gpui::Modifiers::none());
    draw(&view, cx, 850.0);
    let marker = cx.debug_bounds("progress-preview-1:45").expect("hover time");
    assert!(marker.size.width > px(16.) && marker.bottom() <= track.top() + px(1.0));
    cx.simulate_mouse_move(gpui::point(px(0.), px(0.)), None, gpui::Modifiers::none());
    view.update(cx, |fixture, cx| {
        let sample = &mut fixture.message.components.as_mut().unwrap()[0]["components"][1];
        sample["position"] = json!(52.75);
        sample["updated_at"] = json!(1700000001000u64);
        cx.notify();
    });
    draw(&view, cx, 850.0);
    assert!(cx.debug_bounds("progress-preview-1:45").is_none());
    assert!((cx.debug_bounds(fill_id).unwrap().size.width - track.size.width * 0.25).abs() <= px(1.0));
    // A click on the elapsed label focuses the slider without seeking.
    let bar = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(gpui::point(bar.left() + px(5.), bar.center().y), gpui::Modifiers::none());
    let seeking = |cx: &mut VisualTestContext| view.read_with(cx, |fixture, cx| {
        fixture.home.read(cx).message_ui.components.pending.contains("123456:component:0/1")
    });
    assert!(!seeking(cx));
    cx.simulate_keystrokes("right");
    assert!(seeking(cx), "the focused slider must handle the arrow key");
    view.update(cx, |fixture, cx| {
        fixture.message.components.as_mut().unwrap()[0]["components"][1]["duration"] = json!(0);
        cx.notify();
    });
    draw(&view, cx, 850.0);
    assert!(cx.debug_bounds(selector).is_none());
}

#[gpui::test]
fn component_embed_footer_stays_inside_the_measured_message_row(cx: &mut TestAppContext) {
    let message = Message {
        id: "123456".into(),
        flags: 32768,
        components: Some(vec![json!({"type":17,"accent_color": 65280,"components":[
            {"type":10,"content":"SUPPORT / HELP CENTER"},
            {"type":10,"content":"## Support center\nCreate a request using the button below. Our team will help you in a private channel as soon as possible."},
            {"type":14,"divider":true},
            {"type":10,"content":"**REQUEST TOPICS**\nComplaint\nSupport\nQuestion\nPartnership\n**PRIVATE CHANNEL**\nOnly you and the support team can see your request."},
            {"type":14,"divider":true},
            {"type":1,"components":[{"type":2,"style":5,"label":"Create support request","url":"https://example.com"}]},
            {"type":10,"content":"SUPPORT SERVICE - Safe and fast help. Powered by the support team."}
        ]})]),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    for width in [320.0, 550.0, 850.0, 320.0] {
        draw(&view, cx, width);
        assert_inside_row(cx, "message-component-123456:component:0/6");
    }
}

#[gpui::test]
fn classic_embeds_wrap_fields_and_footers_without_overlapping_the_next_message(cx: &mut TestAppContext) {
    let embed = json!({"author":{"name":"An author with a long display name that must wrap inside the card"},
        "title":"An embed title that is long enough to occupy multiple lines in a narrow message column",
        "description":"Description line one.\nDescription line two with additional information.\nDescription line three.",
        "fields":[{"name":"FIRST FIELD","value":"A long field value that wraps onto several lines without a fixed height."},
                  {"name":"SECOND FIELD","value":"One\nTwo\nThree\nFour","inline":true}],
        "footer":{"text":"Footer text with enough detail to wrap onto multiple lines and remain inside the message row."}});
    let message = Message {
        id: "123456".into(),
        embeds: json!([embed.clone(), embed]),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    for width in [320.0, 550.0, 850.0, 320.0] {
        draw(&view, cx, width);
        assert_inside_row(cx, "message-embed-123456-0-footer");
        assert_inside_row(cx, "message-embed-123456-1-footer");
    }
}

#[gpui::test]
fn embed_media_reserves_height_before_loading_and_keeps_footer_inside_after_loading(cx: &mut TestAppContext) {
    let url = "https://embed.test/image.png";
    let icon = "https://embed.test/icon.png";
    let message = Message {
        id: "123456".into(),
        embeds: json!([{
            "title":"Embed media", "author":{"name":"Author","icon_url":icon},
            "image":{"url":url,"width":800,"height":400}, "thumbnail":{"url":icon},
            "footer":{"text":"A footer that stays visible while images load.","icon_url":icon}
        }]),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    cx.update(|_, cx| {
        crate::media::seed_test_image(url, None, cx);
        crate::media::seed_test_image(icon, None, cx);
    });
    draw(&view, cx, 550.0);
    assert_inside_row(cx, "message-embed-123456-0-footer");
    let before = cx.debug_bounds("embed-message-row").unwrap();
    let image = cx.debug_bounds("message-embed-123456-0-image").unwrap();
    assert!(image.size.height > px(50.0));
    let thumb = cx.debug_bounds("message-embed-123456-0-thumbnail").unwrap();
    cx.simulate_click(thumb.center(), gpui::Modifiers::none());
    view.read_with(cx, |fixture, cx| {
        let gallery = fixture.home.read(cx).gallery.as_ref().unwrap();
        assert_eq!(gallery.index, 1);
        assert_eq!(gallery.items.len(), 2);
        assert_eq!(gallery.items[gallery.index].url, icon);
    });
    cx.update(|_, cx| {
        crate::media::seed_test_image(url, Some((800, 400)), cx);
        crate::media::seed_test_image(icon, Some((64, 64)), cx);
    });
    draw(&view, cx, 550.0);
    assert_inside_row(cx, "message-embed-123456-0-footer");
    assert_eq!(
        before.size.height,
        cx.debug_bounds("embed-message-row").unwrap().size.height
    );
    draw(&view, cx, 320.0);
    assert_inside_row(cx, "message-embed-123456-0-footer");
}

#[gpui::test]
fn v2_gallery_reserves_declared_size_before_the_image_loads(cx: &mut TestAppContext) {
    let url = "https://embed.test/card.png";
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(), flags: 32768,
        components: Some(vec![
            json!({"type":12,"items":[{"media":{"url":url,"width":1200,"height":440}}]}),
            json!({"type":12,"items":[{"media":{"url":"attachment://pending.png","height":96}}]}),
            json!({"type":10,"content":"Ses %85"}),
        ]),
        ..Default::default()
    });
    let card = "component-media-123456:component:0/media/0/0";
    let pending = "component-media-123456:component:1/media/0/0";
    cx.update(|_, cx| crate::media::seed_test_image(url, None, cx));
    draw(&view, cx, 550.0);
    let before = cx.debug_bounds(card).unwrap();
    let next = cx.debug_bounds("after-embed").unwrap().top();
    assert!(before.size.width > px(100.0));
    assert!((before.size.height - before.size.width * (440.0 / 1200.0)).abs() <= px(1.0));
    assert_eq!(cx.debug_bounds(pending).unwrap().size.height, px(96.0));
    cx.update(|_, cx| crate::media::seed_test_image(url, Some((410, 150)), cx));
    draw(&view, cx, 550.0);
    assert_eq!(before, cx.debug_bounds(card).unwrap());
    assert_eq!(next, cx.debug_bounds("after-embed").unwrap().top());
    assert_inside_row(cx, pending);
}

#[gpui::test]
fn v2_thumbnail_reserves_its_square_while_waiting_for_the_attachment(cx: &mut TestAppContext) {
    let url = "https://embed.test/thumbnail.png";
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(), flags: 32768,
        components: Some(vec![json!({
            "type":9,"components":[{"type":10,"content":"Text"}],
            "accessory":{"type":11,"media":{"url":"attachment://thumb.png","width":128,"height":128}}
        })]),
        ..Default::default()
    });
    let thumb = "component-media-123456:component:0/accessory";
    draw(&view, cx, 320.0);
    let before = cx.debug_bounds(thumb).unwrap();
    assert_eq!(before.size, size(px(64.0), px(64.0)));
    let next = cx.debug_bounds("after-embed").unwrap().top();
    cx.update(|_, cx| crate::media::seed_test_image(url, Some((128, 128)), cx));
    view.update(cx, |fixture, _| {
        fixture.message.attachments.push(crate::app_api::Attachment {
            filename: "thumb.png".into(), url: url.into(), ..Default::default()
        });
    });
    draw(&view, cx, 320.0);
    assert_eq!(before, cx.debug_bounds(thumb).unwrap());
    assert_eq!(next, cx.debug_bounds("after-embed").unwrap().top());
}

#[gpui::test]
fn media_spoiler_fills_its_tile_and_joins_the_gallery_after_reveal(cx: &mut TestAppContext) {
    let first = "https://embed.test/first.png";
    let hidden = "https://embed.test/hidden.png";
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(), flags: 32768,
        components: Some(vec![json!({"type":12,"items":[
            {"media":{"url":first}}, {"media":{"url":hidden},"spoiler":true}
        ]})]),
        ..Default::default()
    });
    cx.update(|_, cx| {
        crate::media::seed_test_image(first, Some((320, 240)), cx);
        crate::media::seed_test_image(hidden, Some((320, 240)), cx);
    });
    draw(&view, cx, 550.0);
    let first_tile = cx.debug_bounds("component-media-123456:component:0/media/0/0").unwrap();
    let spoiler = cx.debug_bounds("component-spoiler-123456:component:0/media/0/1").unwrap();
    assert!(spoiler.size.height > px(48.0));
    assert!((spoiler.size.height - first_tile.size.height).abs() <= px(1.0));
    cx.simulate_click(first_tile.center(), gpui::Modifiers::none());
    view.read_with(cx, |fixture, cx| {
        let gallery = fixture.home.read(cx).gallery.as_ref().unwrap();
        assert_eq!(gallery.items.len(), 1);
        assert_eq!(gallery.items[0].url, first);
    });
    cx.simulate_click(spoiler.center(), gpui::Modifiers::none());
    draw(&view, cx, 550.0);
    let revealed = cx.debug_bounds("component-media-123456:component:0/media/0/1").unwrap();
    assert_eq!(revealed.size, spoiler.size);
    cx.simulate_click(revealed.center(), gpui::Modifiers::none());
    view.read_with(cx, |fixture, cx| {
        let gallery = fixture.home.read(cx).gallery.as_ref().unwrap();
        assert_eq!(gallery.index, 1);
        assert_eq!(gallery.items[1].url, hidden);
    });
}

#[gpui::test]
fn thinking_and_private_responses_use_their_own_cards(cx: &mut TestAppContext) {
    let (view, cx) = fixture(cx, Message { id: "ephemeral-123456".into(), deferred: true, ..Default::default() });
    draw(&view, cx, 550.0);
    assert!(cx.debug_bounds("thinking-card").is_some());
    assert!(cx.debug_bounds("private-message-footer").is_none());
    assert!(cx.debug_bounds("message-body-ephemeral-123456").is_none());
    view.update(cx, |fixture, _| {
        fixture.message.deferred = false;
        fixture.message.ephemeral = true;
        fixture.message.content = "A private bot response".into();
    });
    draw(&view, cx, 550.0);
    let card = cx.debug_bounds("private-message-card").unwrap();
    let footer = cx.debug_bounds("private-message-footer").unwrap();
    assert_eq!(footer.bottom(), card.bottom() - px(1.0));
    let body = cx.debug_bounds("message-body-ephemeral-123456").unwrap();
    assert!(body.top() >= card.top() && body.bottom() <= footer.top());
}

#[gpui::test]
fn nested_sections_gallery_files_and_controls_keep_their_full_intrinsic_height(cx: &mut TestAppContext) {
    let message = Message {
        id: "123456".into(),
        flags: 32768,
        components: Some(vec![json!({"type":17,"components":[
            {"type":9,"components":[{"type":10,"content":"## Section heading"},{"type":10,"content":"Section text that wraps across several lines in a narrow card."}],
             "accessory":{"type":2,"style":5,"label":"An accessory button with a long label","url":"https://example.com"}},
            {"type":12,"items":[{"media":{"url":"https://example.com/one.mp4","content_type":"video/mp4"}},{"media":{"url":"https://example.com/two.mp4","content_type":"video/mp4"}}]},
            {"type":13,"file":{"url":"https://example.com/file.txt"},"name":"A downloadable file with a long name.txt","size":2048},
            {"type":14},
            {"type":1,"components":[{"type":3,"custom_id":"select","placeholder":"Choose an option","options":[{"label":"Option","value":"one"}]},{"type":2,"style":5,"label":"Open a support request using this button","url":"https://example.com"}]},
            {"type":10,"content":"Final footer after the section, gallery, file and interactive controls."}
        ]})]),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    for width in [320.0, 550.0, 850.0] {
        draw(&view, cx, width);
        assert_inside_row(cx, "message-component-123456:component:0/5");
    }
}

#[gpui::test]
fn wrapped_button_rows_keep_every_line_inside_the_measured_message_row(cx: &mut TestAppContext) {
    let button = |label: &str| json!({"type":2,"style":1,"custom_id":label,"label":label});
    let message = Message {
        id: "123456".into(),
        content: "B seçili görünmeli. Temizle'ye basınca varsayılan kalkmalı.".into(),
        components: Some(vec![
            json!({"type":1,"components":[{"type":3,"custom_id":"select","placeholder":"Başlangıçta B seçili olmalı","options":[{"label":"A","value":"a"}]}]}),
            json!({"type":1,"components":[
                button("Sayaç: 0"), button("Modal → update"), button("Modal → deferUpdate"), button("Seçimi temizle")
            ]}),
        ]),
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    for width in [320.0, 550.0, 850.0, 320.0] {
        draw(&view, cx, width);
        assert_inside_row(cx, "message-component-button-123456:component:1/3");
    }
}

#[gpui::test]
fn music_card_reflows_without_dimensions_and_tracks_chat_width(cx: &mut TestAppContext) {
    let url = "https://embed.test/music-card.png";
    let (view, cx) = fixture(cx, Message {
        id: "123456".into(),
        attachments: vec![crate::app_api::Attachment {
            id: "42".into(),
            content_type: "image/png".into(),
            url: url.into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    cx.update(|_, cx| crate::media::seed_test_image(url, None, cx));
    draw(&view, cx, 550.0);
    assert_eq!(cx.debug_bounds("chat-image-preview").unwrap().size.height, px(260.0));
    cx.update(|_, cx| crate::media::seed_test_image(url, Some((1200, 440)), cx));
    for width in [550.0, 300.0, 400.0, 550.0] {
        draw(&view, cx, width);
        assert_inside_row(cx, "chat-image-preview");
        let frame = cx.debug_bounds("chat-image-preview").unwrap();
        assert!((frame.size.height - frame.size.width * (440.0 / 1200.0)).abs() <= px(1.0), "{frame:?}");
        assert!(frame.size.width <= px(400.0));
        let gap = cx.debug_bounds("after-embed").unwrap().top() - frame.bottom();
        assert!(gap >= px(0.0) && gap <= px(8.0), "gap={gap:?}");
    }
}

#[gpui::test]
fn video_preview_reflows_row_when_portrait_poster_arrives(cx: &mut TestAppContext) {
    let url = "https://embed.test/portrait.webp";
    let message = Message {
        id: "123456".into(),
        attachments: vec![crate::app_api::Attachment {
            id: "42".into(),
            content_type: "video/mp4".into(),
            url: "https://embed.test/portrait.mp4".into(),
            thumbnail_url: Some(url.into()),
            width: Some(400),
            height: Some(225),
            ..Default::default()
        }],
        ..Default::default()
    };
    let (view, cx) = fixture(cx, message);
    cx.update(|_, cx| crate::media::seed_test_image(url, None, cx));
    draw(&view, cx, 550.0);
    let before = cx.debug_bounds("chat-video-preview").unwrap();
    assert_eq!(before.size.height, px(225.0));
    cx.update(|_, cx| crate::media::seed_test_image(url, Some((320, 569)), cx));
    for width in [1264.0, 550.0, 300.0, 1264.0] {
        draw(&view, cx, width);
        let preview = cx.debug_bounds("chat-video-preview").unwrap();
        assert_inside_row(cx, "chat-video-preview");
        assert!((preview.size.width / preview.size.height - 320.0 / 569.0).abs() < 0.005, "{preview:?}");
        let after = cx.debug_bounds("after-embed").unwrap();
        let gap = after.top() - preview.bottom();
        assert!(gap >= px(0.0) && gap <= px(8.0), "width={width}, gap={gap:?}, preview={preview:?}");
        if width >= 550.0 {
            assert!((preview.size.height - px(500.0)).abs() <= px(1.0), "{preview:?}");
        }
    }
}
