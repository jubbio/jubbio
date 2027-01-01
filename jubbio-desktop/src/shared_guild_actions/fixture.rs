//! Deterministic, offline render of the real editor for the native gallery.
use super::*;
use serde_json::json;

const PREVIEW_GUILD: &str = "98236121";
fn seed(state: &str, focus: FocusHandle, cx: &mut Context<HomeView>) -> Panel {
    let scope = Scope {
        user: 15,
        guild: PREVIEW_GUILD.into(),
        room: "305".into(),
        generation: 0,
    };
    let mut p = Panel::new(scope, focus);
    p.focus_on_open.set(false);
    if state == "loading" {
        p.fetching = true;
        return p;
    }
    if state == "error" {
        p.error = Some("roomActivities.loadFailed");
        return p;
    }
    let write = state != "readonly";
    let mut page = json!({"id":"main","name":"Fikir panosu","owner":"15","changed":12,"epoch":0,"objects":null});
    let pages = json!([page,{"id":"page-2","name":"Haftalık plan","owner":"21","changed":9,"epoch":2,"objects":null}]);
    if state != "empty" {
        page["objects"] = json!([
            {"id":"a","v":1,"by":"15","kind":"text","x":104,"y":75,"w":720,"h":60,"font":"sans","text":"Birlikte üretelim","size":40,"color":"#202331"},
            {"id":"b","v":2,"by":"15","kind":"marker","x":105,"y":136,"w":292,"h":7,"color":"#f28c28","size":16,"points":[{"x":0,"y":900},{"x":650,"y":0},{"x":1000,"y":430}]},
            {"id":"c","v":3,"by":"15","kind":"note","x":103,"y":191,"w":218,"h":198,"font":"sans","text":"Yeni fikirler\n\nBirlikte oyun\nFilm gecesi","size":23,"color":"#ffe48b"},
            {"id":"d","v":4,"by":"21","kind":"arrow","x":348,"y":278,"w":92,"h":10,"color":"#3074ec","size":5,"points":[{"x":0,"y":950},{"x":1000,"y":0}]},
            {"id":"e","v":5,"by":"21","kind":"note","x":467,"y":185,"w":209,"h":212,"font":"sans","text":"Sıradaki adım\n\nTarih seç\nAnket aç","size":22,"color":"#aceaca"},
            {"id":"f","v":6,"by":"15","kind":"star","x":746,"y":209,"w":140,"h":134,"color":"#974bea","size":5,"filled":false},
            {"id":"g","v":7,"by":"15","kind":"text","x":756,"y":70,"w":92,"h":92,"font":"sans","text":"🚀","size":68,"color":"#202331"},
            {"id":"h","v":8,"by":"15","kind":"pen","x":103,"y":442,"w":566,"h":24,"color":"#3074ec","size":5,
             "points":[{"x":0,"y":690},{"x":160,"y":200},{"x":330,"y":130},{"x":480,"y":440},{"x":730,"y":660},{"x":920,"y":460},{"x":1000,"y":0}]}
        ]);
    }
    let snapshot = json!({"revision":12,"access":{"write":write,"manage":write,"attach":write,"user":"15"},"board":page,"pages":pages});
    p.data = Board::read(snapshot, 15);
    if !write {
        p.tool = Tool::Select;
    }
    match state {
        "pages" => p.menu = Some(Menu::Boards),
        "shapes" => p.menu = Some(Menu::Shapes),
        "share" => p.menu = Some(Menu::Share),
        "ink" => {
            p.menu = Some(Menu::Ink);
            p.field = Some(crate::guild_admin_tools::input("#202331", tr("tuval.custom"), 7, cx));
        }
        "selected" => {
            p.tool = Tool::Select;
            p.selected.push("c".into());
        }
        "report" => {
            p.tool = Tool::Select;
            p.selected.push("e".into());
            p.menu = Some(Menu::Report);
            p.report_by = "21".into();
            p.field = Some(cx.new(|cx| TextInput::new(tr("tuval.reason"), false, cx).with_multiline()));
        }
        _ => {}
    }
    p
}

