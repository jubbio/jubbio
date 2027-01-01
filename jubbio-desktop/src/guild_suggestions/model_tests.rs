use super::*;
use serde_json::from_value;

fn events() -> Agenda {
    from_value(json!({"can_manage":true,"events":[{
        "id":"42","guild_id":"10","guild_name":"Club","channel_id":"30","channel_name":"room",
        "title":"talk","description":"note","starts_at":"2030-01-01T20:00:00Z","version":2,
        "attending":true,"remind":true,"participants":1
    }]}))
    .unwrap()
}

#[test]
fn next_event_and_editing_skip_started_items_but_keep_the_cancel_action() {
    let mut agenda = events();
    let now = DateTime::parse_from_rfc3339("2030-01-01T21:00:00Z").unwrap().with_timezone(&Utc);
    assert_eq!(agenda.next(now).unwrap().id, "42");
    let revision = agenda.events[0].revision();
    let mut later = agenda.events[0].clone();
    later.id = "43".to_owned();
    later.starts_at = "2030-01-02T20:00:00Z".to_owned();
    agenda.events.push(later);
    assert_eq!(agenda.next(now).unwrap().id, "43");
    let draft = Draft { channel:"30", title:"Test", description:"", when:"2030-01-04 16:30", revision:Some(&revision) };
    let rooms = [Room { id:"30".into(), name:"Room".into(), kind:"voice".into() }];
    assert!(agenda.save("10", draft, &rooms, now).is_none());
    assert!(agenda.cancel("10", &revision).is_some());
    agenda.events.clear();
    assert!(agenda.next(now).is_none());
}

#[test]
fn event_failures_distinguish_edited_versions_from_retryable_network_errors() {
    assert_eq!(event_error(Some(400), Some("EVENT_LIMIT")), "guildEvents.limit");
    assert_eq!(event_error(Some(400), None), "guildEvents.invalid");
    for status in [401, 403, 404, 409] {
        assert_eq!(event_error(Some(status), None), "guildEvents.changed");
    }
    for status in [None, Some(500)] {
        assert_eq!(event_error(status, None), "guildEvents.failed");
    }
}

#[test]
fn events_guard_role_room_revision_and_dates() {
    let mut list = events();
    let rooms = [Room {
        id: "30".into(),
        name: "room".into(),
        kind: "text".into(),
    }];
    let now = local_time("2030-01-01 12:00").unwrap();
    let when = "2030-01-01 13:00";
    let rev = list.events[0].revision();
    let stale = Revision("42".into(), 1);
    let save = |list: &Agenda, date: &str, revision: Option<&Revision>, rooms: &[Room]| {
        list.save(
            "10",
            Draft {
                channel: "30",
                title: "Demo",
                description: "Details",
                when: date,
                revision,
            },
            rooms,
            now,
        )
    };
    let Some(Request::Post(path, body)) = save(&list, when, None, &rooms) else {
        panic!()
    };
    assert_eq!(path, "/api/v1/guilds/10/events");
    let dt = DateTime::parse_from_rfc3339(body["starts_at"].as_str().unwrap()).unwrap();
    assert_eq!(dt.with_timezone(&Local).format(DATE_FORMAT).to_string(), when);
    let Some(Request::Put(path, body)) = save(&list, when, Some(&rev), &rooms) else {
        panic!()
    };
    assert_eq!(path, "/api/v1/guilds/10/events/42");
    assert_eq!(body["version"], 2);
    assert!(save(&list, when, Some(&stale), &rooms).is_none());
    assert!(save(&list, when, None, &[]).is_none());
    for bad in ["2030-01-01 11:00", "2031-01-02 12:00", "bad"] {
        assert!(save(&list, bad, None, &rooms).is_none());
    }
    assert!(list.cancel("11", &rev).is_none());
    assert!(list.cancel("10", &stale).is_none());
    assert_eq!(
        list.cancel("10", &rev),
        Some(Request::Delete("/api/v1/guilds/10/events/42?version=2".into()))
    );
    list.can_manage = false;
    assert!(list.cancel("10", &rev).is_none());
    assert!(save(&list, when, None, &rooms).is_none());
}

#[test]
fn event_signup_leave_reminder_and_dismiss_are_versioned() {
    let list = events();
    let e = &list.events[0];
    let path = "/api/v1/guilds/10/events/42/attendance?version=2";
    for remind in [true, false] {
        assert_eq!(
            e.attend(Some(remind)),
            Some(Request::Put(path.into(), json!({"remind":remind})))
        );
    }
    assert!(e.remind_email.is_none());
    assert!(e.set_event_email(true).is_none());
    let mut enabled = e.clone();
    enabled.remind_email = Some(false);
    assert_eq!(
        enabled.set_event_email(true),
        Some(Request::Put(path.into(), json!({"remind":true,"remind_email":true})))
    );
    let mut disabled = enabled;
    disabled.phase = "soon".into();
    assert_eq!(
        disabled.dismiss(),
        Some(Request::Post(
            "/api/v1/guilds/10/events/42/dismiss?version=2&phase=soon".into(),
            json!({})
        ))
    );
    disabled.remind = false;
    assert!(disabled.set_event_email(true).is_none());
    assert_eq!(e.attend(None), Some(Request::Delete(path.into())));
    assert_eq!(
        e.dismiss(),
        Some(Request::Post(
            "/api/v1/guilds/10/events/42/dismiss?version=2".into(),
            json!({})
        ))
    );
}

#[test]
fn reminder_hint_stays_in_the_list_when_attendance_or_preferences_change() {
    let mut agenda = events();
    let now = agenda.events[0].starts().unwrap().with_timezone(&Utc) - chrono::Duration::hours(1);
    assert_eq!(agenda.upcoming_reminders(now), Some(true));
    agenda.events[0].remind = false;
    assert_eq!(agenda.upcoming_reminders(now), Some(false));
    agenda.events[0].attending = false;
    assert_eq!(agenda.upcoming_reminders(now), Some(false));
    assert_eq!(agenda.upcoming_reminders(now + chrono::Duration::hours(1)), None);
    agenda.events.clear();
    assert_eq!(agenda.upcoming_reminders(now), None);
}

#[test]
fn access_loss_clears_private_data_and_late_response_cannot_restore_it() {
    let mut s = Snapshot::default();
    s.begin(1, true);
    assert!(s.finish(1, Some(events())));
    s.begin(2, false);
    assert!(s.data.is_some());
    s.begin(3, true);
    assert!(s.data.is_none());
    assert!(!s.finish(2, Some(events())));
    assert!(s.finish(3, None));
    assert!(s.data.is_none() && s.failed);
    s.begin(4, true);
    let mut new = events();
    new.events[0].channel_id = "35".into();
    assert!(s.finish(4, Some(new)));
    assert_eq!(s.data.unwrap().events[0].channel_id, "35");
}
