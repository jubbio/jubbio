//! Start local restore alongside GPUI initialization. Only the final, validated
//! account gets a Session. A disk snapshot is never a gateway READY or resume.
mod cache;
#[cfg(test)]
mod tests;
mod view;

use crate::{
    home::{HomeData, HomeView, Load},
    session::{self, RestoreError},
    store,
};
use cache::Snapshot;
use gpui::{Context, Task};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const LOGO_DELAY: Duration = Duration::from_millis(850);
static EPOCH: AtomicU64 = AtomicU64::new(0);

enum Event {
    Account(store::Account),
    Cached(Box<Snapshot>),
    Moderation(Moderation),
    Finished(Result<Box<HomeData>, RestoreError>),
}

type Moderation = async_channel::Receiver<Result<crate::rest::moderation::ModerationStatus, crate::api::ApiError>>;

pub(crate) struct Restore {
    started: Instant,
    events: async_channel::Receiver<Event>,
}

pub(crate) fn restore(started: Instant) -> Restore {
    let (send, events) = async_channel::bounded(4);
    let _ = std::thread::Builder::new()
        .name("account-restore".into())
        .spawn(move || {
            crate::legacy_session::import_once();
            let result = session::restore_with(
                None,
                |base, account| {
                    let _ = send.try_send(Event::Account(account.clone()));
                    let (base, account, local) = (base.to_owned(), account.clone(), send.clone());
                    // An expensive disk read must not delay token refresh.
                    let _ = std::thread::Builder::new().name("startup-cache".into()).spawn(move || {
                        if let Some(snapshot) = Snapshot::load(&base, &account) {
                            let _ = local.try_send(Event::Cached(Box::new(snapshot)));
                        }
                    });
                },
                |api| {
                    // Both reads require the validated refresh. The socket still
                    // waits for the verified profile and the moderation decision.
                    let api = api.clone();
                    let (tx, rx) = async_channel::bounded(1);
                    if std::thread::Builder::new()
                        .name("startup-moderation".into())
                        .spawn(move || {
                            let _ = tx.try_send(crate::rest::moderation::get_moderation_status(&api));
                        })
                        .is_ok()
                    {
                        let _ = send.try_send(Event::Moderation(rx));
                    }
                },
            )
            .and_then(|(session, me)| crate::home::load_data(session, me))
            .map(Box::new);
            let _ = send.try_send(Event::Finished(result));
        });
    Restore { started, events }
}

#[derive(Default)]
pub(crate) struct Startup {
    account: Option<store::Account>,
    pub(crate) moderation: Option<Moderation>,
    preview: Option<Box<Snapshot>>,
    hydrated: bool,
    slow: bool,
    timer: Option<Task<()>>,
    save: Option<Task<()>>,
    enabled: bool,
    saved_once: bool,
    started: Option<Instant>,
    traced_frame: bool,
    selection: Option<crate::navigation::Route>,
}

impl Startup {
    pub fn enable(&mut self) {
        self.enabled = true;
    }

    pub fn reset(&mut self) {
        if self.enabled {
            EPOCH.fetch_add(1, Ordering::AcqRel);
        }
        *self = Self {
            enabled: self.enabled,
            ..Default::default()
        };
    }

    fn trace(&self, stage: &str) {
        if let Some(started) = self.started {
            if std::env::var_os("JUBBIO_TRACE_STARTUP").is_some() {
                eprintln!("startup {stage} {:.2} ms", started.elapsed().as_secs_f64() * 1000.);
            }
        }
    }

    pub fn first_frame(&mut self) {
        if !self.traced_frame {
            self.traced_frame = true;
            self.trace("first-render");
        }
    }
}

