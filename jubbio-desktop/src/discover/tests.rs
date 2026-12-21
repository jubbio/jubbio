use super::*;
use crate::{
    app_api::CurrentUser,
    home::{HomeData, Load},
};
use serde_json::json;

#[gpui::test]
fn non_member_tags_in_cards_and_preview(cx: &mut gpui::TestAppContext) {
    struct Cards(Entity<HomeView>, DiscoveryGuild, FeaturedGuild);
    impl Render for Cards {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |home, cx| {
                div()
                    .size_full()
                    .child(
                        div()
                            .w(px(280.))
                            .flex()
                            .flex_col()
                            .child(home.discover_card(&self.1, 280., window, cx))
                            .child(home.discover_featured_card(self.2.clone(), cx)),
                    )
                    .children(home.guild_preview_layer(cx))
            })
        }
    }
    cx.update(jubbio_ui::init);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let home = cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.realtime.snapshot_ready = true;
            home.load = Load::Ready(HomeData {
                session: std::sync::Arc::new(crate::bench::OfflineSession),
                me: CurrentUser {
                    id: 1,
                    ..Default::default()
                },
                guilds: vec![],
                dms: vec![],
                friends: vec![],
            });
            home
        });
        let row = |id: &str| {
            json!({
                "id": id, "name": "A long public name that needs truncation on small cards",
                "is_verified": true, "is_creator": true,
                "server_tag": {"tag":"JUB","badge":"lotus","color":"#fbbf24"}
            })
        };
        Cards(
            home,
            serde_json::from_value(row("12")).unwrap(),
            serde_json::from_value(row("13")).unwrap(),
        )
    });
    cx.simulate_resize(gpui::size(px(720.), px(680.)));
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
    };
    draw(cx);
    for selector in ["discover-tag-12-JUB", "discover-tag-13-JUB"] {
        let badge = cx.debug_bounds(selector).unwrap();
        assert!(badge.right() <= px(280.) && badge.size.height == px(18.), "{badge:?}");
    }
    view.update(cx, |view, cx| {
        let guild = view.1.clone();
        view.1.server_tag = None;
        view.2.server_tag = None;
        view.0.update(cx, |home, cx| home.open_guild_preview(guild, cx));
    });
    draw(cx);
    assert!(cx.debug_bounds("discover-tag-12-JUB").is_none());
    assert!(cx.debug_bounds("discover-tag-13-JUB").is_none());
    assert!(cx.debug_bounds("server-tag-pill").is_some());
    let home = view.read_with(cx, |view, _| view.0.clone());
    home.update(cx, |home, cx| {
        home.guild_preview.as_mut().unwrap().phase =
            crate::guild_preview::PreviewPhase::Application { questions: vec![] };
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("server-tag-pill").is_some());

    // The listing can render sooner than the membership snapshot. Once the
    // server sends an update or clears its tag, the old listing must not win.
    crate::server_tag::reset();
    home.update(cx, |home, cx| {
        let listing = home.guild_preview.as_ref().unwrap().guild.server_tag.clone();
        assert_eq!(crate::server_tag::guild_style_or("12", listing.as_ref()), listing);
        let update = json!({"guild_id":"12","style":{"tag":"NEXT","badge":"fox","color":"#22d3ee"}});
        home.server_tag_event("guild_server_tag_updated", &update, cx);
        assert_eq!(
            crate::server_tag::guild_style_or("12", listing.as_ref()).unwrap().tag,
            "NEXT"
        );
        home.server_tag_event("guild_server_tag_updated", &json!({"guild_id":"12","style":null}), cx);
        assert!(crate::server_tag::guild_style_or("12", listing.as_ref()).is_none());
    });
    crate::server_tag::reset();
}
