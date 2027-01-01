//! `AttachmentGallery` (React `AttachmentGallery.tsx`, Slint `attachment_gallery.slint`): the
//! full-window viewer a click on a message's attachment opens. Images and GIFs show whole (70% of
//! the height), other files as a card, with previous / next arrows when the message has several,
//! download and close, and the caption underneath. Escape closes, the arrow keys page.
//!
//! GPUI has no video decoder: a video plays in a child WebView over the video area (`video.rs`),
//! like the Slint client.
use crate::app_api::Attachment;
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, KeyDownEvent, ObjectFit, SharedString, Window};
mod zoom;

/// A visual embed uses the same viewer as a message attachment, even without a filename or MIME type.
pub(crate) fn embed_media_attachment(url: &str, content_type: &str) -> Option<Attachment> {
    let url = reqwest::Url::parse(url).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let filename = url.path_segments()?.next_back().filter(|part| !part.is_empty()).unwrap_or("media");
    let mime = if content_type.starts_with("image/") || content_type.starts_with("video/") {
        content_type
    } else {
        match filename.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
            "mp4" => "video/mp4",
            "webm" => "video/webm",
            "mov" => "video/quicktime",
            _ => "image/*",
        }
    };
    Some(Attachment { filename: filename.to_owned(), url: url.to_string(), content_type: mime.to_owned(), ..Default::default() })
}

pub struct Gallery {
    pub items: std::rc::Rc<Vec<Attachment>>,
    pub index: usize,
    moderation: Option<(u64, Vec<String>)>,
    zoom:zoom::Zoom,
    pan: [f32; 2],
    drag: Option<([f32; 2], [f32; 2])>,
    dragged: bool,
}
impl Gallery {
    pub(crate) fn new(items:std::rc::Rc<Vec<Attachment>>,index:usize)->Self {Self{items,index,moderation:None,zoom:Default::default(),pan:[0.0;2],drag:None,dragged:false}}
}

