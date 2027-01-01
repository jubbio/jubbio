use crate::{app_api::Message, home::HomeView, i18n::{format, tr}, theme::Theme, ui::{Btn, BtnKind}};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::Value;

impl HomeView {
    pub(super) fn message_invite_card(&mut self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if message.message_type != "invite" { return None; }
        let raw = serde_json::from_str::<Value>(&message.content).unwrap_or_default();
        let link = raw["invite_url"].as_str().and_then(|url| {
            crate::link_warning::extract_invite_code(url).map(|code| (url.to_owned(), code))
        });
        let code = raw["invite_code"].as_str().filter(|code| {
            (1..=64).contains(&code.len()) && code.bytes().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'_' | b'-'))
        }).map(str::to_owned).or_else(|| crate::link_warning::extract_invite_code(message.content.trim()))?;
        let guild = &raw["guild"];
        let id = crate::wire::id(&guild["id"]);
        let name = guild["name"].as_str().unwrap_or_default();
        let expired = raw["expires_at"].as_str().and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok())
            .is_some_and(|date| date <= chrono::Utc::now());
        let already_member = id.as_ref().is_some_and(|id| self.data().is_some_and(|data| data.guilds.iter().any(|guild| &guild.id == id)));
        let joining = self.message_ui.joining_invites.contains(&code);
        let mut card = div().w(px(300.0)).max_w_full().flex().flex_col().gap(px(8.0));
        if let Some((url, code)) = link {
            card = card.child(div().id("message-invite-link").text_size(px(14.0)).text_color(Theme::text_link())
                .cursor_pointer().hover(|style| style.underline()).child(url)
                .on_click(cx.listener(move |this, _, _, cx| this.open_invite_modal(code.clone(), cx))));
        }
        let frame = div().border_1().border_color(Theme::border_default()).rounded(px(8.0))
            .bg(Theme::surface_raised()).flex().flex_col();
        if expired {
            return Some(card.child(frame.p(px(12.0)).text_color(Theme::status_error()).child(tr("chat.invite.expired"))).into_any_element());
        }
        let mut banner = div().w_full().h(px(80.0)).rounded_t(px(8.0)).bg(Theme::surface_overlay());
        if let Some(image) = guild["banner_url"].as_str().and_then(|url| {
            let url = reqwest::Url::parse(url).ok()?;
            matches!(url.scheme(), "http" | "https").then_some(())?;
            self.images.get_cover(url.as_str(), 300, 80, cx)
        }) {
            banner = banner.child(crate::media::picture(image, format!("invite-banner-{}", message.id)).size_full().rounded_t(px(8.0)));
        }
        let avatar_url = guild["avatar_url"].as_str().filter(|url| reqwest::Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")));
        let avatar = self.avatar(avatar_url, name, 64.0, 20.0, cx);
        let mut detail = div().flex().flex_col().items_center().gap(px(8.0)).px(px(12.0)).pb(px(12.0))
            .child(div().mt(px(-32.0)).rounded_full().border_4().border_color(Theme::surface_raised()).child(avatar))
            .when(!name.is_empty(), |detail| detail.child(div().text_size(px(16.0)).font_weight(FontWeight::BOLD).child(name.to_owned())))
            .when_some(guild["description"].as_str().filter(|text| !text.is_empty()), |detail, text| {
                detail.child(div().text_center().text_size(px(12.0)).text_color(Theme::text_tertiary()).child(text.to_owned()))
            });
        if let Some(count) = guild["member_count"].as_u64() {
            detail = detail.child(div().text_size(px(12.0)).text_color(Theme::text_secondary()).px(px(10.0)).py(px(4.0))
                .rounded_full().bg(Theme::surface_inset()).child(format("sidebar.memberCount", &[("count", &count.to_string())])));
        }
        if !self.message_ui.read_only {
            let label = tr(if already_member { "invite.modal.goToServer" } else { "invite.modal.joinServer" });
            let key = SharedString::from(format!("message-invite-join-{}", message.id));
            let name = name.to_owned();
            let button = Btn::new(key, label).kind(if already_member { BtnKind::Secondary } else { BtnKind::Default })
                .height(40.0).loading(joining)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if already_member {
                        if let Some(id) = &id { this.navigate_to_joined_guild(id.clone(), 0, cx); }
                    } else {
                        this.join_message_invite(code.clone(), id.clone(), name.clone(), cx);
                    }
                }));
            detail = detail.child(div().w_full().child(button));
        }
        Some(card.child(frame.child(banner).child(detail)).into_any_element())
    }

    fn join_message_invite(&mut self, code: String, guild: Option<String>, name: String, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::GuildJoin, guild.as_deref(), cx) { return; }
        if !self.message_ui.joining_invites.insert(code.clone()) { return; }
        let generation = self.realtime.generation;
        let request = code.clone();
        self.run_in_background(
            move |api| crate::rest::invites::join_guild_by_invite_code(&api, &request),
            move |this, response, cx| {
                if this.realtime.generation != generation { return; }
                this.message_ui.joining_invites.remove(&code);
                match response {
                    Ok(response) if response.application_required == Some(true) => this.open_invite_result(code, Some(response), cx),
                    Ok(response) => {
                        if let Some(id) = response.guild_id.filter(|id| !id.is_empty()).or(guild) {
                            this.navigate_to_joined_guild(id, 0, cx);
                        }
                    }
                    Err(error) => {
                        if let Some(notice) = crate::rest::guilds::JoinRequirements::from_error(&error) {
                            let source = crate::rest::types::discovery::DiscoveryGuild {
                                id: guild.unwrap_or_default(),
                                name,
                                ..Default::default()
                            };
                            this.show_join_requirements(source, notice, false, cx);
                        } else {
                            this.toast(crate::auth::ToastKind::Error, tr("invite.modal.inviteCodeInvalid"), "", cx);
                        }
                    }
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }
}
