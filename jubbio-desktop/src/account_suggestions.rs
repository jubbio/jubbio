//! Account-scoped settings and operator-enabled, explicitly confirmed offers.
//! Editors and summaries live only as long as their owning screen.
use crate::{home::HomeView, input::TextInput, theme::Theme};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString};
use reqwest::Method;
use serde_json::Value;

mod family;
mod identity;
mod model;
mod rewards;
mod year;
pub(crate) use identity::Identity;
use model::*;
pub(crate) use rewards::RewardUi;
pub(crate) use year::{drawing, BannerHover, Year};

#[derive(Default)]
pub(crate) struct AccountSettings {
    family: family::Family,
    trial: RewardUi,
}
impl HomeView {
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn bench_account_samples(&mut self, cx: &mut Context<Self>) {
        if self.bench.is_none() {
            return;
        }
        if let Ok(scene) = std::env::var("JUBBIO_BENCH_YEAR") {
            self.bench_year_story(&scene, cx);
        }
        let Ok(case) = std::env::var("JUBBIO_BENCH_ACCOUNT") else {
            return;
        };
        match case.as_str() {
            "device" | "device-error" => self.bench_device_alert(case == "device-error"),
            "qr" | "qr-viewed" | "qr-approved" | "qr-expired" | "qr-loading" => self.bench_login_qr(&case),
            "overlay-settings" => self.bench_overlay_settings(),
            "switcher" => self.bench_account_switcher(cx),
            "trial" | "rewards" | "rewards-loading" | "rewards-confirm" | "rewards-error" => {
                self.bench_offers(&case, cx)
            }
            "family" | "family-unlink" | "family-child" | "family-error" => self.bench_family(&case, cx),
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn clear_account_suggestions(&mut self) {
        if let Some(board) = self.home_dash.as_mut() {
            board.year = None;
        }
        if let Some(settings) = self.settings.as_mut() {
            settings.account_options = Default::default();
            settings.sharing = Default::default();
        }
        if let Some(tasks) = self.tasks.as_mut() {
            tasks.optional_rewards = Default::default();
        }
    }

    fn account_owner(&self) -> Option<Owner> {
        let id = self.data()?.me.id;
        (id > 0).then_some(Owner {
            id,
            generation: self.realtime.generation,
        })
    }
}

fn tr(key: &'static str) -> SharedString {
    crate::i18n::tr(key).into()
}

fn note(label: impl Into<SharedString>) -> gpui::Div {
    div()
        .min_w_0()
        .text_size(px(12.0))
        .text_color(Theme::text_secondary())
        .line_height(px(18.0))
        .whitespace_normal()
        .child(label.into())
}
fn row() -> gpui::Div {
    div().flex().flex_wrap().items_center().gap(px(8.0))
}
fn action(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    enabled: bool,
    cx: &mut Context<HomeView>,
    call: impl Fn(&mut HomeView, &mut Context<HomeView>) + 'static,
) -> AnyElement {
    let id = id.into();
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .rounded(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .text_size(px(12.0))
        .line_height(px(16.0))
        .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
        .text_color(if active {
            Theme::text_on_accent()
        } else {
            Theme::text_primary()
        })
        .bg(if active {
            Theme::accent_primary()
        } else {
            Theme::surface_overlay()
        })
        .child(label.into())
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.opacity(0.82))
                .on_click(cx.listener(move |this, _, _, cx| call(this, cx)))
        })
        .when(!enabled, |d| d.opacity(0.5))
        .into_any_element()
}

fn input(label: &'static str, max: usize, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let field = cx.new(|cx| TextInput::new(crate::i18n::tr(label), false, cx).with_max_len(max));
    cx.subscribe(&field, |_, _, _: &crate::input::Edited, cx| cx.notify())
        .detach();
    field
}
