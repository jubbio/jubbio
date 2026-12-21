//! One entry per user across all rendered name surfaces. The UI thread owns this
//! cache. Only the IDs and decoded results cross the background task boundary.
use super::api::{self, Tag};
use crate::home::HomeView;
use gpui::Context;
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(60);
const RETRY: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Book {
    guilds: GuildTags,
    values: HashMap<i64, Tag>,
    fresh: HashMap<i64, Instant>,
    pending: BTreeSet<i64>,
    inflight: HashMap<i64, u64>,
}

// All active tags available to this account in a single membership-scoped
// response. An entry here is independent of the tag a member wears.
#[derive(Default)]
struct GuildTags {
    // Before the first snapshot, a live removal must override any older card.
    styles: HashMap<String, Option<api::Style>>,
    loaded: bool,
    fresh_until: Option<Instant>,
    request: Option<u64>,
}

impl GuildTags {
    fn invalidate(&mut self) {
        self.request = None;
        self.fresh_until = None;
    }

    fn begin(&mut self, force: bool) -> Option<u64> {
        if !force && (self.request.is_some() || self.fresh_until.is_some_and(|t| t > Instant::now())) {
            return None;
        }
        let token = crate::navigation::next_request_epoch();
        self.request = Some(token);
        Some(token)
    }

    fn finish(&mut self, token: u64, options: Option<&[api::OptionRow]>) -> Option<bool> {
        if self.request != Some(token) {
            return None;
        }
        self.request = None;
        let Some(options) = options else {
            self.fresh_until = Some(Instant::now() + RETRY);
            return Some(false);
        };
        self.fresh_until = Some(Instant::now() + TTL);
        let styles = options
            .iter()
            .map(|o| (o.identity.guild_id.clone(), Some(o.identity.style.clone())))
            .collect();
        let changed = !self.loaded || self.styles != styles;
        self.loaded = true;
        self.styles = styles;
        Some(changed)
    }
}

pub(crate) fn guild_style(guild: &str) -> Option<api::Style> {
    guild_style_or(guild, None)
}

pub(crate) fn guild_style_or(guild: &str, listed: Option<&api::Style>) -> Option<api::Style> {
    BOOK.with_borrow(|book| match book.guilds.styles.get(guild) {
        Some(style) => style.clone(),
        None if !book.guilds.loaded => listed.cloned(),
        None => None,
    })
}

pub(super) fn begin_guilds(force: bool) -> Option<u64> {
    BOOK.with_borrow_mut(|book| book.guilds.begin(force))
}

pub(super) fn finish_guilds(token: u64, options: Option<&[api::OptionRow]>) -> Option<bool> {
    BOOK.with_borrow_mut(|book| book.guilds.finish(token, options))
}

pub(super) fn saved_design(guild: &str, saved: &api::Settings) {
    if saved.has_design() && !saved.locked() {
        apply_design(guild, &saved.style);
    } else {
        hide_guild(guild);
    }
}

// A design change belongs to the guild. Keep every wearer's selection and
// replace only the visual fields, including in names that are currently offscreen.
pub(super) fn apply_design(guild: &str, style: &api::Style) {
    BOOK.with_borrow_mut(|book| {
        book.guilds.invalidate();
        book.guilds.styles.insert(guild.to_owned(), Some(style.clone()));
        let book = &mut *book;
        // A batch started before the event must not put the old design back.
        book.inflight
            .retain(|id, _| book.values.get(id).is_some_and(|tag| tag.guild_id != guild));
        for (id, tag) in &mut book.values {
            if tag.guild_id == guild {
                tag.style.clone_from(style);
                book.fresh.remove(id);
            }
        }
    });
}

impl Book {
    fn lookup(&mut self, id: i64) -> Option<Tag> {
        if !(1..=i32::MAX as i64).contains(&id) {
            return None;
        }
        if !self.fresh.get(&id).is_some_and(|until| *until > Instant::now()) && !self.inflight.contains_key(&id) {
            self.pending.insert(id);
        }
        self.values.get(&id).cloned()
    }

    fn set(&mut self, id: i64, value: Option<Tag>) {
        self.pending.remove(&id);
        self.inflight.remove(&id);
        self.fresh.insert(id, Instant::now() + TTL);
        if let Some(value) = value {
            self.values.insert(id, value);
        } else {
            self.values.remove(&id);
        }
    }

    fn take(&mut self, token: u64) -> Vec<i64> {
        let mut ids = Vec::with_capacity(self.pending.len().min(api::MAX_BATCH));
        while ids.len() < api::MAX_BATCH {
            let Some(id) = self.pending.pop_first() else { break };
            self.inflight.insert(id, token);
            ids.push(id);
        }
        ids
    }

    fn finish(&mut self, token: u64, ids: &[i64], mut tags: Option<HashMap<i64, Tag>>) {
        for &id in ids {
            // A socket event, explicit choice or a newer lookup supersedes this response.
            if self.inflight.get(&id) != Some(&token) {
                continue;
            }
            if let Some(tags) = tags.as_mut() {
                self.set(id, tags.remove(&id));
            } else {
                self.inflight.remove(&id);
                self.fresh.insert(id, Instant::now() + RETRY);
            }
        }
    }

