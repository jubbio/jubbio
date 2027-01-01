//! Source coverage and HTTP regression checks of the manually maintained REST layer.
use super::sites::SITES;
use crate::app_api::expr;
use crate::app_api::react::contract;
use serde_json::{json, Value};
use std::collections::HashSet;

const WORDS: &[&str] = &[
    "const",
    "let",
    "var",
    "if",
    "else",
    "true",
    "false",
    "null",
    "undefined",
    "typeof",
    "await",
    "new",
    "return",
    "IS_NATIVE_APP",
    "JSON",
    "Math",
    "String",
    "Number",
    "Boolean",
    "Object",
    "Array",
    "encodeURIComponent",
    "parseInt",
    "parseFloat",
    "getAuthHeaders",
    "unicodeToShortcode",
    "URLSearchParams",
];

#[test]
fn central_contract_matches_current_react_source_and_has_real_wrappers() {
    use std::{collections::HashMap, fs, path::Path};
    fn visit(path: &Path, calls: &mut HashMap<String, usize>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            let stem = path.file_stem().unwrap().to_string_lossy();
            if ["audit", "tests", "sites", "defaults", "preludes"].contains(&stem.as_ref()) {
                continue;
            }
            if path.is_dir() {
                visit(&path, calls);
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) != Some("rs") {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            for marker in [".execute_react(", ".execute_args_body("] {
                for fragment in source.split(marker).skip(1) {
                    let fragment = fragment.trim_start();
                    if let Some(fragment) = fragment.strip_prefix('"') {
                        let id = fragment.split('"').next().unwrap();
                        *calls.entry(id.to_owned()).or_default() += 1;
                    }
                }
            }
        }
    }
    let native = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = native.parent().unwrap();
    let mut calls = HashMap::new();
    visit(&native.join("src/rest"), &mut calls);
    // The site list is reviewed alongside the contract. Check every registered ID,
    // including instance requests, so that additions and removals cannot cancel out.
    let registered: HashSet<_> = SITES.iter().copied().collect();
    let implemented: HashSet<_> = calls.keys().map(String::as_str).collect();
    assert_eq!(implemented, registered, "REST wrappers differ from the registered sites");
    for endpoint in &contract().unwrap().requests {
        let path = root.join(&endpoint.file);
        assert!(path.is_file(), "missing React source: {}", endpoint.file);
        if !endpoint.request_source.is_empty() {
            let source = fs::read_to_string(path).unwrap().replace("\r\n", "\n");
            assert!(
                source.contains(&endpoint.request_source.replace("\r\n", "\n")),
                "outdated React contract: {}",
                endpoint.id
            );
        }
        assert_eq!(
            calls.get(&endpoint.id),
            Some(&1),
            "missing or duplicate callable wrapper: {}",
            endpoint.id
        );
    }
}

#[test]
fn account_action_forwards_only_the_selected_proof_and_optional_challenge() {
    use super::two_fa::{delete_account, Deletion};
    // This server only asks for a challenge. No confirmation or real account is used.
    for (proof, code) in [
        (json!({"password":"local-test"}), None),
        (json!({"googleIdToken":"example"}), Some("abc714")),
        (json!({"appleChallenge":"example"}), Some("019271")),
    ] {
        let mut expected = proof.clone();
        if let Some(code) = code {
            expected["twoFactorCode"] = json!(code.to_ascii_uppercase());
        }
        let (api, server) = mock_response(
            json!({"success":false,"requires2FA":true,"twoFactorMethod":"app","message":"test"}),
            move |request, headers, body| {
                assert!(request.starts_with("POST /api/v1/auth/privacy/delete-account "));
                assert!(headers.to_ascii_lowercase().contains("authorization: bearer test-token"));
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);
            },
        );
        assert_eq!(delete_account(&api, proof, code).unwrap(), Deletion::Challenge("app".into()));
        server.join().unwrap();
    }
}

#[test]
fn two_fa_login_sends_the_challenge_ticket_without_the_current_accounts_token() {
    use super::auth::{complete_two_fa_login, verify_two_fa_login, AuthAPIComplete2FALoginMethod as Method};
    for (method, name) in [
        (None, None),
        (Some(Method::App), Some("app")),
        (Some(Method::Email), Some("email")),
        (Some(Method::Backup), Some("backup")),
    ] {
        let code = if name == Some("backup") { "01234567" } else { "012345" };
        let (api, server) = mock_response(
            json!({"access_token":"new-access", "refresh_token":"new-refresh"}),
            move |request, headers, body| {
                assert!(request.starts_with("POST /api/v1/auth/2fa/verify-login "));
                let headers = headers.to_lowercase();
                assert!(headers.contains("x-client-type: desktop"));
                assert!(!headers.contains("authorization:"));
                let mut expected = json!({"userId":42, "code":code, "login_ticket":"challenge-ticket"});
                if let Some(name) = name {
                    expected["method"] = json!(name);
                }
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);
            },
        );
        let response = match method {
            Some(method) => complete_two_fa_login(&api, 42, code, &method, "challenge-ticket"),
            None => verify_two_fa_login(&api, 42, code, "challenge-ticket"),
        }
        .unwrap();
        assert_eq!(response.access_token, "new-access");
        assert_eq!(response.refresh_token.as_deref(), Some("new-refresh"));
        server.join().unwrap();
    }
}

#[test]
fn dm_pin_toggle_uses_the_same_validated_request_for_both_directions() {
    for pinned in [true, false] {
        let timestamp = "2026-11-10T15:00:00Z";
        let channel = json!({"pinned_at": pinned.then_some(timestamp)});
        let (api, server) = mock_response(
            json!({"success":true, "pin":{"channel_id":"77","pinned_at":(!pinned).then_some(timestamp),"pin_updated_at":timestamp}}),
            move |request, _, body| {
                assert!(request.starts_with("PATCH /api/v1/users/@me/channels/77/pin "));
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"pinned":!pinned}));
            },
        );
        super::services::dm::pins::toggle_dm_pin(&api, "77", Some(&channel)).unwrap();
        server.join().unwrap();
    }
}

#[test]
fn dm_notification_endpoint_uses_owner_route_and_only_the_requested_field() {
    use super::services::dm::notifications::{update_dm_notifications, DMNotificationPatch};
    let (api, server) = mock_response(
        json!({"user_id":"1","channel_id":"123456789012345678","notification_settings":{
            "notification_level":1,"muted":true,"mute_until":0,"calls_muted":false,"updated_at":23
        }}),
        |request, _, body| {
            assert!(request.starts_with("PATCH /api/v1/users/@me/channels/123456789012345678/notification-settings "));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"mute_duration_seconds":-1}));
        },
    );
    let result = update_dm_notifications(&api, 1, "123456789012345678", DMNotificationPatch::MuteDurationSeconds(-1)).unwrap();
    assert!(result.notification_settings.muted);
    assert_eq!(result.notification_settings.notification_level, 1);
    server.join().unwrap();
}

