use super::*;
use crate::{
    theme::{alpha, inter, tw},
    ui::{icon, IosSwitch},
};
use gpui::{Focusable, FontWeight};

#[derive(Default)]
pub(super) struct Family {
    request: Option<Request>,
    data: Option<Value>,
    code: Option<Entity<TextInput>>,
    unlink: Option<i64>,
    pending: bool,
    reading: bool,
    copied: Option<String>,
    copy_failed: bool,
    failure: Option<&'static str>,
}

impl Family {
    fn start_request(&mut self, write: bool, quiet: bool) {
        // Foreground reloads lock actions. Background reads can be superseded
        // by writes, whose request IDs prevent the older response winning.
        self.pending = write || !quiet || self.data.is_none();
        self.reading = !write;
        if !quiet {
            self.failure = None;
        }
    }

    fn code_field(cx: &mut Context<HomeView>) -> Entity<TextInput> {
        let field = cx.new(|cx| {
            // The web field is dir=ltr even when the placeholder is Arabic.
            let placeholder = tr("profileFamily.code");
            TextInput::new(format!("\u{200e}{placeholder}"), false, cx)
                .with_max_len(64)
                .with_placeholder_alpha(0.6)
        });
        cx.subscribe(&field, |_, field, _: &crate::input::Edited, cx| {
            let text = field.read(cx).text();
            if text.trim() != text {
                let trimmed = text.trim().to_owned();
                field.update(cx, |input, cx| input.set_text(&trimmed, cx));
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&field, |this, field, _: &crate::input::Submit, cx| {
            let value = field.read(cx).text().trim().to_ascii_lowercase();
            if uuid(&value) {
                this.family_request(Some(FamilyChange::Join(value)), cx);
            }
        })
        .detach();
        field
    }
}

impl HomeView {
    #[cfg(any(test, debug_assertions))]
    pub(super) fn bench_family(&mut self, case: &str, cx: &mut Context<Self>) {
        let Some(owner) = self.account_owner() else { return };
        let Some(settings) = self.settings.as_mut() else { return };
        let child = case == "family-child";
        let error = case == "family-error";
        settings.account_options.family = Family {
            request: Some(Request::new(owner)),
            data: (!error).then(|| {
                serde_json::json!({
                    "role": if child { "child" } else { "parent" },
                    "links": [{
                        "name": if child { "merve" } else { "deniz" },
                        "childId": if child { owner.id } else { 42 },
                        "confirmed": true, "restrictDM": true, "hideActivity": false,
                    }],
                })
            }),
            failure: error.then_some("profileFamily.loadError"),
            code: (!error && !child).then(|| Family::code_field(cx)),
            unlink: (case == "family-unlink").then_some(42),
            ..Family::default()
        };
    }

    pub(crate) fn load_account_family(&mut self, cx: &mut Context<Self>) {
        self.family_fetch(None, false, cx);
    }

    pub(crate) fn refresh_open_family(&mut self, cx: &mut Context<Self>) {
        if self.bench.is_none()
            && self
                .settings
                .as_ref()
                .is_some_and(|s| s.active == crate::user_settings::Tab::Family && !s.hidden)
        {
            self.family_fetch(None, true, cx);
        }
    }

    fn family_request(&mut self, change: Option<FamilyChange>, cx: &mut Context<Self>) {
        self.family_fetch(change, false, cx);
    }

    fn family_fetch(&mut self, change: Option<FamilyChange>, quiet: bool, cx: &mut Context<Self>) {
        const PATH: &str = "/api/v1/auth/me/family";
        let Some(owner) = self.account_owner() else { return };
        let Some(state) = self.settings.as_mut().map(|s| &mut s.account_options.family) else {
            return;
        };
        if state.request.is_none_or(|r| r.owner != owner) {
            *state = Family::default();
        }
        if state.pending || (state.reading && change.is_none()) {
            return;
        }
        let joined = matches!(change.as_ref(), Some(FamilyChange::Join(_)));
        let mut method = Method::GET;
        let mut body = None;
        if let Some(action) = change {
            let Some(data) = state.data.as_ref() else { return };
            if let FamilyChange::Remove(id) = &action {
                if state.unlink != Some(*id) {
                    state.unlink = Some(*id);
                    cx.notify();
                    return;
                }
            }
            body = action.body(owner.id, data);
            if body.is_none() {
                return;
            }
            method = Method::POST;
        }
        let request = Request::new(owner);
        let changed = body.is_some();
        state.start_request(changed, quiet);
        state.request = Some(request);
        self.run_in_background(
            move |api| api.silent_json::<Value>(method, PATH, body.as_ref()),
            move |this, result, cx| {
                let owner = this.account_owner();
                let Some(state) = this.settings.as_mut().map(|s| &mut s.account_options.family) else {
                    return;
                };
                if !request.accepts(owner, state.request) {
                    return;
                }
                state.pending = false;
                state.reading = false;
                let status = result.as_ref().err().and_then(|error| error.status);
                let snapshot = result.ok().filter(|v| {
                    matches!(v["role"].as_str(), Some("parent" | "child" | "unavailable")) && v["links"].is_array()
                });
                let success = snapshot.is_some();
                if success {
                    if !quiet || state.failure == Some("profileFamily.loadError") {
                        state.failure = None;
                    }
                } else if !quiet || state.data.is_none() {
                    state.failure = Some(match (changed, joined, status) {
                        (true, true, Some(400 | 403)) => "profileFamily.invalidCode",
                        (true, _, _) => "profileFamily.error",
                        _ => "profileFamily.loadError",
                    });
                }
                if let Some(data) = snapshot {
                    if !data["links"].as_array().is_some_and(|rows| {
                        rows.iter().any(|m| {
                            state
                                .copied
                                .as_deref()
                                .is_some_and(|code| m["invitation"].as_str() == Some(code))
                        })
                    }) {
                        state.copied = None;
                        state.copy_failed = false;
                    }
                    if data["role"] != "parent" {
                        state.code = None;
                    } else if joined || state.code.is_none() {
                        state.code = Some(Family::code_field(cx));
                    }
                    if let Some(id) = state.unlink {
                        let same =
                            |value: &Value| value["links"].as_array()?.iter().find(|m| m["childId"] == id).cloned();
                        if state.data.as_ref().and_then(same) != same(&data) {
                            state.unlink = None;
                        }
                    }
                    state.data = Some(data);
                }
                let refresh_after = state
                    .data
                    .as_ref()
                    .and_then(|v| v["links"].as_array())
                    .filter(|rows| !rows.is_empty())
                    .map(|rows| {
                        if rows.iter().any(|m| m["confirmed"] == false) {
                            8
                        } else {
                            15
                        }
                    });
                if changed && success {
                    this.forget_profile_card(request.owner.id);
                    this.record_profile_activity(cx);
                }
                if changed && matches!(status, Some(403 | 409)) {
                    // An expired invitation or a changed link may make the last visible
                    // controls obsolete. Reconcile immediately, retaining the error.
                    this.family_fetch(None, true, cx);
                } else if let Some(seconds) = refresh_after {
                    // Stop polling after leaving settings, changing accounts or starting another request.
                    cx.spawn(async move |view, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(seconds))
                            .await;
                        let _ = view.update(cx, |this, cx| {
                            let active = this.settings.as_ref().is_some_and(|s| {
                                s.active == crate::user_settings::Tab::Family
                                    && !s.hidden
                                    && request.accepts(this.account_owner(), s.account_options.family.request)
                            });
                            if active && this.overlay.main_active {
                                this.refresh_open_family(cx);
                            }
                        });
                    })
                    .detach();
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn account_family_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let owner = self.account_owner();
        let Some(state) = self
            .settings
            .as_ref()
            .map(|s| &s.account_options.family)
            .filter(|f| f.request.is_some_and(|r| Some(r.owner) == owner))
        else {
            return loading();
        };
        let ready = !state.pending;
        let width = crate::ui::setting_panel::body_width(self.viewport_w).min(848.);
        let inset = if width < 512. { 16. } else { 20. };
        let alert = |message: &'static str, cx: &mut Context<Self>| {
            card()
                .debug_selector(move || format!("family-{message}"))
                .flex_row()
                .flex_wrap()
                .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
                .items_center()
                .justify_between()
                .p(px(16.))
                .child(
                    note(tr(message))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(Theme::text_danger()),
                )
                .when(message == "profileFamily.loadError", |d| {
                    d.child(button(
                        "family-retry",
                        tr("common.retry"),
                        None,
                        Look::Secondary,
                        ready,
                        cx,
                        |this, cx| this.load_account_family(cx),
                    ))
                })
                .into_any_element()
        };
        let Some(data) = &state.data else {
            return if state.pending {
                loading()
            } else {
                alert("profileFamily.loadError", cx)
            };
        };
        let refresh = button(
            "family-reload",
            tr("profileShare.reload"),
            Some("icons/solar-refresh-linear.svg"),
            if state.reading && state.pending {
                Look::Reloading
            } else {
                Look::Ghost
            },
            ready,
            cx,
            |this, cx| this.load_account_family(cx),
        );
        let child = data["role"] == "child";
        let parent = data["role"] == "parent";
        let members = data["links"].as_array().map(Vec::as_slice).unwrap_or_default();
        let linked = members.iter().any(|m| m["confirmed"] == true);
        let mut section = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(banner(child, parent, linked, width));
        if let Some(message) = state.failure {
            section = section.child(alert(message, cx));
        }
        if !child && !parent {
            section = section.child(
                card()
                    .flex_row()
                    .p(px(16.))
                    .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
                    .items_center()
                    .child(icon(
                        "icons/solar-shield-warning-bold-duotone.svg",
                        24.,
                        tw::amber_500(),
                    ))
                    .child(
                        note(tr("profileFamily.unavailable"))
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .text_color(Theme::text_primary())
                            .flex_1(),
                    ),
            );
        }
        if child && members.is_empty() {
            section = section.child(
                card()
                    .p(px(inset))
                    .child(title("profileFamily.invite", "icons/solar-user-plus-bold-duotone.svg"))
                    .child(help("profileFamily.childHelp"))
                    .child(row().child(button(
                        "family-invite",
                        tr("profileFamily.invite"),
                        Some("icons/solar-user-plus-bold-duotone.svg"),
                        Look::Primary,
                        ready,
                        cx,
                        |this, cx| this.family_request(Some(FamilyChange::Invite), cx),
                    ))),
            );
        }
        if let Some(code) = &state.code {
            let full = members.len() >= 5;
            let mut join = card()
                .p(px(inset))
                .child(
                    row()
                        .when(!crate::i18n::rtl(), |d| d.justify_between())
                        .child(title("profileFamily.code", "icons/solar-key-bold-duotone.svg"))
                        .child(
                            note(format!("{} / 5", members.len()))
                                .text_left()
                                .line_height(px(16.))
                                .font(inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_tertiary()),
                        ),
                )
                .child(help(if full {
                    "profileFamily.limit"
                } else {
                    "profileFamily.parentHelp"
                }));
            if !full {
                let valid = uuid(code.read(cx).text().trim());
                let input = code.clone();
                let writing = state.pending && !state.reading;
                let editor = jubbio_ui::Input::new("family-code")
                    .borderless()
                    .height(40.)
                    .disabled(writing)
                    .on_press({
                        let code = code.clone();
                        move |_, window, cx| code.read(cx).focus(window)
                    })
                    .when(!writing, |d| d.child(code.clone()))
                    .when(writing, |d| {
                        d.child(
                            note(if code.read(cx).text().is_empty() {
                                tr("profileFamily.code")
                            } else {
                                code.read(cx).text().to_owned().into()
                            })
                            .text_left()
                            .text_size(px(14.))
                            .truncate(),
                        )
                    })
                    .into_div()
                    .debug_selector(|| "family-code".to_owned())
                    .text_left()
                    .rounded(px(12.))
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .border_1()
                    .border_color(Theme::border_default())
                    .when(!writing, |d| d.track_focus(&code.read(cx).focus_handle(cx)))
                    .focus(|s| s.border_color(alpha(Theme::accent_primary(), 0.25)));
                join = join.child(
                    (if width < 480. { div().flex().flex_col() } else { row() })
                        .gap(px(10.))
                        .child(div().min_w_0().when(width >= 480., |d| d.flex_1()).child(editor))
                        .child(button(
                            "family-join",
                            tr("profileFamily.accept"),
                            Some("icons/solar-link-bold-duotone.svg"),
                            Look::Primary,
                            ready && valid,
                            cx,
                            move |this, cx| {
                                let value = input.read(cx).text().trim().to_ascii_lowercase();
                                this.family_request(Some(FamilyChange::Join(value)), cx);
                            },
                        )),
                );
            }
            section = section.child(join);
        }
        for member in members {
            let Some(id) = member["childId"].as_i64().filter(|id| *id > 0) else {
                continue;
            };
            let confirmed = member["confirmed"] == true;
            let mut line = card().px(px(inset)).pt(px(16.)).pb(px(10.)).gap(px(0.));
            if child && !confirmed && owner.is_some_and(|o| o.id == id) {
                if let Some(code) = member["invitation"].as_str().filter(|code| uuid(code)) {
                    line = line
                        .child(heading("profileFamily.code"))
                        .child(help("profileFamily.private").mt(px(4.)))
                        .child(
                            row()
                                .mt(px(12.))
                                .gap(px(12.))
                                .border_1()
                                .border_dashed()
                                .border_color(alpha(Theme::accent_primary(), 0.3))
                                .rounded(px(12.))
                                .p(px(12.))
                                .bg(Theme::accent_subtle())
                                .child(
                                    note(code.to_owned())
                                        .text_left()
                                        .flex_1()
                                        .flex_basis(px(288.))
                                        .text_size(px(14.))
                                        .line_height(px(20.))
                                        .text_color(Theme::text_primary())
                                        .min_w_0()
                                        .font(inter(FontWeight::SEMIBOLD)),
                                )
                                .child({
                                    let value = code.to_owned();
                                    let copied = state.copied.as_deref() == Some(code);
                                    button(
                                        "family-copy",
                                        tr(if copied { "common.copied" } else { "common.copy" }),
                                        Some(if copied {
                                            "icons/solar-check-circle-bold-duotone.svg"
                                        } else {
                                            "icons/solar-copy-bold-duotone.svg"
                                        }),
                                        Look::Copy,
                                        true,
                                        cx,
                                        move |this, cx| {
                                            if this.account_owner() != owner {
                                                return;
                                            }
                                            let Some(s) = this.settings.as_mut() else { return };
                                            if !s.account_options.family.data.as_ref().is_some_and(|v| {
                                                v["links"].as_array().is_some_and(|links| {
                                                    links
                                                        .iter()
                                                        .any(|link| link["invitation"].as_str() == Some(value.as_str()))
                                                })
                                            }) {
                                                return;
                                            }
                                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(value.clone()));
                                            let copied =
                                                cx.read_from_clipboard().and_then(|item| item.text()).as_deref()
                                                    == Some(value.as_str());
                                            s.account_options.family.copy_failed = !copied;
                                            s.account_options.family.copied = copied.then(|| value.clone());
                                            cx.notify();
                                        },
                                    )
                                }),
                        )
                        .when(state.copy_failed, |d| {
                            d.child(
                                note(tr("server.operationFailed"))
                                    .mt(px(8.))
                                    .text_color(Theme::text_danger()),
                            )
                        });
                }
            }
            if let Some(name) = member["name"].as_str().filter(|s| !s.trim().is_empty()) {
                let account = row()
                    .gap(px(12.))
                    .flex_1()
                    .flex_basis(px(192.))
                    .min_w_0()
                    .child(
                        div()
                            .size(px(44.))
                            .flex_none()
                            .text_size(px(18.))
                            .font(inter(FontWeight::SEMIBOLD))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(Theme::accent_subtle())
                            .text_color(Theme::accent_primary_text())
                            .child(SharedString::from(
                                name.chars().take(1).collect::<String>().to_uppercase(),
                            )),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                note(format!("@{name}"))
                                    .text_size(px(15.))
                                    .line_height(px(20.))
                                    .text_color(Theme::text_primary())
                                    .font(inter(FontWeight::SEMIBOLD))
                                    .truncate(),
                            )
                            .child(
                                note(tr(if child {
                                    "profileFamily.parent"
                                } else {
                                    "profileFamily.child"
                                }))
                                .line_height(px(16.))
                                .text_color(Theme::text_tertiary()),
                            ),
                    );
                let mut identity = row().gap(px(12.)).child(account);
                if confirmed {
                    identity = identity.child(label(
                        "profileFamily.connected",
                        "icons/solar-check-circle-bold-duotone.svg",
                        if Theme::is_dark() {
                            tw::emerald_400()
                        } else {
                            tw::emerald_700()
                        },
                    ));
                } else if child {
                    let expected = name.to_owned();
                    identity = identity.child(button(
                        format!("family-confirm-{id}"),
                        tr("profileFamily.confirm"),
                        Some("icons/solar-shield-check-bold.svg"),
                        Look::Primary,
                        ready,
                        cx,
                        move |this, cx| this.family_request(Some(FamilyChange::Confirm(expected.clone())), cx),
                    ));
                } else if parent {
                    identity = identity.child(label(
                        "profileFamily.pending",
                        "icons/solar-clock-circle-bold-duotone.svg",
                        if Theme::is_dark() {
                            tw::amber_400()
                        } else {
                            tw::amber_700()
                        },
                    ));
                }
                line = line.child(identity);
                if child && !confirmed {
                    line = line.child(
                        note(tr("profileFamily.review"))
                            .mt(px(12.))
                            .text_size(px(13.))
                            .line_height(px(20.)),
                    );
                }
            }
            line = line.child(div().h(px(16.)).flex_none());
            if let (true, Some(dm), Some(history)) = (
                confirmed,
                member["restrictDM"].as_bool(),
                member["hideActivity"].as_bool(),
            ) {
                for (kind, key, checked, setting) in [
                    ("dm", "profileFamily.restrictDM", dm, Restriction::DirectMessages(!dm)),
                    (
                        "history",
                        "profileFamily.hideActivity",
                        history,
                        Restriction::Activity(!history),
                    ),
                ] {
                    let toggle = IosSwitch::new(SharedString::from(format!("family-toggle-{kind}-{id}")), checked)
                        .disabled(!parent || !ready)
                        .on_toggle(cx.listener(move |this, _, _, cx| {
                            this.family_request(Some(FamilyChange::Restrict { child: id, setting }), cx);
                        }));
                    line = line.child(
                        permission(key, true)
                            .debug_selector(move || {
                                format!("family-{kind}-{id}-{}", if checked { "on" } else { "off" })
                            })
                            .child(
                                div()
                                    .debug_selector(move || format!("family-{kind}-{id}"))
                                    .child(toggle),
                            ),
                    );
                }
            }
            let removing = state.unlink == Some(id);
            let mut actions = row()
                .map(|d| if crate::i18n::rtl() { d.justify_start() } else { d.justify_end() })
                .border_t_1()
                .border_color(Theme::border_default())
                .pt(px(10.));
            if removing {
                actions = actions
                    .child(
                        note(tr(if child && confirmed {
                            "profileFamily.childUnlinkPrompt"
                        } else {
                            "profileFamily.unlinkPrompt"
                        }))
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .min_w_0()
                        .flex_1()
                        .flex_basis(px(192.)),
                    )
                    .child(button(
                        format!("family-cancel-{id}"),
                        tr("common.cancel"),
                        None,
                        Look::Ghost,
                        ready,
                        cx,
                        |this, cx| {
                            if let Some(state) = this.settings.as_mut() {
                                state.account_options.family.unlink = None;
                                cx.notify();
                            }
                        },
                    ));
            }
            let key = if removing {
                "common.confirm"
            } else if confirmed {
                "profileFamily.disconnect"
            } else {
                "profileFamily.cancelInvite"
            };
            let remove = div()
                .id(SharedString::from(format!("family-remove-{id}")))
                .debug_selector(move || format!("family-remove-{id}"))
                .px(px(10.))
                .min_h(px(32.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
                .when(removing, |d| d.bg(alpha(Theme::text_danger(), 0.10)))
                .when(!ready, |d| d.opacity(0.5))
                .child(icon(
                    "icons/solar-link-broken-bold-duotone.svg",
                    16.,
                    Theme::text_danger(),
                ))
                .when(ready, |d| {
                    d.cursor_pointer()
                        .tab_index(0)
                        .hover(|s| s.bg(alpha(Theme::text_danger(), 0.1)))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.family_request(Some(FamilyChange::Remove(id)), cx)),
                        )
                })
                .child(
                    note(tr(key))
                        .text_size(px(13.))
                        .font(inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_danger()),
                );
            section = section.child(line.child(actions.child(remove)));
        }
        if !linked {
            section = section.child(
                card()
                    .px(px(inset))
                    .pt(px(16.))
                    .pb(px(4.))
                    .gap(px(0.))
                    .child(heading("profileFamily.permissions").pb(px(4.)))
                    .child(permission("profileFamily.restrictDM", false))
                    .child(permission("profileFamily.hideActivity", false)),
            );
        }
        section
            .child(
                row()
                    .px(px(4.))
                    .gap(px(12.))
                    .items_start()
                    .justify_between()
                    .child(
                        row()
                            .flex_1()
                            .flex_basis(px(256.))
                            .min_w_0()
                            .items_start()
                            .child(
                                icon("icons/solar-lock-keyhole-bold-duotone.svg", 16., Theme::text_tertiary())
                                    .mt(px(2.)),
                            )
                            .child(
                                note(tr("profileFamily.notice"))
                                    .text_size(px(13.))
                                    .line_height(px(20.))
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(Theme::text_tertiary()),
                            ),
                    )
                    .child(refresh),
            )
            .into_any_element()
    }
}

