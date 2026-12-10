//! Text field of the auth forms (`Field` in auth_controls.slint, web `AuthInput` / `PasswordInput`):
//! optional label with a required star, a 48px box with a leading icon, the editor, an eye toggle for
//! passwords, and the info / error line below.
use super::icon;
use crate::input::TextInput;
use crate::theme::{alpha, tw, Theme};
use gpui::{
    div, prelude::*, px, AnyElement, App, ElementId, Entity, IntoElement, MouseButton,
    SharedString, Window,
};

#[derive(IntoElement)]
pub struct Field {
    id: ElementId,
    input: Entity<TextInput>,
    label: Option<SharedString>,
    label_right: Option<AnyElement>,
    required: bool,
    icon: Option<&'static str>,
    error: Option<SharedString>,
    info: Option<SharedString>,
    box_h: f32,
    label_size: f32,
    label_color: Option<gpui::Rgba>,
    password: bool,
    borderless: bool,
    right: Option<AnyElement>,
}

impl Field {
    pub fn new(id: impl Into<ElementId>, input: &Entity<TextInput>) -> Self {
        Self {
            id: id.into(),
            input: input.clone(),
            label: None,
            label_right: None,
            required: false,
            icon: None,
            error: None,
            info: None,
            box_h: 48.0,
            label_size: 14.0,
            label_color: None,
            password: false,
            borderless: false,
            right: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Something right-aligned in the label row (the "forgot password" link).
    pub fn label_right(mut self, element: impl IntoElement) -> Self {
        self.label_right = Some(element.into_any_element());
        self
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn icon(mut self, path: &'static str) -> Self {
        self.icon = Some(path);
        self
    }

    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        let error: SharedString = error.into();
        if !error.is_empty() {
            self.error = Some(error);
        }
        self
    }

    pub fn info(mut self, info: impl Into<SharedString>) -> Self {
        let info: SharedString = info.into();
        if !info.is_empty() {
            self.info = Some(info);
        }
        self
    }


    pub fn box_height(mut self, height: f32) -> Self {
        self.box_h = height;
        self
    }

    /// For compound editors whose shared frame already supplies the border and focus ring.
    pub fn borderless(mut self) -> Self { self.borderless = true; self }

    pub fn label_size(mut self, size: f32) -> Self {
        self.label_size = size;
        self
    }

    /// Label colour when it is not the primary text (the web's `text-text-tertiary` profile labels).
    pub fn label_color(mut self, colour: gpui::Rgba) -> Self {
        self.label_color = Some(colour);
        self
    }

    /// Something at the right end of the box (an emoji button); the password eye takes that place when set.
    pub fn right(mut self, element: impl IntoElement) -> Self {
        self.right = Some(element.into_any_element());
        self
    }

    /// Password field: the input starts masked and gets the eye toggle.
    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }
}

impl RenderOnce for Field {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = self.input.read(cx).is_focused(window);
        let reveal = window.use_keyed_state((self.id.clone(), "reveal"), cx, |_, _| false);
        let revealed = *reveal.read(cx);
        let has_error = self.error.is_some();

        let input = self.input.clone();
        let focus_input = self.input.clone();
        let toggle_input = self.input.clone();
        let toggle_state = reveal.clone();

        let label_row = self.label.clone().map(|label| {
            div()
                .flex()
                .items_center()
                .child(
                    jubbio_ui::Label::new(label).into_div().text_size(px(self.label_size)).when_some(self.label_color, |l, c| l.text_color(c)),
                )
                .when(self.required, |row| {
                    row.child(
                        div()
                            .text_size(px(self.label_size))
                            .text_color(alpha(tw::red_500(), 0.9))
                            .child("*"),
                    )
                })
                .child(div().flex_1())
                .children(self.label_right)
        });

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(label_row)
            .child(
                jubbio_ui::Input::new(self.id.clone())
                    .height(self.box_h)
                    .focused(focused)
                    .invalid(has_error)
                    .when(self.input.read(cx).is_multiline(), |field| field.multiline())
                    .when(self.borderless, |field| field.borderless())
                    .when_some(self.icon, |field, path| field.icon(path))
                    .on_press(move |_, window, cx| {
                        focus_input.read(cx).focus(window);
                    })
                    .child(input)
                    .when_some(self.right.take().filter(|_| !self.password), |field, element| field.right(element))
                    .when(self.password, |field| {
                        field.right(
                            div()
                                .id((self.id.clone(), "eye"))
                                .flex_none()
                                .size(px(20.0))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(move |_, window, cx| {
                                    let next = !*toggle_state.read(cx);
                                    toggle_state.update(cx, |state, cx| {
                                        *state = next;
                                        cx.notify();
                                    });
                                    toggle_input.update(cx, |input, cx| input.set_masked(!next, cx));
                                    toggle_input.read(cx).focus(window);
                                })
                                .child(icon(
                                    if revealed {
                                        "icons/solar-eye-closed-bold-duotone.svg"
                                    } else {
                                        "icons/solar-eye-bold-duotone.svg"
                                    },
                                    20.0,
                                    Theme::muted_foreground(),
                                )),
                        )
                    }),
            )
            .children(self.info.filter(|_| !has_error).map(|info| {
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::muted_foreground())
                    .child(info)
            }))
            .children(self.error.map(|error| {
                div()
                    .text_size(px(14.0))
                    .text_color(Theme::destructive())
                    .child(error)
            }))
    }
}