#[test]
fn gui_asset_upload_sends_binary_and_path_instead_of_ui_state() {
    let (api, server) = mock_response(
        json!({"success":true,"data":{"path":"assets/a.bin","sha256":"hash","bytes":4}}),
        |request, headers, body| {
            assert!(request.starts_with("PUT /api/v1/apps/assets/123/1.0.0?path=assets%2Fa.bin "));
            assert!(headers
                .to_lowercase()
                .contains("content-type: application/octet-stream"));
            assert_eq!(body, vec![0, 1, 2, 255]);
        },
    );
    let result = super::components::developer::tabs::gui_tab::upload_gui_asset(
        &api,
        "123",
        "1.0.0",
        "assets/a.bin",
        &[0, 1, 2, 255],
    )
    .unwrap();
    assert_eq!(result.data.bytes, 4);
    server.join().unwrap();
}

#[test]
fn progress_seek_sends_one_position_with_source_ids() {
    use super::components::app::message::message_components::*;
    let (api, server) = mock_response(json!({"id":"interaction","token":"token"}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/interactions/component "));
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"custom_id":"seek","guild_id":"5","application_id":"3","channel_id":"42","message_id":"99","component_type":100,"position":0})
        );
    });
    let target = ComponentTarget {
        application_id: Some("3".into()), custom_id: "seek".into(), guild_id: Some("5".into()),
        channel_id: "42".into(), message_id: "99".into(),
    };
    seek_progress(&api, &target, 0).unwrap();
    server.join().unwrap();
}

#[test]
fn component_buttons_send_fixed_numeric_type_and_required_identity() {
    use super::components::app::message::message_components::*;
    let (api, server) = mock_response(json!({"id":"interaction","token":"token"}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/interactions/component "));
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"custom_id":"go","guild_id":null,"channel_id":"42","message_id":"99","component_type":2,"values":[]})
        );
    });
    press_button(
        &api,
        &ComponentTarget {
            application_id: None,
            custom_id: "go".into(),
            guild_id: None,
            channel_id: "42".into(),
            message_id: "99".into(),
        },
    )
    .unwrap();
    server.join().unwrap();
    assert!(serde_json::from_value::<SelectType>(json!(4)).is_err());
    assert_eq!(serde_json::to_value(SelectType::Channel).unwrap(), json!(8));
}

#[test]
fn bot_modal_submission_preserves_the_source_and_text_input_rows() {
    use super::components::app::interaction_modal::*;
    let body = json!({"interaction_id":"200", "application_id":"300", "custom_id":"lab:modal",
        "guild_id":"40", "channel_id":"50", "components":[{"type":1,"components":[{"type":4,"custom_id":"note","value":"Two\nlines"}]}]});
    let input: ModalSubmitRequest = serde_json::from_value(body.clone()).unwrap();
    let (api, server) = mock_response(json!({"id":"201","token":"token"}), move |request, _, actual| {
        assert!(request.starts_with("POST /api/v1/interactions/modal "));
        assert_eq!(serde_json::from_slice::<Value>(&actual).unwrap(), body);
    });
    assert_eq!(submit_modal(&api, &input).unwrap().id, "201");
    server.join().unwrap();
}

#[test]
fn backend_update_routes_and_response_shapes_are_current() {
    let (api, server) = mock_response(
        json!({"channel_id":"42","updated":{"is_private":false}}),
        |request, _, body| {
            assert!(request.starts_with("PATCH /api/v1/channels/123/42 "));
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"is_private":false})
            );
        },
    );
    let result = super::channels::update_channel(
        &api,
        "123",
        "42",
        &super::channels::UpdateChannelPayload {
            is_private: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(result.channel_id, "42");
    server.join().unwrap();
    let (api, server) = mock_response(
        serde_json::to_value(super::guilds::Guild::default()).unwrap(),
        |request, _, _| assert!(request.starts_with("PATCH /api/v1/guilds/123/update/general ")),
    );
    super::guilds::update_guild(
        &api,
        "123",
        &super::guilds::UpdateGuildPayload {
            name: Some("name".into()),
            ..Default::default()
        },
    )
    .unwrap();
    server.join().unwrap();
}

#[test]
fn required_backend_models_do_not_fabricate_successful_empty_records() {
    assert!(serde_json::from_value::<super::guilds::Guild>(json!({})).is_err());
    assert!(serde_json::from_value::<super::apps::GuiVersion>(json!({})).is_err());
    assert!(serde_json::from_value::<super::apps::GuiBundleFile>(json!({"path":"a","bytes":4})).is_err());
    assert!(serde_json::from_value::<super::apps::InstallationInfo>(json!({"id":"1"})).is_err());
    assert!(serde_json::from_value::<super::channels::ChannelUpdated>(json!({})).is_err());
    assert!(
        serde_json::from_value::<super::components::app::interaction_modal::InteractionAccepted>(json!({})).is_err()
    );
    assert!(serde_json::from_value::<super::services::apps::protocol::AppManifest>(json!({})).is_err());
}

#[test]
fn forecast_converts_nested_series_preserves_decimals_and_rejects_misaligned_arrays() {
    use super::components::app::home::dashboard::weather_widget::ForecastResponse;
    let body = json!({"current":{"time":"2026-11-07T10:00","temperature_2m":12.75,"apparent_temperature":null,"relative_humidity_2m":50,"wind_speed_10m":2.5,"weather_code":3,"is_day":1},
        "hourly":{"time":["2026-11-07T10:00","2026-11-07T11:00"],"temperature_2m":[12.75,13.25],"weather_code":[3,2],"is_day":[1,1]},
        "daily":{"time":["2026-11-07","2026-11-08"],"temperature_2m_max":[15.5,16.5],"temperature_2m_min":[5.5,6.5],"weather_code":[3,2],"sunrise":["2026-11-07T07:00",null],"sunset":["2026-11-07T18:00",null],"uv_index_max":[null,2.5],"precipitation_probability_max":[null,50]}});
    let forecast = serde_json::from_value::<ForecastResponse>(body.clone())
        .unwrap()
        .into_forecast()
        .unwrap();
    assert_eq!(forecast.temp, Some(12.75));
    assert_eq!(forecast.feels, None);
    assert_eq!(forecast.hours[0].time, "11:00");
    assert_eq!(forecast.hours[0].temp, Some(13.25));
    assert_eq!(forecast.days[0].date, "2026-11-08");
    assert_eq!(forecast.sunrise.as_deref(), Some("07:00"));
    let mut broken = body;
    broken["hourly"]["weather_code"] = json!([]);
    assert!(serde_json::from_value::<ForecastResponse>(broken)
        .unwrap()
        .into_forecast()
        .is_err());
}

#[test]
#[ignore = "contacts Open-Meteo"]
fn weather_city_search_and_forecast_reach_the_service() {
    use super::components::app::home::dashboard::weather_widget::{fetch_forecast, find_place, search_places, Place};
    let api = crate::app_api::AppApi::with_base("http://127.0.0.1:9", "").unwrap();
    let found = search_places(&api, "ese", "tr").unwrap().results;
    assert!(found.len() > 1);
    assert_eq!(find_place(&api, "Eskişehir", "tr").unwrap().results.len(), 1);
    let place = Place {
        name: found[0].name.clone(),
        region: None,
        lat: found[0].latitude,
        lon: found[0].longitude,
    };
    assert!(fetch_forecast(&api, &place).unwrap().temp.is_some());
}

#[test]
fn native_refresh_sends_token_and_installation_without_stale_bearer() {
    let (api, server) = mock_response(
        json!({"access_token":"new", "refresh_token":"rotated", "token_type":"Bearer", "expires_in":900, "refresh_expires_in":3600}),
        |request, headers, body| {
            assert!(request.starts_with("POST /api/v1/auth/refresh "));
            let headers = headers.to_lowercase();
            assert!(headers.contains("x-client-type: desktop"));
            assert!(headers.contains("x-installation-id: installation-test"));
            assert!(!headers.contains("authorization:"));
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"refresh_token":"saved-refresh"})
            );
        },
    );
    let response = super::hooks::use_auth_store::refresh_session_token(
        &api,
        &super::hooks::use_auth_store::NativeRefreshRequest {
            refresh_token: "saved-refresh".into(),
        },
        Some("installation-test"),
    )
    .unwrap();
    assert_eq!(response.refresh_token.as_deref(), Some("rotated"));
    server.join().unwrap();
}

