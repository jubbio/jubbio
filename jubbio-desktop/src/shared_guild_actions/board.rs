//! Editor actions and pointer capture. The canvas is one stable hit target;
//! overlays and the tool strips are siblings, never drawing targets.
use super::share::Export;
use super::*;
use gpui::{DispatchPhase, KeyDownEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollWheelEvent};

#[derive(Clone, Copy)]
pub(super) enum Action {
    Tool(Tool),
    Menu(Menu),
    Undo,
    Redo,
    Zoom(f32),
    Fit,
    All,
    Remove,
    Duplicate,
    Edit,
    Style,
    Hide,
    Reveal,
    Media,
    Upload,
    Save,
    Cancel,
    Submit,
    Export(Export),
    Retry,
    Dismiss,
    Report,
}

pub(super) fn uid() -> String {
    format!("{:032x}", rand::random::<u128>())
}
fn screen(pos: gpui::Point<Pixels>) -> (f32, f32) {
    (f32::from(pos.x), f32::from(pos.y))
}

impl HomeView {
    pub(super) fn tuval_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        use Action::*;
        let Some(p) = self.guild_shared.as_mut() else { return };
        if matches!(action, Retry) {
            p.error = None;
            p.images.failed.clear();
            if p.data.is_none() || p.revalidating {
                self.fetch_shared(None, None, cx);
            } else {
                self.tuval_fetch_images(cx);
            }
            cx.notify();
            return;
        }
        if p.revalidating || p.switching {
            return;
        }
        let Some(b) = p.data.as_ref() else { return };
        let rights = b.access.clone();
        let busy = p.busy();
        let picked = p.picked();
        if p.typing.is_some() && !matches!(action, Cancel | Save) {
            self.tuval_action(Save, window, cx);
            return;
        }
        let p = self.guild_shared.as_mut().unwrap();
        p.focus.focus(window);
        match action {
            Tool(tool) if tool.allowed(rights.write) => {
                if tool == p.tool
                    && matches!(
                        tool,
                        geometry::Tool::Draw(Kind::Pen | Kind::Marker | Kind::Text | Kind::Note)
                    )
                {
                    self.tuval_toggle(super::Menu::Ink, window, cx);
                } else {
                    p.choose(tool);
                }
            }
            Menu(menu) => self.tuval_toggle(menu, window, cx),
            Undo | Redo if !busy && rights.write => {
                let (stack, mode) = if matches!(action, Undo) {
                    (&p.history.undo, Mode::Undo)
                } else {
                    (&p.history.redo, Mode::Redo)
                };
                if let Some(edit) = stack.last().cloned() {
                    p.selected.clear();
                    p.queue_edit(edit, mode);
                    self.tuval_flush(cx);
                }
            }
            Zoom(by) if p.gesture.is_none() => p.camera.zoom(by, (0., 0.), 1.),
            Fit => {
                let items = p.visible();
                p.camera.fit(&items);
            }
            All => {
                p.choose(geometry::Tool::Select);
                p.selected = p.visible().into_iter().map(|o| o.id).collect();
            }
            Remove if !busy && rights.write && !picked.is_empty() => {
                p.selected.clear();
                p.queue_edit(model::Edit::removing(picked), Mode::Normal);
                self.tuval_flush(cx);
            }
            Duplicate if !busy && rights.write && (rights.attach || picked.iter().all(|o| o.kind != Kind::Image)) => {
                let copies: Vec<_> = picked
                    .into_iter()
                    .map(|mut o| {
                        o.id = uid();
                        o.x += 24;
                        o.y += 24;
                        o.v = 0;
                        o.by = rights.user.clone();
                        o
                    })
                    .collect();
                p.selected = copies.iter().map(|o| o.id.clone()).collect();
                p.queue_edit(model::Edit::adding(copies), Mode::Normal);
                self.tuval_flush(cx);
            }
            Edit if !busy && picked.len() == 1 && picked[0].editable(&rights) => {
                Self::tuval_type(p, picked[0].clone(), window, cx);
            }
            Style
                if !busy
                    && rights.write
                    && picked.len() == 1
                    && picked[0].kind != Kind::Image
                    && (!picked[0].kind.text() || picked[0].editable(&rights)) =>
            {
                p.styling = Some((picked[0].clone(), Options::from_item(&picked[0])));
                self.tuval_toggle(super::Menu::Ink, window, cx);
            }
            Hide | Reveal => {
                if matches!(action, Hide) {
                    p.hidden.extend(p.selected.iter().cloned());
                } else {
                    p.hidden.clear();
                }
                p.selected.clear();
                p.close_menu();
                panels::save_hidden(p);
                self.tuval_fetch_images(cx);
            }
            Media if rights.write && rights.attach => self.tuval_open_picker(cx),
            Upload if rights.write && rights.attach => self.tuval_upload(cx),
            Save => {
                if p.typing.is_some() {
                    if p.commit_text(cx) {
                        self.tuval_flush(cx);
                    } else if let Some(field) = &p.field {
                        field.read(cx).focus(window);
                    }
                } else if let Some((old, opts)) = p.styling.take() {
                    let mut next = old.clone();
                    opts.apply(&mut next);
                    art::fit_text(&mut next);
                    p.close_menu();
                    p.queue_edit(
                        model::Edit {
                            before: vec![old],
                            after: vec![next],
                        },
                        Mode::Normal,
                    );
                    self.tuval_flush(cx);
                }
            }
            Cancel => {
                if p.typing.take().is_some() {
                    p.field = None;
                } else if p.menu.is_some() {
                    p.close_menu();
                } else {
                    p.choose(geometry::Tool::Select);
                }
            }
            Submit if !busy => {
                let Some(super::Menu::Page(mode, revision)) = p.menu else {
                    return;
                };
                let name = p
                    .field
                    .as_ref()
                    .map(|field| field.read(cx).text().trim().to_string())
                    .unwrap_or_default();
                let command = p.data.as_ref().and_then(|b| b.operation(mode, &name, revision));
                if let Some(body) = command {
                    p.close_menu();
                    self.fetch_shared(Some(body), None, cx);
                } else {
                    p.error = Some(if p.data.as_ref().is_some_and(|b| b.revision != revision) {
                        "roomActivities.conflict"
                    } else {
                        "roomActivities.failed"
                    });
                }
            }
            Export(mode) => self.tuval_export(mode, cx),
            Report => self.tuval_report(cx),
            Dismiss => {
                p.error = None;
            }
            _ => {}
        }
        cx.notify();
    }

    fn tuval_type(p: &mut Panel, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        let ink = if item.kind == Kind::Note {
            0x24222a
        } else {
            color(&item.color).unwrap_or(PALETTE[0])
        };
        let scale = p.view.get().scale(p.camera);
        let text = (item.size as f32 * scale).clamp(13., 48.);
        let field = cx.new(|cx| {
            let mut input = TextInput::new(tr("tuval.write"), false, cx)
                .with_max_len(1000)
                .with_multiline()
                .with_multiline_height(text * 1.3)
                .with_text_size(text)
                .with_colors(rgb(ink), rgb(0x777981));
            input.set_text(&item.text, cx);
            input
        });
        field.read(cx).focus(window);
        p.typing = Some(item);
        p.field = Some(field);
        p.gesture = None;
        cx.notify();
    }

    fn tuval_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.guild_shared.as_mut() else { return };
        if p.gesture.is_some() || p.switching || p.revalidating {
            return;
        }
        cx.stop_propagation();
        if p.typing.is_some() {
            self.tuval_action(Action::Save, window, cx);
            return;
        }
        if p.menu.is_some() {
            self.tuval_action(Action::Cancel, window, cx);
            return;
        }
        p.focus.focus(window);
        let Some(b) = &p.data else { return };
        let access = b.access.clone();
        let screen = screen(e.position);
        let viewport = p.view.get();
        let at = viewport.world(p.camera, screen);
        let visible = p.visible();
        let picked = p.picked();
        let toggle = e.modifiers.shift || e.modifiers.control || e.modifiers.platform;
        let mut before = vec![];
        let pan = p.space || e.button == MouseButton::Middle || p.tool == Tool::Hand;
        let resize = access.write
            && !p.busy()
            && Rect::bounds(&picked).is_some_and(|a| a.resize_hit(at, viewport.scale(p.camera)));
        cx.notify();
        let intent = if pan {
            Intent::Pan
        } else if resize {
            before = picked;
            Intent::Resize
        } else {
            match p.tool {
                Tool::Select => {
                    if let Some(o) = top(&visible, at) {
                        if toggle {
                            if p.selected.contains(&o.id) {
                                p.selected.retain(|id| *id != o.id);
                            } else {
                                p.selected.push(o.id.clone());
                            }
                            return;
                        }
                        if !p.selected.contains(&o.id) {
                            p.selected = vec![o.id.clone()];
                        }
                        if !access.write || p.busy() {
                            return;
                        }
                        if e.click_count >= 2 && o.editable(&access) {
                            p.selected = vec![o.id.clone()];
                            Self::tuval_type(p, o.clone(), window, cx);
                            return;
                        }
                        before = p.picked();
                        Intent::Move
                    } else {
                        if toggle {
                            before = picked;
                        } else {
                            p.selected.clear();
                        }
                        Intent::Marquee
                    }
                }
                Tool::Eraser if access.write && !p.busy() => {
                    p.selected.clear();
                    Intent::Erase
                }
                Tool::Draw(kind) if access.write => {
                    p.selected.clear();
                    if kind.text() {
                        let mut item = p.options.text(uid(), kind, at);
                        viewport.place_text(p.camera, &mut item);
                        Self::tuval_type(p, item, window, cx);
                        return;
                    }
                    Intent::Draw(kind)
                }
                _ => return,
            }
        };
        let mut g = Gesture::new(intent, uid(), screen, p.camera, viewport, p.options.clone(), before);
        g.update(screen, e.modifiers.shift, false, &visible, &mut p.camera);
        p.gesture = Some(g);
    }

    fn tuval_drag(&mut self, pos: gpui::Point<Pixels>, shift: bool, finish: bool, cx: &mut Context<Self>) {
        let Some(p) = self.guild_shared.as_mut() else { return };
        let Some(mut g) = p.gesture.take() else { return };
        let visible = if matches!(g.intent, Intent::Erase | Intent::Marquee) {
            p.visible()
        } else {
            vec![]
        };
        g.update(screen(pos), shift, finish, &visible, &mut p.camera);
        if g.intent == Intent::Resize {
            for o in &mut g.preview.after {
                art::fit_text(o);
            }
        }
        if !finish {
            p.gesture = Some(g);
        } else if g.intent == Intent::Marquee {
            p.selected = g.select_in(&visible);
        } else if !g.preview.empty() {
            if matches!(g.intent, Intent::Draw(k) if k.shape()) {
                p.choose(Tool::Select);
                p.selected = g.preview.after.iter().map(|o| o.id.clone()).collect();
            }
            p.queue_edit(g.preview, Mode::Normal);
            self.tuval_flush(cx);
        }
        cx.notify();
    }

    pub(super) fn tuval_canvas(&self, p: &Panel, cx: &mut Context<Self>) -> AnyElement {
        let view = p.view.clone();
        // The responsive threshold belongs to the outer workspace. Measuring
        // the padded sheet alone makes 677–692 px windows oscillate forever.
        let horizontal_padding = view.get().padding() * 2.;
        let focus_on_open = p.focus_on_open.clone();
        let frame = art::Frame::new(p, cx);
        let active = p.gesture.is_some();
        let owner = cx.entity().downgrade();
        let token = p.token;
        let surface = gpui::canvas(
            |_, _, _| (),
            move |rect, _, window, cx| {
                let viewport = Viewport {
                    workspace_width: f32::from(rect.size.width) + horizontal_padding,
                    left: rect.origin.x.into(),
                    top: rect.origin.y.into(),
                    width: rect.size.width.into(),
                    height: rect.size.height.into(),
                };
                if focus_on_open.replace(false) {
                    let focus_owner = owner.clone();
                    window.on_next_frame(move |window, cx| {
                        let _ = focus_owner.update(cx, |this, _| {
                            if let Some(p) = this
                                .guild_shared
                                .as_ref()
                                .filter(|p| p.token == token && p.field.is_none())
                            {
                                p.focus.focus(window);
                            }
                        });
                    });
                }
                let old = view.replace(viewport);
                if (old.width - viewport.width).abs() > 0.5 || (old.height - viewport.height).abs() > 0.5 {
                    let refresh = owner.clone();
                    cx.defer(move |cx| {
                        let _ = refresh.update(cx, |_, cx| cx.notify());
                    });
                }
                frame.paint(viewport, window, cx);
                if !active {
                    return;
                }
                let drag = owner.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let _ = drag.update(cx, |this, cx| {
                        let Some(p) = this
                            .guild_shared
                            .as_mut()
                            .filter(|p| p.token == token && p.gesture.is_some())
                        else {
                            return;
                        };
                        if !matches!(event.pressed_button, Some(MouseButton::Left | MouseButton::Middle)) {
                            p.gesture = None;
                            cx.notify();
                        } else {
                            this.tuval_drag(event.position, event.modifiers.shift, false, cx);
                        }
                    });
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture
                        || !matches!(event.button, MouseButton::Left | MouseButton::Middle)
                    {
                        return;
                    }
                    let _ = owner.update(cx, |this, cx| {
                        if this.guild_shared.as_ref().is_some_and(|p| p.token == token) {
                            this.tuval_drag(event.position, event.modifiers.shift, true, cx);
                        }
                    });
                });
            },
        )
        .size_full();
        let cursor = match p.tool {
            Tool::Hand => gpui::CursorStyle::OpenHand,
            Tool::Select => gpui::CursorStyle::Arrow,
            Tool::Draw(Kind::Text) => gpui::CursorStyle::IBeam,
            _ => gpui::CursorStyle::Crosshair,
        };
        div()
            .id("tuval-canvas")
            .debug_selector(|| "tuval-canvas".into())
            .absolute()
            .inset_0()
            .size_full()
            .cursor(cursor)
            .child(surface)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::tuval_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::tuval_down))
            // A fast tap can end before the next frame installs pointer capture.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, _, cx| this.tuval_drag(e.position, e.modifiers.shift, true, cx)),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, e: &MouseUpEvent, _, cx| this.tuval_drag(e.position, e.modifiers.shift, true, cx)),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if !active && e.pressed_button.is_some() {
                    this.tuval_drag(e.position, e.modifiers.shift, false, cx);
                }
            }))
            .on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, _, cx| {
                cx.stop_propagation();
                if let Some(p) = this
                    .guild_shared
                    .as_mut()
                    .filter(|p| p.gesture.is_none() && p.typing.is_none())
                {
                    let view = p.view.get();
                    let by = (f32::from(e.delta.pixel_delta(px(40.)).y) * 0.0017).exp();
                    p.camera.zoom(by, view.offset(screen(e.position)), view.scale(p.camera));
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, window, cx| {
                cx.stop_propagation();
                if let (Some(p), Some(path)) = (&this.guild_shared, paths.paths().first()) {
                    let at = p.view.get().world(p.camera, screen(window.mouse_position()));
                    this.tuval_file_at(p.token, path.clone(), at, cx);
                }
            }))
            .into_any_element()
    }

    pub(super) fn tuval_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.guild_shared.as_mut() else { return };
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if mods.alt || p.revalidating || self.message_ui.emoji_picker.is_some() || self.forward.is_some() {
            return;
        }
        let ctrl = mods.control || mods.platform;
        if ctrl && e.is_held && matches!(key, "d" | "y" | "z") {
            cx.stop_propagation();
            return;
        }
        let action = if key == "escape" {
            Action::Cancel
        } else if p.typing.is_some() {
            if ctrl && key == "enter" {
                Action::Save
            } else {
                return;
            }
        } else if p.menu.is_some() && p.menu != Some(Menu::Keys) {
            if key == "enter" && matches!(p.menu, Some(Menu::Page(_, _))) {
                Action::Submit
            } else {
                return;
            }
        } else if ctrl {
            match key {
                "a" => Action::All,
                "d" => Action::Duplicate,
                "z" if !mods.shift => Action::Undo,
                "y" | "z" => Action::Redo,
                "/" => Action::Menu(Menu::Keys),
                "-" => Action::Zoom(0.8),
                "=" | "+" => Action::Zoom(1.25),
                "0" => Action::Zoom(0.),
                "v" => {
                    cx.stop_propagation();
                    self.tuval_paste(cx);
                    return;
                }
                _ => return,
            }
        } else {
            match key {
                "space" => {
                    p.space = true;
                    cx.stop_propagation();
                    return;
                }
                "s" | "v" => Action::Tool(Tool::Select),
                "h" => Action::Tool(Tool::Hand),
                "p" | "b" => Action::Tool(Tool::Draw(Kind::Pen)),
                "e" => Action::Tool(Tool::Eraser),
                "t" => Action::Tool(Tool::Draw(Kind::Text)),
                "n" => Action::Tool(Tool::Draw(Kind::Note)),
                "g" => Action::Media,
                "delete" | "backspace" => Action::Remove,
                "enter" => Action::Edit,
                _ => return,
            }
        };
        cx.stop_propagation();
        self.tuval_action(action, window, cx);
    }
}
