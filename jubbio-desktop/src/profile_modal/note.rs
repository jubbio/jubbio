//! Friend-note editor: stable geometry, request-scoped data and a reversible disclosure.
use super::*;

impl HomeView {
    pub(crate) fn open_profile_note(&mut self, cx: &mut Context<Self>) {
        let Some((user_id, instance)) = self.pm_prepare_note(cx) else {
            return;
        };
        let Some(state) = self.profile_modal.as_mut() else {
            return;
        };
        state.note.open(Instant::now());
        if !state.note.requested && !state.note.busy {
            self.pm_load_note(user_id, instance, cx);
        }
        cx.notify();
    }

    fn pm_prepare_note(&mut self, cx: &mut Context<Self>) -> Option<(i64, u64)> {
        let (user_id, instance, missing) = self
            .profile_modal
            .as_ref()
            .map(|s| (s.user_id, s.instance, s.note_input.is_none()))?;
        if !self.data().is_some_and(|data| {
            data.me.id != user_id && data.friends.iter().any(|f| f.friend_id == user_id && !f.is_blocked)
        }) {
            return None;
        }
        if missing {
            let input = self.pm_note_input(user_id, instance, cx);
            self.profile_modal.as_mut()?.note_input = Some(input);
        }
        Some((user_id, instance))
    }
    pub(super) fn pm_note_input(&mut self, user_id: i64, instance: u64, cx: &mut Context<Self>) -> Entity<TextInput> {
        let input = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("profileModal.notePlaceholder"), false, cx)
                .with_max_len(190)
                .with_text_size(13.0)
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&input, move |this: &mut Self, input, _: &Edited, cx| {
            if let Some(state) = this
                .profile_modal
                .as_mut()
                .filter(|s| s.user_id == user_id && s.instance == instance)
            {
                state.note.edit(input.read(cx).text());
                cx.notify();
            }
        })
        .detach();
        input
    }

    pub(super) fn pm_toggle_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((user_id, instance)) = self.pm_prepare_note(cx) else {
            return;
        };
        let Some(state) = self.profile_modal.as_mut() else {
            return;
        };
        state.note.toggle(Instant::now());
        let load = state.note.is_open() && !state.note.requested && !state.note.busy;
        if !state.note.is_open() {
            window.focus(&self.focus_handle);
        }
        if load {
            self.pm_load_note(user_id, instance, cx);
        }
        cx.notify();
    }

    fn pm_load_note(&mut self, user_id: i64, instance: u64, cx: &mut Context<Self>) {
        let Some(state) = self.profile_modal.as_mut().filter(|state| state.instance == instance && state.user_id == user_id && !state.note.busy) else { return; };
        state.note.requested = true;
        self.ensure_profile_sections(user_id, vec![crate::profile_store::Section::Note], cx);
    }

    fn pm_save_note(&mut self, user_id: i64, instance: u64, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return; };
        let generation = self.realtime.generation;
        let Some(state) = self.profile_modal.as_mut().filter(|s| s.user_id == user_id && s.instance == instance && !s.note.busy) else { return; };
        let text = state.note.text.trim().to_owned();
        if !(5..=190).contains(&text.chars().count()) || text.len() > 760 { return; }
        let revision = state.note.begin_write();
        let submitted = text.clone();
        let work = cx.background_spawn(async move {
            AppApi::for_session(session, 0).and_then(|api| crate::rest::friends::save_friend_note(&api, user_id, &text))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                if let Some(state) = this.profile_modal.as_mut().filter(|s| s.user_id == user_id && s.instance == instance) {
                    if result.is_ok() { state.note.saved(revision); } else { state.note.busy = false; }
                }
                if result.is_ok() { this.stores.profiles.save_note(user_id, Some(submitted)); }
                this.sync_profile_views(user_id, cx);
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn pm_delete_note(&mut self, user_id: i64, instance: u64, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return; };
        let generation = self.realtime.generation;
        let Some(state) = self.profile_modal.as_mut().filter(|s| s.user_id == user_id && s.instance == instance && !s.note.busy) else { return; };
        let revision = state.note.begin_write();
        let work = cx.background_spawn(async move {
            AppApi::for_session(session, 0).and_then(|api| crate::rest::friends::delete_friend_note(&api, user_id))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation { return; }
                if let Some(state) = this.profile_modal.as_mut().filter(|s| s.user_id == user_id && s.instance == instance) {
                    if result.is_ok() {
                        if state.note.deleted(revision) {
                            if let Some(input) = state.note_input.clone() { input.update(cx, |input, cx| input.clear(cx)); }
                        }
                    } else { state.note.busy = false; }
                }
                if result.is_ok() { this.stores.profiles.save_note(user_id, None); }
                this.sync_profile_views(user_id, cx);
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    /// The friend-note editor (React's note card): toggled by the note icon next to the name.
    pub(super) fn pm_note_editor(
        &mut self,
        palette: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        let state = self.profile_modal.as_ref()?;
        if !state.note.visible(now) {
            return None;
        }
        let input = state.note_input.clone()?;
        let (fraction, animating, text, saved, busy, user_id, instance) = (
            state.note.fraction(now),
            state.note.animating(now),
            state.note.text.clone(),
            state.note.saved,
            state.note.busy,
            state.user_id,
            state.instance,
        );
        if animating {
            window.on_next_frame(|window, _| window.refresh());
        }
        let count = text.chars().count();
        let valid = (5..=190).contains(&count) && text.len() <= 760 && !busy;
        let accent = palette.accent_text();
        // The input is created when the modal opens, before the per-user theme is resolved; the
        // note surface owns its colours (React `--text-secondary` / `--text-muted` on the gradient).
        input.update(cx, |input, _| {
            input.set_colors(palette.secondary(), palette.muted());
        });
        // React's note textarea has `autoFocus`; focus it on the first render after it opens.
        if self.profile_modal.as_ref().is_some_and(|state| state.note.focus) {
            input.update(cx, |input, _| input.focus(window));
            if let Some(state) = self.profile_modal.as_mut() {
                state.note.focus = false;
            }
        }
        let focused = input.read(cx).is_focused(window);

        let mut actions = div().h(px(20.0)).flex_none().flex().items_center().gap(px(8.0)).child(
            div()
                .id("pm-note-cancel")
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(palette.muted())
                .hover(|d| d.text_color(palette.secondary()))
                .cursor_pointer()
                .child(SharedString::from(crate::i18n::tr("profileModal.cancel")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(state) = this.profile_modal.as_mut().filter(|s| s.instance == instance) {
                        state.note.close(Instant::now());
                        window.focus(&this.focus_handle);
                    }
                    cx.notify();
                })),
        );
        if saved {
            actions = actions.child(
                div()
                    .id("pm-note-delete")
                    .text_size(px(13.0))
                    .line_height(px(20.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(tw::red_400())
                    .hover(|d| d.text_color(tw::red_300()))
                    .opacity(if busy { 0.5 } else { 1.0 })
                    .when(!busy, |d| d.cursor_pointer())
                    .child(SharedString::from(crate::i18n::tr("profileModal.delete")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.profile_modal.as_ref().is_some_and(|s| s.note.busy) {
                            this.pm_delete_note(user_id, instance, cx);
                        }
                    })),
            );
        }
        actions = actions.child(
            div()
                .id("pm-note-save")
                .text_size(px(13.0))
                .line_height(px(20.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(accent)
                .opacity(if valid { 1.0 } else { 0.3 })
                .when(valid, |d| d.cursor_pointer())
                .child(SharedString::from(crate::i18n::tr("profileModal.save")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let ok = this.profile_modal.as_ref().is_some_and(|s| {
                        let count = s.note.text.chars().count();
                        (5..=190).contains(&count) && s.note.text.len() <= 760 && !s.note.busy
                    });
                    if ok {
                        this.pm_save_note(user_id, instance, cx);
                    }
                })),
        );

        let panel = div()
            .relative()
            .w_full()
            .h(px(note_state::PANEL_HEIGHT))
            .flex_none()
            .px(px(20.0))
            .pt(px(4.0))
            .pb(px(12.0))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .h(px(20.0))
                            .flex_none()
                            .mb(px(8.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(icon("icons/solar-file-text-bold-duotone.svg", 14.0, palette.muted()))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .line_height(px(20.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(palette.tertiary())
                                            .child(SharedString::from(crate::i18n::tr("profileModal.note"))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(20.0))
                                    .text_color(palette.muted())
                                    .child(SharedString::from(crate::i18n::tr("profileModal.noteOnlyYou"))),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .h(px(64.0))
                            .flex_none()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(if focused {
                                alpha(palette.accent(), 0.3)
                            } else {
                                palette.line_soft
                            })
                            .bg(alpha(palette.inset, 0.3))
                            .text_size(px(13.0))
                            .line_height(px(20.0))
                            .text_color(palette.secondary())
                            .child(input),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .h(px(20.0))
                            .flex_none()
                            .mt(px(4.0))
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                    .text_color(if count > 0 && count < 5 {
                                        tw::red_400()
                                    } else {
                                        palette.muted()
                                    })
                                    .child(SharedString::from(format!("{count}/190"))),
                            )
                            .child(actions),
                    ),
            );

        let mut clip = div()
            .relative()
            .w_full()
            .flex_none()
            .h(px((note_state::PANEL_HEIGHT * fraction).round()))
            .overflow_hidden()
            .child(panel);
        if !animating
            && self
                .profile_modal
                .as_ref()
                .is_some_and(|s| s.note.reveal && s.note.is_open())
        {
            let weak = cx.entity().downgrade();
            clip = clip.child(
                gpui::canvas(
                    move |bounds, window, _| {
                        window.on_next_frame(move |window, cx| {
                            let _ = weak.update(cx, |this, _| {
                                let Some(state) = this
                                    .profile_modal
                                    .as_mut()
                                    .filter(|s| s.instance == instance && s.note.is_open())
                                else {
                                    return;
                                };
                                state.note.reveal = false;
                                let viewport = state.left_scroll.bounds();
                                let mut offset = state.left_scroll.offset();
                                if bounds.bottom() > viewport.bottom() {
                                    offset.y -= bounds.bottom() - viewport.bottom();
                                } else if bounds.top() < viewport.top() {
                                    offset.y += viewport.top() - bounds.top();
                                }
                                state.left_scroll.set_offset(offset);
                            });
                            window.refresh();
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
        Some(clip.into_any_element())
    }
}
