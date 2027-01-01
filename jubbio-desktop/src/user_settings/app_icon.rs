//! The icon belongs to this device and applies immediately. It does not alter
//! the account-wide appearance draft or require a server settings request.
use super::*;
use crate::os::app_icon::{self, Choice};
use std::{cell::OnceCell, sync::Arc};

fn preview(icon: Choice) -> Option<Arc<gpui::Image>> {
    thread_local! {
        static IMAGES: [OnceCell<Option<Arc<gpui::Image>>>; 4] = [const { OnceCell::new() }; 4];
    }
    IMAGES.with(|slots| {
        slots[icon as usize]
            .get_or_init(|| Some(Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, icon.png(96)?))))
            .clone()
    })
}

impl HomeView {
    pub(super) fn settings_app_icon(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = app_icon::current();
        let rtl = crate::i18n::rtl();
        let mut tiles = div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap(px(10.0))
            .when(rtl, |d| d.flex_row_reverse());
        for choice in Choice::ALL {
            let active = selected == choice;
            let label = match choice {
                Choice::Classic => "desktopIcon.classic",
                Choice::Violet => "desktopIcon.violet",
                Choice::Ocean => "desktopIcon.ocean",
                Choice::Coral => "desktopIcon.coral",
            };
            let caption = if active {
                Theme::accent_primary_text()
            } else {
                Theme::text_secondary()
            };
            tiles = tiles.child(
                div()
                    .id(("app-icon", choice as usize))
                    .w(px(108.0))
                    .flex_grow()
                    .px(px(8.0))
                    .py(px(12.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(9.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(if active {
                        Theme::accent_border()
                    } else {
                        Theme::border_default()
                    })
                    .bg(if active {
                        Theme::accent_subtle()
                    } else {
                        Theme::surface_raised()
                    })
                    .when(!active, |tile| {
                        tile.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                    })
                    .when_some(preview(choice), |tile, image| {
                        tile.debug_selector(move || format!("desktop-icon-{}", choice.id()))
                            .child(gpui::img(image).size(px(48.0)))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .when(rtl, |d| d.flex_row_reverse())
                            .text_center()
                            .whitespace_normal()
                            .gap(px(4.0))
                            .text_color(caption)
                            .text_size(px(13.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .when(active, |row| {
                                row.child(icon(crate::ui::action_icons::CHECK, 14.0, caption))
                            })
                            .child(tr(label)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if app_icon::current() == choice {
                            return;
                        }
                        if app_icon::select(choice).is_err() {
                            this.toast(
                                crate::auth::ToastKind::Error,
                                crate::i18n::tr("desktopIcon.failed"),
                                "",
                                cx,
                            );
                        }
                        cx.notify();
                    })),
            );
        }
        tiles.into_any_element()
    }
}
