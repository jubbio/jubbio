//! Jubbio UI kit: the GPUI twins of the web app's `src/components/ui/*` and `src/components/shared/*`.
//!
//! One Rust component per React file, with the same variant / size names and the metrics of its class
//! string. Every colour comes from [`theme`]; views never hold a colour literal.
//!
//! ```ignore
//! use jubbio_ui::prelude::*;
//!
//! v_flex().gap(px(12.0))
//!     .child(Button::new("save", "Save").on_click(cx.listener(|this, _, _, cx| this.save(cx))))
//!     .child(Button::new("cancel", "Cancel").variant(ButtonVariant::Outline).size(ButtonSize::Sm))
//!     .child(Checkbox::new("agree", self.agree).on_change(cx.listener(|this, on: &bool, _, cx| {
//!         this.agree = *on;
//!         cx.notify();
//!     })))
//! ```
//!
//! Conventions
//! * a component is a `#[derive(IntoElement)]` builder: `X::new(id, …)`, chained options, `on_*` callbacks;
//! * values are controlled: the view owns `checked` / `value` / `selected` and updates it in the callback
//!   (callbacks take `&T, &mut Window, &mut App`, so `cx.listener(..)` fits directly);
//! * transient state (hover, open, drag) is kept by the component under its `id`;
//! * a window calls [`init`] once and wraps its content in [`root`], which draws the shared tooltip and
//!   the scrollbar drag layer.
//!
//! Run the gallery with `cargo run -p jubbio-ui --example gallery`.
//!
//! | React | here |
//! |---|---|
//! | `ui/button.tsx` | [`Button`], [`IconButton`] |
//! | `ui/submit-button.tsx` | [`Btn`] |
//! | `ui/badge.tsx` | [`Badge`] |
//! | settings section heads | [`SectionHeader`] |
//! | `ui/input.tsx`, `ui/textarea.tsx` | [`Input`], [`Textarea`] (the chrome; the editor is a child) |
//! | `ui/label.tsx`, `ui/separator.tsx` | [`Label`], [`Separator`] |
//! | `ui/checkbox.tsx`, `ui/switch.tsx`, `ui/slider.tsx` | [`Checkbox`], [`Switch`], [`Slider`] |
//! | `ui/tabs.tsx`, `ui/select.tsx` | [`Tabs`], [`Select`] |
//! | `ui/card.tsx`, `ui/avatar.tsx` | [`card`] & co., [`Avatar`] |
//! | `ui/dialog.tsx`, `ui/popover.tsx` | [`Dialog`], [`popover()`] |
//! | `shared/SimpleTooltip.tsx` | [`SimpleTooltip`] |
//! | `shared/Kbd.tsx`, `shared/EmptyState.tsx` | [`Kbd`], [`EmptyState`], [`ErrorState`], [`page_loader`] |
pub mod anchor;
pub mod app_tour;
pub mod segmented_progress;
mod update_card_design;
mod update_card;
pub mod release_notes;
pub mod assets;
pub mod avatar;
pub mod badge;
pub mod button;
pub mod calendar;
pub mod card;
pub mod carousel;
pub mod checkbox;
pub mod choice_group;
pub mod color_picker;
pub mod confirm;
pub mod danger_button;
pub mod dialog;
pub mod empty_state;
pub mod failed_message_notice;
pub mod field_surface;
pub mod focus;
pub mod gif;
pub mod frozen;
pub mod hover_card;
pub mod input;
pub mod jubit_icon;
pub mod kbd;
pub mod label;
pub mod link;
pub mod loading_spinner;
pub mod menu;
pub mod notification;
pub mod otp;
pub mod resizable;
pub mod occluder;
pub mod pagination;
pub mod popover;
pub mod presence;
pub mod scroll_cull;
pub mod scrollbar;
pub mod select;
pub mod setting_panel;
pub mod permission_manager;
pub use permission_manager::PermissionManager;
pub mod raised;
pub mod section_header;
pub mod separator;
pub mod sheet;
pub mod slider;
pub mod sticky;
pub mod style;
pub mod submit_button;
pub mod switch;
pub mod switch_card;
pub mod tab_pill;
pub mod table;
pub mod tabs;
pub mod theme;
pub mod toast;
pub mod tooltip;
pub mod unread_badge;
pub mod visibility_switch;