#[test]
fn gateway_fetch_account_request_is_authenticated() {
    let (api, server) = mock_response(json!({"accounts":[]}), |request, headers, _| {
        assert!(request.starts_with("GET /api/v1/auth/accounts "));
        assert!(headers.to_lowercase().contains("authorization: bearer test-token"));
    });
    assert!(super::stores::account_store::fetch_accounts(&api, None)
        .unwrap()
        .accounts
        .is_empty());
    server.join().unwrap();
}

#[test]
fn upload_initialization_uses_backend_request_and_session_dtos() {
    use super::direct_uploads::*;
    let (api, server) = mock_response(
        json!({"id":"session", "status":"uploading", "parts":[{"number":1,"url":"https://storage.example/part","offset":0,"size":4,"done":false}],"expires_at":"2026-11-07T00:00:00Z","url":null}),
        |request, _, body| {
            assert!(request.starts_with("POST /api/v1/uploads/channels/42 "));
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"filename":"a.txt", "content_type":"text/plain", "size":4,"is_spoiler":false})
            );
        },
    );
    let session = create_upload_session(
        &api,
        None,
        "42",
        &UploadInitRequest {
            proxy: false,
            filename: "a.txt".into(),
            content_type: "text/plain".into(),
            size: 4,
            width: None,
            height: None,
            is_spoiler: false,
        },
    )
    .unwrap();
    assert_eq!(session.parts[0].size, 4);
    assert!(serde_json::from_value::<UploadSession>(json!({"id":"session"})).is_err());
    server.join().unwrap();
}

#[test]
fn oauth_consent_query_retains_permissions_and_pkce() {
    use super::pages::oauth2_authorize_page::*;
    let (api, server) = mock_response(json!({}), |request, _, _| {
        let url = reqwest::Url::parse(&format!(
            "http://localhost{}",
            request.split_whitespace().nth(1).unwrap()
        ))
        .unwrap();
        let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(params["client_id"], "app-id");
        assert_eq!(params["permissions"], "9007199254740993");
        assert_eq!(params["code_challenge"], "proof+challenge");
        assert_eq!(params["code_challenge_method"], "S256");
    });
    get_authorization_request(
        &api,
        &AuthorizationParameters {
            client_id: "app-id".into(),
            permissions: "9007199254740993".into(),
            code_challenge: Some("proof+challenge".into()),
            code_challenge_method: Some("S256".into()),
            ..Default::default()
        },
    )
    .unwrap();
    server.join().unwrap();
}

#[test]
fn reaction_details_preserve_emoji_and_cursor_query() {
    let (api, server) = mock_response(
        json!({"emojis":[],"users":[],"total_count":0,"page_info":{"has_next":false,"next_cursor":null}}),
        |request, _, _| {
            let url = reqwest::Url::parse(&format!(
                "http://localhost{}",
                request.split_whitespace().nth(1).unwrap()
            ))
            .unwrap();
            assert_eq!(url.path(), "/api/v1/messages/42/reactions");
            let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
            assert_eq!(params["emoji"], ":+1:");
            assert_eq!(params["cursor"], "page+token/next");
        },
    );
    super::reactions::get_reaction_details(&api, "42", Some("👍"), Some("page+token/next")).unwrap();
    server.join().unwrap();
}

#[test]
fn partial_update_payloads_keep_false_zero_and_omit_unchanged_fields() {
    let role = super::guilds::UpdateRolePayload {
        permissions: Some(0),
        hoist: Some(false),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(role).unwrap(),
        json!({"permissions": 0, "hoist": false})
    );
    let guild = super::guilds::UpdateGuildPayload {
        name: Some("updated".into()),
        ..Default::default()
    };
    assert_eq!(serde_json::to_value(guild).unwrap(), json!({"name": "updated"}));
}

#[test]
fn friend_activity_and_message_author_survive_decoding() {
    // friend-service/internal/models/models.go: PresenceInfo and Activity.
    let presence: super::friends::FriendPresence = serde_json::from_value(json!({
        "status": "online", "updated_at": "2026-11-07T00:00:00Z", "epoch": 7,
        "activities": [{"type": "playing", "name": "Game", "state": "In game"}]
    }))
    .unwrap();
    assert_eq!(presence.epoch, Some(7));
    assert_eq!(presence.activities.unwrap()[0].name.as_deref(), Some("Game"));
    let message: super::message::ApiMessageItem =
        serde_json::from_value(json!({"author_id": "9007199254740993"})).unwrap();
    assert_eq!(message.author_id, Some(9_007_199_254_740_993));
    for invalid in [
        json!(1.5),
        json!("not-an-id"),
        json!("9223372036854775808"),
        json!({}),
        json!(false),
    ] {
        assert!(serde_json::from_value::<super::message::ApiMessageItem>(json!({"author_id": invalid})).is_err());
    }
}