fn row() -> gpui::Div {
    super::row().when(crate::i18n::rtl(), |d| d.flex_row_reverse().text_right())
}

fn loading() -> AnyElement {
    row()
        .justify_center()
        .py(px(64.))
        .child(jubbio_ui::spinner("family-loading", 16., Theme::text_tertiary()))
        .child(
            note(tr("common.loading"))
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(Theme::text_tertiary()),
        )
        .into_any_element()
}

fn card() -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(12.))
        .rounded(px(16.))
        .border_1()
        .border_color(Theme::border_default())
        .overflow_hidden()
        .when(crate::i18n::rtl(), |d| d.text_right())
        .bg(alpha(Theme::surface_raised(), 0.6))
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Primary,
    Secondary,
    Ghost,
    Copy,
    Reloading,
}

fn button(
    id: impl Into<SharedString>,
    text: impl Into<SharedString>,
    symbol: Option<&'static str>,
    look: Look,
    enabled: bool,
    cx: &mut Context<HomeView>,
    call: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
) -> AnyElement {
    let id = id.into();
    let primary = look == Look::Primary;
    let ink = match look {
        Look::Primary => Theme::text_on_accent(),
        Look::Secondary | Look::Copy => Theme::text_primary(),
        Look::Ghost | Look::Reloading => Theme::text_secondary(),
    };
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .flex_none()
        .min_h(px(if primary {
            40.
        } else if look == Look::Copy {
            36.
        } else {
            32.
        }))
        .px(px(
            if matches!(look, Look::Ghost | Look::Reloading) && symbol.is_some() {
                10.
            } else {
                12.
            },
        ))
        .rounded(px(if primary { 12. } else { 8. }))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(if primary || look == Look::Copy { 8. } else { 6. }))
        .text_size(px(
            if matches!(look, Look::Ghost | Look::Reloading) && symbol.is_some() {
                13.
            } else {
                14.
            },
        ))
        .line_height(px(20.))
        .font(inter(if primary {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        }))
        .text_color(ink)
        .when(primary, |d| d.bg(Theme::accent_primary()))
        .when(look == Look::Secondary, |d| d.bg(Theme::surface_overlay()))
        .when(look == Look::Copy, |d| d.bg(Theme::surface_raised()))
        .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
        .children(symbol.map(|path| {
            if look == Look::Reloading {
                jubbio_ui::spinning("family-refreshing", path, 16., ink).into_any_element()
            } else {
                icon(path, 16., ink).flex_none().into_any_element()
            }
        }))
        .child(text.into())
        .when(enabled, |d| {
            d.cursor_pointer()
                .tab_index(0)
                .hover(move |s| {
                    s.bg(if primary {
                        Theme::accent_primary_hover()
                    } else {
                        Theme::interactive_hover()
                    })
                })
                .on_click(cx.listener(move |this, _, _, cx| call(this, cx)))
        })
        .when(!enabled, |d| d.opacity(0.5))
        .into_any_element()
}

