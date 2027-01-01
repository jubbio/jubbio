//! Offline HomeView fixtures. The normal application never calls this entry.
use super::*;
use serde_json::json;

impl HomeView {
    pub(crate) fn bench_bot_tools(&mut self, case: &str, cx: &mut Context<Self>) {
        if matches!(case, "guild-owner" | "guild-2fa" | "guild-denied") {
            self.bench_bot_install_issue(case, cx);
            return;
        }
        if matches!(
            case,
            "group" | "personal" | "remove" | "group-error" | "group-loading" | "group-empty"
        ) {
            self.bench_bot_consent(case, cx);
            return;
        }
        self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        self.open_settings(cx);
        self.settings_select_tab(Tab::Developer, cx);
        let Some(scope) = self.developer_scope() else { return };
        let mut ui = Console::new(scope);
        let index = Index::read(
            1,
            &json!({
                "pagination":{"current_page":1,"has_next":false},
                "applications":[
                    {"id":"501","name":"Atlas","is_owner":true},
                    {"id":"502","name":"Pusula","is_owner":false}
                ]
            }),
            &json!({"transfers":[{
                "application_id":"503","name":"Liman","sender_id":"4821","sender":"deniz",
                "offer_id":"e304e57f-5b34-4272-879f-9da50ccaf205","expires_at":"2027-01-02T13:30:00Z"
            }]}),
        )
        .unwrap();
        ui.apply(Reply::Index(index), cx);
        if case != "inbox" {
            let status = match case {
                "verify" => json!({"status":"rejected","reason":"Sahiplik bilgilerini ve destek bağlantısını ekle."}),
                "pending" => json!({"status":"pending","reason":null}),
                "verified" | "targets" => json!({"status":"verified","reason":null}),
                _ => Value::Null,
            };
            let team = Team::read(
                501,
                &json!({
                    "editable":true,"can_verify":true,"offer":null,"verification":status,
                    "members":[{"user_id":"9142","username":"atlas","settings":true,"commands":true,"publishing":false}]
                }),
            )
            .unwrap();
            ui.apply(Reply::Team(team), cx);
            if let Some(e) = &mut ui.editor {
                e.rights = [true, true, false];
                e.member.update(cx, |input, cx| input.set_text("9142", cx));
                e.brief.update(cx, |input, cx| {
                    input.set_text(
                        "Atlas, etkinlik takvimini ve katılımcı listesini yöneten bir topluluk botudur.",
                        cx,
                    )
                });
            }
            if case == "targets" {
                ui.apply(
                    Reply::Targets(
                        501,
                        Some(Targets {
                            guild: true,
                            group_dm: false,
                            personal: true,
                        }),
                    ),
                    cx,
                );
            }
            if case == "transfer" {
                ui.apply(Reply::Challenge(9142, Factor::Email), cx);
            }
        }
        if let Some(settings) = self.settings.as_mut() {
            settings.developer_actions = Some(Box::new(ui));
            settings.developer.auto_launch = Some(false);
            let default_offset = match case {
                "verify" | "pending" | "verified" => 1110.0,
                "targets" => 1320.0,
                "team" => 620.0,
                "transfer" => 680.0,
                _ => 500.0,
            };
            let offset = std::env::var("JUBBIO_BENCH_BOT_SCROLL")
                .ok()
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(default_offset);
            settings.content_scroll.set_offset(gpui::point(px(0.), px(-offset)));
        }
        cx.notify();
    }
}

#[cfg(test)]
#[gpui::test]
fn transfer_consent_wraps_in_the_confirmation_and_binds_only_to_the_current_recipient(cx: &mut gpui::TestAppContext) {
    use crate::navigation::{suggestion_fixture, suggestion_response, SuggestionServer};
    let server = SuggestionServer::with_response(suggestion_response);
    let (view, cx) = suggestion_fixture(cx, &server);
    cx.simulate_resize(gpui::size(px(838.), px(630.)));
    view.update(cx, |home, cx| home.bench_bot_tools("transfer", cx));
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    let card = cx.debug_bounds("dev-confirmation").unwrap();
    let line = cx.debug_bounds("dev-transfer-consent").unwrap();
    let label = cx.debug_bounds("dev-transfer-label").unwrap();
    assert!(line.left() >= card.left() && line.right() <= card.right());
    assert!(label.left() > line.left() && label.right() <= line.right() + px(1.));
    assert!(label.size.width > px(100.) && label.size.height >= px(18.));
    view.update(cx, |home, cx| {
        let ui = home.settings.as_mut().unwrap().developer_actions.as_mut().unwrap();
        ui.handle(Click::Consent(9143, true), cx);
        assert!(!ui.challenge.as_ref().unwrap().consent);
    });
    cx.simulate_click(label.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    view.read_with(cx, |home, _| {
        let ui = home.settings.as_ref().unwrap().developer_actions.as_ref().unwrap();
        assert!(ui.challenge.as_ref().unwrap().consent);
    });
    assert!(!server.saw("/api/v1/applications/501/transfer"));
}
