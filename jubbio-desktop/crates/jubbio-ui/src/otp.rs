//! OTP entry (web `InputOTP`): slots are 48px high, 48px wide for 6 digits or 40px for 8, adjacent,
//! the active slot has `ring-1 ring-ring`, a minus separates the halves. A transparent editor
//! (the [`OtpEditor`] implementor, usually the app's `TextInput`) lies over the slots and takes the
//! typing — the kit stays gpui-only, so the editor itself lives in the application.
use crate::icon;
use crate::theme::Theme;
use gpui::{div, prelude::*, px, App, Entity, FontWeight, IntoElement, MouseButton, Render, Window};

/// The editor an [`OtpInput`] types into. The application implements this for its text editor and
/// hands the entity to [`OtpInput::new`].
pub trait OtpEditor: Render {
    /// The digits typed so far.
    fn otp_text(&self) -> String;
    /// Whether the editor currently has keyboard focus (drives the active slot).
    fn otp_focused(&self, window: &Window) -> bool;
    /// Focus the editor (the slots capture the click otherwise).
    fn otp_focus(&self, window: &mut Window);
}

#[derive(IntoElement)]
pub struct OtpInput<E: OtpEditor> {
    input: Entity<E>,
    count: usize,
}

impl<E: OtpEditor + 'static> OtpInput<E> {
    pub fn new(input: &Entity<E>, count: usize) -> Self {
        Self {
            input: input.clone(),
            count,
        }
    }
}

impl<E: OtpEditor + 'static> RenderOnce for OtpInput<E> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let text: Vec<char> = self.input.read(cx).otp_text().chars().collect();
        let focused = self.input.read(cx).otp_focused(window);
        let slot_w = if self.count == 8 { 40.0 } else { 48.0 };
        let half = self.count / 2;
        let focus_input = self.input.clone();

        let mut row = div().flex().items_center();
        for index in 0..self.count {
            if index == half {
                row = row.child(
                    div()
                        .w(px(16.0))
                        .h(px(48.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/lucide-minus.svg", 16.0, Theme::text_tertiary())),
                );
            }
            let active = focused && text.len() == index;
            row = row.child(
                div()
                    .w(px(slot_w))
                    .h(px(48.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if text.len() == index { Theme::ring() } else { Theme::border_strong() })
                    .when(active, |slot| slot.border_2())
                    .text_size(px(20.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .children(text.get(index).map(|c| c.to_string())),
            );
        }

        div()
            .relative()
            .w(px(self.count as f32 * slot_w + 16.0))
            .h(px(48.0))
            .flex_none()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                focus_input.read(cx).otp_focus(window)
            })
            .child(row)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .opacity(0.0)
                    .child(self.input),
            )
    }
}