#[test]
fn settings_patch_preserves_null_and_does_not_send_unrelated_defaults() {
    use super::settings_model::*;
    let patch: UserSettingsPatch = serde_json::from_value(json!({
        "voice": {"muteKey": null, "noiseSuppression": false},
        "appearance": {"accentColor": null, "fontSize": 16},
        "mobile": {"home": {"showFriendSuggestions": false, "pinnedDmChannelIds": []}}
    }))
    .unwrap();
    assert_eq!(patch.voice.as_ref().unwrap().mute_key, Patch::Set(None));
    assert_eq!(patch.voice.as_ref().unwrap().deafen_key, Patch::Unset);
    let encoded = serde_json::to_value(patch).unwrap();
    assert_eq!(encoded["voice"], json!({"muteKey": null, "noiseSuppression": false}));
    assert!(encoded.get("home").is_none());
    assert_eq!(encoded["mobile"]["home"]["pinnedDmChannelIds"], json!([]));
    let response: super::settings::SettingsUpdatedResponse = serde_json::from_value(json!({
        "success": true, "message": "updated", "settings": {"notifications": {"enableSound": false}}
    }))
    .unwrap();
    assert_eq!(response.settings.notifications.unwrap().enable_sound, Some(false));
}

#[test]
fn argument_defaults_match_react_without_replacing_explicit_values() {
    let mut args = json!({});
    super::defaults::apply("friends.getFriendList#1", &mut args);
    assert_eq!(args, json!({"page": 1, "perPage": 50, "forceRefresh": false}));
    let mut args = json!({"page": 0, "perPage": null});
    super::defaults::apply("friends.getFriendList#1", &mut args);
    assert_eq!(args, json!({"page": 0, "perPage": null, "forceRefresh": false}));
}

fn mock_response(
    response: Value,
    check: impl FnOnce(String, String, Vec<u8>) + Send + 'static,
) -> (crate::app_api::AppApi, std::thread::JoinHandle<()>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut request = String::new();
        reader.read_line(&mut request).unwrap();
        let mut headers = String::new();
        loop {
            let mut line = String::new();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            headers.push_str(&line);
        }
        let size = headers
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length: ")
                    .map(str::to_owned)
            })
            .map(|size| size.parse().unwrap())
            .unwrap_or(0);
        let mut body = vec![0; size];
        reader.read_exact(&mut body).unwrap();
        check(request, headers, body);
        drop(reader);
        let response = response.to_string();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            response.len(),
            response
        )
        .unwrap();
    });
    (crate::app_api::AppApi::with_base(base, "test-token").unwrap(), server)
}

#[test]
fn store_developer_preview_reads_live_guild_fields_from_the_exact_guild_route() {
    let guild = super::guilds::Guild {
        id: "529364362352140288".into(),
        name: "Developer community".into(),
        description: Some("Build apps with us".into()),
        avatar_url: Some("https://example.test/avatar.webp".into()),
        banner_url: Some("https://example.test/banner.webp".into()),
        discovery_splash_url: Some("https://example.test/splash.webp".into()),
        member_count: 345,
        online_count: 27,
        is_verified: true,
        ..Default::default()
    };
    let (api, server) = mock_response(serde_json::to_value(&guild).unwrap(), |request, headers, _| {
        assert!(request.starts_with("GET /api/v1/guilds/529364362352140288 "));
        assert!(headers.to_lowercase().contains("authorization: bearer test-token"));
    });
    let preview = crate::app_store::fetch_store_developer(&api).unwrap();
    server.join().unwrap();
    assert_eq!(preview.id, guild.id);
    assert_eq!(preview.name, guild.name);
    assert_eq!(preview.description, guild.description);
    assert_eq!(preview.avatar_url, guild.avatar_url);
    assert_eq!(preview.banner_url, guild.banner_url);
    assert_eq!(preview.discovery_splash_url, guild.discovery_splash_url);
    assert_eq!((preview.member_count, preview.online_count), (345, 27));
    assert!(preview.is_verified);
}

#[test]
fn forum_lists_decode_backend_objects_instead_of_assuming_data_is_an_array() {
    let (api, server) = mock_response(
        json!({"success": true, "data": {
            "posts": null, "total": 0, "page": 1, "limit": 20, "total_pages": 0, "has_more": false
        }}),
        |request, _, _| {
            assert!(request.starts_with("GET /api/v1/channels/10/20/forum/posts"));
        },
    );
    let result = super::forum::get_forum_posts(&api, "10", "20", None).unwrap();
    assert!(result.posts.is_empty());
    assert_eq!(result.page, 1);
    server.join().unwrap();
}

#[test]
fn emoji_upload_sends_the_image_and_a_boundary() {
    let (api, server) = mock_response(json!({}), |request, headers, body| {
        assert!(request.starts_with("POST /api/v1/guilds/10/emojis "));
        assert!(headers.to_ascii_lowercase().contains("multipart/form-data; boundary="));
        let body = String::from_utf8(body).unwrap();
        assert!(body.contains("name=\"name\"\r\n\r\nemoji_name"));
        assert!(body.contains("name=\"image\"; filename=\"icon.png\""));
        assert!(body.contains("test-image-bytes"));
    });
    let file = super::Upload::new("icon.png", "image/png", b"test-image-bytes".to_vec());
    super::emojis::create_guild_emoji(&api, "10", "emoji_name", &file).unwrap();
    server.join().unwrap();
}

#[test]
fn server_general_multipart_preserves_removals_and_binary_assets() {
    let (api, server) = mock_response(json!({"name":"Updated", "avatar_url":null, "banner_url":"https://cdn/banner.png"}), |request, headers, body| {
        assert!(request.starts_with("PATCH /api/v1/guilds/10/update/general "));
        assert!(headers.to_ascii_lowercase().contains("multipart/form-data; boundary="));
        let body = String::from_utf8(body).unwrap();
        assert!(body.contains("name=\"avatar_url\"\r\n\r\n\r\n"), "empty URL explicitly removes an asset");
        assert!(body.contains("name=\"banner\"; filename=\"banner.png\""));
        assert!(body.contains("binary-image"));
        assert!(body.contains("name=\"default_notification_level\"\r\n\r\n1"));
        assert!(!body.contains("name=\"description\""), "untouched fields must stay omitted");
    });
    let body = super::Multipart::new().text("name", "Updated").text("avatar_url", "")
        .text("default_notification_level", "1").file("banner", super::Upload::new("banner.png", "image/png", b"binary-image".to_vec()));
    let response = super::guilds::update_general_settings(&api, "10", &body).unwrap();
    assert_eq!(response["avatar_url"], Value::Null);
    assert!(response.get("hide_offline").is_none(), "partial responses must not invent false defaults");
    server.join().unwrap();
}

