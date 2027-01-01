//! Additional profile surfaces shared by direct messages, the full profile and settings.
//! Public responses never populate the private editor. Session changes clear in-flight views.
use crate::{home::HomeView, input::TextInput, profile_theme::Palette, theme::Theme};
use gpui::{AnyElement, Context, Entity, SharedString, div, prelude::*, px};
use reqwest::Method;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

mod cards;
mod editor;
mod history;
mod model;
mod sites;

pub(crate) use cards::ProfileSections;
pub(crate) use sites::PublicSite;

#[derive(Clone, Copy)]
pub(crate) enum ProfileSurface {
    Dm,
    Modal,
}

pub(crate) use editor::SharingEditor;
pub(crate) use model::{status_edit, review_access, valid_proof, ReviewAccess, ReviewTarget};
use model::*;

impl ReviewAccess {
    pub(crate) fn hint(self, at_limit: bool) -> String {
        let key = match self {
            Self::Wait(retry) => {
                let local = retry.with_timezone(&chrono::Local);
                let date = crate::dates::date_time(&local, crate::dates::DateStyle::Medium);
                return crate::i18n::format("profileShare.retryAfter", &[("date", &date)]);
            }
            Self::Email => "profileShare.emailNeeded",
            Self::Website if at_limit => "profileShare.linkLimit",
            Self::Website => "profileShare.websiteNeeded",
            Self::Ineligible => "profileShare.notEligible",
            Self::Active | Self::Ready => return String::new(),
        };
        crate::i18n::tr(key).to_owned()
    }
}

pub(crate) fn has_status(text: &str, emoji: &str) -> bool {
    model::status_present(text, emoji)
}

#[derive(Default)]
pub(crate) struct ProfileSuggestions {
    cards: HashMap<i64, cards::Slot>,
    reported: Option<(i64, &'static str, String)>,
    revision: u64,
    history_revision: u64,
}

impl ProfileSuggestions {
    pub(crate) fn reset_views(&mut self) {
        self.cards.clear();
        self.reported = None;
        self.history_revision = self.history_revision.wrapping_add(1);
    }
    fn next(&mut self) -> u64 {
        self.revision = self.revision.wrapping_add(1);
        self.revision
    }
}

fn tr(key: &'static str) -> SharedString {
    crate::i18n::tr(key).into()
}

fn provider_label(index: usize) -> &'static str {
    match PROVIDERS[index] {
        "website" => crate::i18n::tr("profileShare.website"),
        "x" => "X",
        "instagram" => "Instagram",
        "tiktok" => "TikTok",
        "samsung" => "Samsung",
        "hoyoverse" => "HoYoverse",
        "shopify" => "Shopify",
        "bionluk" => "Bionluk",
        _ => "",
    }
}

fn control(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let id = id.into();
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .flex_none()
        .rounded(px(7.0))
        .px(px(10.0))
        .py(px(6.0))
        .text_size(px(12.0))
        .line_height(px(18.0))
        .bg(if active {
            Theme::accent_primary()
        } else {
            Theme::surface_overlay()
        })
        .text_color(if active {
            Theme::text_on_accent()
        } else {
            Theme::text_primary()
        })
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.84)))
        .when(!enabled, |d| d.opacity(0.5))
        .child(label.into())
}

impl HomeView {
    pub(crate) fn commit_profile_status_draft(
        &mut self, input: &Entity<TextInput>, emoji: &str, cx: &mut Context<Self>,
    ) -> bool {
        let had_status = crate::profile_store::has_status_text(self.self_custom_status().as_ref());
        match status_change(input.read(cx).text(), emoji, had_status) {
            Some(StatusChange::Save(text, icon)) => self.commit_self_custom_status(Some((text, icon)), cx),
            Some(StatusChange::Clear) => self.commit_self_custom_status(None, cx),
            None => false,
        }
    }

    fn profile_online(&self) -> bool {
        self.realtime.snapshot_ready && self.realtime.status == crate::gateway::ConnectionStatus::Connected
    }
}

#[cfg(debug_assertions)]
mod bench;