    fn invalidate(&mut self, id: i64) {
        self.fresh.remove(&id);
        self.inflight.remove(&id);
    }
}

thread_local! { static BOOK:RefCell<Book> = RefCell::new(Book::default()); }

pub(super) fn lookup(id: i64) -> Option<Tag> {
    BOOK.with_borrow_mut(|book| book.lookup(id))
}
pub(super) fn set(id: i64, tag: Option<Tag>) {
    BOOK.with_borrow_mut(|book| book.set(id, tag));
}
pub(super) fn invalidate(id: i64) {
    BOOK.with_borrow_mut(|book| book.invalidate(id));
}
// A previously missing badge has no guild to index. When a guild regains
// Tier 2, only re-query those negative entries that are drawn again.
pub(super) fn restore_guild() {
    BOOK.with_borrow_mut(|book| {
        book.fresh.retain(|id, _| book.values.contains_key(id));
        book.inflight.retain(|id, _| book.values.contains_key(id));
    });
}

pub(super) fn hide_guild(guild: &str) {
    BOOK.with_borrow_mut(|book| {
        book.guilds.invalidate();
        if book.guilds.loaded {
            book.guilds.styles.remove(guild);
        } else {
            book.guilds.styles.insert(guild.to_owned(), None);
        }
        book.inflight.retain(|id, _| book.values.contains_key(id));
        book.values.retain(|id, tag| {
            if tag.guild_id != guild {
                return true;
            }
            book.fresh.remove(id);
            book.inflight.remove(id);
            false
        });
    });
}
pub(crate) fn reset() {
    BOOK.with_borrow_mut(|book| *book = Book::default());
}

impl HomeView {
    // Reuse the name-style pump so a long conversation does not arm timers per row.
    pub(crate) fn flush_server_tags(&mut self, cx: &mut Context<Self>) {
        if let Some(me) = self.data().map(|d| d.me.id) {
            lookup(me);
        }
        if self.tag_refresh.is_none() {
            self.tag_refresh = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(RETRY).await;
                let _ = this.update(cx, |this, cx| {
                    this.tag_refresh = None;
                    this.invalidate_dm_sidebar(cx);
                    cx.notify();
                });
            }));
        }
        self.load_guild_tags(false, cx);
        if BOOK.with_borrow(|book| book.pending.is_empty()) {
            return;
        }
        let token = crate::navigation::next_request_epoch();
        let ids = BOOK.with_borrow_mut(|book| book.take(token));
        if ids.is_empty() {
            return;
        }
        let asked = ids.clone();
        self.run_in_background(
            move |client| api::batch(&client, &ids),
            move |this, result, cx| {
                BOOK.with_borrow_mut(|book| book.finish(token, &asked, result.ok()));
                this.invalidate_dm_sidebar(cx);
                cx.notify();
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tag(guild: &str) -> Tag {
        Tag {
            guild_id: guild.into(),
            name: "Jubbio".into(),
            style: api::Style {
                tag: "JUB".into(),
                badge: "fox".into(),
                color: "#22d3ee".into(),
            },
        }
    }

    #[test]
    fn saved_design_updates_wearers_and_rejects_stale_batches() {
        reset();
        set(7, Some(tag("99")));
        set(8, Some(tag("99")));
        set(9, Some(tag("100")));
        invalidate(7);
        lookup(7);
        let ids = BOOK.with_borrow_mut(|book| book.take(17));
        assert_eq!(ids, [7]);
        let mut settings: api::Settings = serde_json::from_value(serde_json::json!({
            "tag":"JUB","badge":"saturn","color":"#ff9911","boost_tier":2,"fuel_level":30,
            "thresholds":[10,30,90],"revision":"2"
        }))
        .unwrap();
        saved_design("99", &settings);
        BOOK.with_borrow_mut(|book| book.finish(17, &ids, Some(HashMap::new())));
        for id in [7, 8] {
            assert_eq!(lookup(id).unwrap().style, settings.style);
        }
        assert_eq!(lookup(9).unwrap(), tag("100"));
        settings.style.tag.clear();
        saved_design("99", &settings);
        assert!(lookup(7).is_none() && lookup(8).is_none());
        reset();
    }

    #[test]
    fn obsolete_reads_cannot_restore_a_removed_or_replaced_badge() {
        let mut book = Book::default();
        for id in 1..=104 {
            book.lookup(id);
            book.lookup(id);
        }
        let first = book.take(1);
        assert_eq!(first.len(), 100);
        assert_eq!(book.take(2), [101, 102, 103, 104]);
        book.set(1, None);
        book.set(2, Some(tag("200")));
        book.invalidate(3);
        book.lookup(3);
        assert_eq!(book.take(3), [3]);
        book.finish(3, &[3], Some(HashMap::new()));
        book.finish(
            1,
            &first,
            Some(HashMap::from([(1, tag("100")), (2, tag("100")), (3, tag("100"))])),
        );
        assert_eq!(book.lookup(1), None);
        assert_eq!(book.lookup(2), Some(tag("200")));
        assert_eq!(book.lookup(3), None);
        assert!(book.take(4).is_empty());
    }
}
