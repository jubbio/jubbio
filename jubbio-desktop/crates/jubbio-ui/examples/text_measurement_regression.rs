//! Native regression check: narrow → intrinsic text measurement, selection, and DM placeholders.
//! Run with `cargo run -p jubbio-ui --example text_measurement_regression`.
//! Opens a temporary local window and quits after the assertions run; no account or network.
use gpui::*;

struct Probe {
    text: StyledText,
    layout: TextLayout,
    label: String,
    layout_id: Option<LayoutId>,
}
impl IntoElement for Probe {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Probe {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let result = self.text.request_layout(id, inspector, window, cx);
        self.layout_id = Some(result.0);
        result
    }
    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Reproduce a final speculative pass leaving glyphs narrow after the parent has
        // already obtained the correct cached box size. Shaping must be restored explicitly.
        window.compute_layout(
            self.layout_id.unwrap(),
            size(AvailableSpace::Definite(px(1.)), AvailableSpace::MaxContent),
            cx,
        );
        let stale_lines = self.layout.wrapped_text().lines().count();
        assert!(
            stale_lines > 10,
            "The regression setup must leave a one-character layout"
        );
        let restored = self.text.reflow(bounds.size.width, window, cx);
        assert!(
            restored.height <= px(40.),
            "Final-width reflow must restore the glyph layout"
        );
        self.text.prepaint(id, inspector, bounds, state, window, cx);
        assert!(self.layout.wrapped_text().lines().count() <= 2);
        assert!(
            bounds.size.width > px(300.),
            "The editor must retain the space between the buttons"
        );
        assert!(
            bounds.size.height <= px(40.),
            "Selection and placeholders must not become one-character columns"
        );
        println!(
            "{} width={:?} height={:?} text={:?}",
            self.label,
            bounds.size.width,
            bounds.size.height,
            self.layout.wrapped_text()
        );
        let mut measured = StyledText::new("DeadLyBro kişisine mesaj gönder...").into_any_element();
        let narrow = measured.layout_as_root(
            size(AvailableSpace::Definite(px(1.)), AvailableSpace::MaxContent),
            window,
            cx,
        );
        let intrinsic =
            measured.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx);
        println!("intrinsic cache check narrow={narrow:?}, intrinsic={intrinsic:?}");
        assert!(
            intrinsic.width > px(100.),
            "A narrow text layout poisoned the intrinsic measurement"
        );
        assert_eq!(intrinsic.height, px(20.));
        let constrained = measured.layout_as_root(
            size(AvailableSpace::Definite(px(100.)), AvailableSpace::MaxContent),
            window,
            cx,
        );
        assert!(constrained.width <= px(100.));
        assert!(constrained.height > px(20.));
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.text.paint(id, inspector, bounds, state, &mut (), window, cx);
        window.on_next_frame(|_, cx| cx.quit());
        window.request_animation_frame();
    }
}
struct Editor {
    selected: bool,
    placeholder: bool,
}
impl Render for Editor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let content = if self.placeholder {
            "DeadLyBro kişisine mesaj gönder..."
        } else {
            "deneme 123 deneme 123 deneme 123 deneme 123 deneme 123 deneme 123"
        };
        let mut text = StyledText::new(content);
        if self.selected {
            text = text.with_highlights([(
                0..content.len(),
                HighlightStyle {
                    background_color: Some(rgb(0x336633).into()),
                    ..Default::default()
                },
            )]);
        }
        let layout = text.layout().clone();
        div().flex().flex_col().w_full().min_w_0().text_size(px(14.)).child(
            div()
                .id("scroll")
                .flex()
                .flex_col()
                .w_full()
                .min_w_0()
                .min_h(px(20.))
                .max_h(px(120.))
                .overflow_hidden()
                .overflow_y_scroll()
                .whitespace_normal()
                .line_height(px(20.))
                .child(Probe {
                    text,
                    layout,
                    label: format!("selected={} placeholder={}", self.selected, self.placeholder),
                    layout_id: None,
                }),
        )
    }
}
struct Demo {
    editors: Vec<Entity<Editor>>,
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(self.editors.iter().map(|editor| {
                div().w(px(560.)).flex().flex_col().child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .p(px(8.))
                        .child(div().size(px(34.)).flex_none())
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .min_h(px(32.))
                                .justify_center()
                                .overflow_hidden()
                                .child(editor.clone()),
                        )
                        .children((0..4).map(|_| div().size(px(34.)).flex_none())),
                )
            }))
    }
}
fn main() {
    Application::new().run(|cx| {
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(50.), px(50.)),
                    size(px(900.), px(500.)),
                ))),
                ..Default::default()
            },
            |_, cx| {
                let editors = [(false, false), (true, false), (false, true)]
                    .map(|(selected, placeholder)| cx.new(|_| Editor { selected, placeholder }))
                    .into();
                cx.new(|_| Demo { editors })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
