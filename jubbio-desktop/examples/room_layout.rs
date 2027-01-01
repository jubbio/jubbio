//! Fast, offline room layout check. Uses the same stage as the voice room.
//! cargo test --example room_layout
//! cargo run --example room_layout
#[path = "../src/voice/apps/stage.rs"]
mod stage;

use gpui::{div, prelude::*, px, rgb, App, Application, Context, Window, WindowOptions};

#[derive(Default)]
struct Room {
    selected: bool,
}

impl Render for Room {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let width = f32::from(size.width);
        let pill = |name: &'static str, width: f32, text: &'static str| {
            div()
                .id(name)
                .debug_selector(move || name.to_owned())
                .w(px(width))
                .h(px(40.))
                .flex()
                .justify_center()
                .items_center()
                .rounded_full()
                .bg(rgb(0x222226))
                .child(text)
        };
        let title = pill(
            "title",
            218.,
            if self.selected {
                "✓  Beyaz tahta"
            } else {
                "Beyaz tahta"
            },
        )
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x353539)))
        .on_click(cx.listener(|this, _, _, cx| {
            this.selected = !this.selected;
            cx.notify();
        }));
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .p(px(12.))
            .gap(px(12.))
            .child(title)
            .child(div().flex_1().w_full().rounded(px(16.)).bg(rgb(0x17171a)));
        stage::stage(
            (width, f32::from(size.height)),
            true,
            pill("people", if width < 820. { 152. } else { 260. }, "Tuval · 1 kişi").into_any_element(),
            pill("close", 40., "×").into_any_element(),
            body.into_any_element(),
        )
        .bg(rgb(0x0b0b0d))
        .text_color(rgb(0xffffff))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| cx.new(|_| Room::default()))
            .expect("open room layout");
        cx.activate(true);
    });
}

#[cfg(test)]
#[gpui::test]
fn toolbar_shares_space_without_losing_clicks(cx: &mut gpui::TestAppContext) {
    let (room, cx) = cx.add_window_view(|_, _| Room::default());
    for (index, width) in [1570., 820., 819., 661., 660., 380., 1120.].into_iter().enumerate() {
        // Resizing across the breakpoint also exercises the compact header.
        let height = if width < 700. { 390. } else { 540. };
        cx.simulate_resize(gpui::size(px(width), px(height)));
        cx.update(|window, app| {
            window.refresh();
            window.draw(app).clear();
        });
        let people = cx.debug_bounds("people").unwrap();
        let title = cx.debug_bounds("title").unwrap();
        let close = cx.debug_bounds("close").unwrap();
        if width > 660. {
            assert_eq!(people.center().y, title.center().y);
            assert_eq!(close.center().y, title.center().y);
            assert!(people.right() < title.left() && title.right() < close.left());
        } else {
            assert_eq!(people.center().y, px(27.));
            assert!(title.top() > people.bottom());
        }
        cx.simulate_click(title.center(), gpui::Modifiers::none());
        assert_eq!(room.read_with(cx, |r, _| r.selected), index % 2 == 0);
    }
}
