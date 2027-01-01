use super::{pictures, policy};
use serde_json::{json, Value};

pub const DURATIONS: [i64; 9] = [5, 15, 30, 60, 360, 720, 1440, 4320, 10080];

pub fn poll_path(guild: Option<&str>, channel: &str, id: &str) -> String {
    format!("{}/polls/{id}", policy::channel_path(guild, channel))
}

pub fn send_path(guild: Option<&str>, channel: &str) -> String {
    match guild.filter(|g| !matches!(*g, "" | "0")) {
        Some(guild) => format!("/api/v1/guilds/{guild}/channels/{channel}/messages"),
        None => format!("/api/v1/messages/dm/{channel}"),
    }
}

pub fn vote_path(guild: Option<&str>, channel: &str, id: &str, answer: &str, remove: bool) -> String {
    format!(
        "{}/answers/{answer}{}",
        poll_path(guild, channel, id),
        if remove { "/vote" } else { "" }
    )
}

pub fn voters_path(guild: Option<&str>, channel: &str, id: &str, answer: &str) -> String {
    format!("{}/answers/{answer}/voters", poll_path(guild, channel, id))
}

pub fn end_path(guild: Option<&str>, channel: &str, id: &str) -> String {
    format!("{}/end", poll_path(guild, channel, id))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Recovery {
    Keep,
    Refresh,
    CheckAccess,
}

pub fn after_write(status: Option<u16>, invalidated: bool) -> Recovery {
    match status {
        // A 404 while retracting may only mean a second client already removed
        // the vote. A 403 may mean expiry. Only a read can confirm membership.
        Some(403 | 404) => Recovery::CheckAccess,
        // Another client may have already cast this vote or closed this poll.
        Some(409) => Recovery::Refresh,
        _ if invalidated => Recovery::Refresh,
        _ => Recovery::Keep,
    }
}

pub fn permitted(guild: Option<&str>, has_permission: bool, group: bool, restricted: bool) -> bool {
    !restricted
        && if matches!(guild, None | Some("" | "0")) {
            group
        } else {
            has_permission
        }
}

pub fn group_message_matches(message: &Value, channel: &str) -> bool {
    let poll = &message["poll"];
    message["channel_id"] == channel
        && message["type"] == "poll"
        && message["id"].as_str().is_some_and(|id| !id.is_empty())
        && poll["id"].as_str().is_some_and(|id| !id.is_empty())
        && (poll["message_id"].is_null() || poll["message_id"] == message["id"])
        && poll["answers"]
            .as_array()
            .is_some_and(|rows| (2..=10).contains(&rows.len()))
}

pub fn valid_text(text: &str, limit: usize) -> bool {
    (1..=limit).contains(&text.trim().chars().count()) && !text.contains('\0')
}

pub fn picture_source(answer: &Value) -> Option<&str> {
    let data = answer["image_data"].as_str()?;
    pictures::is_inline(data, answer["image_alt"].as_str()?).then_some(data)
}

pub type DraftAnswer<'a> = (&'a str, Option<(&'a str, &'a str)>);

/// Shared by the submit button and final request. Don't allocate a fresh copy
/// of up to ten base64 photos every time the user types or moves the mouse.
pub fn invalid_reason<'a>(
    question: &str,
    answers: impl Iterator<Item = DraftAnswer<'a>>,
    duration: i64,
) -> Option<&'static str> {
    if !valid_text(question, 300) {
        return Some("poll.reasonQuestion");
    }
    let mut count = 0;
    for (text, picture) in answers {
        if text.trim().is_empty() && picture.is_none() {
            continue;
        }
        if !valid_text(text, 100) {
            return Some("poll.reasonOptions");
        }
        if picture.is_some_and(|(data, alt)| data.is_empty() || !pictures::valid_alt(alt)) {
            return Some("conversation.imageAlt");
        }
        count += 1;
    }
    if !(2..=10).contains(&count) {
        return Some("poll.reasonOptions");
    }
    (!DURATIONS.contains(&duration)).then_some("poll.duration")
}

pub fn payload<'a>(
    question: &str,
    answers: impl Iterator<Item = DraftAnswer<'a>>,
    duration: i64,
    [multi, anonymous, hidden]: [bool; 3],
) -> Option<Value> {
    let answers = answers.collect::<Vec<_>>();
    if invalid_reason(question, answers.iter().copied(), duration).is_some() {
        return None;
    }
    let mut list = Vec::new();
    for (text, picture) in answers {
        let text = text.trim();
        if text.is_empty() && picture.is_none() {
            continue;
        }
        let mut answer = json!({"text":text});
        if let Some((data, alt)) = picture {
            answer["image_data"] = json!(data);
            answer["image_alt"] = json!(alt.trim());
        }
        list.push(answer);
    }
    Some(
        json!({"question":question.trim(),"answers":list,"duration_minutes":duration,
        "allow_multiselect":multi,"is_anonymous":anonymous,"hide_results_until_vote":hidden}),
    )
}