pub use app_tour::{AppTour, TourAction, TourLabels, TourStep, TourTarget};
pub use segmented_progress::SegmentedProgress;
pub use update_card::update_card;
pub use release_notes::{ReleaseItem, ReleaseKind, ReleaseLabels, ReleaseList, ReleaseRow, ReleaseTimeline};
pub use avatar::Avatar;
pub use badge::{Badge, BadgeVariant};
mod brand;
pub use brand::jubbio_wordmark;
pub use button::{Button, ButtonSize, ButtonVariant, IconButton};
pub use calendar::{month_grid, Calendar, CalendarCell, CalendarDate, days_in_month, weekday_monday};
pub use otp::{OtpEditor, OtpInput};
pub use card::{card, card_content, card_description, card_footer, card_header, card_title};
pub use carousel::Carousel;
pub use checkbox::Checkbox;
pub use choice_group::{choice_preview, Choice, ChoiceArt, ChoiceGroup, ChoiceStyle};
pub use confirm::ConfirmDialog;
pub use frozen::Frozen;
pub use hover_card::{HoverAlign, HoverCard, HoverSide, HoverTone};
pub use jubit_icon::JubitIcon;
pub use loading_spinner::LoadingSpinner;
pub use menu::{Menu, MenuEntry, MenuEvent, MenuSlider};
pub use notification::{
    MessageNotificationToast, NotificationContainer, NotificationItem, NotificationKind,
    PageProgressBar,
};
mod desktop_notification;
pub use desktop_notification::{DesktopNotification, DesktopNotificationPopup};
pub use dialog::{Dialog, DialogButton};
pub use empty_state::{page_loader, EmptyState, ErrorState};
pub use failed_message_notice::FailedMessageNotice;
pub use gif::GifHover;
pub use input::{Input, Textarea};
pub use kbd::Kbd;
pub use label::Label;
pub use link::Link;
pub use pagination::{page_items, Pagination};
pub use raised::{chip_bg, raised_active_bg, raised_edge, raised_fill, raised_ghost_hover_bg, raised_hover_bg};
pub use popover::{popover, Popover};
pub use scrollbar::{scrollbar, ScrollMetrics, ScrollTarget};
pub use select::{Select, SelectLeading};
pub use setting_panel::SettingPanelLayout;
pub use section_header::SectionHeader;
pub use separator::Separator;
pub use sheet::{drawer_handle, sheet_description, sheet_footer, sheet_header, sheet_title, Sheet, SheetSide};
pub use slider::Slider;
pub use color_picker::{hsv_to_hex, hsv_to_rgb, rgb_to_hsv, ColorPicker, Hsv};
pub use style::{h_flex, ring, v_flex, StyledExt};
pub use submit_button::{Btn, BtnKind};
pub use switch::{IosSwitch, Switch, SwitchSize};
pub use switch_card::SwitchCard;
pub use danger_button::DangerButton;
pub use table::{table_caption, table_footer, Table, TableCell, TableHead, TableRow};
pub use tabs::Tabs;
pub use toast::{Toast, ToastHost, ToastKind, ToastPosition};
pub use tooltip::{Side, SimpleTooltip};
pub use unread_badge::{ChannelUnreadIndicator, GuildUnreadIndicator, UnreadBadge, UnreadBadgeSize};
pub use visibility_switch::{VisibilitySwitch, VisibilityVariant};

use gpui::{
    div, prelude::*, px, svg, App, Div, FontWeight, Hsla, Pixels, SharedString, Svg, Window,
};
use std::{borrow::Cow, time::Duration};

