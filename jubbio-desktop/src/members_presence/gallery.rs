//! Offline sidebar examples shared with the HTTP and virtual-list tests.
use serde_json::{json, Value};

pub(crate) fn catalog() -> Vec<(String, Value)> {
    [
        ("12", "Rehberler", 2, 0x65cbbb),
        ("10", "all", 0, 0),
        ("11", "Moderatörler", 1, 0xe7a66b),
    ]
    .into_iter()
    .map(|(id, name, position, color)| {
        (
            id.to_owned(),
            json!({"id":id, "name":name, "position":position, "color":color, "hoist":true}),
        )
    })
    .collect()
}

fn member(user: i64, key: &str) -> Value {
    const NAMES: [&str; 16] = [
        "Sedef", "Alp", "Lale", "Sarp", "Eylül", "Arda", "Ece", "Onur", "Yağmur", "Deniz", "Meriç", "Can", "Elif",
        "Tuna", "Başak", "Cem",
    ];
    let name = NAMES[(user as usize / 2 + (user % 2) as usize * 8) % NAMES.len()];
    let status = match (key, user) {
        ("offline", _) => "offline",
        (_, 3 | 4 | 58 | 108) => "idle",
        (_, 5 | 6 | 114 | 121) => "dnd",
        _ => "online",
    };
    let roles = match key {
        "11" => vec!["12", "10", "11"],
        "12" => vec!["12", "10"],
        _ if user == 7 => vec!["12"],
        _ => vec!["10"],
    };
    json!({
        "id": format!("89{user:03}"), "user_id":user, "username":format!("uye{user}"),
        "display_name":format!("{name} · {user}"), "roles":roles,
        "is_bot":user == 122, "is_owner":user == 2,
        "presence":{"status":status, "epoch":100, "mobile_online":user == 8},
    })
}

/// Mirrors community-service's TestMemberSidebarOrderCountsAndLiveBoundary.
/// The server emits 50 rows per page. User 7 is invisible, 122 is a bot.
pub(crate) fn page(index: usize) -> Value {
    let groups: [(&str, Vec<i64>); 4] = [
        ("11", (2..=122).step_by(2).collect()),
        ("12", (1..=55).step_by(2).filter(|&id| id != 7).collect()),
        ("all", (57..=121).step_by(2).collect()),
        ("offline", std::iter::once(7).chain(123..=164).collect()),
    ];
    let mut skip = index * 50;
    let mut remaining = 50;
    let mut roles = Vec::new();
    let mut offline = Vec::new();
    let mut next = String::new();
    for (rank, (key, ids)) in groups.into_iter().enumerate() {
        let slice: Vec<_> = ids
            .iter()
            .skip(skip)
            .take(remaining)
            .map(|&id| member(id, key))
            .collect();
        skip = skip.saturating_sub(ids.len());
        remaining -= slice.len();
        let Some(last) = slice.last() else { continue };
        if remaining == 0 {
            next = format!("after:{}:{}", rank + 1, last["user_id"]);
        }
        if key == "offline" {
            offline = slice;
        } else {
            let (_, role) = catalog()
                .into_iter()
                .find(|(id, _)| id == key || (key == "all" && id == "10"))
                .unwrap();
            roles.push(json!({
                "role_id":key, "role_name":role["name"], "role_color":role["color"],
                "role_position":role["position"], "count":ids.len(), "members":slice,
            }));
        }
    }
    let mut presence = Vec::new();
    if !roles.is_empty() {
        presence.push(json!({"status":"online", "count":121, "roles":roles}));
    }
    if !offline.is_empty() {
        presence.push(json!({"status":"offline", "count":43, "members":offline}));
    }
    json!({
        "presence_groups":presence,
        "page_info":{
            "limit":50, "has_next":!next.is_empty(), "next_cursor":next,
            "role_counts":{"11":61,"12":27,"all":33}, "online_count":121, "offline_count":43, "total":164
        }
    })
}

pub(crate) fn compact() -> Value {
    json!({
        "presence_groups":[
            {"status":"online","count":6,"roles":[
                {"role_id":"all","role_name":"all","role_position":0,"members":[member(57,"all"), member(59,"all")]},
                {"role_id":"12","role_name":"Rehberler","role_position":2,"members":[member(3,"12"), member(5,"12")]},
                {"role_id":"11","role_name":"Moderatörler","role_position":1,"members":[member(2,"11"), member(8,"11")]}
            ]},
            {"status":"offline","count":2,"members":[member(7,"offline"), member(123,"offline")]}
        ],
        "page_info":{"has_next":false,"role_counts":{"11":2,"12":2,"all":2},"online_count":6,"offline_count":2}
    })
}

pub(crate) fn promotion() -> Value {
    json!({
        "guild_id":"qa-guild", "user_id":"3", "effective_role_color":0xe7a66b,
        "member":{"user_id":3, "roles":[{"role_id":"12"},"11"], "presence":{"status":"offline"},
            "hoist_role_id":"11", "hoist_role_name":"Moderatörler", "hoist_role_position":1}
    })
}

impl crate::home::HomeView {
    pub(crate) fn bench_member_roster(&mut self, case: &str, cx: &mut gpui::Context<Self>) {
        use crate::home::Fetch;
        let roles = catalog();
        self.stores
            .guild_roles
            .insert("qa-guild".into(), roles.iter().cloned().collect());
        self.message_search.search_open = false;
        let state = self.server.as_mut().unwrap();
        state.show_members = Some(true);
        state.member_pages = Default::default();
        state.members_cursor = None;
        let mut rows = Vec::new();
        let pages = match case {
            "roster-first" => 1,
            "roster-boundary" => 2,
            "roster-offline" => 4,
            _ => 0,
        };
        for index in 0..pages {
            let raw = page(index);
            state
                .member_pages
                .merge(&mut rows, &raw, &roles, raw["page_info"]["has_next"] == true, false);
        }
        if pages == 0 && !matches!(case, "roster-loading" | "roster-empty" | "roster-error") {
            let mut raw = compact();
            if case == "roster-overflow" {
                let role = &mut raw["presence_groups"][0]["roles"][2];
                role["role_name"] = json!("Topluluk ve Etkinliklerden Sorumlu Moderatörler");
                role["members"][0]["display_name"] = json!("Umut · Topluluk ve Tasarım Ekibi Koordinatörü");
                role["members"][0]["custom_status"] = json!({"text":"Etkinlik takvimini güncelliyorum"});
            }
            state.member_pages.merge(&mut rows, &raw, &roles, false, false);
        }
        crate::members_sidebar::sync_list(&state.members_list, &mut state.members_keys, &rows);
        state.members = match case {
            "roster-loading" => Fetch::Loading,
            "roster-error" => Fetch::Failed("Üye listesi yüklenemedi.".into()),
            _ => Fetch::Ready(rows),
        };
        let top = match case {
            "roster-boundary" => 55,
            "roster-offline" => 118,
            _ => 0,
        };
        if top > 0 {
            state.members_list.scroll_to(gpui::ListOffset {
                item_ix: top,
                offset_in_item: gpui::px(0.),
            });
        }
        if case == "roster-live" {
            self.apply_member_role_event(&promotion());
        }
        cx.notify();
    }
}