pub fn active(poll: &Value, now: i64) -> bool {
    poll["is_finalized"] != true && policy::live(poll["expires_at"].as_str(), now)
}

pub struct Results {
    pub total: i64,
    pub visible: bool,
    pub finished: bool,
    pub multi: bool,
    pub anonymous: bool,
    pub prompt: bool,
    pub tiles: bool,
    pub winning_count: Option<i64>,
}

fn count(value: &Value) -> i64 {
    value.as_i64().or_else(|| value.as_str()?.parse().ok()).unwrap_or(-1)
}

impl Results {
    pub fn for_poll(poll: &Value, pictures: usize, compact: bool, now: i64) -> Self {
        let total = count(&poll["total_votes"]);
        let finished = !active(poll, now);
        let voted = poll["my_votes"].as_array().is_some_and(|votes| !votes.is_empty());
        let prompt = !finished && !voted && poll["hide_results_until_vote"] == true;
        let threshold = count(&poll["min_votes_to_reveal"]).max(0);
        // A broken timestamp disables voting, but must not act as proof that
        // a hidden poll ended and unlock the tally or the voter list.
        let closed = poll["is_finalized"] == true
            || (finished
                && poll["expires_at"]
                    .as_str()
                    .is_some_and(|at| chrono::DateTime::parse_from_rfc3339(at).is_ok()));
        let visible = total >= 0 && (closed || (!finished && !prompt && total >= threshold));
        let answers = poll["answers"].as_array().map(Vec::as_slice).unwrap_or_default();
        let winning_count = answers
            .iter()
            .map(|a| count(&a["vote_count"]))
            .max()
            .filter(|&n| finished && visible && total > 0 && n > 0);
        Self {
            total,
            visible,
            finished,
            prompt,
            winning_count,
            multi: poll["allow_multiselect"] == true,
            anonymous: poll["is_anonymous"] == true,
            tiles: !compact && matches!(pictures, 2 | 4) && answers.len() == pictures,
        }
    }

    pub fn share(&self, votes: i64) -> Option<u8> {
        (self.visible && self.total > 0)
            .then(|| (100. * votes.clamp(0, self.total) as f64 / self.total as f64).round() as u8)
    }
}

pub fn voters_visible(poll: &Value) -> bool {
    let results = Results::for_poll(poll, 0, false, policy::now());
    results.total > 0 && results.visible && poll["is_anonymous"] == false
}

pub fn tallies(poll: &Value) -> Vec<(String, String, i64)> {
    let mut answers: Vec<_> = poll["answers"].as_array().into_iter().flatten().collect();
    answers.sort_by_key(|answer| answer["position"].as_i64().unwrap_or_default());
    answers
        .into_iter()
        .filter_map(|answer| {
            Some((
                answer["id"].as_str()?.to_owned(),
                answer["text"].as_str()?.to_owned(),
                count(&answer["vote_count"]).max(0),
            ))
        })
        .collect()
}