impl HomeView {
    /// The gallery hosts this inside its normal application frame at any width.
    /// No presence update, room mutation, or API request is made by the fixture.
    pub(crate) fn tuval_fixture(&mut self, state: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut p = seed(state, cx.focus_handle(), cx);
        let measured = cx.entity().entity_id();
        thread_local! {
            static MEASURE:std::cell::RefCell<Option<(gpui::EntityId,Rc<Cell<Viewport>>)>>=const {std::cell::RefCell::new(None)};
        }
        MEASURE.with(|slot| {
            let mut old = slot.borrow_mut();
            if let Some((id, view)) = old.as_ref().filter(|(id, _)| *id == measured) {
                let _ = id;
                p.view = view.clone();
            } else {
                *old = Some((measured, p.view.clone()));
            }
        });
        self.tuval_body(&p, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[gpui::test]
    fn native_preview_seeds_real_objects_and_access(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |home, cx| {
            for state in [
                "board", "empty", "readonly", "selected", "shapes", "ink", "share", "pages", "report",
            ] {
                let p = seed(state, cx.focus_handle(), cx);
                let b = p.data.as_ref().unwrap();
                assert_eq!(b.access.write, state != "readonly");
                assert_eq!(b.objects.is_empty(), state == "empty");
                assert_eq!(b.pages.len(), 2);
                let _ = home.tuval_body(&p, cx);
            }
            assert!(seed("error", cx.focus_handle(), cx).error.is_some());
            assert!(seed("loading", cx.focus_handle(), cx).fetching);
        });
    }

    #[gpui::test]
    fn refresh_during_a_drag_tracks_only_the_grabbed_objects(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |_, cx| {
            let mut p = seed("selected", cx.focus_handle(), cx);
            let mut board = p.data.clone().unwrap();
            let view = Viewport {
                width: 1000.,
                height: 600.,
                ..Default::default()
            };
            let mut drag = Gesture::new(
                Intent::Move,
                "unused".into(),
                (110., 205.),
                p.camera,
                view,
                p.options.clone(),
                p.picked(),
            );
            drag.update((139., 252.), false, false, &p.visible(), &mut p.camera);
            p.gesture = Some(drag);
            assert_eq!(p.displayed()[2].x, 132);
            board.revision += 1;
            board.objects[3].x += 7;
            board.objects[3].v = board.revision;
            p.set_snapshot(board.clone(), cx);
            assert!(p.gesture.is_some());
            assert_eq!(p.displayed()[2].x, 132);
            assert_eq!(p.displayed()[3].x, 355);
            board.revision += 1;
            board.objects[2].x += 6;
            board.objects[2].v = board.revision;
            p.set_snapshot(board, cx);
            assert!(p.gesture.is_none());
            assert_eq!(p.displayed()[2].x, 109);
            assert_eq!(p.error, Some("roomActivities.conflict"));
        });
    }

