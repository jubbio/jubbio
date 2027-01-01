use super::*;
use crate::profile_store::{Section, Update};

impl HomeView {
    /// Message, search and member rows share the open profile's badge cache.
    pub(crate) fn bot_name_mark(
        &mut self, user: i64, key: &str, size: f32, cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.stores.profiles.needs_bot_badges(user) && !self.profile_blocked(user) {
            self.ensure_profile_sections(user, vec![Section::Badges], cx);
        }
        self.stores.profiles.verified_bot(user)
            .then(|| crate::ui::user_badges::verified_bot_mark(key, size))
    }

    /// Revalidate only the affected server profile. Closed cards fetch on next open.
    pub(crate) fn refresh_member_roles(
        &mut self, user: i64, guild: &str, snapshot: Option<&[serde_json::Value]>, cx: &mut Context<Self>,
    ) {
        self.stores.profiles.member_roles_changed(user, guild, snapshot, self.stores.guild_roles.get(guild));
        let open = self.user_popover.as_ref().is_some_and(|card| {
            card.user_id == user && card.member_guild.as_deref() == Some(guild)
        }) || self.profile_modal.as_ref().is_some_and(|modal| {
            modal.user_id == user && modal.guild_id.as_deref() == Some(guild)
        });
        if open {
            self.ensure_profile_sections(user, vec![Section::MemberDetails(guild.to_owned())], cx);
        }
    }

    pub(crate) fn ensure_open_profile_sections(&mut self, cx: &mut Context<Self>) {
        let mut targets: std::collections::HashMap<i64, Vec<Section>> = Default::default();
        if let Some(state) = &self.profile_modal {
            let sections = targets.entry(state.user_id).or_default();
            sections.extend([Section::Badges, Section::Guilds, Section::Connections, Section::Note]);
            if !state.is_bot {
                sections.push(Section::Friends);
            }
            if let Some(guild) = &state.guild_id {
                sections.push(Section::MemberDetails(guild.clone()));
            }
        }
        if let Some(state) = &self.user_popover {
            let sections = targets.entry(state.user_id).or_default();
            sections.extend([Section::Badges, Section::Friends]);
            if let Some(guild) = &state.member_guild {
                sections.push(Section::MemberDetails(guild.clone()));
            }
        }
        if let Some(user) = self.dm.as_ref().map(|state| state.profile.user_id).filter(|id| *id > 0) {
            let sections = targets.entry(user).or_default();
            sections.extend([Section::Badges, Section::Note]);
            if self.participant_from_any(user).is_some_and(|p| p.is_bot != Some(true)) {
                sections.push(Section::Friends);
            }
        }
        for (user, sections) in targets {
            self.ensure_profile_sections(user, sections, cx);
        }
    }

    /// Blocked users are the only ones whose profile data is hidden, self included (React loads the
    /// own-profile badges).
    pub(crate) fn profile_blocked(&self, user: i64) -> bool {
        self.stores.blocked_users.contains_key(&user.to_string())
            || self
                .data()
                .is_some_and(|data| data.friends.iter().any(|friend| friend.friend_id == user && friend.is_blocked))
    }

    fn profile_access(&self, user: i64) -> (bool, bool) {
        let Some(data) = self.data() else {
            return (false, false);
        };
        let blocked = self.profile_blocked(user);
        let allowed = data.me.id != user && !blocked;
        (
            allowed,
            allowed
                && data
                    .friends
                    .iter()
                    .any(|friend| friend.friend_id == user && !friend.is_blocked),
        )
    }

    /// `friend_removed`: they are not friends any more, so there are no mutual friends to show (nothing is requested).
    pub(crate) fn profile_friend_removed(&mut self, user: i64, cx: &mut Context<Self>) {
        if let Some(profile) = self.stores.profiles.users.get_mut(&user) {
            profile.friends = Some((Vec::new(), 0));
        }
        self.sync_profile_views(user, cx);
    }

