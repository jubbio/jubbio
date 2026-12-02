//! Offline native smoke test: GIFs + spinner + pulse + typing dots over static UI.
//! Prints root-render/full-draw counts per second and exits after 30 seconds.
//! `cargo run -p jubbio-ui --example animation_isolation --offline`
use gpui::{
    App, Application, Bounds, Context, Render, TitlebarOptions, Window, WindowBounds, WindowOptions, div, img,
    prelude::*, px, size,
};
use jubbio_ui::{assets::Assets, theme::Theme};
use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

struct Demo {
    renders: Rc<Cell<u64>>,
    gif: PathBuf,
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        div()
            .size_full()
            .flex()
            .gap(px(24.0))
            .p(px(24.0))
            .bg(Theme::surface_base())
            .text_color(Theme::text_primary())
            .child(
                div()
                    .w(px(240.0))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child("Static content")
                    .children((0..18).map(|index| {
                        div()
                            .h(px(24.0))
                            .rounded(px(4.0))
                            .bg(Theme::surface_raised())
                            .child(format!("Row {}", index + 1))
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child("GIF and decorative animation isolation")
                    .child(div().flex().gap(px(12.0)).children((0..3usize).map(|index| {
                        img(self.gif.clone())
                            .id(("fixture-gif", index))
                            .size(px(128.0))
                            .rounded(px(8.0))
                    })))
                    .child(jubbio_ui::spinner("fixture-spinner", 32.0, Theme::accent_primary()))
                    .child(gpui::paint_animation(
                        "fixture-pulse",
                        div().w_full().h(px(40.0)).rounded(px(8.0)).bg(Theme::surface_overlay()),
                        gpui::PaintAnimation::Pulse {
                            duration: Duration::from_secs(2),
                            min_opacity: 0.5,
                        },
                    ))
                    .child(div().flex().gap(px(6.0)).children((0..3usize).map(|index| {
                        gpui::paint_animation(
                            ("fixture-dot", index),
                            div().size(px(8.0)).rounded_full().bg(Theme::text_muted()),
                            gpui::PaintAnimation::Bounce {
                                duration: Duration::from_secs(1),
                                height: 3.0,
                                phase: (2 - index) as f32 * 0.15,
                            },
                        )
                    }))),
            )
    }
}
fn main() {
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        jubbio_ui::init(cx);
        let renders = Rc::new(Cell::new(0));
        let count = renders.clone();
        let bounds = Bounds::centered(None, size(px(920.0), px(640.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Animation isolation".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|_| Demo {
                    renders,
                    gif: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../vendor/gpui/examples/image/black-cat-typing.gif"),
                })
            },
        )
        .unwrap();
        cx.spawn(async move |cx| {
            let mut previous = (0, gpui::draw_stats().0);
            for second in 1..=30 {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let current = (count.get(), gpui::draw_stats().0);
                eprintln!(
                    "isolation second={second} root_renders={} full_draws={}",
                    current.0 - previous.0,
                    current.1 - previous.1
                );
                previous = current;
            }
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
        cx.activate(true);
    });
}