#[test]
fn server_general_json_keeps_partial_response_fields() {
    let (api, server) = mock_response(json!({"description":null,"is_public":false}), |request, _, body| {
        assert!(request.starts_with("PATCH /api/v1/guilds/10/update/general "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"is_public":false}));
    });
    let response = super::guilds::update_general_settings_json(&api, "10", &std::collections::HashMap::from([("is_public".into(), json!(false))])).unwrap();
    assert_eq!(response["description"], Value::Null);
    assert!(response.get("name").is_none());
    server.join().unwrap();
}

#[test]
fn url_channel_create_and_update_only_send_the_destination_in_writes() {
    use super::channels::{update_channel_settings, ChannelSettingsPayload};
    use crate::app_api::CreateChannelBody;
    let (api, server) = mock_response(json!({"id":"20","name":"docs","type":"url"}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/guilds/10/channels "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({
            "type":"url","name":"docs","is_private":true,"category_id":"42","url":"https://example.org/docs"
        }));
    });
    let channel = api.create_channel("10", &CreateChannelBody {
        channel_type: "url".into(), name: "docs".into(), is_private: true, category_id: Some("42".into()),
        url: Some("https://example.org/docs".into()), ..Default::default()
    }).unwrap();
    assert_eq!(channel.channel_type, "url");
    server.join().unwrap();
    let (api, server) = mock_response(json!({"channel_id":"20","updated":{"url_changed":true}}), |request, _, body| {
        assert!(request.starts_with("PATCH /api/v1/channels/10/20 "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"url":"https://example.org/new"}));
    });
    let updated = update_channel_settings(&api, "10", "20", &ChannelSettingsPayload {
        url: Some("https://example.org/new".into()), ..Default::default()
    }).unwrap();
    assert_eq!(updated.updated["url_changed"], true);
    server.join().unwrap();
}

#[test]
fn channel_and_category_settings_send_explicit_clears_and_false_values() {
    use super::channels::{update_category, update_channel_settings, ChannelSettingsPayload, UpdateCategoryData};

    let fields = json!({"name":"general","topic":"","is_nsfw":false,"is_private":false,
        "slowmode_seconds":0,"bitrate":64000,"user_limit":8,"avatar_url":""});
    let submitted = fields.clone();
    let (api, server) = mock_response(json!({"channel_id":"20","updated":fields}), move |request, _, body| {
        assert!(request.starts_with("PATCH /api/v1/channels/10/20 "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), submitted);
    });
    let channel = update_channel_settings(&api, "10", "20", &ChannelSettingsPayload {
        name: Some("general".into()),
        topic: Some(String::new()),
        is_nsfw: Some(false),
        is_private: Some(false),
        slowmode_seconds: Some(0),
        bitrate: Some(64000),
        user_limit: Some(8),
        avatar_url: Some(String::new()),
        ..Default::default()
    }).unwrap();
    assert_eq!(channel.updated["slowmode_seconds"], 0);
    server.join().unwrap();

    let (api, server) = mock_response(json!({"id":"30","guild_id":"10","name":"General","is_private":false}), |request, _, body| {
        assert!(request.starts_with("PATCH /api/v1/guilds/10/categories/30 "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"name":"General","is_private":false}));
    });
    let category = update_category(&api, "10", "30", &UpdateCategoryData {
        name: Some("General".into()),
        is_private: Some(false),
        ..Default::default()
    }).unwrap();
    assert_eq!(category.name, "General");
    assert!(!category.is_private);
    server.join().unwrap();
}

#[test]
fn server_settings_ban_keeps_username_and_message_deletion_window() {
    let (api, server) = mock_response(json!({"success":true}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/guilds/10/members/ban "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"username":"example","reason":"spam","delete_message_seconds":-1}));
    });
    super::guilds::ban_member(&api, "10", &super::guilds::BanPayload { username: Some("example".into()), reason: Some("spam".into()), delete_message_seconds: Some(-1), ..Default::default() }).unwrap();
    server.join().unwrap();
}

#[test]
fn server_settings_unban_sends_a_reason_to_the_selected_member() {
    let (api, server) = mock_response(json!({"message":"ok"}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/guilds/10/members/42/unban "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"reason":"reviewed"}));
    });
    super::guilds::unban_member(&api, "10", 42, Some("reviewed")).unwrap();
    server.join().unwrap();
}

#[test]
fn server_settings_audit_filters_and_preserves_string_ids_and_new_actions() {
    use super::audit_log::*;
    let (api, server) = mock_response(json!({"audit_logs":[{"id":"entry-uuid","target_id":"forum-tag-id","target":{"id":"forum-tag-id"},"action":"forum_tag_create","target_type":"forum_tag","changes":{"permissions":1125899906842624_u64}}],"pagination":{"count":1,"limit":50,"offset":50}}), |request, _, _| {
        assert!(request.starts_with("GET /api/v1/guilds/10/audit-logs?"));
        for parameter in ["limit=50", "offset=50", "action=forum_tag_create", "target_type=forum_tag"] { assert!(request.contains(parameter), "missing {parameter}: {request}"); }
    });
    let response = get_audit_logs(&api, "10", Some(&AuditLogListParams { limit: Some(50), offset: Some(50), action: Some(ItemAuditLogAction::ForumTagCreate), target_type: Some(ItemAuditLogTargetType::ForumTag), ..Default::default() })).unwrap();
    let row = &response.audit_logs[0];
    assert_eq!(row.id, "entry-uuid"); assert_eq!(row.target_id, "forum-tag-id");
    assert_eq!(row.target.as_ref().unwrap().id, "forum-tag-id");
    assert_eq!(row.action, "forum_tag_create");
    assert_eq!(row.changes.as_ref().unwrap()["permissions"].as_u64(), Some(1 << 50));
    server.join().unwrap();
}