fn help(key: &'static str) -> gpui::Div {
    note(tr(key))
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(Theme::text_tertiary())
}

fn heading(key: &'static str) -> gpui::Div {
    note(tr(key))
        .text_size(px(14.))
        .line_height(px(20.))
        .font(inter(FontWeight::SEMIBOLD))
        .text_color(Theme::text_primary())
}

fn title(key: &'static str, symbol: &'static str) -> gpui::Div {
    row()
        .child(icon(symbol, 20., Theme::accent_primary_text()))
        .child(heading(key))
}

fn label(key: &'static str, symbol: &'static str, color: gpui::Rgba) -> gpui::Div {
    let pending = key == "profileFamily.pending";
    row()
        .gap(px(6.))
        .when(!pending, |d| {
            d.rounded(px(8.))
                .px(px(10.))
                .py(px(4.))
                .bg(if key == "profileFamily.connected" {
                    alpha(tw::emerald_500(), 0.1)
                } else {
                    Theme::accent_subtle()
                })
        })
        .child(icon(symbol, 16., color))
        .child(
            note(tr(key))
                .text_color(color)
                .line_height(px(if pending { 20. } else { 16. }))
                .text_size(px(if pending { 13. } else { 12. }))
                .font(inter(if pending {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::SEMIBOLD
                })),
        )
}