impl HomeView {
    pub(crate) fn start_restore(&mut self, restore: Restore, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        self.startup.moderation = None;
        self.delay_logo(restore.started, cx);
        // The gateway generation changes as soon as moderation finishes.
        // This launch ID spans both that transition and the parallel disk read.
        let started = restore.started;
        // Often the cache is already there before the first window render.
        while let Ok(event) = restore.events.try_recv() {
            if self.restore_event(event, cx) {
                return;
            }
        }
        cx.spawn(async move |this, cx| {
            while let Ok(event) = restore.events.recv().await {
                if this
                    .update(cx, |view, cx| {
                        view.startup.started != Some(started) || view.restore_event(event, cx)
                    })
                    .unwrap_or(true)
                {
                    return;
                }
            }
            let _ = this.update(cx, |view, cx| {
                if view.startup.started == Some(started) && matches!(view.load, Load::Loading) {
                    view.finish_load(
                        Err(RestoreError::Unavailable(crate::i18n::tr("auth.networkError").into())),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    fn restore_event(&mut self, event: Event, cx: &mut Context<Self>) -> bool {
        match event {
            Event::Account(account) => {
                if self
                    .startup
                    .preview
                    .as_ref()
                    .is_some_and(|s| s.me.id != account.user_id)
                {
                    self.startup.preview = None;
                    self.home_dash = None;
                    self.startup.selection = None;
                    self.invalidate_home_panes(cx);
                    cx.notify();
                }
                self.startup.account = Some(account);
                false
            }
            Event::Moderation(rx) => {
                self.startup.moderation = Some(rx);
                false
            }
            Event::Cached(snapshot) => {
                if self.startup.account.as_ref().is_some_and(|a| a.user_id != snapshot.me.id) {
                    return false;
                }
                if let Load::Ready(data) = &self.load {
                    // Fast /auth/me or a slow keyring. Never replace a live
                    // snapshot, newer profile, or subscription with disk data.
                    if !self.realtime.snapshot_ready
                        && !self.startup.hydrated
                        && !self.moderation_blocks_current_scope()
                        && data.me.id == snapshot.me.id
                    {
                        let subscription = self.stores.subscription.take();
                        let moderation = self.stores.moderation.take();
                        snapshot.install(self, None);
                        self.stores.subscription = subscription;
                        self.stores.moderation = moderation;
                        self.startup.hydrated = true;
                        self.merge_dm_pins();
                        self.merge_dm_notifications(cx);
                        self.invalidate_home_panes(cx);
                        self.startup.trace("cache-after-profile");
                        cx.notify();
                    }
                    return true;
                }
                if !matches!(self.load, Load::Loading | Load::Failed(_)) {
                    return true;
                }
                crate::theme::apply_settings(
                    &snapshot.me.settings,
                    crate::theme::system_is_light(cx.window_appearance()),
                );
                self.startup.preview = Some(snapshot);
                self.preview_initial_home(cx);
                self.invalidate_home_panes(cx);
                self.startup.trace("cache");
                cx.notify();
                matches!(self.load, Load::Failed(_))
            }
            Event::Finished(result) => {
                self.startup.trace("auth");
                self.finish_load(result.map(|data| *data), cx);
                self.startup.hydrated || matches!(self.load, Load::SignedOut)
            }
        }
    }

    pub(crate) fn adopt_cached_state(&mut self, data: &mut HomeData) {
        self.startup.account = None;
        if let Some(snapshot) = self.startup.preview.take().filter(|s| s.me.id == data.me.id) {
            snapshot.install(self, Some(data));
            self.startup.hydrated = true;
        } else {
            self.startup.selection = None;
        }
    }

    pub(crate) fn delay_logo(&mut self, started: Instant, cx: &mut Context<Self>) {
        self.startup.started = Some(started);
        self.startup.slow = false;
        let delay = LOGO_DELAY.saturating_sub(started.elapsed());
        self.startup.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |view, cx| {
                if !view.realtime.snapshot_ready && !view.startup_shell() && matches!(view.load, Load::Loading | Load::Ready(_)) {
                    view.startup.slow = true;
                    cx.notify();
                }
            });
        }));
    }

    pub(crate) fn startup_ready(&mut self, cx: &mut Context<Self>) {
        self.startup.trace("ready");
        // Replace the cached, read-only hit targets even if every row is unchanged.
        self.invalidate_home_panes(cx);
        self.startup.timer = None;
        self.startup.started = None;
        self.startup.hydrated = true;
        if !self.moderation_blocks_current_scope() {
            match self.startup.selection.take() {
                Some(crate::navigation::Route::Guild(id, _)) => {
                    if let Some(index) = self.data().and_then(|d| d.guilds.iter().position(|g| g.id == id)) {
                        self.select_by_user(Some(index), cx);
                    }
                }
                Some(crate::navigation::Route::Dm(id)) => {
                    if let Some(index) = self
                        .data()
                        .and_then(|d| d.dms.iter().position(|dm| dm.channel_id == id))
                    {
                        self.open_dm_by_user(index, cx);
                    }
                }
                _ => {}
            }
        }
        self.schedule_startup_save(cx);
    }

    pub(crate) fn schedule_startup_save(&mut self, cx: &mut Context<Self>) {
        if !self.startup.enabled || !self.realtime.snapshot_ready || self.startup.save.is_some() {
            return;
        }
        let delay = if self.startup.saved_once {
            Duration::from_secs(30)
        } else {
            Duration::from_millis(1200)
        };
        self.startup.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let Ok(Some((epoch, snapshot))) = this.update(cx, |view, _| {
                view.startup.save = None;
                if !view.realtime.snapshot_ready || view.moderation_blocks_current_scope() {
                    return None;
                }
                view.startup.saved_once = true;
                Snapshot::capture(view).map(|snapshot| (EPOCH.fetch_add(1, Ordering::AcqRel).wrapping_add(1), snapshot))
            }) else {
                return;
            };
            cx.background_executor()
                .spawn(async move {
                    snapshot.save(epoch);
                })
                .detach();
        }));
    }

    pub(crate) fn flush_startup(&mut self) {
        if !self.startup.enabled || !self.realtime.snapshot_ready || self.moderation_blocks_current_scope() {
            return;
        }
        self.startup.save = None;
        let epoch = EPOCH.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        if let Some(snapshot) = Snapshot::capture(self) {
            snapshot.save(epoch);
        }
        self.startup.enabled = false;
    }
}

// Preserve allocations of unchanged rows even when a snapshot moves them.
// The server supplies ordering and membership. A missing list never calls this.
pub(crate) fn reconcile<T: PartialEq, K: Eq + std::hash::Hash>(
    old: &mut Vec<T>,
    mut next: Vec<T>,
    key: impl Fn(&T) -> K,
) {
    if old.is_empty() {
        *old = next;
        return;
    }
    if old.len() == next.len() && old.iter().zip(&next).all(|(a, b)| a == b || key(a) == key(b)) {
        for (a, b) in old.iter_mut().zip(next) {
            if *a != b {
                *a = b;
            }
        }
        return;
    }
    let positions: HashMap<_, _> = next.iter().enumerate().map(|(i, row)| (key(row), i)).collect();
    for row in old.iter_mut() {
        if let Some(&i) = positions.get(&key(row)) {
            if *row == next[i] {
                std::mem::swap(row, &mut next[i]);
            }
        }
    }
    *old = next;
}