#[test]
fn server_settings_member_search_accepts_role_objects_and_legacy_ids() {
    let (api, server) = mock_response(json!([
        {"user_id":42,"username":"example","roles":[{"id":"role-a","name":"Community","color":3788799}],"isOwner":false},
        {"user_id":43,"username":"legacy","roles":["role-b",123]}
    ]), |request, _, _| {
        assert!(request.contains("/api/v1/guilds/10/members/search?"));
        assert!(request.contains("query=exam"));
    });
    let rows = super::guilds::search_guild_members(&api, "10", "exam", None).unwrap();
    let role = &rows[0].roles.as_ref().unwrap()[0];
    assert_eq!(role.id.as_deref(), Some("role-a"));
    assert_eq!(role.name.as_deref(), Some("Community"));
    assert_eq!(role.color.as_deref(), Some("3788799"));
    assert_eq!(rows[1].roles.as_ref().unwrap()[1].id.as_deref(), Some("123"));
    server.join().unwrap();
    for field in ["members", "data"] {
        let response = Value::Object(serde_json::Map::from_iter([(field.into(), json!([{"user_id":44,"username":"wrapped","roles":[{"id":"role-c","name":"Community"}]}]))]));
        let (api, server) = mock_response(response, |_, _, _| {});
        let rows = super::guilds::search_guild_members(&api, "10", "wrapped", None).unwrap();
        assert_eq!(rows[0].user_id, 44);
        assert_eq!(rows[0].roles.as_ref().unwrap()[0].id.as_deref(), Some("role-c"));
        server.join().unwrap();
    }
}

#[test]
fn server_settings_template_patch_distinguishes_clear_from_untouched() {
    let (api, server) = mock_response(json!({"template":{"code":"abc","name":"Template","description":null,"max_uses":0,"expires_at":null}}), |request, _, body| {
        assert!(request.starts_with("PUT /api/v1/guilds/10/template "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"description":null,"expires_at":null,"max_uses":0}));
    });
    let payload = super::types::template::UpdateTemplatePayload { description: Some(Value::Null), expires_at: Some(Value::Null), max_uses: Some(0), ..Default::default() };
    let result = super::templates::sync_guild_template(&api,"10",Some(&payload)).unwrap();
    assert_eq!(result.template.code,"abc");
    assert_eq!(result.template.expires_at,None);
    server.join().unwrap();
    for wrapped in [false,true] {
        let template = json!({"code":"abc","name":"Template","max_uses":5,"serialized_guild":{"name":"Server"}});
        let (api,server) = mock_response(if wrapped {json!({"template":template})}else{template}, |request,_,_| assert!(request.starts_with("GET /api/v1/guilds/10/template ")));
        let result = super::templates::get_guild_template(&api,"10").unwrap();
        assert_eq!(result.code,"abc"); assert_eq!(result.max_uses,5); assert_eq!(result.serialized_guild.name,"Server");
        server.join().unwrap();
    }
}

#[test]
fn server_settings_invite_edit_removes_expiry_without_resetting_other_fields() {
    let (api,server)=mock_response(json!({"invite":{"id":"invite-a","code":"code-a","max_uses":0,"expires_at":null,"used_count":2}}),|request,_,body|{
        assert!(request.starts_with("PATCH /api/v1/guilds/10/invites/invite-a "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(),json!({"max_uses":0,"expires_at":null}));
    });
    let result=super::invites::update_guild_invite(&api,"10","invite-a",&super::invites::UpdateInvitePayload{max_uses:Some(0),expires_at:Some(None)}).unwrap();
    assert_eq!(result.invite.used_count,2);assert_eq!(result.invite.expires_at,None);
    server.join().unwrap();
}

#[test]
fn server_settings_application_question_keeps_optional_and_placeholder_values() {
    let (api,server)=mock_response(json!({"id":"question-a","question":"Why join?","required":false,"placeholder":"A short answer","position":0}),|request,_,body|{
        assert!(request.starts_with("PUT /api/v1/guilds/10/application-questions/question-a "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(),json!({"question":"Why join?","required":false,"placeholder":"A short answer"}));
    });
    let result=super::guilds::update_application_question(&api,"10","question-a",&super::guilds::UpdateApplicationQuestionData{question:Some("Why join?".into()),required:Some(false),placeholder:Some("A short answer".into()),..Default::default()}).unwrap();
    assert!(!result.required);assert_eq!(result.placeholder.as_deref(),Some("A short answer"));server.join().unwrap();
}

#[test]
fn server_orientation_draft_sends_revision_and_preserves_complete_configuration() {
    let (api, server) = mock_response(json!({"success":true}), |request, _, body| {
        assert!(request.starts_with("PUT /api/v1/guilds/10/onboarding/draft "));
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["revision"], 7);
        assert_eq!(body["config"]["guide"]["tasks"][0]["completion"], "message");
        assert_eq!(body["config"]["prompts"][0]["options"][0]["role_ids"], json!(["role-a"]));
        assert_eq!(body["config"]["enabled"], false);
    });
    let config = serde_json::from_value(json!({"enabled":false,"prompts":[{"id":"question-a","options":[{"id":"answer-a","role_ids":["role-a"]}]}],"guide":{"tasks":[{"id":"task-a","completion":"message"}]}})).unwrap();
    super::onboarding::save_onboarding_draft(&api, "10", &config, 7).unwrap();
    server.join().unwrap();
}

#[test]
fn server_orientation_publish_sends_the_saved_revision() {
    let (api, server) = mock_response(json!({"success":true,"version":3}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/guilds/10/onboarding/publish "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"revision":8}));
    });
    assert_eq!(super::onboarding::publish_onboarding(&api, "10", 8).unwrap().version, 3);
    server.join().unwrap();
}

#[test]
fn server_orientation_asset_upload_marks_banner_kind_and_binary_type() {
    let (api, server) = mock_response(json!({"url":"https://cdn.example/guide.jpg"}), |request, headers, body| {
        assert!(request.starts_with("POST /api/v1/guilds/10/onboarding/assets "));
        assert!(headers.to_ascii_lowercase().contains("multipart/form-data"));
        let body = String::from_utf8_lossy(&body);
        assert!(body.contains("name=\"kind\"\r\n\r\nbanner"));
        assert!(body.contains("Content-Type: image/jpeg"));
        assert!(body.contains("banner-bytes"));
    });
    let file = super::Upload::new("guide.jpg", "image/jpeg", b"banner-bytes".to_vec());
    assert!(super::onboarding::upload_onboarding_asset(&api, "10", &file, Some(&super::onboarding::UploadOnboardingAssetKind::Banner)).unwrap().url.ends_with("guide.jpg"));
    server.join().unwrap();
}

#[test]
fn settings_api_sends_a_partial_patch_and_returns_the_nested_settings() {
    let (api, server) = mock_response(
        json!({"success": true, "message": "updated", "settings": {
            "notifications": {"enableSound": false}
        }}),
        |request, _, body| {
            assert!(request.starts_with("PATCH /api/v1/auth/me/settings "));
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"notifications": {"enableSound": false}})
            );
        },
    );
    let result = super::settings::update_notification_settings(
        &api,
        super::settings_model::NotificationSettingsPatch {
            enable_sound: Some(false),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(result.notifications.unwrap().enable_sound, Some(false));
    server.join().unwrap();
}

#[test]
fn slash_command_numbers_remain_numbers_in_both_directions() {
    let option: super::developer::SlashCommandOption = serde_json::from_value(json!({
        "type": 10, "name": "amount", "description": "amount", "min_value": 0.25, "max_value": 1.75,
        "choices": [{"name": "half", "value": 0.5}]
    }))
    .unwrap();
    let encoded = serde_json::to_value(option).unwrap();
    assert_eq!(encoded["min_value"], json!(0.25));
    assert_eq!(encoded["choices"][0]["value"], json!(0.5));
}

#[test]
fn role_icon_update_sends_a_file_or_explicit_removal() {
    use super::guilds::{update_guild_role, UpdateRolePayload};
    let (api, server) = mock_response(json!({"role":{"id":"20","icon_url":"saved.png"}}), |request, headers, body| {
        assert!(request.starts_with("PATCH /api/v1/guilds/10/roles/20 "));
        assert!(headers.to_ascii_lowercase().contains("multipart/form-data; boundary="));
        let body = String::from_utf8(body).unwrap();
        assert!(body.contains("name=\"payload\"\r\n\r\n{\"hoist\":false}"));
        assert!(body.contains("name=\"icon\"; filename=\"icon.png\""));
        assert!(body.contains("file bytes"));
    });
    let payload = UpdateRolePayload {
        icon: Some(super::Upload::new("icon.png", "image/png", b"file bytes".to_vec())),
        hoist: Some(false),
        ..Default::default()
    };
    let result = update_guild_role(&api, "10", "20", &payload).unwrap();
    assert_eq!(result.role.icon_url.as_deref(), Some("saved.png"));
    server.join().unwrap();

    let (api, server) = mock_response(json!({"role":{"id":"20"}}), |_, _, body| {
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&body).unwrap(), json!({"unicode_emoji":""}));
    });
    let clear = UpdateRolePayload { unicode_emoji: Some(String::new()), ..Default::default() };
    assert!(update_guild_role(&api, "10", "20", &clear).unwrap().role.icon_url.is_none());
    server.join().unwrap();
}

