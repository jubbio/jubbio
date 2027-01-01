//! Member paging and the current moderation queue have independent lifetimes.
//! Replacing a member page must not erase an in-progress appeal reply.
use super::*;
use serde::Deserialize;
use std::collections::HashSet;

pub(super) const PAGE_SIZE: usize = 25;

pub(super) fn query_text(value: &str, locale: &str) -> String {
    if matches!(locale, "tr" | "az") {
        return value.replace('İ', "i").replace('I', "ı").to_lowercase();
    }
    value.to_lowercase()
}

pub(super) fn search_term(value: &str, locale: &str) -> String {
    let trimmed = value.trim();
    query_text(trimmed.strip_prefix(['#', '@']).unwrap_or(trimmed), locale)
}

pub(super) fn matches_ban(id: i64, member: Option<&BannedMember>, term: &str, locale: &str) -> bool {
    if term.is_empty() || id.to_string().contains(term) { return true; }
    let Some(member) = member else { return false };
    let user = member.user.as_ref();
    [user.and_then(|u| u.display_name.as_deref()), user.map(|u| u.username.as_str()), member.banned_reason.as_deref()]
        .into_iter().flatten().any(|v| query_text(v, locale).contains(term))
}

pub(super) fn merge_page(rows: &mut Vec<BannedMember>, guild: &str, offset: usize, page: Vec<BannedMember>) -> bool {
    if offset == 0 { rows.clear(); }
    let has_extra = page.len() > PAGE_SIZE;
    let mut seen: HashMap<_,_> = rows.iter().enumerate().map(|(index,row)| (row.id.clone(),index)).collect();
    for row in page.into_iter().take(PAGE_SIZE) {
        if row.id.is_empty() || row.user_id <= 0 || (!row.guild_id.is_empty() && row.guild_id != guild) { continue; }
        if let Some(&index) = seen.get(&row.id) {
            rows[index] = row;
        } else {
            seen.insert(row.id.clone(), rows.len());
            rows.push(row);
        }
    }
    has_extra && rows.len() > offset
}

#[derive(Clone, Deserialize)]
pub(super) struct Pending {
    pub id: String,
    pub guild_id: String,
    pub user_id: i64,
    pub active: bool,
    pub decision: String,
    pub reason: String,
    pub created_at: Option<String>,
    pub ban: Option<BannedMember>,
}

impl Pending {
    pub fn eligible(&self, guild: &str, own_id: i64) -> bool {
        self.guild_id == guild && self.active && self.decision == "pending"
            && own_id > 0 && self.user_id > 0 && self.user_id != own_id
            && self.id.bytes().all(|c| c.is_ascii_digit())
            && self.id.parse::<i64>().is_ok_and(|id| id > 0)
            && self.ban.as_ref().is_none_or(|b| {
                b.user_id == self.user_id && (b.guild_id.is_empty() || b.guild_id == guild)
            })
    }

    pub fn matching_ban<'a>(&'a self, members: &'a [BannedMember]) -> Option<&'a BannedMember> {
        self.ban.as_ref().or_else(|| members.iter().find(|r| r.user_id == self.user_id))
    }
}

#[derive(Deserialize)]
pub(super) struct Reviews {
    pub appeals: Vec<Pending>,
    #[serde(default)]
    pub has_more: bool,
}

impl Reviews {
    pub fn current(self, guild: &str, account: i64) -> Vec<Pending> {
        let mut seen = HashSet::new();
        self.appeals.into_iter()
            .filter(|item| item.eligible(guild, account) && seen.insert(item.id.clone()))
            .take(100).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(index: i64) -> BannedMember {
        BannedMember {
            id: (index + 1000).to_string(),
            guild_id: "90".into(),
            user_id: index,
            user: Some(BannedMemberUser {
                username: "İpek".to_owned(), display_name: Some("ALİ".to_owned()), ..Default::default()
            }),
            banned_reason: Some("Yayın kuralı".to_owned()),
            ..Default::default()
        }
    }

    #[test]
    fn missing_ban_ids_wrong_guild_and_duplicate_pages_never_inflate_the_total() {
        let mut rows = Vec::new();
        assert!(merge_page(&mut rows, "90", 0, (1..=26).map(member).collect()));
        assert_eq!(rows.len(), 25);
        let mut repeated: Vec<_> = (1..=26).map(member).collect();
        repeated[0].banned_reason = Some("updated".into());
        assert!(!merge_page(&mut rows, "90", 25, repeated));
        assert_eq!(rows[0].banned_reason.as_deref(), Some("updated"));
        let mut other = member(26);
        other.guild_id = "91".into();
        assert!(!merge_page(&mut rows, "90", 25, vec![member(25), other, BannedMember::default(), member(27)]));
        assert_eq!(rows.len(), 26);
        assert_eq!(rows.last().unwrap().user_id, 27);
    }

    #[test]
    fn moderation_search_handles_turkish_case_usernames_ids_and_reasons() {
        let row = member(150);
        for query in ["@ipek", "ALİ", "ali", " #150 ", "kuralı", "YAYIN"] {
            assert!(matches_ban(150, Some(&row), &search_term(query, "tr"), "tr"), "{query}");
        }
        assert!(!matches_ban(150, Some(&row), "ali2", "tr"));
        assert!(matches_ban(150, None, "150", "en"));
    }

    #[test]
    fn moderation_queue_rejects_self_cross_server_mismatched_bans_and_closed_requests() {
        let request = Pending { id: "600".into(), guild_id: "90".into(), user_id: 7, active: true,
            decision: "pending".into(), reason: "appeal".into(), created_at: None, ban: Some(member(7)) };
        let mut rows = vec![request.clone(), request.clone()];
        for mut row in [
            Pending { id: "601".into(), guild_id: "91".into(), ..request.clone() },
            Pending { id: "602".into(), active: false, ..request.clone() },
            Pending { id: "603".into(), decision: "accepted".into(), ..request.clone() },
            Pending { id: "604".into(), ban: Some(member(8)), ..request.clone() },
            Pending { id: "../604".into(), ..request.clone() },
        ] {
            assert!(!row.eligible("90", 6));
            row.reason.clear();
            rows.push(row);
        }
        assert!(request.eligible("90", 6));
        assert!(!request.eligible("90", 7));
        let page = Reviews { appeals: rows, has_more: true }.current("90", 6);
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].matching_ban(&[]).unwrap().user_id, 7);
    }
}
