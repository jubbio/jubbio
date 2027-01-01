use super::*;
use crate::menus::Owner;
use gpui::{Modifiers, VisualTestContext};

fn right_click(view: &gpui::Entity<HomeView>, cx: &mut VisualTestContext, selector: &'static str) -> Option<Owner> {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    let bounds = cx.debug_bounds(selector).expect(selector);
    let at = if selector == "sidebar-bottom-space" {
        // The spacer defines vertical padding. Hit the visible list background, above the floating user panel.
        view.update(cx, |home, _| {
            let list = &home.server.as_ref().unwrap().channels_list;
            let viewport = list.viewport_bounds();
            let row = list.bounds_for_item(list.item_count() - 1).expect("measured bottom row");
            let visible = row.intersect(&viewport);
            let top = visible.top().max(bounds.top());
            let mut bottom = visible.bottom().min(bounds.bottom());
            if home.nav_vertical() {
                if let Some(panel) = crate::ui::anchor::bounds("sidebar-user-panel") {
                    bottom = bottom.min(panel.top());
                }
            }
            assert!(bottom > top, "no exposed background: {row:?}, {viewport:?}, {bounds:?}");
            gpui::point(visible.center().x, top + px(12.).min((bottom - top) / 2.))
        })
    } else {
        bounds.center()
    };
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    view.update(cx, |home, cx| {
        cx.notify();
        home.open_menu.take().map(|menu| menu.owner)
    })
}

#[gpui::test]
fn sidebar_creation_menu_only_on_background(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("chat-search".into(), cx);
        home.bench = None;
        home.message_search.search_open = false;
        home
    });
    cx.simulate_resize(gpui::size(px(1280.), px(1080.)));
    assert!(matches!(
        right_click(&view, cx, "sidebar-channel-qa-lobby"),
        Some(Owner::Channel(id, _, _)) if id == "qa-lobby"
    ));
    assert!(matches!(
        right_click(&view, cx, "sidebar-category-qa-category"),
        Some(Owner::Category(id, _)) if id == "qa-category"
    ));
    view.update(cx, |home, cx| {
        assert!(home.resolved_guild_access("qa-guild").has(MANAGE_CHANNELS));
        let server = home.server.as_mut().unwrap();
        server.channel = None;
        server.set_channels(Fetch::Ready(vec![]));
        cx.notify();
    });
    assert!(right_click(&view, cx, "sidebar-empty-content").is_none());
    assert!(matches!(
        right_click(&view, cx, "sidebar-bottom-space"),
        Some(Owner::ChannelSidebar)
    ));

    // A guild manager can create categories but cannot manage the URL channel.
    view.update(cx, |home, cx| {
        let guild = &mut home.data_mut().unwrap().guilds[0];
        guild.is_owner = Some(false);
        guild.permissions = Some(MANAGE_GUILD.to_string());
        let access = home.resolved_guild_access("qa-guild");
        assert!(access.has(MANAGE_GUILD) && !access.has(MANAGE_CHANNELS));
        home.server
            .as_mut()
            .unwrap()
            .set_channels(Fetch::Ready(vec![ChannelCategory {
                category_id: "0".into(),
                channels: vec![Channel {
                    id: "docs".into(),
                    name: "Docs".into(),
                    channel_type: "url".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }]));
        cx.notify();
    });
    assert!(right_click(&view, cx, "sidebar-channel-docs").is_none());
    assert!(matches!(
        right_click(&view, cx, "sidebar-bottom-space"),
        Some(Owner::ChannelSidebar)
    ));
}