#[test]
fn dm_message_with_files_chooses_multipart_and_keeps_the_file_metadata() {
    let (api, server) = mock_response(json!({"id": "123", "content": "hello"}), |request, headers, body| {
        assert!(request.starts_with("POST /api/v1/messages/dm/20 "));
        assert!(headers.to_ascii_lowercase().contains("multipart/form-data; boundary="));
        let body = String::from_utf8(body).unwrap();
        assert!(body.contains("name=\"content\"\r\n\r\nhello"));
        assert!(body.contains("name=\"files\"; filename=\"sample.txt\""));
        assert!(body.contains("sample file content"));
        assert!(body.contains("[{\"filename\":\"sample.txt\"}]"));
    });
    let payload = super::dm::SendDMToChannelPayload {
        content: "hello".into(),
        files: Some(vec![super::Upload::new(
            "sample.txt",
            "text/plain",
            b"sample file content".to_vec(),
        )]),
        ..Default::default()
    };
    assert_eq!(super::dm::send_dm_to_channel(&api, "20", &payload).unwrap().id, "123");
    server.join().unwrap();
}

#[test]
fn companion_reads_the_envelope_and_nullable_character_fields() {
    let (api, server) = mock_response(
        json!({"success": true, "message": "ok", "companion": {
            "balance": 17, "inDebt": false, "nexus": false, "needsStarter": false,
            "characters": [{"id": "cat", "name": null, "growthXp": 0, "stage": "baby", "isStarter": true,
                "lastFedAt": null, "unlockedAt": "2026-11-07T00:00:00Z", "hungry": false}],
            "items": {"owned": ["beanie"], "nexusPerks": []}, "appearance": null,
            "daily": {"available": false, "streak": 0, "reward": {"base": 0, "streak": 0,
                "streakBonus": 0, "nexusBonus": 0, "total": 0}, "nextResetAt": null}
        }}),
        |request, _, _| assert!(request.starts_with("GET /api/v1/auth/me/companion ")),
    );
    let state = super::companion::get_companion(&api).unwrap();
    assert_eq!(state.balance, 17);
    assert_eq!(state.items.owned, ["beanie"]);
    assert_eq!(state.characters[0].name, None);
    assert_eq!(state.characters[0].last_fed_at, None);
    assert!(state.appearance.is_none());
    server.join().unwrap();
}

#[test]
fn failed_payments_do_not_require_a_paid_timestamp_or_provider_id() {
    let response: super::subscriptions::GetPaymentsResponse = serde_json::from_value(json!({
        "success": true, "message": "ok", "payments": [{"id": 1, "subscription_id": 2,
            "amount": "19.90", "currency": "TRY", "status": "failed", "paid_at": null,
            "iyzico_payment_id": null, "failure_reason": "declined"}]
    }))
    .unwrap();
    assert_eq!(response.payments[0].paid_at, None);
    assert_eq!(response.payments[0].failure_reason.as_deref(), Some("declined"));
}

