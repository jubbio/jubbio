use super::*;
fn view() -> Viewport {
    Viewport {
        workspace_width: 1032.,
        left: 100.,
        top: 30.,
        width: 1000.,
        height: 600.,
    }
}
fn object() -> Item {
    Item {
        id: "a".into(),
        v: 4,
        kind: Kind::Rect,
        color: "#ff0000".into(),
        w: 100,
        h: 60,
        size: 4,
        ..Item::default()
    }
}
fn gesture(intent: Intent, before: Vec<Item>) -> Gesture {
    Gesture::new(
        intent,
        "b".into(),
        (120., 60.),
        Camera::default(),
        view(),
        Options::default(),
        before,
    )
}
#[test]
fn every_shape_and_ink_is_valid_and_reverse_paths_keep_direction() {
    for k in Kind::SHAPES.into_iter().chain([Kind::Pen, Kind::Marker]) {
        let mut g = gesture(Intent::Draw(k), vec![]);
        g.update((110., 40.), false, true, &[], &mut Camera::default());
        let o = &g.preview.after[0];
        assert!(o.valid(), "{k:?}");
        assert_eq!((o.x, o.y, o.w, o.h), (10, 10, 10, 20));
        if k.path() {
            assert_eq!(o.points, vec![Point::at(1000, 1000), Point::at(0, 0)]);
        }
        if k == Kind::Marker {
            assert_eq!(o.size, 20);
        }
    }
}
#[test]
fn long_stroke_preserves_start_and_end_within_budget() {
    let mut g = gesture(Intent::Draw(Kind::Pen), vec![]);
    for x in 1..=2000 {
        g.update(
            (120. + x as f32, 60. + x as f32),
            false,
            x == 2000,
            &[],
            &mut Camera::default(),
        );
    }
    let ink = &g.preview.after[0];
    assert!(ink.valid() && ink.points.len() <= 512);
    assert_eq!(ink.points.first(), Some(&Point::at(0, 0)));
    assert_eq!(ink.points.last(), Some(&Point::at(1000, 1000)));
    assert!(hit(ink, Point::at(1020, 1030)));
    assert!(!hit(ink, Point::at(1020, 80)));
}
#[test]
fn move_is_anchored_to_pointer_down_and_resize_keeps_image_ratio() {
    let original = object();
    let mut g = gesture(Intent::Move, vec![original.clone()]);
    for _ in 0..20 {
        g.update((252., 90.), false, false, &[], &mut Camera::default());
    }
    assert_eq!((g.preview.after[0].x, g.preview.after[0].y), (132, 30));
    g.update((120., 60.), false, true, &[], &mut Camera::default());
    assert!(g.preview.empty());
    let image = Item {
        kind: Kind::Image,
        color: String::new(),
        size: 0,
        asset: "d".repeat(64),
        ..original
    };
    let mut r = gesture(Intent::Resize, vec![image]);
    r.update((220., 60.), false, true, &[], &mut Camera::default());
    let scaled = &r.preview.after[0];
    assert!((scaled.h as f32 / scaled.w as f32 - 0.6).abs() < 0.01);
}
#[test]
fn marquee_eraser_and_zoom_work_in_world_coordinates() {
    let items = vec![
        object(),
        Item {
            id: "b".into(),
            x: 120,
            ..object()
        },
    ];
    let mut g = gesture(Intent::Marquee, vec![]);
    g.update((265., 100.), false, true, &items, &mut Camera::default());
    assert_eq!(g.select_in(&items), vec!["a", "b"]);
    let mut eraser = gesture(Intent::Erase, vec![]);
    for p in [(120., 60.), (125., 63.), (270., 61.)] {
        eraser.update(p, false, false, &items, &mut Camera::default());
    }
    assert_eq!(eraser.preview.before, items);
    let view = Viewport {
        width: 350.,
        height: 420.,
        ..view()
    };
    let mut camera = Camera::default();
    let cursor = (123., 155.);
    let expected = view.world(camera, cursor);
    camera.zoom(1.25, view.offset(cursor), view.scale(camera));
    assert_eq!(view.world(camera, cursor), expected);
    camera.fit(&items);
    assert_eq!(camera.center(), Point::at(110, 30));
    assert!(!Tool::Eraser.allowed(false));
    assert!(Tool::Hand.allowed(false));
    assert!(!Tool::Draw(Kind::Text).allowed(false));
}