/// Everything a view needs: the components, the tokens and the GPUI basics.
pub mod prelude {
    pub use crate::theme::{alpha, inter, radius, text, tw, Theme, ThemeKind};
    pub use crate::{
        card, card_content, card_description, card_footer, card_header, card_title, h_flex, icon, page_loader,
        popover, ring, scrollbar, spinner, v_flex, AppTour, Avatar, Badge, BadgeVariant, Btn, BtnKind, Button, ButtonSize,
        ButtonVariant, Calendar, CalendarDate, Carousel, ChannelUnreadIndicator, Checkbox, ConfirmDialog, Dialog,
        DialogButton, EmptyState, ErrorState, GuildUnreadIndicator, HoverAlign, HoverCard, HoverSide, HoverTone, IconButton, Input, JubitIcon, Kbd,
        Label, Link, LoadingSpinner, Menu, MenuEntry, MenuEvent, MenuSlider, MessageNotificationToast, NotificationContainer,
        NotificationItem, NotificationKind, PageProgressBar, Pagination, ScrollMetrics, ScrollTarget, Select,
        SectionHeader, Separator, Sheet,
        SheetSide, Side, SimpleTooltip, Slider, StyledExt, Switch, SwitchSize, Table, TableCell, TableHead,
        TableRow, Tabs, Textarea, Toast, ToastHost, ToastKind, ToastPosition, TourAction, TourLabels, TourStep, TourTarget, UnreadBadge, UnreadBadgeSize,
        VisibilitySwitch, VisibilityVariant,
    };
    pub use gpui::{div, prelude::*, px, App, Context, Entity, FontWeight, SharedString, Window};
}

/// Once per application: registers Inter (the font every component asks for) and the kit's keys.
pub fn init(cx: &mut App) {
    // Raised borders follow the theme: register the starting theme's border colours.
    theme::Theme::sync_raised_borders();
    // macOS (CoreText) cannot pick a weight on a variable font, so bold text came out thin there: it gets one
    // static file per weight instead. Windows and Linux keep the variable files.
    #[cfg(target_os = "macos")]
    let fonts = vec![
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-Light.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-ExtraBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-Black.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-Italic.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-MediumItalic.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-SemiBoldItalic.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/static/Inter-BoldItalic.ttf").as_slice()),
    ];
    #[cfg(not(target_os = "macos"))]
    let fonts = vec![
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/Inter-Variable.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/inter/Inter-Variable-Italic.ttf").as_slice()),
    ];
    cx.text_system().add_fonts(fonts).expect("failed to load Inter font");
    bind_keys(cx);
}

/// Key bindings shared by the kit: Tab / Shift+Tab.
pub fn bind_keys(cx: &mut App) {
    focus::bind_keys(cx);
}

/// The window root: base surface, default text style, and above `content` the layers the components
/// rely on (scrollbar drags, the shared tooltip). Call it from the root view's `render`.
pub fn root(window: &Window, content: impl IntoElement) -> Div {
    // Built before the content renders, like the application root does.
    let tooltip = tooltip::layer(window);
    div()
        .relative()
        .size_full()
        .bg(theme::Theme::surface_base())
        .text_color(theme::Theme::text_primary())
        .text_size(px(theme::text::SM))
        .font(theme::inter(FontWeight::NORMAL))
        .child(content)
        .child(scrollbar::drag_guard())
        .children(tooltip)
}

/// A monochrome (alpha mask) icon from `assets/icons`, tinted like Slint's `colorize`.
pub fn icon(path: &'static str, size: f32, color: impl Into<Hsla>) -> Svg {
    svg().path(path).size(px(size)).flex_none().text_color(color)
}

/// The spinner of the loading buttons: `icons/spinner.svg` turning once per second.
pub fn spinner(id: impl Into<SharedString>, size: f32, color: impl Into<Hsla>) -> impl gpui::IntoElement {
    spinning(id, "icons/spinner.svg", size, color)
}

/// Any icon turning once per second (`animate-spin`).
pub fn spinning(
    id: impl Into<SharedString>,
    path: &'static str,
    size: f32,
    color: impl Into<Hsla>,
) -> impl gpui::IntoElement {
    let id: SharedString = id.into();
    gpui::paint_animation(
        gpui::ElementId::Name(id),
        icon(path, size, color),
        gpui::PaintAnimation::Spin(Duration::from_millis(1000)),
    )
}

/// `px()` on an f32 without the import.
pub fn p(value: f32) -> Pixels {
    px(value)
}
