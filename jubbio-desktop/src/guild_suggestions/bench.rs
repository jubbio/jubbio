//! Offline examples for the existing debug gallery. No session or API calls.
use super::*;

impl HomeView {
    pub(crate) fn bench_guild_navigation(&mut self, case: &str, cx: &mut Context<Self>) -> bool {
        let Some(guild) = self.channel_sidebar_guild().filter(|g| g == "qa-guild") else {
            return false;
        };
        let Some(viewer) = self.data().map(|d| d.me.id) else {
            return false;
        };
        if !case.starts_with("guild-nav-") {
            return false;
        }
        if let Some(server) = self.server.as_mut() {
            let channels = [
                ("qa-lobby", "genel", "text"),
                ("482", "tasarım", "text"),
                ("483", "atölye", "voice"),
                ("484", "oyun-gecesi", "voice"),
                ("485", "duyurular", "announcement"),
                ("486", "kurallar", "rules"),
            ]
            .into_iter()
            .map(|(id, name, kind)| crate::app_api::Channel {
                id: id.into(),
                name: name.into(),
                channel_type: kind.into(),
                effective_permissions: Some(u64::MAX),
                ..Default::default()
            })
            .collect();
            server.set_channels(Fetch::Ready(vec![crate::app_api::ChannelCategory {
                category_id: "481".into(),
                category_name: "Topluluk".into(),
                channels,
                ..Default::default()
            }]));
            server.channel = Some("qa-lobby".into());
            if matches!(
                case,
                "guild-nav-shortcuts"
                    | "guild-nav-channel-menu"
                    | "guild-nav-category-menu"
                    | "guild-nav-locked"
                    | "guild-nav-emoji"
            ) {
                let rows = vec![crate::app_api::Message {
                    id: "917".into(), guild_id: guild.clone(), channel_id: "qa-lobby".into(),
                    author_id: "42".into(), created_at: "2026-12-21T13:12:00Z".into(),
                    author: Some(crate::app_api::UserMeta {
                        id: 42, username: "deniz".into(), display_name: Some("Deniz".into()),
                        ..Default::default()
                    }),
                    content: "Hoş geldin! <#486> ve <#guide> ile başlayabilirsin.\n<#questions> bölümünü tamamla ve <#channels> listesinden sohbetlerini seç.".into(),
                    ..Default::default()
                }];
                server.messages = Fetch::Ready(rows.into());
                self.stores
                    .onboarding
                    .insert(guild.clone(), serde_json::json!({"enabled":true,"guide_enabled":true}));
            }
        }
        self.sync_bench_community(cx);
        self.install_role_fixture(&[]);
        match case {
            "guild-nav-channel-menu" | "guild-nav-category-menu" => {
                self.bench_sidebar_menu(case == "guild-nav-category-menu", cx);
            }
            "guild-nav-shortcuts" | "guild-nav-locked" => {}
            "guild-nav-categories" => self.bench_navigation_categories(cx),
            "guild-nav-appeal" => {
                self.bench_navigation_categories(cx);
                self.bench_discovery_appeal(cx);
            }
            "guild-nav-widget" => self.bench_widget_invite(cx),
            "guild-nav-emoji" => self.bench_emoji_destination(guild),
            "guild-nav-events" | "guild-nav-event-form" | "guild-nav-calendar" | "guild-nav-event-error" => {
                let sample = |id: &str, title: &str, description: &str, hours: i64, attending: bool| Event {
                    id: id.into(),
                    title: title.into(),
                    description: description.into(),
                    guild_id: guild.clone(),
                    guild_name: "Jubbio Tasarım".into(),
                    channel_id: if attending { "483" } else { "484" }.into(),
                    channel_name: if attending { "atölye" } else { "oyun-gecesi" }.into(),
                    channel_type: "voice".into(),
                    version: 1,
                    attending,
                    remind: attending,
                    remind_email: Some(false),
                    phase: String::new(),
                    participants: if attending { 18 } else { 9 },
                    starts_at: (chrono::Utc::now() + chrono::Duration::hours(hours)).to_rfc3339(),
                };
                let events = vec![
                    sample(
                        "811",
                        "Tasarım atölyesi",
                        "Yeni profil tasarımlarını birlikte inceleyelim. Taslağını yanında getir.",
                        26,
                        true,
                    ),
                    sample(
                        "812",
                        "Topluluk oyun gecesi",
                        "Takımları odada kuruyoruz. Herkes katılabilir.",
                        51,
                        false,
                    ),
                ];
                let revision = events[0].revision();
                let failed = case == "guild-nav-event-error";
                self.guild_suggestions.panel = Some(Panel {
                    guild,
                    viewer,
                    opened: true,
                    saving: None,
                    error: None,
                    edit: None,
                    cancel: None,
                    content: Snapshot {
                        data: (!failed).then_some(Agenda {
                            can_manage: true,
                            events,
                        }),
                        failed,
                        ..Default::default()
                    },
                });
                if matches!(case, "guild-nav-event-form" | "guild-nav-calendar") {
                    self.event_edit(Some(revision), cx);
                    if case == "guild-nav-calendar" {
                        if let Some(edit) = self.guild_suggestions.panel.as_mut().and_then(|p| p.edit.as_mut()) {
                            edit.calendar = Some(schedule::Picker::new(&edit.date));
                        }
                    }
                }
            }
            "guild-nav-room" | "guild-nav-wrong" | "guild-nav-age" | "guild-nav-minor" => {
                self.bench_room_prompt(case, guild, cx)
            }
            "guild-nav-trophies" | "guild-nav-trophy-manage" => {
                self.bench_trophy_catalog(guild, case.ends_with("manage"), cx)
            }
            "guild-nav-conditions" | "guild-nav-conditions-error" => self.show_join_requirements(
                crate::rest::types::discovery::DiscoveryGuild {
                    id: "901".into(),
                    name: "Tasarım Topluluğu".into(),
                    ..Default::default()
                },
                if case.ends_with("-error") {
                    crate::rest::guilds::JoinRequirements {
                        code: "GUILD_JOIN_CHECK_UNAVAILABLE".into(),
                        ..Default::default()
                    }
                } else {
                    crate::rest::guilds::JoinRequirements {
                        code: "GUILD_JOIN_REQUIREMENTS".into(),
                        missing: vec!["email".into(), "account_age".into(), "two_factor".into()],
                        eligible_at: Some((chrono::Utc::now() + chrono::Duration::hours(4)).to_rfc3339()),
                    }
                },
                true,
                cx,
            ),
            "guild-nav-preview" => self.bench_public_preview(viewer, cx),
            "guild-nav-unavailable" => self.bench_unavailable_preview(viewer, cx),
            "guild-nav-role" => self.bench_navigation_role(guild, viewer),
            _ => return false,
        }
        cx.notify();
        true
    }
}