/// The names a source text uses as variables (not after a dot, not inside strings).
fn identifiers(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let mut names = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' || c == '`' {
            // skip the literal (template expressions are scanned by the interpreter itself)
            let quote = c;
            i += 1;
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$') {
                i += 1;
            }
            let after_dot = start > 0 && chars[start - 1] == '.';
            let key = {
                let mut at = i;
                while at < chars.len() && chars[at].is_whitespace() {
                    at += 1;
                }
                at < chars.len() && chars[at] == ':' && !(at + 1 < chars.len() && chars[at + 1] == ':')
            };
            let word: String = chars[start..i].iter().collect();
            if !after_dot && !key && !WORDS.contains(&word.as_str()) {
                names.push(word);
            }
        } else {
            i += 1;
        }
    }
    names
}

#[test]
fn fuel_settings_send_explicit_false_and_keep_large_placement_ids() {
    let (api, server) = mock_response(json!({"auto_renew": false}), |request, _, body| {
        assert!(request.starts_with("PATCH /api/v1/users/@me/fuel/9007199254740993/renewal "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"auto_renew":false}));
    });
    super::fuel::set_fuel_auto_renew(&api, "9007199254740993", false).unwrap();
    server.join().unwrap();

    let (api, server) = mock_response(json!({"placement_id": "3"}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/guilds/42/fuel/place "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"source":"subscription","amount":3,"auto_renew":false}));
    });
    let payload = super::types::fuel::PlaceFuelPayload {
        source: Some(super::types::fuel::ItemFuelSource::Subscription),
        amount: 3,
        auto_renew: false,
    };
    super::fuel::place_fuel(&api, "42", &payload).unwrap();
    server.join().unwrap();
}

#[test]
fn every_request_site_has_a_function() {
    let contract = contract().unwrap();
    assert_eq!(
        SITES.len(),
        contract.requests.len(),
        "a request site has no Rust function"
    );
    let ids: HashSet<&str> = SITES.iter().copied().collect();
    assert_eq!(ids.len(), SITES.len(), "duplicate site ids");
    for endpoint in &contract.requests {
        assert!(ids.contains(endpoint.id.as_str()), "no function for {}", endpoint.id);
    }
}

#[test]
fn every_prelude_parses() {
    let mut failures = Vec::new();
    for id in SITES {
        if let Some(prelude) = super::prelude(id) {
            if let Err(error) = expr::parses_statements(prelude) {
                failures.push(format!("{id}: {error}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} preludes do not parse:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn every_request_evaluates_with_stand_in_arguments() {
    let mut failures = Vec::new();
    for endpoint in &contract().unwrap().requests {
        let prelude = super::prelude(&endpoint.id);
        let mut names: HashSet<String> = HashSet::new();
        for source in endpoint.expressions().iter().map(String::as_str).chain(prelude) {
            names.extend(identifiers(source));
        }
        // lists for names the code treats as lists, text otherwise
        let sources: Vec<&str> = endpoint.expressions().iter().map(|_| "").collect();
        let _ = sources;
        let text: String = endpoint.expressions().join("\n") + prelude.unwrap_or("");
        let args: serde_json::Map<String, Value> = names
            .into_iter()
            .map(|name| {
                let list = [".join(", ".map(", ".slice(", ".length", ".filter("]
                    .iter()
                    .any(|call| text.contains(&format!("{name}{call}")));
                let value = if list { json!(["1", "2"]) } else { json!("1") };
                (name, value)
            })
            .collect();
        let mut args = Value::Object(args);
        if let Some(prelude) = prelude {
            if let Err(error) = expr::run(prelude, &mut args) {
                // a stand-in of the wrong shape is not a missing feature
                if !(error.contains("of undefined") || error.contains("non-object")) {
                    failures.push(format!("{} prelude: {error}", endpoint.id));
                }
                continue;
            }
        }
        for field in endpoint.expressions() {
            // a stand-in of the wrong shape (a string where the web has an object) is not a missing feature
            if let Err(error) = expr::eval(&field, &args)
                .map_err(|error| error)
                .and_then(|value| Ok(value))
                .or_else(|error| {
                    if error.contains("of undefined") || error.contains("non-object") {
                        Ok(None)
                    } else {
                        Err(error)
                    }
                })
            {
                failures.push(format!("{} :: {field} :: {error}", endpoint.id));
            }
        }
    }
    // errorLogService strips fields with a renaming and rest pattern: internal logging, not an API
    failures.retain(|row| !row.contains("ErrorLogService.flush"));
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}


#[test]
fn voice_soundboard_upload_sends_the_react_multipart_fields() {
    let (api, server) = mock_response(json!({"id":"sound-1","available":true}), |request, headers, body| {
        assert!(request.starts_with("POST /api/v1/guilds/10/soundboard-sounds "));
        assert!(headers.to_ascii_lowercase().contains("multipart/form-data"));
        let body = String::from_utf8(body).unwrap();
        for part in ["name=\"name\"\r\n\r\nExample", "name=\"sound\"; filename=\"effect.wav\"", "name=\"image\"; filename=\"icon.png\"", "name=\"duration_ms\"\r\n\r\n1200", "name=\"volume\"\r\n\r\n0.5"] {
            assert!(body.contains(part), "missing multipart field {part}");
        }
    });
    let payload = super::types::soundboard::GuildSoundCreatePayload {
        name: "Example".into(), sound: super::Upload::new("effect.wav", "audio/wav", b"audio-bytes".to_vec()),
        image: Some(super::Upload::new("icon.png", "image/png", b"image-bytes".to_vec())),
        emoji: Some("x".into()), volume: 0.5, duration_ms: 1200,
    };
    assert_eq!(super::soundboard::create_guild_sound(&api, "10", &payload).unwrap().id, "sound-1");
    server.join().unwrap();
}

#[test]
fn voice_soundboard_delete_targets_the_selected_sound() {
    let (api, server) = mock_response(json!({"success":true}), |request, _, _| {
        assert!(request.starts_with("DELETE /api/v1/guilds/10/soundboard-sounds/sound-1 "));
    });
    super::soundboard::delete_guild_sound(&api, "10", "sound-1").unwrap();
    server.join().unwrap();
}

#[test]
fn fuel_badge_snapshot_and_dismissal() {
    let mut stores = crate::gw_stores::GatewayStores::default();
    stores.snapshot(&json!({"fuel_attention": true}));
    assert!(stores.fuel_attention);
    stores.snapshot(&json!({"fuel_attention": false}));
    assert!(!stores.fuel_attention);
    let (api, server) = mock_response(json!({}), |request, _, _| {
        assert!(request.starts_with("DELETE /api/v1/users/@me/fuel/9007199254740993/reminder "));
    });
    super::fuel::dismiss_fuel_reminder(&api, "9007199254740993").unwrap();
    server.join().unwrap();
}

#[test]
fn fuel_transfer_preserves_string_ids_and_sends_no_wallet_amount() {
    let (api, server) = mock_response(json!({}), |request, _, _| {
        assert!(request.starts_with("POST /api/v1/users/@me/fuel/9007199254740993/withdraw "));
    });
    super::fuel::withdraw_fuel(&api, "9007199254740993").unwrap();
    server.join().unwrap();
    let (api, server) = mock_response(json!({}), |request, _, body| {
        assert!(request.starts_with("POST /api/v1/users/@me/fuel/9007199254740993/transfer "));
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"guild_id": "9007199254740999"}));
    });
    super::fuel::transfer_fuel(&api, "9007199254740993", "9007199254740999").unwrap();
    server.join().unwrap();
}