pub fn first_leader(answers: &[(String, String, i64)]) -> Option<String> {
    answers
        .iter()
        .min_by_key(|(_, _, count)| std::cmp::Reverse(*count))
        .map(|(id, ..)| id.clone())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PollEvent {
    Ignored,
    Updated,
    NeedsDetail,
}

/// Merge only counts from guild broadcasts. An ignored event must not cancel
/// an in-flight request for the signed-in member's actual results.
pub fn apply_event(poll: &mut Value, kind: &str, data: &Value, own_answer: Option<String>) -> PollEvent {
    if (!data["poll_id"].is_null() && data["poll_id"] != poll["id"])
        || (poll["is_finalized"] == true && kind != "poll_ended")
    {
        return PollEvent::Ignored;
    }
    if let (Some(answers), Some(counts)) = (poll["answers"].as_array_mut(), data["answer_counts"].as_array()) {
        for answer in answers {
            if let Some(row) = counts.iter().find(|row| row["id"] == answer["id"]) {
                answer["vote_count"] = json!(count(&row["vote_count"]));
            }
        }
    }
    if data.get("total_votes").is_some() {
        poll["total_votes"] = json!(count(&data["total_votes"]));
    }
    let minimum = count(&data["min_votes_to_reveal"]);
    if minimum >= 0 {
        poll["min_votes_to_reveal"] = json!(minimum);
    }
    if kind == "poll_ended" {
        poll["is_finalized"] = json!(true);
    } else if let Some(answer) = own_answer.filter(|id| {
        poll["answers"]
            .as_array()
            .is_some_and(|choices| choices.iter().any(|a| a["id"] == id.as_str()))
    }) {
        let mut votes = poll["my_votes"].as_array().cloned().unwrap_or_default();
        votes.retain(|vote| vote != answer.as_str());
        if kind == "poll_vote_add" {
            if poll["allow_multiselect"] != true {
                votes.clear();
            }
            votes.push(json!(answer));
        }
        poll["my_votes"] = json!(votes);
    }
    if count(&poll["total_votes"]) < 0
        && poll["hide_results_until_vote"] == true
        && poll["my_votes"].as_array().is_some_and(|votes| !votes.is_empty())
    {
        PollEvent::NeedsDetail
    } else {
        PollEvent::Updated
    }
}

pub fn same_poll(current: &Value, incoming: &Value, message: &str) -> bool {
    current["id"]
        .as_str()
        .is_some_and(|id| !id.is_empty() && incoming["id"] == id)
        && incoming["message_id"] == message
        && (current["is_finalized"] != true || incoming["is_finalized"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recover_concurrent_vote_retract_and_end_without_dropping_accessible_polls() {
        for invalidated in [true, false] {
            assert_eq!(after_write(Some(403), invalidated), Recovery::CheckAccess);
            assert_eq!(after_write(Some(404), invalidated), Recovery::CheckAccess);
            assert_eq!(after_write(Some(409), invalidated), Recovery::Refresh);
        }
        assert_eq!(after_write(None, true), Recovery::Refresh);
        assert_eq!(after_write(None, false), Recovery::Keep);
        assert_eq!(after_write(Some(500), false), Recovery::Keep);
    }

    #[test]
    fn wrong_poll_event_cannot_finalize_or_replace_a_tally() {
        let mut poll = json!({"id":"1","total_votes":3,"is_finalized":false});
        let event = json!({"poll_id":"2","total_votes":300});
        assert_eq!(apply_event(&mut poll, "poll_ended", &event, None), PollEvent::Ignored);
        assert_eq!(poll["is_finalized"], false);
        assert_eq!(poll["total_votes"], 3);
    }

    #[test]
    fn group_and_guild_use_separate_endpoints_and_permissions() {
        assert!(!permitted(None, true, false, false));
        assert!(permitted(None, false, true, false));
        assert!(!permitted(None, true, true, true));
        assert!(!permitted(Some("10"), false, true, false));
        assert!(permitted(Some("10"), true, false, false));
        assert_eq!(send_path(None, "13"), "/api/v1/messages/dm/13");
        assert_eq!(send_path(Some("10"), "13"), "/api/v1/guilds/10/channels/13/messages");
        assert_eq!(
            vote_path(None, "13", "17", "19", false),
            "/api/v1/dm/13/polls/17/answers/19"
        );
        assert_eq!(
            vote_path(Some("10"), "13", "17", "19", true),
            "/api/v1/guilds/10/channels/13/polls/17/answers/19/vote"
        );
        for group in [None, Some(""), Some("0")] {
            assert!(permitted(group, false, true, false));
            assert!(!permitted(group, true, false, false));
            assert_eq!(send_path(group, "13"), "/api/v1/messages/dm/13");
            assert_eq!(
                voters_path(group, "13", "17", "19"),
                "/api/v1/dm/13/polls/17/answers/19/voters"
            );
            assert_eq!(end_path(group, "13", "17"), "/api/v1/dm/13/polls/17/end");
        }
        assert_eq!(
            end_path(Some("10"), "13", "17"),
            "/api/v1/guilds/10/channels/13/polls/17/end"
        );
    }

    #[test]
    fn group_creation_checks_the_response_belongs_to_its_message_and_channel() {
        let mut row = json!({"channel_id":"42", "type":"poll", "id":"100",
            "poll":{"id":"77", "message_id":"100", "answers":[{"id":"a"}, {"id":"b"}]}});
        assert!(group_message_matches(&row, "42"));
        assert!(!group_message_matches(&row, "43"));
        row["poll"]["message_id"] = json!("101");
        assert!(!group_message_matches(&row, "42"));
        row["poll"]["message_id"] = Value::Null;
        assert!(group_message_matches(&row, "42"));
        row["type"] = json!("default");
        assert!(!group_message_matches(&row, "42"));
        row["type"] = json!("poll");
        row["poll"]["answers"] = json!([]);
        assert!(!group_message_matches(&row, "42"));
    }

    #[test]
    fn draft_checks_unicode_and_requires_a_label_for_each_photograph() {
        let q = "🎟".repeat(300);
        let title = "ğ".repeat(100);
        let alt = "🌲".repeat(160);
        let options = [("A", None), (title.as_str(), Some(("jpeg", alt.as_str())))];
        assert_eq!(invalid_reason(&q, options.into_iter(), 5), None);
        assert_eq!(
            invalid_reason(&(q + "?"), options.into_iter(), 5),
            Some("poll.reasonQuestion")
        );
        for (text, label, reason) in [
            ("", "B", "poll.reasonOptions"),
            ("B", "", "conversation.imageAlt"),
            ("B", "x\0y", "conversation.imageAlt"),
        ] {
            let options = [("A", None), ("B", None), (text, Some(("jpeg", label)))];
            assert_eq!(invalid_reason("?", options.into_iter(), 15), Some(reason));
            assert!(payload("?", options.into_iter(), 15, [false; 3]).is_none());
        }
    }

    #[test]
    fn layout_uses_only_two_or_four_complete_tiles_and_real_vote_shares() {
        for n in 2..=10 {
            let answers = vec![json!({"vote_count":5}); n];
            let poll = json!({"total_votes":10,"answers":answers,"is_finalized":true});
            let results = Results::for_poll(&poll, n, false, 0);
            assert_eq!(results.tiles, matches!(n, 2 | 4));
            assert!(!Results::for_poll(&poll, n, true, 0).tiles);
            assert!(!Results::for_poll(&poll, n - 1, false, 0).tiles);
            assert_eq!(results.winning_count, Some(5));
            assert_eq!(results.share(5), Some(50));
            assert_eq!(results.share(-1), Some(0));
            assert_eq!(results.share(12), Some(100));
        }
    }

    #[test]
    fn history_rejects_remote_images_and_limits_preview_cache_keys() {
        let data = "data:image/jpeg;base64,QQ==";
        let answer = |data: &str, alt: &str| json!({"image_data":data, "image_alt":alt});
        assert_eq!(picture_source(&answer(data, "camp")), Some(data));
        assert!(picture_source(&answer("https://example.invalid/p", "camp")).is_none());
        assert!(picture_source(&answer("data:image/svg+xml;base64,YQ==", "camp")).is_none());
        assert!(picture_source(&answer(data, "   ")).is_none());
        assert!(picture_source(&answer(&format!("{data}{}", "A".repeat(48 * 1024)), "camp")).is_none());
    }

    #[test]
    fn live_votes_replace_single_selections_and_keep_photos_private() {
        let mut poll = json!({"my_votes":["a"],"total_votes":1,"hide_results_until_vote":true,
            "answers":[{"id":"a","image_data":"jpeg","image_alt":"Lake"},{"id":"b"}]});
        let broadcast = json!({"total_votes":-1,"answer_counts":[{"id":"b","vote_count":-1}]});
        assert_eq!(
            apply_event(&mut poll, "poll_vote_add", &broadcast, None),
            PollEvent::NeedsDetail
        );
        assert_eq!(poll["my_votes"], json!(["a"]));
        assert_eq!(poll["answers"][0]["image_data"], "jpeg");
        assert_eq!(poll["answers"][0]["image_alt"], "Lake");
        let counts = json!({"total_votes":2,"answer_counts":[{"id":"b","vote_count":2}]});
        assert_eq!(
            apply_event(&mut poll, "poll_vote_add", &counts, Some("b".into())),
            PollEvent::Updated
        );
        assert_eq!(poll["my_votes"], json!(["b"]));
        assert_eq!(poll["answers"][1]["vote_count"], 2);
        poll["allow_multiselect"] = json!(true);
        apply_event(&mut poll, "poll_vote_add", &counts, Some("a".into()));
        assert_eq!(poll["my_votes"], json!(["b", "a"]));
        apply_event(&mut poll, "poll_vote_remove", &counts, Some("b".into()));
        assert_eq!(poll["my_votes"], json!(["a"]));
        apply_event(&mut poll, "poll_ended", &counts, None);
        apply_event(&mut poll, "poll_vote_remove", &broadcast, Some("a".into()));
        assert_eq!(poll["total_votes"], 2);
        assert_eq!(poll["my_votes"], json!(["a"]));
    }

    #[test]
    fn voters_open_on_the_first_tied_option_in_display_order() {
        let poll = json!({"answers":[
            {"position":2, "id":"200", "text":"second", "vote_count":3},
            {"position":1, "id":"100", "text":"first", "vote_count":3},
            {"position":3, "id":"300", "text":"third", "vote_count":1},
        ]});
        let rows = tallies(&poll);
        assert_eq!(rows[0].1, "first");
        assert_eq!(first_leader(&rows).as_deref(), Some("100"));
        assert_eq!(first_leader(&[]), None);
    }

    #[test]
    fn broken_deadline_does_not_unlock_anonymous_or_hidden_results() {
        let mut poll = json!({"is_anonymous":false, "total_votes":1, "answers":[{"vote_count":1}],
            "hide_results_until_vote":true,"my_votes":[],"expires_at":"invalid"});
        assert!(!active(&poll, 0));
        assert!(!voters_visible(&poll));
        let invalid = Results::for_poll(&poll, 0, false, 0);
        assert!(invalid.winning_count.is_none() && invalid.share(1).is_none());
        poll["is_finalized"] = json!(true);
        assert!(voters_visible(&poll));
        poll["is_anonymous"] = json!(true);
        assert!(!voters_visible(&poll));
    }

    #[test]
    fn hidden_results_have_no_winner_or_share_even_at_expiry() {
        let mut poll = json!({"total_votes":-1,"answers":[{"vote_count":3}],"hide_results_until_vote":true,
            "my_votes":[],"expires_at":"1970-01-01T00:00:02Z"});
        let waiting = Results::for_poll(&poll, 0, false, 1999);
        assert!(waiting.prompt && !waiting.visible && !waiting.finished);
        let expired = Results::for_poll(&poll, 0, false, 2000);
        assert!(expired.finished && !expired.prompt && !expired.visible);
        assert!(expired.share(3).is_none() && expired.winning_count.is_none());
        poll["total_votes"] = json!(5);
        let visible = Results::for_poll(&poll, 0, false, 2000);
        assert_eq!(visible.share(3), Some(60));
        assert_eq!(visible.winning_count, Some(3));
    }

    #[test]
    fn payload_keeps_picture_alignment_when_an_empty_option_is_skipped() {
        let options = [("A", None), ("", None), ("B", Some(("jpeg", "  Mavi  ")))];
        let make = |minutes| payload("  Renk?  ", options.into_iter(), minutes, [true, true, true]);
        let poll = make(5).unwrap();
        assert_eq!(
            poll["answers"][1],
            json!({"text":"B","image_data":"jpeg","image_alt":"Mavi"})
        );
        assert_eq!(poll["is_anonymous"], true);
        assert_eq!(poll["hide_results_until_vote"], true);
        assert!(poll.get("allowed_role_ids").is_none());
        assert!(make(10080).is_some() && make(10081).is_none() && make(4).is_none());
        for (text, alt) in [("B", ""), ("B", "   "), ("", "Mavi"), ("B", "X\0X")] {
            assert!(payload(
                "?",
                [("A", None), (text, Some(("jpeg", alt)))].into_iter(),
                5,
                [false; 3]
            )
            .is_none());
        }
        assert!(payload("? ", std::iter::repeat_n(("A", None), 11), 5, [false; 3]).is_none());
    }

    #[test]
    fn hidden_votes_never_expose_voters_and_late_responses_do_not_reopen_polls() {
        let mut poll = json!({"id":"71","message_id":"82","is_anonymous":false,"total_votes":1,
            "hide_results_until_vote":true,"my_votes":[],"is_finalized":false,"expires_at":"1970-01-01T00:00:02Z"});
        assert!(active(&poll, 1999));
        assert!(!active(&poll, 2000));
        poll["expires_at"] = json!("2099-01-01T00:00:00Z");
        assert!(!voters_visible(&poll));
        poll["my_votes"] = json!(["55"]);
        assert!(voters_visible(&poll));
        poll["min_votes_to_reveal"] = json!(2);
        assert!(!voters_visible(&poll));
        let older = poll.clone();
        poll["is_finalized"] = json!(true);
        assert!(voters_visible(&poll));
        poll["is_anonymous"] = json!(true);
        assert!(!voters_visible(&poll));
        assert!(!same_poll(&poll, &older, "82"));
        assert!(!same_poll(&poll, &poll, "99"));
        assert!(same_poll(&older, &poll, "82"));
        poll["id"] = json!("72");
        assert!(!same_poll(&older, &poll, "82"));
    }
}