    #[gpui::test]
    fn access_loss_discards_pending_writes_and_invalidates_saved_handles(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |_, cx| {
            let mut p = seed("selected", cx.focus_handle(), cx);
            let token = p.token;
            let mut board = p.data.clone().unwrap();
            let mut note = board.objects[2].clone();
            note.id = "copy".into();
            note.v = 0;
            let addition = Edit::adding(vec![note]);
            assert!(p.queue_edit(addition.clone(), Mode::Normal));
            p.sending = true;
            let mut second = addition.clone();
            second.after[0].id = "copy-2".into();
            assert!(p.queue_edit(second, Mode::Normal));
            assert_eq!(p.displayed().len(), 10);
            assert!(!p.queue_edit(Edit::removing(p.picked()), Mode::Normal));
            p.revalidating = true;
            assert!(!p.queue_edit(addition.clone(), Mode::Normal));
            p.typing = Some(board.objects[2].clone());
            p.history.undo.push(addition.clone());
            p.menu = Some(Menu::Share);
            p.link = Some("saved".into());
            board.access.write = false;
            board.access.manage = false;
            board.access.attach = false;
            p.set_snapshot(board, cx);
            assert_ne!(p.token, token);
            assert_eq!(p.tool, Tool::Select);
            assert_eq!(p.displayed().len(), 8);
            assert!(p.typing.is_none() && p.selected.is_empty());
            assert!(p.queue.is_empty() && p.history.undo.is_empty());
            assert!(p.link.is_none() && p.menu.is_none());
            assert!(!p.queue_edit(addition, Mode::Normal));
            p.choose(Tool::Draw(Kind::Marker));
            assert_eq!(p.tool, Tool::Select);
        });
    }

    #[gpui::test]
    fn page_clear_and_confirmation_are_bound_to_epoch_and_revision(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |_, cx| {
            let mut p = seed("selected", cx.focus_handle(), cx);
            let mut board = p.data.clone().unwrap();
            let old_token = p.token;
            p.menu = Some(Menu::Page(Operation::Clear, board.revision));
            board.revision += 1;
            p.set_snapshot(board.clone(), cx);
            assert_eq!(p.token, old_token);
            assert!(p.menu.is_none());
            assert_eq!(p.picked().len(), 1);
            p.typing = Some(p.picked()[0].clone());
            board.page.epoch += 1;
            board.objects.clear();
            p.set_snapshot(board, cx);
            assert_ne!(p.token, old_token);
            assert!(p.typing.is_none() && p.selected.is_empty() && p.visible().is_empty());
        });
    }

    struct Host(Entity<HomeView>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.update(cx, |home, cx| {
                let p = home.guild_shared.take().unwrap();
                let body = home.tuval_body(&p, cx);
                home.guild_shared = Some(p);
                body
            })
        }
    }
    fn surface(cx: &mut gpui::TestAppContext) -> (Entity<HomeView>, &mut gpui::VisualTestContext) {
        cx.update(jubbio_ui::init);
        let (host, cx) = cx.add_window_view(|_, cx| {
            Host(cx.new(|cx| {
                let mut home = HomeView::create(cx, false);
                home.guild_shared = Some(Box::new(seed("board", cx.focus_handle(), cx)));
                home
            }))
        });
        (host.read_with(cx, |host, _| host.0.clone()), cx)
    }
    fn draw(cx: &mut gpui::VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
    }
    fn inside(cx: &mut gpui::VisualTestContext, control: &'static str, parent: &'static str) {
        let outer = cx.debug_bounds(parent).expect(parent);
        let inner = cx.debug_bounds(control).expect(control);
        assert!(
            inner.left() >= outer.left() - px(1.)
                && inner.right() <= outer.right() + px(1.)
                && inner.top() >= outer.top() - px(1.)
                && inner.bottom() <= outer.bottom() + px(1.)
                && inner.size.width > px(0.)
                && inner.size.height > px(0.),
            "{control} {inner:?} outside {parent} {outer:?}"
        );
    }
    #[gpui::test]
    fn narrow_and_wide_layouts_keep_panels_inside_the_canvas(cx: &mut gpui::TestAppContext) {
        let (home, cx) = surface(cx);
        for (w, h, state) in [
            (1120., 690., "board"),
            (680., 478., "board"),
            (660., 478., "board"),
            (384., 480., "pages"),
            (336., 408., "selected"),
            (360., 400., "shapes"),
            (360., 360., "ink"),
            (395., 400., "report"),
            (368., 390., "share"),
            (335., 355., "readonly"),
            (360., 380., "empty"),
        ] {
            cx.simulate_resize(gpui::size(px(w), px(h)));
            home.update(cx, |home, cx| {
                home.guild_shared = Some(Box::new(seed(state, cx.focus_handle(), cx)));
                cx.notify();
            });
            draw(cx);
            draw(cx);
            let sheet = cx.debug_bounds("tuval-canvas").unwrap();
            if matches!(w as u32, 660 | 680) {
                draw(cx);
                assert_eq!(sheet, cx.debug_bounds("tuval-canvas").unwrap());
                let padding = if w <= 660. { 16. } else { 32. };
                assert_eq!(sheet.size.width, px(w - padding));
            }
            for name in ["tuval-tools", "tuval-key-tuval.select", "tuval-key-tuval.plus"] {
                inside(cx, name, "tuval-canvas");
            }
            inside(cx, "tuval-boards", "tuval-workspace");
            if matches!(state, "pages" | "shapes" | "ink" | "share" | "report") {
                inside(cx, "tuval-panel", "tuval-canvas");
            }
            if state == "selected" {
                inside(cx, "tuval-selection", "tuval-canvas");
            }
            assert_eq!(cx.debug_bounds("tuval-key-tuval.pen").is_some(), state != "readonly");
        }
    }
    #[gpui::test]
    fn toolbar_clicks_and_pan_release_stay_local(cx: &mut gpui::TestAppContext) {
        let (home, cx) = surface(cx);
        cx.simulate_resize(gpui::size(px(720.), px(520.)));
        draw(cx);
        draw(cx);
        let click = |cx: &mut gpui::VisualTestContext, label: &'static str| {
            let key = cx.debug_bounds(label).expect(label);
            cx.simulate_mouse_move(key.center(), None, gpui::Modifiers::none());
            draw(cx);
            cx.simulate_click(key.center(), gpui::Modifiers::none());
            draw(cx);
        };
        click(cx, "tuval-key-tuval.shapes");
        assert_eq!(
            home.read_with(cx, |h, _| h.guild_shared.as_ref().unwrap().menu),
            Some(Menu::Shapes)
        );
        inside(cx, "tuval-panel", "tuval-canvas");
        click(cx, "tuval-key-tuval.hand");
        let viewport = cx.debug_bounds("tuval-canvas").unwrap();
        let start = viewport.center();
        let end = gpui::point(viewport.right() + px(3.), start.y + px(18.));
        cx.simulate_mouse_down(start, MouseButton::Left, gpui::Modifiers::none());
        draw(cx);
        cx.simulate_mouse_move(end, Some(MouseButton::Left), gpui::Modifiers::none());
        draw(cx);
        cx.simulate_mouse_up(end, MouseButton::Left, gpui::Modifiers::none());
        draw(cx);
        home.read_with(cx, |h, _| {
            let p = h.guild_shared.as_ref().unwrap();
            assert_eq!(p.tool, Tool::Hand);
            assert!(p.menu.is_none() && p.gesture.is_none() && p.queue.is_empty());
            assert!(p.camera.x < 500. && p.camera.y < 300.);
        });
        click(cx, "tuval-key-tuval.plus");
        assert_eq!(
            home.read_with(cx, |h, _| h.guild_shared.as_ref().unwrap().camera.zoom),
            1.25
        );
        cx.simulate_keystrokes("v");
        draw(cx);
        assert_eq!(
            home.read_with(cx, |h, _| h.guild_shared.as_ref().unwrap().tool),
            Tool::Select
        );
    }

    #[gpui::test]
    fn closing_a_share_panel_invalidates_public_links_and_render_callbacks(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |_, cx| {
            let mut p = seed("share", cx.focus_handle(), cx);
            p.exporting = true;
            p.link = Some("old-link".into());
            let epoch = p.share_epoch;
            p.choose(Tool::Select);
            assert!(p.menu.is_none() && p.link.is_none() && !p.exporting);
            assert_ne!(p.share_epoch, epoch);
        });
    }

    #[gpui::test]
    fn typed_note_preserves_concurrent_motion_and_keeps_draft_on_conflict(cx: &mut gpui::TestAppContext) {
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |_, cx| {
            let mut p = seed("selected", cx.focus_handle(), cx);
            let original = p.picked().pop().unwrap();
            p.typing = Some(original.clone());
            p.field = Some(crate::guild_admin_tools::input(
                "Yeni bir fikir",
                tr("tuval.write"),
                1000,
                cx,
            ));
            let mut board = p.data.clone().unwrap();
            board.revision += 1;
            board.objects[2].x += 33;
            board.objects[2].v = board.revision;
            p.set_snapshot(board.clone(), cx);
            assert!(p.commit_text(cx));
            let pending = &p.queue.front().unwrap().edit;
            assert_eq!(pending.before[0], board.objects[2]);
            assert_eq!(pending.after[0].x, original.x + 33);
            assert_eq!(pending.after[0].text, "Yeni bir fikir");
            assert!(p.typing.is_none());
            p.reject_front();
            assert_eq!(p.field.as_ref().unwrap().read(cx).text(), "Yeni bir fikir");
            board.revision += 1;
            board.objects[2].v = board.revision;
            board.objects[2].text = "Another session".into();
            p.set_snapshot(board.clone(), cx);
            assert!(!p.commit_text(cx));
            assert!(p.queue.is_empty());
            assert_eq!(p.error, Some("roomActivities.conflict"));
            assert_eq!(p.field.as_ref().unwrap().read(cx).text(), "Yeni bir fikir");
            // A lost acknowledgement followed by the identical server state
            // must not generate a duplicate retry.
            board.objects[2].text = "Yeni bir fikir".into();
            p.set_snapshot(board, cx);
            assert!(p.commit_text(cx));
            assert!(p.queue.is_empty() && p.typing.is_none() && p.field.is_none());
        });
    }
}
