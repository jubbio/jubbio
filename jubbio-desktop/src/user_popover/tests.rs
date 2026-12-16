use super::*;
use crate::app_api::{Friend, FriendMetadata};
use crate::home::{HomeData, Load};
use gpui::{size, TestAppContext};
use serde_json::json;

#[gpui::test]
fn profile_popover_preserves_action_width_and_right_padding(cx: &mut TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    const USER: i64 = 93517;
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut home = HomeView::create(cx, false);
        home.realtime.snapshot_ready = true;
        home.nav = crate::navigation::History::starting_at(crate::navigation::Route::Friends);
        home.load = Load::Ready(HomeData {
            session: std::sync::Arc::new(crate::bench::OfflineSession),
            me: crate::app_api::CurrentUser {
                id: 1,
                ..Default::default()
            },
            guilds: vec![],
            dms: vec![],
            friends: vec![Friend {
                friend_id: USER,
                friend_metadata: FriendMetadata {
                    id: USER,
                    username: "quantumcoder".into(),
                    display_name: "QuantumCoder".into(),
                    profile_theme: Some("#000000|#ffffff".into()),
                    bio: Some("BOT Developer\nhttps://example.com/invite/abcdef\nDestek: support@example.com".into()),
                    ..Default::default()
                },
                custom_status: Some(json!({"text":"support@example.com"})),
                ..Default::default()
            }],
        });
        home.open_user_popover(
            USER,
            false,
            Bounds::new(point(px(32.), px(50.)), size(px(40.), px(40.))),
            cx,
        );
        home
    });
    cx.simulate_resize(size(px(1100.), px(840.)));
    let long = "Çok uzun bir profil adı ve kullanıcı adı";
    for (name, style, selector) in [
        ("QuantumCoder", Some("script"), "pm-fa-friend"),
        ("Ada", None, "pm-fa-friend"),
        (long, None, "pm-fa-friend"),
        (long, Some("script"), "pm-fa-accept"),
        (long, None, "pm-fa-cancel"),
        ("Ada", None, "pm-fa-add"),
    ] {
        view.update(cx, |home, cx| {
            crate::name_style::set(USER, style);
            let username = name.to_lowercase().replace(' ', "_");
            if selector == "pm-fa-friend" {
                let meta = &mut home.data_mut().unwrap().friends[0].friend_metadata;
                meta.display_name = name.into();
                meta.username = username;
            } else {
                home.data_mut().unwrap().friends.clear();
                home.stores
                    .users
                    .insert(USER.to_string(), json!({"username": username, "display_name": name}));
                home.stores.incoming_requests.clear();
                home.stores.outgoing_requests.clear();
                if selector == "pm-fa-accept" {
                    home.stores.incoming_requests.insert(USER.to_string(), json!({}));
                } else if selector == "pm-fa-cancel" {
                    home.stores.outgoing_requests.insert(USER.to_string(), json!({}));
                }
            }
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear());
        let card = cx.debug_bounds("user-popover-card").expect("profile card");
        let row = cx.debug_bounds("user-popover-name-row").unwrap();
        let identity = cx.debug_bounds("user-popover-identity").unwrap();
        let action = cx.debug_bounds(selector).unwrap();
        let more = cx.debug_bounds("pm-fa-more").unwrap();
        assert_eq!(card.size.width, px(CARD_WIDTH));
        assert_eq!(more.size, size(px(28.), px(28.)));
        assert!(
            identity.size.width > px(0.) && identity.right() + px(7.) <= action.left(),
            "{selector}: {identity:?} {action:?}"
        );
        let last = if selector == "pm-fa-accept" {
            cx.debug_bounds("pm-fa-reject").unwrap()
        } else {
            action
        };
        assert!((last.right() - more.left()).abs() <= px(1.));
        assert_eq!(identity.left() - row.left(), px(16.));
        assert_eq!(row.right() - more.right(), px(16.), "{selector}: {row:?} {more:?}");
        assert!((card.right() - more.right() - (identity.left() - card.left())).abs() <= px(1.));
    }
    let more = cx.debug_bounds("pm-fa-more").unwrap();
    cx.simulate_click(more.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(view.read_with(cx, |home, _| matches!(
        home.open_menu.as_ref().map(|m| &m.owner),
        Some(crate::menus::Owner::ProfileModal(USER))
    )));
}
