//! Offline examples built from the bundled room art through the real thumbnail pipeline.
use crate::{
    app_api::{DMChannel, DMParticipant, Message, UserMeta},
    chat::suggestions::PollPictures,
    home::{DmState, Fetch, HomeView},
};
use gpui::{px, Context, ListAlignment, ListState, ScrollHandle};
use serde_json::json;

const ROOMS: [(&str, &str, &str); 4] = [
    ("camp.webp", "Kamp", "Ormanda yanan bir kamp ateşi"),
    ("cinema.webp", "Sinema", "Sinema salonu ve büyük perde"),
    ("library.webp", "Kütüphane", "Kitap rafları ve okuma köşesi"),
    ("konak.webp", "Konak", "Konağın oturma odası"),
];
const QUESTION: &str = "Bu akşam hangi odada buluşalım?";

impl HomeView {
    pub(crate) fn bench_polls_forum(&mut self, case: &str, cx: &mut Context<Self>) {
        if case.starts_with("forum-") {
            self.bench_forum_counters(case, cx);
            return;
        }
        let group = case == "poll-group";
        let emoji = case == "character-emoji";
        let draft = case.starts_with("poll-compose");
        let mixed = case == "poll-mixed" || group;
        let hidden = case == "poll-hidden";
        let ended = case == "poll-ended";
        let finished = case == "poll-tie" || ended;
        let count = if draft || hidden || ended {
            2
        } else if mixed {
            3
        } else {
            4
        };
        let mut pictures = Vec::new();
        if !emoji && case != "poll-compose-empty" {
            for (file, _, _) in ROOMS.iter().take(count) {
                pictures.push(PollPictures::sample(file).expect("local room thumbnail"));
            }
        }
        let author = UserMeta {
            id: 1,
            username: "Deniz".into(),
            ..Default::default()
        };
        let mut message = Message {
            id: "901".into(),
            channel_id: if group { "43" } else { "qa-lobby" }.into(),
            guild_id: if group { "0" } else { "qa-guild" }.into(),
            author_id: "1".into(),
            author: Some(author),
            created_at: "2026-12-27T16:15:00Z".into(),
            message_type: "default".into(),
            ..Default::default()
        };
        if emoji {
            message.content = "Buluşma hazır! :jubik_wink: :fasul_love: :topalak_wow:".into();
        } else if draft {
            message.content = "Odayı hep birlikte seçelim.".into();
        } else {
            let votes = if ended {
                [0, 0, 0, 0]
            } else if finished {
                [5, 5, 2, 1]
            } else if mixed {
                [7, 4, 2, 0]
            } else {
                [7, 3, 2, 1]
            };
            let answers: Vec<_> = ROOMS
                .iter()
                .take(count)
                .enumerate()
                .map(|(i, (_, name, alt))| {
                    let mut answer = json!({
                        "id": (i + 1).to_string(), "position": i, "text": name,
                        "vote_count": if hidden { -1 } else { votes[i] }
                    });
                    if !mixed || i != 1 {
                        answer["image_data"] = json!(pictures[i]);
                        answer["image_alt"] = json!(alt);
                    }
                    if case == "poll-broken" && i == 1 {
                        answer["image_data"] = json!("data:image/jpeg;base64,QQ==");
                    }
                    answer
                })
                .collect();
            message.message_type = "poll".into();
            message.poll = Some(json!({
                "id":"902","message_id":"901","question":QUESTION, "answers":answers,
                "allow_multiselect":!mixed, "is_anonymous":hidden, "hide_results_until_vote":hidden,
                "min_votes_to_reveal":0, "total_votes": if hidden { -1 } else if ended { 0 } else { 13 },
                "is_finalized":finished, "my_votes": if hidden || ended { vec![] } else { vec!["1"] },
                "expires_at":(chrono::Utc::now() + chrono::Duration::minutes(112)).to_rfc3339(),
                "created_by":1
            }));
        }
        if group {
            let Some(data) = self.data_mut() else { return };
            data.dms = vec![DMChannel {
                id: "43".into(),
                channel_id: "43".into(),
                name: Some("Akşam ekibi".into()),
                is_group: true,
                owner_id: Some(1),
                participants: ["Deniz", "Mert", "Ece"]
                    .iter()
                    .enumerate()
                    .map(|(i, name)| DMParticipant {
                        user_id: (i + 1) as i64,
                        username: name.to_lowercase(),
                        display_name: name.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }];
            self.selected = None;
            self.server = None;
            self.dm_profile_open = false;
            self.dm = Some(DmState {
                index: 0,
                messages: Fetch::Ready(vec![message].into()),
                scroll: ScrollHandle::new(),
                messages_list: ListState::new(0, ListAlignment::Bottom, px(0.)),
                pagination: Default::default(),
                profile: Default::default(),
                group_members: None,
            });
        } else if let Some(server) = &mut self.server {
            server.messages = Fetch::Ready(vec![message].into());
            if let Fetch::Ready(categories) = &mut server.channels {
                for room in categories.iter_mut().flat_map(|c| &mut c.channels) {
                    room.effective_permissions = Some(u64::MAX);
                }
            }
        }
        self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        if draft {
            self.open_poll_creator(cx);
            if case == "poll-compose-empty" {
                return;
            }
            let Some(creator) = self.message_ui.poll_creator.as_mut() else {
                return;
            };
            creator.question.update(cx, |input, cx| input.set_text(QUESTION, cx));
            creator.options[0] = true;
            for (i, data) in pictures.into_iter().enumerate() {
                self.supply_poll_picture_for_test(i, Some(data), cx);
                let creator = self.message_ui.poll_creator.as_ref().unwrap();
                let answer = &creator.answers[i];
                answer.update(cx, |input, cx| input.set_text(ROOMS[i].1, cx));
                if let Some(alt) = creator.pictures.sample_description(answer) {
                    alt.update(cx, |input, cx| input.set_text(ROOMS[i].2, cx));
                }
            }
            if case == "poll-compose-error" {
                self.supply_poll_picture_for_test(1, None, cx);
            } else if case == "poll-compose-loading" {
                if let Some(creator) = self.message_ui.poll_creator.as_mut() {
                    creator.pictures.begin(&creator.answers[1]);
                }
            }
        } else if case == "poll-voting" {
            self.message_ui.polls_voting.insert("901".into(), "2".into());
        } else if case == "poll-loading" {
            self.message_ui.poll_cards.verifying.insert("901".into());
        } else if emoji {
            cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.toggle_composer_picker(crate::chat::emoji_picker::Mode::Emoji, cx);
                });
            })
            .detach();
        }
        cx.notify();
    }
}
