use crate::theme::{alpha, inter, tw, Theme};
use crate::update_card_design as design;
use crate::{v_flex, SegmentedProgress};
use gpui::{div, img, prelude::*, px, Div, FontWeight, ObjectFit, SharedString};

/// The update panel used in the app and in the component gallery.
pub fn update_card(
    title: impl Into<SharedString>,
    version: Option<SharedString>,
    progress: Option<SegmentedProgress>,
    detail: Option<SharedString>,
) -> Div {
    v_flex()
        .w(px(design::WIDTH)).max_w_full()
        .pt(px(design::PAD_TOP)).pb(px(design::PAD_BOTTOM)).px(px(design::PAD_X))
        .items_center().rounded(px(design::RADIUS)).border_1()
        .border_color(alpha(tw::white(), design::BORDER_OPACITY)).bg(Theme::surface_raised())
        .child(img("icons/jubbio-logo-white.svg").size(px(design::LOGO_SIZE)).object_fit(ObjectFit::Contain))
        .child(div().mt(px(design::TITLE_GAP)).text_center().text_size(px(design::TITLE_SIZE))
            .line_height(px(design::TITLE_LINE)).font(inter(FontWeight::BOLD)).text_color(Theme::text_primary())
            .child(title.into()))
        .when_some(version, |card, version| card.child(div().mt(px(design::VERSION_GAP))
            .text_size(px(design::VERSION_SIZE)).line_height(px(design::VERSION_LINE))
            .text_color(Theme::text_tertiary()).child(version)))
        .when_some(progress, |card, progress| card.child(div().mt(px(design::ROW_GAP)).child(progress)))
        .when_some(detail, |card, detail| card.child(div().mt(px(design::ROW_GAP)).text_center()
            .text_size(px(design::DETAIL_SIZE)).line_height(px(design::DETAIL_LINE))
            .text_color(Theme::text_secondary()).child(detail)))
}
