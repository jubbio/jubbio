use super::*;

fn scope() -> Scope {
    Scope {
        user: 15,
        generation: 3,
        guild: "401".into(),
        room: "502".into(),
    }
}
fn snapshot() -> Value {
    let p = json!({"id":"main", "owner":"", "name":"", "epoch":0, "changed":9, "objects":null});
    json!({"revision":9,"access":{"write":true,"manage":false,"attach":true,"user":"15"},"board":p,"pages":[p]})
}
fn board() -> Board {
    Board::read(snapshot(), 15).unwrap()
}
fn note() -> Item {
    Item {
        id: "n".into(),
        kind: Kind::Note,
        size: 20,
        font: "sans".into(),
        text: "Fikir".into(),
        color: "#ffe48b".into(),
        w: 210,
        h: 210,
        ..Default::default()
    }
}
fn saved(o: &Item, v: u64) -> Item {
    Item {
        v,
        by: "15".into(),
        ..o.clone()
    }
}

#[test]
fn reads_and_submissions_are_scoped_and_use_objects() {
    let s = scope();
    assert_eq!(
        s.route(None).unwrap(),
        "/api/v1/guilds/401/rooms/502/board?view=objects"
    );
    assert!(s.route(Some("page-3")).unwrap().ends_with("?view=objects&page=page-3"));
    assert!(s.route(Some("main&export=png")).is_none());
    assert!(s.current(Some(&s), 22, 22, true));
    assert!(!s.current(Some(&s), 21, 22, true));
    assert!(!s.current(Some(&s), 22, 22, false));
    assert!(!s.current(None, 22, 22, true));
    for other in [
        Scope { user: 16, ..s.clone() },
        Scope {
            generation: 4,
            ..s.clone()
        },
        Scope {
            guild: "402".into(),
            ..s.clone()
        },
        Scope {
            room: "503".into(),
            ..s.clone()
        },
    ] {
        assert!(!s.current(Some(&other), 22, 22, true));
    }
    for id in [
        "",
        "0",
        "-42",
        "2/../3",
        "?name=4",
        "01%20",
        "+20",
        "001",
        "9223372036854775808",
    ] {
        assert!(Scope {
            guild: id.into(),
            ..s.clone()
        }
        .path()
        .is_none());
        assert!(Scope {
            room: id.into(),
            ..s.clone()
        }
        .path()
        .is_none());
    }
}
#[test]
fn reject_legacy_wrong_account_or_malformed_content() {
    assert!(Board::read(snapshot(), 16).is_none());
    let mut v = snapshot();
    v["board"] = json!({"strokes":null});
    assert!(Board::read(v, 15).is_none());
    for malformed in [
        json!([note()]),
        json!([saved(&note(), 10)]),
        json!([saved(&note(), 7), saved(&note(), 7)]),
        json!([Item {
            color: "#zzzzzz".into(),
            ..saved(&note(), 7)
        }]),
        json!({}),
    ] {
        let mut v = snapshot();
        v["board"]["objects"] = malformed;
        assert!(Board::read(v, 15).is_none());
    }
    let mut v = snapshot();
    v["board"]["objects"] = json!([saved(&note(), 9)]);
    assert_eq!(Board::read(v, 15).unwrap().objects[0].text, "Fikir");
}
#[test]
fn pages_guard_owner_revision_clear_epoch_and_limits() {
    let mut b = board();
    assert!(b.operation(Operation::Drop, "", 9).is_none());
    assert!(b.operation(Operation::Rename, "X", 9).is_none());
    assert!(b.operation(Operation::Create, " \t ", 9).is_none());
    assert!(b.operation(Operation::Create, &"Ç".repeat(61), 9).is_none());
    assert_eq!(b.operation(Operation::Create, "  Yeni  ", 9).unwrap()["name"], "Yeni");
    b.page.owner = "15".into();
    assert!(b.operation(Operation::Drop, "", 8).is_none());
    assert!(b.operation(Operation::Rename, "X", 9).is_some());
    b.objects = vec![saved(&note(), 9)];
    assert!(b.operation(Operation::Clear, "", 9).is_none());
    b.access.manage = true;
    assert_eq!(
        b.operation(Operation::Clear, "", 9),
        Some(json!({"action":"clear","revision":9,"epoch":0,"page":"main"}))
    );
    let mut changed = b.clone();
    changed.page.epoch = 10;
    assert!(!b.same_editor(&changed));
    b.pages = vec![b.page.clone(); MAX_PAGES];
    assert!(b.operation(Operation::Create, "Yeni", 9).is_none());
    b.access.write = false;
    assert!(b.operation(Operation::Drop, "", 9).is_none());
    assert!(b.edit(&Edit::removing(b.objects.clone())).is_none());
}
#[test]
fn permissions_protect_other_authors_and_media() {
    let mut b = board();
    let theirs = Item {
        by: "20".into(),
        ..saved(&note(), 8)
    };
    b.objects.push(theirs.clone());
    let mut edit = Edit {
        before: vec![theirs.clone()],
        after: vec![Item {
            x: 12,
            ..theirs.clone()
        }],
    };
    assert!(b.edit(&edit).is_some());
    edit.after[0].text.push('!');
    assert!(b.edit(&edit).is_none());
    edit.after[0] = Item {
        kind: Kind::Text,
        ..theirs.clone()
    };
    assert!(b.edit(&edit).is_none());
    let removal = b.edit(&Edit::removing(vec![theirs])).unwrap();
    assert_eq!(removal["remove"], json!([{"id":"n","v":8}]));
    assert_eq!(removal["action"], "edit");
    let image = Item {
        id: "img".into(),
        kind: Kind::Image,
        w: 1,
        h: 1,
        asset: "a".repeat(64),
        ..Item::default()
    };
    let add = Edit::adding(vec![image]);
    assert!(b.edit(&add).is_some());
    b.access.attach = false;
    assert!(b.edit(&add).is_none());
    assert!(b
        .edit(&Edit::adding(vec![Item {
            id: "a".into(),
            ..note()
        }]))
        .is_some());
}
#[test]
fn version_checks_are_per_item_and_undo_rebases_only_local_changes() {
    let mut b = board();
    let mut history = History::default();
    let added = Edit::adding(vec![note()]);
    let first = saved(&note(), 10);
    history.remember(Mode::Normal, &added, std::slice::from_ref(&first));
    let moved = Item { x: 40, ..first.clone() };
    let second = saved(&moved, 11);
    let op = Edit {
        before: vec![first.clone()],
        after: vec![moved],
    };
    history.remember(Mode::Normal, &op, std::slice::from_ref(&second));
    b.objects = vec![second];
    b.revision = 18;
    let undo = history.undo.last().unwrap().clone();
    assert_eq!(b.edit(&undo).unwrap()["put"][0]["v"], 11);
    b.objects[0].v = 14;
    assert!(b.edit(&undo).is_none());
    b.objects[0] = saved(&first, 19);
    history.remember(Mode::Undo, &undo, &b.objects);
    let undo_add = history.undo.last().unwrap().clone();
    assert_eq!(b.edit(&undo_add).unwrap()["remove"][0]["v"], 19);
    history.remember(Mode::Undo, &undo_add, &[]);
    assert_eq!(history.redo.last().unwrap().after[0].v, 0);
    let redo_add = history.redo.last().unwrap().clone();
    b.objects[0] = saved(&first, 21);
    history.remember(Mode::Redo, &redo_add, &b.objects);
    assert_eq!(history.redo.last().unwrap().before[0].v, 21);
    let remote = Item {
        x: 100,
        ..saved(&note(), 25)
    };
    let third = Item {
        x: 120,
        ..remote.clone()
    };
    let update = Edit {
        before: vec![remote.clone()],
        after: vec![third.clone()],
    };
    history.remember(Mode::Normal, &update, &[saved(&third, 26)]);
    let undo = history.undo.last().unwrap().clone();
    history.remember(Mode::Undo, &undo, &[saved(&remote, 27)]);
    assert_eq!(history.undo.last().unwrap().before[0].v, 21);
}
#[test]
fn overlay_preserves_order_until_ack_and_capacity_is_512() {
    let mut b = board();
    b.objects = (0..512)
        .map(|i| Item {
            id: i.to_string(),
            ..saved(&note(), 8)
        })
        .collect();
    assert!(b.edit(&Edit::adding(vec![note()])).is_none());
    let orig = b.objects[155].clone();
    let moved = Item { x: 50, ..orig.clone() };
    let edit = Edit {
        before: vec![orig],
        after: vec![moved.clone()],
    };
    assert!(b.edit(&edit).is_some());
    edit.overlay(&mut b.objects);
    assert_eq!(b.objects[155], moved);
    assert_eq!(b.objects.len(), 512);
    Edit::removing(vec![moved]).overlay(&mut b.objects);
    assert_eq!(b.objects[155].id, "156");
}