fn permission(key: &'static str, linked: bool) -> gpui::Div {
    let first = key == "profileFamily.restrictDM";
    let (symbol, color, tint) = if first {
        (
            "icons/solar-chat-round-dots-bold-duotone.svg",
            if Theme::is_dark() { tw::sky_400() } else { tw::sky_600() },
            tw::sky_500(),
        )
    } else {
        (
            "icons/solar-eye-closed-bold-duotone.svg",
            if Theme::is_dark() {
                tw::violet_400()
            } else {
                gpui::rgb(0x7c3aed)
            },
            tw::violet_500(),
        )
    };
    row()
        .py(px(12.))
        .gap(px(12.))
        .when(linked || !first, |d| {
            d.border_t_1().border_color(if first {
                Theme::border_default()
            } else {
                Theme::border_subtle()
            })
        })
        .child(
            div()
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .bg(alpha(tint, 0.1))
                .child(icon(symbol, 20., color)),
        )
        .child(
            note(tr(key))
                .text_size(px(13.))
                .line_height(px(20.))
                .font(inter(FontWeight::MEDIUM))
                .flex_1()
                .min_w_0(),
        )
}

fn banner(child: bool, parent: bool, linked: bool, width: f32) -> gpui::Div {
    // Use the same decoded input on every draw, including the initial frame
    // before asset-source lookups have completed.
    static ART: std::sync::LazyLock<std::sync::Arc<gpui::Image>> = std::sync::LazyLock::new(|| {
        std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../../assets/family-accounts.png").to_vec(),
        ))
    });
    let narrow = width < 512.;
    let rtl = crate::i18n::rtl();
    let side = (width * if narrow { 0.26 } else { 0.33 }).min(240.);
    let copy_width = (width - side - if narrow { 30. } else { 50. }).clamp(1., 448.);
    let mut body = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .py(px(if narrow { 20. } else { 24. }))
        .when(rtl, |d| d.items_end().text_right());
    if parent || child {
        body = body.child(
            row().w_full().mb(px(10.)).child(
                label(
                    if child {
                        "profileFamily.child"
                    } else {
                        "profileFamily.parent"
                    },
                    "icons/solar-users-group-two-rounded-bold-duotone.svg",
                    Theme::accent_primary_text(),
                )
                .child(
                    note(if child { "13–17" } else { "18+" })
                        .text_left()
                        .line_height(px(16.))
                        .font(inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::accent_primary_text()),
                ),
            ),
        );
    }
    body = body
        .child(
            heading(if linked {
                "profileFamily.manage"
            } else {
                "profileFamily.connect"
            })
            .text_size(px(if narrow { 20. } else { 24. }))
            .line_height(px(if narrow { 25. } else { 30. }))
            .w_full()
            .font(inter(FontWeight::BOLD)),
        )
        .child(
            note(tr("profileFamily.intro"))
                .mt(px(8.))
                .w(px(copy_width))
                .text_size(px(if narrow { 13. } else { 14. }))
                .line_height(px(20.)),
        );
    // Web rings: a bordered circle at 110% of the artwork column with a 22px
    // accent ring outside it, and a filled circle at 80%. The card clips them.
    let picture = side.min(192.);
    let badge = if narrow { 32. } else { 48. };
    let height = picture * 728. / 1040.;
    let circle = |diameter: f32| {
        div()
            .absolute()
            .left(px((side - diameter) / 2.))
            .top(px((height - diameter) / 2.))
            .size(px(diameter))
            .rounded_full()
    };
    let accent = Theme::accent_primary();
    let art = div()
        .relative()
        .flex_none()
        .w(px(side))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .child(
            circle(side * 1.1 + 44.)
                .border(px(22.))
                .border_color(Theme::accent_subtle()),
        )
        .child(circle(side * 1.1).border_1().border_color(alpha(accent, 0.15)))
        .child(circle(side * 0.8).bg(alpha(accent, 0.10)))
        .child(
            gpui::img(ART.clone())
                .w(px(picture))
                .h(px(height))
                .object_fit(gpui::ObjectFit::Contain),
        )
        .child(
            div()
                .absolute()
                .right(px(side * 0.12))
                .bottom(px(height * 0.09))
                .size(px(badge))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(accent)
                .child(icon(
                    "icons/solar-shield-check-bold.svg",
                    badge * 0.65,
                    Theme::text_on_accent(),
                )),
        );
    card()
        .flex_row()
        .min_h(px(160.))
        .gap(px(0.))
        .px(px(if narrow { 20. } else { 24. }))
        .when(narrow && rtl, |d| d.pl(px(8.)))
        .when(narrow && !rtl, |d| d.pr(px(8.)))
        .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
        .items_center()
        .overflow_hidden()
        .bg(Theme::surface_raised())
        .child(crate::ui::accent_light(false, rtl))
        .child(body)
        .child(art)
}

#[cfg(test)]
mod tests {
    use super::Family;

    #[test]
    fn family_only_background_reads_leave_actions_available_and_retain_the_error() {
        let mut state = Family {
            data: Some(serde_json::json!({"role":"parent","links":[]})),
            failure: Some("profileFamily.invalidCode"),
            ..Family::default()
        };
        state.start_request(false, true);
        assert!(state.reading && !state.pending);
        assert_eq!(state.failure, Some("profileFamily.invalidCode"));
        state.start_request(true, false);
        assert!(!state.reading && state.pending);
        assert_eq!(state.failure, None);
    }

    #[test]
    fn family_manual_refresh_locks_actions_even_with_cached_data() {
        let mut state = Family::default();
        state.start_request(false, true);
        assert!(state.pending && state.reading);
        state.data = Some(serde_json::json!({"role":"parent","links":[]}));
        state.failure = Some("profileFamily.loadError");
        state.start_request(false, false);
        assert!(state.pending && state.reading);
        assert!(state.data.is_some() && state.failure.is_none());
    }
}
