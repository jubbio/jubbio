//! The batched requests of `nameStyleStore`: names ask for the style of their person while they are drawn; a short time
//! later everybody who is still unknown is fetched in one request (at most 100 ids), and the screen is drawn again.
use crate::home::HomeView;
use gpui::Context;
use std::time::Duration;

const BATCH_DELAY: Duration = Duration::from_millis(120);

impl HomeView {
    /// Called at the start of every frame: asks for the account's own style and, if no round is armed yet, arms one.
    pub(crate) fn name_style_pump(&mut self, cx: &mut Context<Self>) {
        if let Some(data) = self.data() {
            let me = data.me.id;
            super::with_book(|book| {
                book.effects.entry(me).or_insert_with(|| crate::profile_effects::Choices::from_names([
                    data.me.mini_background.as_deref(), data.me.avatar_effect.as_deref(), data.me.profile_effect.as_deref(),
                ]));
            });
            super::want(me);
        }
        if self.name_style_timer.is_some() {
            return;
        }
        self.name_style_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BATCH_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.name_style_timer = None;
                this.name_style_flush(cx);
            });
        }));
    }

    fn name_style_flush(&mut self, cx: &mut Context<Self>) {
        if self.data().is_none() {
            return;
        }
        self.flush_server_tags(cx);
        let batch = super::take_batch();
        if batch.is_empty() {
            return;
        }
        let asked = batch.clone();
        let generation = self.realtime.generation;
        let owner = self.me_id();
        self.run_in_background(
            move |api| crate::rest::name_style::get_batch(&api, &batch),
            move |this, result, cx| {
                if this.me_id() != owner || this.realtime.generation != generation {
                    if this.me_id() == owner { super::finish(&asked, None); }
                    return;
                }
                match &result {
                    Ok(answer) => {
                        super::receive_effects(&asked, &answer.effects);
                        super::finish(&asked, Some(&answer.styles));
                        this.invalidate_home_panes(cx);
                        // the settings page reads the same answer from the shared store
                        for id in &asked {
                            this.stores.set_name_style(*id, answer.styles.get(&id.to_string()).cloned());
                        }
                    }
                    Err(_) => super::finish(&asked, None),
                }
                cx.notify();
            },
            cx,
        );
        // more than one batch was waiting
        if super::has_pending() {
            self.name_style_timer = None;
        }
    }

    /// Forget everybody (sign-out, account switch).
    pub(crate) fn name_style_reset(&mut self) {
        super::reset();
        crate::server_tag::reset();
        self.tag_preview_request = None;
        self.tag_refresh = None;
        if self.guild_preview.as_ref().is_some_and(|p| p.tag_access.is_some()) { self.guild_preview = None; }
        self.name_style_timer = None;
    }
}