    pub(crate) fn refresh_profile_relations(&mut self, cx: &mut Context<Self>) {
        self.stores.profiles.invalidate_relations();
        let mut targets = std::collections::HashMap::<i64, bool>::new();
        if let Some(state) = &self.profile_modal {
            targets.insert(state.user_id, true);
        }
        if let Some(state) = &self.user_popover {
            targets.entry(state.user_id).or_default();
        }
        if let Some(state) = &self.dm {
            if state.profile.user_id > 0 {
                targets.entry(state.profile.user_id).or_default();
            }
        }
        for (user, guilds) in targets {
            // no request for what is already shown: the relation of the two people changed, not their mutual friends or servers; only a
            // section that was not allowed before (a blocked person unblocked) and has nothing yet is loaded
            let cache = self.stores.profiles.users.get(&user).cloned().unwrap_or_default();
            let mut sections = Vec::new();
            if cache.friends.is_none()
                && self
                    .participant_from_any(user)
                    .is_some_and(|person| person.is_bot != Some(true))
            {
                sections.push(Section::Friends);
            }
            if guilds && cache.guilds.is_none() {
                sections.push(Section::Guilds);
            }
            self.ensure_profile_sections(user, sections, cx);
        }
    }

    pub(crate) fn ensure_profile_sections(&mut self, user: i64, mut sections: Vec<Section>, cx: &mut Context<Self>) {
        if self.data().is_none() {
            return;
        }
        let (allowed, note_allowed) = self.profile_access(user);
        let badges_allowed = !self.profile_blocked(user);
        if allowed && (self.participant_from_any(user).is_some_and(|p| p.is_bot == Some(true))
            || self.profile_modal.as_ref().is_some_and(|s| s.user_id == user && s.is_bot))
        {
            if let Some(s) = self.profile_modal.as_ref().filter(|s| s.user_id == user) {
                sections.push(Section::Bot(s.guild_id.clone()));
            }
            if let Some(s) = self.user_popover.as_ref().filter(|s| s.user_id == user) {
                sections.push(Section::Bot(s.member_guild.clone()));
            }
            if self.dm.as_ref().is_some_and(|dm| dm.profile.user_id == user) {
                sections.push(Section::Bot(None));
            }
        }
        for section in sections {
            let permitted = match &section {
                // React loads the own profile's badges and connections too: only a block hides them.
                Section::Badges | Section::Connections => badges_allowed,
                Section::MemberDetails(_) => true,
                _ => allowed,
            };
            if !permitted {
                continue;
            }
            if section == Section::Note && !note_allowed {
                continue;
            }
            if section == Section::Friends && self.participant_from_any(user).is_some_and(|p| p.is_bot == Some(true)) {
                continue;
            }
            let Some(revision) = self.stores.profiles.reserve(user, section.clone()) else {
                continue;
            };
            let target = section.clone();
            self.run_in_background(
                move |api| match &target {
                    Section::Bot(guild) => {
                        let query = guild.iter().map(|id| ("guild_id", id.clone())).collect();
                        api.get(&format!("/api/v1/bots/{user}/profile"), query)
                            .map(|data| Update::Bot(guild.clone(), data))
                    }
                    Section::Badges => {
                        crate::rest::badge::get_user_badges(&api, user).map(|r| Update::Badges(r.badges))
                    }
                    Section::Friends => crate::rest::friends::get_mutual_friends(&api, user)
                        .map(|r| Update::Friends(r.mutual_friends, r.count)),
                    Section::Guilds => crate::rest::guilds::get_mutual_guilds(&api, user)
                        .map(|r| Update::Guilds(r.mutual_guilds, r.count)),
                    Section::Connections => crate::rest::connections::get_user_public_connections(&api, user)
                        .map(Update::Connections),
                    Section::Note => crate::rest::friends::get_friend_note(&api, user).map(|r| Update::Note(r.note)),
                    Section::MemberDetails(guild) => {
                        crate::rest::guilds::get_guild_member_detail(&api, guild, &user.to_string(), None)
                            .map(|detail| Update::MemberDetail(guild.clone(), Box::new(detail)))
                    }
                },
                move |this, result, cx| {
                    let bot_detail = matches!(&result, Ok(Update::MemberDetail(_, detail)) if detail.is_bot == Some(true));
                    this.stores.profiles.finish(user, section, revision, result.ok());
                    if bot_detail {
                        if let Some(state) = this.profile_modal.as_mut().filter(|state| state.user_id == user) {
                            state.is_bot = true;
                            state.friends_tab = false;
                        }
                        this.ensure_profile_sections(user, Vec::new(), cx);
                        return;
                    }
                    this.sync_profile_views(user, cx);
                    cx.notify();
                },
                cx,
            );
        }
        self.sync_profile_views(user, cx);
        cx.notify();
    }

