use super::*;
use serde_json::json;

#[test]
fn canonical_destination_matches_web() {
    for bad in [
        "javascript:alert(1)",
        "data:text/plain,hello",
        "file:///example.org",
        "https://user@host",
        "https://@example.org",
        "//host",
        "http:///host",
        "https://host:65536",
        "http://example.org:",
        "https://host/\u{202e}abc",
        "https://host/a b",
        "https://host/a\\b",
        "https://host/%xy",
        "https://host/a\nb",
        "https://?q=x",
        "https://host/a\u{200b}b",
    ] {
        assert!(parse(bad).is_none(), "{bad:?}");
    }
    for (input, expected) in [
        (" HTTP://EXAMPLE.COM ", "http://example.com/"),
        (
            "https://BÜCHER.example:443/a/../b?x=1&y=2#c",
            "https://xn--bcher-kva.example/b?x=1&y=2#c",
        ),
        ("http://[::1]:8080/a%20b", "http://[::1]:8080/a%20b"),
    ] {
        assert_eq!(parse(input).unwrap().as_str(), expected);
    }
    let url = "https://example.org/";
    let boundary = format!("{url}{}", "a".repeat(2048 - url.len()));
    assert!(parse(&boundary).is_some());
    assert!(parse(&(boundary + "a")).is_none());
}

#[test]
fn numeric_ready_and_rest_are_actions_not_chat_targets() {
    let guild = json!({"channels":[{"id":"12","type":23},{"id":"13","type":"url"}]});
    let categories = crate::wire::channels_with_permissions(&guild, "1", (0, true)).unwrap();
    assert_eq!(categories[0].channels.len(), 2);
    assert!(categories[0].channels.iter().all(|c| c.channel_type == "url"));
    assert_eq!(crate::server::entry_channel(None, "1", &categories), None);
    for kind in [json!(23), json!("23"), json!("url")] {
        let channel: crate::app_api::Channel = serde_json::from_value(json!({"id":"15","type":kind})).unwrap();
        assert_eq!(channel.channel_type, "url");
    }
}

#[gpui::test]
fn removal_or_second_click_invalidates_an_older_request(cx: &mut gpui::TestAppContext) {
    cx.update(jubbio_ui::init);
    let (session, requests) = crate::app_api::fixture_session(vec![
        json!({"url":"https://example.org/one"}),
        json!({"url":"https://example.org/two"}),
    ]);
    let view = cx.new(|cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("chat-search".into(), cx);
        home.data_mut().unwrap().session = session;
        let channels = vec![ChannelCategory {
            channels: ["first", "second"]
                .map(|id| crate::app_api::Channel {
                    id: id.into(),
                    channel_type: "url".into(),
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        }];
        home.nav.pending_guild = Some(("qa-guild".into(), "first".into()));
        home.apply_channels(0, channels, cx);
        assert!(home.server.as_ref().unwrap().channel.is_none());
        assert!(home.nav.pending_guild.is_none());
        home
    });
    view.update(cx, |home, cx| {
        home.request_channel_url("first".into(), cx);
        let old = home.server.as_ref().unwrap().url_channel.as_ref().unwrap().request;
        home.request_channel_url("second".into(), cx);
        home.finish_url_channel(old, true, cx);
        assert_eq!(
            home.server.as_ref().unwrap().url_channel.as_ref().unwrap().channel,
            "second"
        );
        home.server.as_mut().unwrap().set_channels(Fetch::Ready(vec![]));
    });
    cx.run_until_parked();
    assert_eq!(requests().len(), 2);
    assert!(view.read_with(cx, |v, _| v.server.as_ref().unwrap().url_channel.is_none()));
    assert!(cx.opened_url().is_none());
}