fn size_text(bytes: i64) -> String {
    let bytes = bytes.max(0) as u64;
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{:.1} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

impl HomeView {
    pub(crate) fn open_gallery(&mut self, items: std::rc::Rc<Vec<Attachment>>, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut gallery = Gallery::new(items,index);
        gallery.moderation = self.moderation_gallery_scope();
        if gallery.moderation.as_ref().is_some_and(|(_, ids)| ids.is_empty()) { return; }
        self.gallery = Some(gallery);
        window.focus(&self.gallery_focus);
        cx.notify();
    }

    pub(crate) fn close_gallery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::video::hide();
        if self.gallery.take().is_some() {
            window.focus(&self.focus_handle);
            cx.notify();
        }
    }

    fn step_gallery(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(gallery) = self.gallery.as_mut() {
            let next = gallery.index as isize + step;
            if next >= 0 && (next as usize) < gallery.items.len() {
                gallery.index = next as usize;
                gallery.zoom=Default::default();
                gallery.pan=[0.0;2]; gallery.drag=None; gallery.dragged=false;
                cx.notify();
            }
        }
    }

    fn gallery_zoom(&mut self,wheel:f32,cx:&mut Context<Self>) {
        if let Some(gallery)=self.gallery.as_mut(){
            if gallery.zoom.target <= 1.0 { gallery.pan=[0.0;2]; }
            let target=gallery.zoom.target*(wheel/400.0).clamp(-1.0,1.0).exp();
            gallery.zoom.set(target);cx.notify();
        }
    }

    /// The viewer, `None` while closed.
    pub(crate) fn gallery_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some((instance, ids)) = self.gallery.as_ref()?.moderation.as_ref() {
            if self.moderation_gallery_scope().is_none_or(|(current, visible)| {
                current != *instance || !visible.starts_with(ids.as_slice())
            }) {
                self.close_gallery(window, cx);
                return None;
            }
        }
        let (items, index) = {
            let gallery = self.gallery.as_ref()?;
            (gallery.items.clone(), gallery.index)
        };
        let att = items.get(index)?.clone();
        let count = items.len();
        let (can_prev, can_next) = (index > 0, index + 1 < count);
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let content_w = (vw - 32.0).min(1024.0);
        let content_h = vh * 0.7;

        let is_image = att.content_type.starts_with("image/");
        let is_video = att.content_type.starts_with("video/");
        let is_audio = att.content_type.starts_with("audio/") && att.url.starts_with("https://");
        if !is_video && !is_audio {
            crate::video::hide();
        }

        let stage: AnyElement = if is_image {
            let side = content_w.max(content_h) as u32;
            let picture = if att.content_type == "image/gif" && !crate::media::is_gif(&att.url) {
                self.images.get_fit_animated(&att.url, side, cx)
            } else {
                self.images.get_fit_playing(&att.url, side, true, cx)
            };
            div()
                .relative()
                .w(px(content_w))
                .h(px(content_h))
                .flex()
                .items_center()
                .justify_center()
                .children(picture.map(|picture| {
                    let size=picture.size(0);
                    let source_w=att.width.filter(|n|*n>0).map_or(size.width.0 as f32,|n|n as f32);
                    let source_h=att.height.filter(|n|*n>0).map_or(size.height.0 as f32,|n|n as f32);
                    let (w,h)=zoom::fitted_image(source_w,source_h,content_w,content_h);
                    let motion=&self.gallery.as_ref().unwrap().zoom;
                    let factor=motion.value();let moving=motion.is_animating();
                    let gallery=self.gallery.as_ref().unwrap();
                    let pan=zoom::clamp_pan(gallery.pan,w,h,factor);
                    let image=div().id("gallery-image-hitbox").absolute()
                        .left(px((content_w-w*factor)*0.5+pan[0])).top(px((content_h-h*factor)*0.5+pan[1]))
                        .w(px(w*factor)).h(px(h*factor))
                        .cursor(if factor > 1.001 { gpui::CursorStyle::OpenHand } else { gpui::CursorStyle::Arrow })
                        .on_mouse_down(gpui::MouseButton::Left,cx.listener(move|this,event:&gpui::MouseDownEvent,_,cx|{
                            cx.stop_propagation();
                            if let Some(gallery)=this.gallery.as_mut(){
                                gallery.dragged=false;
                                if factor>1.001 {gallery.pan=pan;gallery.drag=Some(([f32::from(event.position.x),f32::from(event.position.y)],pan));cx.notify();}
                            }
                        }))
                        .on_click(cx.listener(|this,_,_,cx|{cx.stop_propagation();if let Some(gallery)=this.gallery.as_mut(){gallery.dragged=false;}}))
                        .on_scroll_wheel(cx.listener(|this,event:&gpui::ScrollWheelEvent,_,cx|{
                            cx.stop_propagation();this.gallery_zoom(f32::from(event.delta.pixel_delta(px(40.0)).y),cx);
                        }))
                        .child(crate::media::picture(picture, format!("gallery-{}", att.url))
                        .w_full().h_full()
                        .object_fit(ObjectFit::Contain)
                        .rounded(px(12.0)))
                        // Keep image element IDs stable across wheel events: GIF playback must not reset.
                        .child(gpui::canvas(|_,_,_|(),move|_,_,window,_|{
                            if moving{window.on_next_frame(|window,_|window.refresh());}
                        }).absolute().inset_0());
                    image
                }))
                .into_any_element()
        } else if is_video {
            // GPUI cannot decode video: the player page runs in a child WebView laid over this area
            // (Slint `AttachmentGallery` video-area), placed from the painted bounds each frame.
            let video_h = (content_w * 0.5625).min(content_h);
            let url = att.url.clone();
            // A coloured border frames the video area so the player stands out from the dark
            // gallery backdrop. The WebView is laid over this div from the canvas bounds, so the
            // canvas is inset by the border width — otherwise the view would paint over the frame.
            let video_border = px(2.0);
            div()
                .id("gallery-video")
                .relative()
                .w(px(content_w))
                .h(px(video_h))
                .rounded(px(12.0))
                .overflow_hidden()
                .border(video_border)
                .border_color(Theme::border_subtle())
                .bg(tw::black())
                // shown until the player window opens over it (WebView2 needs a moment to start)
                .child(
                    div().absolute().inset_0().flex().items_center().justify_center().child(crate::ui::spinner(
                        "gallery-video-spinner",
                        36.0,
                        alpha(tw::white(), 0.8),
                    )),
                )
                .child(
                    gpui::canvas(
                        |bounds, _, _| bounds,
                        move |bounds, _, window, cx| crate::video::place(window, cx, &url, bounds),
                    )
                    .absolute()
                    .inset(video_border),
                )
                .into_any_element()
        } else if is_audio {
            // the audio pill of the web: its player page runs in a child WebView laid over this area, like the video's
            let source = format!("chat-audio:{}", att.url);
            div()
                .id("gallery-audio")
                .relative()
                .w(px(content_w.min(480.0)))
                .h(px(58.0))
                .rounded_full()
                .overflow_hidden()
                .bg(Theme::surface_raised())
                .child(
                    gpui::canvas(|bounds, _, _| bounds, move |bounds, _, window, cx| crate::video::place(window, cx, &source, bounds))
                        .absolute()
                        .inset_0(),
                )
                .into_any_element()
        } else {
            let name = crate::download::display_name(&att.filename);
            let ext: String = name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_default();
            let url = att.url.clone();
            div()
                .w(px(400.0))
                .h(px(64.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(alpha(tw::white(), 0.1))
                // opaque: white at 10 % over the black backdrop (#1a1a1a), so the chat behind it does not show through
                .bg(gpui::rgb(0x1a1a1a))
                .child(
                    div()
                        .size(px(40.0))
                        .flex_none()
                        .rounded(px(8.0))
                        .bg(alpha(tw::blue_500(), 0.15))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(tw::blue_400())
                        .child(SharedString::from(ext.chars().take(4).collect::<String>())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::white())
                                .child(SharedString::from(name.clone())),
                        )
                        .child(div().text_size(px(12.0)).text_color(alpha(tw::white(), 0.6)).child(SharedString::from(size_text(att.size)))),
                )
                .child(
                    div()
                        .id("gallery-file-download")
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(tw::white(), 0.1)))
                        .child(icon("icons/lucide-download.svg", 20.0, alpha(tw::white(), 0.7)))
                            .on_click(move |_, _, _| crate::download::start(&url, Some(&name))),
                )
                .into_any_element()
        };

        let posted = chrono::DateTime::parse_from_rfc3339(&att.created_at)
            .map(|time| crate::dates::date_time(&time.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
            .unwrap_or_default();
        let subtitle = if count > 1 { format!("{posted} · {}/{count}", index + 1) } else { posted };
        let title = crate::download::display_name(&att.filename);
        let round_button = |id: &'static str, svg: &'static str| {
            div()
                .id(id)
                .size(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(tw::white(), 0.1)))
                .child(icon(svg, 20.0, alpha(tw::white(), 0.7)))
        };
        let arrow = |id: &'static str, svg: &'static str, enabled: bool| {
            div()
                .id(id)
                .absolute()
                .top(px(vh / 2.0 - 20.0))
                .w(px(36.0))
                .h(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .bg(alpha(tw::white(), if enabled { 0.1 } else { 0.05 }))
                .opacity(if enabled { 1.0 } else { 0.4 })
                .when(enabled, |a| a.cursor_pointer().hover(|s| s.bg(alpha(tw::white(), 0.2))))
                .child(icon(svg, 22.0, tw::white()))
        };
        let download_url = att.url.clone();
        let download_name = att.filename.clone();

        let view = cx.entity();
        let close_view = view.clone();
        Some(
            gpui::deferred(
                div()
                    .id("attachment-gallery")
                    .track_focus(&self.gallery_focus)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .overflow_hidden()
                    .on_mouse_down(gpui::MouseButton::Left,cx.listener(|this,_,_,cx|{
                        cx.stop_propagation();if let Some(gallery)=this.gallery.as_mut(){gallery.dragged=false;gallery.drag=None;}
                    }))
                    .on_scroll_wheel(cx.listener(move|this,event:&gpui::ScrollWheelEvent,_,cx|{
                        cx.stop_propagation();if is_image{this.gallery_zoom(f32::from(event.delta.pixel_delta(px(40.0)).y),cx);}
                    }))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .bg(alpha(tw::black(), 0.9))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| match event.keystroke.key.as_str() {
                        "escape" => this.close_gallery(window, cx),
                        "left" => this.step_gallery(-1, cx),
                        "right" => this.step_gallery(1, cx),
                        _ => {}
                    }))
                    .on_mouse_move(cx.listener(|this,event:&gpui::MouseMoveEvent,_,cx|{
                        let Some(gallery)=this.gallery.as_mut() else{return};
                        let Some((start,origin))=gallery.drag else{return};
                        if event.pressed_button != Some(gpui::MouseButton::Left){gallery.drag=None;cx.notify();return;}
                        let dx=f32::from(event.position.x)-start[0];let dy=f32::from(event.position.y)-start[1];
                        if dx.abs()+dy.abs()>3.0 {gallery.dragged=true;}
                        gallery.pan=[origin[0]+dx,origin[1]+dy];cx.stop_propagation();cx.notify();
                    }))
                    .capture_any_mouse_up(cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                        if event.button == gpui::MouseButton::Left
                            && this.gallery.as_mut().and_then(|gallery| gallery.drag.take()).is_some()
                        {
                            cx.notify();
                        }
                    }))
                    .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        if this.gallery.as_mut().and_then(|gallery| gallery.drag.take()).is_some() {
                            cx.notify();
                        }
                    }))
                    .when(self.gallery.as_ref().is_some_and(|gallery| gallery.drag.is_some()), |layer| {
                        layer.child(gpui::canvas(|_, _, _| (), |_, _, window, _| {
                            window.set_window_cursor_style(gpui::CursorStyle::ClosedHand);
                        }).absolute().inset_0())
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(gallery)=this.gallery.as_mut(){if gallery.dragged{gallery.dragged=false;cx.stop_propagation();return;}}
                        this.close_gallery(window, cx)
                    }))
                    .child(div().id("gallery-content").when(!is_image,|content|content.on_click(|_,_,cx|cx.stop_propagation())).child(stage))
                    // header: the file name with its date underneath, download and close on the right
                    .child(
                        div()
                            .id("gallery-header")
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(72.0))
                            .px(px(20.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.0))
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(15.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(tw::white())
                                            .child(SharedString::from(title)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(alpha(tw::white(), 0.6))
                                            .child(SharedString::from(subtitle)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        round_button("gallery-download", "icons/lucide-download.svg").on_click(move |_, _, cx| {
                                            cx.stop_propagation();
                                            crate::download::start(&download_url, Some(&download_name));
                                        }),
                                    )
                            .child(round_button("gallery-close", "icons/lucide-x.svg").on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                close_view.update(cx, |this, cx| this.close_gallery(window, cx));
                            })),
                            ),
                    )
                    .when(count > 1, |root| {
                        root.child(
                            arrow("gallery-prev", "icons/lucide-chevron-left.svg", can_prev)
                                .left(px(12.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.step_gallery(-1, cx);
                                })),
                        )
                        .child(
                            arrow("gallery-next", "icons/lucide-chevron-right.svg", can_next)
                                .right(px(12.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.step_gallery(1, cx);
                                })),
                        )
                    }),
            )
            .with_priority(220)
            .into_any_element(),
        )
    }
}