    pub(crate) fn sync_profile_views(&mut self, user: i64, cx: &mut Context<Self>) {
        let (allowed, note_allowed) = self.profile_access(user);
        let badges_allowed = !self.profile_blocked(user);
        let cache = self.stores.profiles.users.get(&user).cloned().unwrap_or_default();
        let loading = |section: Section| self.stores.profiles.loading(user, &section);
        let display_badges = cache.display_badges();
        let badges_loading = badges_allowed && cache.badges.is_none() && loading(Section::Badges);
        let mutual_loading = allowed && cache.friends.is_none() && loading(Section::Friends);
        let guilds_loading = allowed && cache.guilds.is_none() && loading(Section::Guilds);
        let connections_loading = badges_allowed && cache.connections.is_none() && loading(Section::Connections);
        let note_loading = loading(Section::Note);
        if let Some(state) = self.profile_modal.as_mut().filter(|state| state.user_id == user) {
            state.badges_loading = badges_loading;
            state.mutual_loading = mutual_loading;
            state.guilds_loading = guilds_loading;
            state.connections_loading = connections_loading;
            if badges_allowed {
                if let Some(rows) = &display_badges {
                    state.badges = rows.clone();
                }
            } else {
                state.badges.clear();
            }
            if allowed {
                if let Some((rows, count)) = &cache.friends {
                    state.mutual = rows.clone();
                    state.mutual_count = *count;
                }
                if let Some((rows, count)) = &cache.guilds {
                    state.guilds = rows.clone();
                    state.guilds_count = *count;
                }
            } else {
                state.mutual.clear();
                state.mutual_count = 0;
                state.guilds.clear();
                state.guilds_count = 0;
            }
            if badges_allowed {
                if let Some(rows) = &cache.connections {
                    state.connections = rows.clone();
                }
            } else {
                state.connections.clear();
            }
            if !note_allowed {
                state.note.close(Instant::now());
            }
            if let Some((joined, created)) = state.guild_id.as_ref().and_then(|guild| cache.dates.get(guild)) {
                state.guild_joined_at = joined.clone();
                state.account_created_at = created.clone();
            }
            if note_allowed && !state.note.busy && state.note_cache_revision != Some(cache.note_revision) {
                if let Some(note) = &cache.note {
                    state.note_cache_revision = Some(cache.note_revision);
                    if state
                        .note
                        .loaded(note.clone(), state.note.write_version, Instant::now())
                    {
                        if let Some(input) = state.note_input.clone() {
                            input.update(cx, |input, cx| input.set_text(&state.note.text, cx));
                        }
                    }
                } else if !note_loading {
                    state.note.requested = false;
                }
            }
        }
        if let Some(state) = self
            .dm
            .as_mut()
            .map(|dm| &mut dm.profile)
            .filter(|state| state.user_id == user)
        {
            state.badges_loading = badges_loading;
            state.mutual_loading = mutual_loading;
            if badges_allowed {
                if let Some(rows) = &display_badges {
                    state.badges = rows.clone();
                }
            } else {
                state.badges.clear();
            }
            if allowed {
                if let Some((rows, count)) = &cache.friends {
                    state.mutual = rows.clone();
                    state.mutual_count = *count;
                }
            } else {
                state.mutual.clear();
                state.mutual_count = 0;
            }
            if note_allowed
                && state.note.is_some()
                && !state.note_busy
                && !state.note_dirty
                && state.note_cache_revision != Some(cache.note_revision)
            {
                if let Some(note) = &cache.note {
                    state.note_cache_revision = Some(cache.note_revision);
                    state.note_saved = note.as_ref().is_some_and(|text| !text.is_empty());
                    state.note_text = note.clone().unwrap_or_default();
                    if let Some(input) = state.note.clone() {
                        input.update(cx, |input, cx| input.set_text(&state.note_text, cx));
                    }
                }
            }
        }
        if let Some(state) = self.user_popover.as_mut().filter(|state| state.user_id == user) {
            state.badges_loading = badges_loading;
            state.mutual_loading = mutual_loading;
            if badges_allowed {
                if let Some(rows) = &display_badges {
                    state.badges = rows.clone();
                }
            } else {
                state.badges.clear();
            }
            if allowed {
                if let Some((rows, _)) = &cache.friends {
                    state.mutual = rows.clone();
                }
            } else {
                state.mutual.clear();
            }
        }
    }
}
