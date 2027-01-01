use super::*;

impl HomeView {
    // Only consume the server-accepted public activity of the current account.
    // An unshared local process name must never enter a history request.
    fn history_candidate(&self) -> Option<(i64, &'static str, String)> {
        if !self.profile_online() || !matches!(self.status, 1..=3) {
            return None;
        }
        let user = self.data()?.me.id;
        let activity = self.activity_of(user)?;
        let (kind, name) = if let Some(track) = activity.listening {
            ("listening", track.title)
        } else {
            ("playing", activity.name)
        };
        let title = name.trim().chars().take(100).collect::<String>();
        (!title.is_empty() && !title.chars().any(char::is_control)).then_some((user, kind, title))
    }
    pub(crate) fn record_profile_activity(&mut self, cx: &mut Context<Self>) {
        let next = self.history_candidate();
        if self.profile_suggestions.reported == next {
            return;
        }
        self.profile_suggestions.reported = next.clone();
        self.profile_suggestions.history_revision = self.profile_suggestions.history_revision.wrapping_add(1);
        let revision = self.profile_suggestions.history_revision;
        let Some(candidate) = next else { return };
        self.run_in_background(
            |api| api.silent_json::<Value>(Method::GET, "/api/v1/auth/me/sharing", None),
            move |this, result, cx| {
                if this.profile_suggestions.history_revision != revision
                    || this.history_candidate().as_ref() != Some(&candidate)
                {
                    return;
                }
                let Ok(preferences) = result else {
                    this.profile_suggestions.reported = None;
                    return;
                };
                if !history_opted_in(&preferences) {
                    return;
                }
                let (user, kind, title) = candidate;
                this.run_in_background(
                    move |api| {
                        api.silent_json::<Value>(
                            Method::POST,
                            "/api/v1/auth/me/activity-history",
                            Some(&json!({"kind":kind, "title":title})),
                        )
                    },
                    move |this, result, cx| {
                        if this.profile_suggestions.history_revision != revision {
                            return;
                        }
                        if result.is_ok_and(|raw| raw["ok"] == true) {
                            this.forget_profile_card(user);
                            cx.notify();
                        } else {
                            this.profile_suggestions.reported = None;
                        }
                    },
                    cx,
                );
            },
            cx,
        );
    }
}
