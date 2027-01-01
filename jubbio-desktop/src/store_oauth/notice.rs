use super::{
    management::{install_issue, Issue},
    *,
};
use crate::{api::ApiError, app_api::AppApi, user_settings::Tab};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Message(String),
    Management(Issue),
}

impl Failure {
    pub(super) fn from_api(api: &AppApi, guild: Option<&str>, error: ApiError) -> Self {
        let issue = install_issue(guild, error.status, &error.details, |path, timeout| {
            api.silent_json_with_timeout(reqwest::Method::GET, path, None, Some(timeout))
                .ok()
        });
        issue.map(Self::Management).unwrap_or(Self::Message(error.message))
    }

    pub(super) fn render(self, id: u64, cx: &mut Context<HomeView>) -> AnyElement {
        let issue = match self {
            Self::Message(message) => {
                return div()
                    .text_size(px(12.))
                    .text_color(Theme::danger())
                    .child(message)
                    .into_any_element();
            }
            Self::Management(issue) => issue,
        };
        let icon_path = match issue {
            Issue::OwnerOnly => "icons/solar-crown-bold-duotone.svg",
            Issue::TwoFactor => "icons/solar-shield-check-bold-duotone.svg",
            Issue::Denied => "icons/solar-lock-keyhole-bold-duotone.svg",
        };
        let mut text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(px(13.))
            .line_height(px(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(Theme::text_primary())
            .child(tr(issue.label()));
        if issue == Issue::TwoFactor {
            text = text.child(
                div()
                    .id("oauth-open-security")
                    .debug_selector(|| "oauth-open-security".into())
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::accent_primary_text())
                    .hover(|row| row.underline())
                    .child(div().min_w_0().child(tr("guildTools.joinTwoFactor")))
                    .child(icon(
                        "icons/solar-alt-arrow-right-bold.svg",
                        14.,
                        Theme::accent_primary_text(),
                    ))
                    .on_click(cx.listener(move |home, _, _, cx| {
                        let current = home.store_oauth.as_ref().is_some_and(|state| {
                            state.id == id
                                && state.generation == home.realtime.generation
                                && state.pending.is_none()
                                && state.error == Some(Failure::Management(Issue::TwoFactor))
                        });
                        if !current || home.data().is_none() {
                            return;
                        }
                        home.dismiss_store_oauth(cx);
                        if home.settings.is_none() {
                            home.open_settings(cx);
                        }
                        home.settings_select_tab(Tab::Privacy, cx);
                        if let Some(settings) = home.settings.as_mut().filter(|s| s.active == Tab::Privacy) {
                            settings.jump_to_section = Some("security");
                        }
                    })),
            );
        }
        div()
            .debug_selector(|| "oauth-install-issue".into())
            .w_full()
            .flex()
            .items_start()
            .gap(px(10.))
            .rounded(px(12.))
            .p(px(12.))
            .border_1()
            .border_color(alpha(Theme::danger(), 0.2))
            .bg(alpha(Theme::danger(), 0.1))
            .child(icon(icon_path, 20., Theme::danger()))
            .child(text)
            .into_any_element()
    }
}

impl HomeView {
    /// Render the real consent form with offline data, without submitting a grant.
    pub(crate) fn bench_bot_install_issue(&mut self, case: &str, cx: &mut Context<Self>) {
        let issue = match case {
            "guild-owner" => Issue::OwnerOnly,
            "guild-2fa" => Issue::TwoFactor,
            _ => Issue::Denied,
        };
        let mut state = self.new_store_oauth("501".into(), None, None, cx);
        state.info = Fetch::Ready(OAuth2AuthorizeInfo {
            id: "501".into(),
            client_id: "501".into(),
            name: "Atlas".into(),
            description: Some("Etkinlik takvimini ve katılımcı listesini yöneten topluluk botu.".into()),
            ..Default::default()
        });
        state.guilds = Fetch::Ready(vec![GuildSummary {
            id: "10".into(),
            name: "Stüdyo".into(),
            permissions: Some("32".into()),
            is_owner: Some(false),
            ..Default::default()
        }]);
        state.selected = "10".into();
        state.error = Some(Failure::Management(issue));
        self.store_oauth = Some(state);
        cx.notify();
    }
}

#[cfg(test)]
#[path = "notice_tests.rs"]
mod tests;
