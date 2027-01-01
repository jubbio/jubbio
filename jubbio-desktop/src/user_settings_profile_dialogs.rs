//! Dialogs of the Profile tab: the upload type picker (`UploadTypePicker`), the image crop modal
//! (`ImageCropModal.tsx`) and the colour picker the web gets from `<input type="color">`.
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_description, dialog_header, dialog_title, Dialog};
use crate::ui::icon;
use gpui::{
    div, img, point, prelude::*, px, AnyElement, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, RenderImage, SharedString, Window,
};
use image::{Frame, RgbaImage};
use std::sync::Arc;

pub(crate) use crate::user_settings_profile::ColorTarget;

const MAX_UPLOAD_BYTES: u64 = 10 * 1024 * 1024;
/// The crop area of the web modal: `min-h-[300px]` inside `mx-5` of the 512px dialog.
const CROP_W: f32 = 472.0;
const CROP_H: f32 = 300.0;

pub(crate) enum ProfileDialog {
    /// `UploadTypePicker`: normal image vs animated GIF (Nexus).
    UploadType { avatar: bool },
    Crop(CropState),
    Color(ColorState),
    Username(UsernameState),
}

pub(crate) struct CropState {
    pub channel: Option<(String, gpui::EntityId)>,
    pub guild: Option<(String, u64, usize, u64)>,
    pub orientation: Option<(String, u64, u64)>,
    /// The crop belongs to the edit-group dialog.
    pub group: bool,
    /// The crop belongs to the server-profile editor (not the account profile).
    pub server: bool,
    pub avatar: bool,
    pub name: String,
    pub source: Arc<RgbaImage>,
    pub aspect: f32,
    pub zoom: f32,
    pub rotation: f32,
    /// Pan of the image centre from the crop centre, in screen pixels.
    pub offset: (f32, f32),
    drag: Option<((f32, f32), (f32, f32))>,
    preview: Option<CropPreview>,
    preview_pending: bool,
    saving: bool,
}

struct CropPreview {
    rotation: f32,
    scale: f32,
    image: Arc<RenderImage>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slider {
    Zoom,
    Rotate,
}

pub(crate) struct ColorState {
    pub target: ColorTarget,
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    pub hex: gpui::Entity<crate::input::TextInput>,
    /// Where the swatch that opened the picker was clicked (the popover hangs below it).
    pub at: gpui::Point<gpui::Pixels>,
    /// The colour the picker was opened with (left half of the preview).
    pub previous: gpui::Rgba,
}

impl HomeView {
    pub(crate) fn profile_open_upload(&mut self, avatar: bool, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, None, cx) { return; }
        if self.settings.as_ref().is_some_and(|s| s.saving) { return; }
        if let Some(state) = self.settings.as_mut() {
            state.profile_dialog = Some(ProfileDialog::UploadType { avatar });
            cx.notify();
        }
    }

    /// Server-profile file input: straight to the crop (no upload-type step, no GIF).
    pub(crate) fn server_profile_choose_file(&mut self, avatar: bool, cx: &mut Context<Self>) {
        let guild = self.settings.as_ref().and_then(|state| state.server_profile.as_ref()).and_then(|draft| draft.guild.clone());
        if !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, guild.as_deref(), cx) { return; }
        if self.settings.as_ref().is_some_and(|s| s.saving) { return; }
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None, filters: crate::chat::composer_filters::image() });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.profile_file_chosen(avatar, false, true, path, cx));
        })
        .detach();
    }

    pub(crate) fn profile_close_dialog(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_mut().is_some_and(|s| s.general_crop.take().is_some()) {
            cx.notify();
            return;
        }
        if self.edit_group.as_mut().is_some_and(crate::edit_group::close_crop)
            || self.create_group.as_mut().is_some_and(crate::create_group::close_crop)
        {
            cx.notify();
            return;
        }
        if self.channel_settings.as_mut().is_some_and(|s| s.avatar_crop.take().is_some()) {
            cx.notify();
            return;
        }
        if let Some(state) = self.settings.as_mut() {
            state.profile_dialog = None;
            cx.notify();
        }
    }

    /// Web file input: pick one image, check the 10MB / type limits, then crop (normal images) or
    /// take the GIF as it is (animated, Nexus).
    fn profile_choose_file(&mut self, avatar: bool, animated: bool, cx: &mut Context<Self>) {
        self.profile_close_dialog(cx);
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters: crate::chat::composer_filters::image(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.profile_file_chosen(avatar, animated, false, path, cx));
        })
        .detach();
    }

    fn profile_file_chosen(&mut self, avatar: bool, animated: bool, server: bool, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("image").to_owned();
        if size > MAX_UPLOAD_BYTES {
            let message = crate::i18n::format(
                "profile.fileTooLarge",
                &[("size", &format!("{:.2}", size as f64 / (1024.0 * 1024.0))), ("max", "10")],
            );
            self.toast(crate::auth::ToastKind::Error, &message, "", cx);
            return;
        }
        let allowed: &[&str] = if animated { &["gif"] } else { &["jpg", "jpeg", "png", "webp"] };
        if !allowed.contains(&extension.as_str()) {
            let key = if animated { "profile.gifOnly" } else { "profile.invalidFileType" };
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr(key), "", cx);
            return;
        }
        let Ok(bytes) = std::fs::read(&path) else { return };
        if animated {
            use image::AnimationDecoder;
            let preview = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&bytes))
                .ok().and_then(|decoder| decoder.into_frames().collect_frames().ok())
                .filter(|frames| !frames.is_empty()).map(|frames| {
                    let frames: Vec<_> = frames.into_iter().map(|frame| {
                        let delay = frame.delay();
                        let mut pixels = frame.into_buffer();
                        for pixel in pixels.chunks_exact_mut(4) { pixel.swap(0, 2); }
                        Frame::from_parts(pixels, 0, 0, delay)
                    }).collect();
                    Arc::new(RenderImage::new(frames))
                });
            let Some(preview) = preview else {
                self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("profile.invalidFileType"), "", cx);
                return;
            };
            if let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
                if avatar {
                    draft.avatar_upload = Some((name, bytes));
                    draft.avatar_preview = Some(preview);
                    draft.avatar_removed = false;
                } else {
                    draft.banner_upload = Some((name, bytes));
                    draft.banner_preview = Some(preview);
                    draft.banner_removed = false;
                    draft.banner.clear();
                }
                cx.notify();
            }
            return;
        }
        let Ok(decoded) = image::load_from_memory(&bytes) else {
            self.toast(crate::auth::ToastKind::Error, crate::i18n::tr("profile.invalidFileType"), "", cx);
            return;
        };
        // The preview works on a bounded copy; the crop itself samples the original.
        let aspect = if avatar { 1.0 } else { 16.0 / 6.0 };
        if let Some(state) = self.settings.as_mut() {
            state.profile_dialog = Some(ProfileDialog::Crop(CropState {
                channel: None,
                guild: None,
                orientation: None,
                group: false,
                server,
                avatar,
                name,
                source: Arc::new(decoded.to_rgba8()),
                aspect,
                zoom: 1.0,
                rotation: 0.0,
                offset: (0.0, 0.0),
                drag: None,
                preview: None,
                preview_pending: false,
                saving: false,
            }));
            cx.notify();
        }
    }

    pub(crate) fn profile_open_color_picker(&mut self, target: ColorTarget, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        if target != ColorTarget::Banner && !self.has_nexus() { return; }
        let theme = self.edited_profile_theme().unwrap_or_default();
        let current = match target {
            ColorTarget::Banner => self.settings.as_ref().and_then(|s| s.profile.as_ref())
                .map(|p| p.banner.as_str()).filter(|v| v.starts_with('#')).unwrap_or("#6366f1"),
            ColorTarget::ThemeTop => theme.split('|').next().filter(|c| !c.is_empty()).unwrap_or("#1a1a2e"),
            ColorTarget::ThemeBottom => theme.split('|').nth(1).filter(|c| !c.is_empty()).unwrap_or("#16213e"),
        }.to_owned();
        let (hue, sat, val) = hex_to_hsv(&current);
        let hex = cx.new(|cx| {
            let mut input = crate::input::TextInput::new("#rrggbb", false, cx).with_max_len(7);
            input.set_text(&current, cx);
            input
        });
        cx.subscribe(&hex, |this, input, _: &crate::input::Edited, cx| {
            let text = input.read(cx).text().to_owned();
            if let Some(ProfileDialog::Color(color)) = this.settings.as_mut().and_then(|s| s.profile_dialog.as_mut()) {
                if let Some(rgb) = parse_hex(&text) {
                    let (h, s, v) = rgb_to_hsv(rgb);
                    color.hue = h;
                    color.sat = s;
                    color.val = v;
                    this.profile_apply_color(cx);
                }
            }
        })
        .detach();
        if let Some(state) = self.settings.as_mut() {
            let previous = { let (r, g, b) = hsv_to_rgb(hue, sat, val); gpui::Rgba { r, g, b, a: 1.0 } };
            state.profile_dialog = Some(ProfileDialog::Color(ColorState { target, hue, sat, val, hex, at, previous }));
            cx.notify();
        }
    }

    /// Applies the colour of the picker to the banner / theme and keeps the dialog open (the web
    /// `<input type="color">` updates live).
    fn profile_apply_color(&mut self, cx: &mut Context<Self>) {
        let Some(ProfileDialog::Color(color)) = self.settings.as_ref().and_then(|s| s.profile_dialog.as_ref()) else { return };
        let hex = hsv_to_hex(color.hue, color.sat, color.val);
        let target = color.target;
        match target {
            ColorTarget::Banner => {
                let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) else { return };
                draft.banner = hex;
                draft.banner_upload = None;
                draft.banner_preview = None;
                draft.banner_removed = true;
            }
            ColorTarget::ThemeTop | ColorTarget::ThemeBottom => {
                let mut parts = self.edited_profile_theme().unwrap_or_default().split('|').map(str::to_owned);
                let top = parts.next().filter(|c| !c.is_empty()).unwrap_or_else(|| "#1a1a2e".to_owned());
                let bottom = parts.next().filter(|c| !c.is_empty()).unwrap_or_else(|| "#16213e".to_owned());
                let theme = if target == ColorTarget::ThemeTop { format!("{hex}|{bottom}") } else { format!("{top}|{hex}") };
                self.profile_set_theme(theme, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn profile_dialog_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.settings.as_ref()?.profile_dialog.as_ref()?;
        Some(match dialog {
            ProfileDialog::UploadType { avatar } => {
                let avatar = *avatar;
                self.upload_type_dialog(avatar, cx)
            }
            ProfileDialog::Crop(_) => self.crop_dialog(window, cx),
            ProfileDialog::Color(_) => self.color_popover(cx),
            ProfileDialog::Username(_) => self.username_dialog(cx),
        })
    }

    fn upload_type_dialog(&mut self, avatar: bool, cx: &mut Context<Self>) -> AnyElement {
        let has_nexus = self.has_nexus();
        let hint_id = if avatar { "profile-avatar-hint" } else { "profile-banner-hint" };
        let stacked = self.viewport_w < 360.0;
        let t = |key: &'static str| SharedString::from(crate::i18n::tr(key).to_owned());
        let view = cx.entity().downgrade();
        let card = |id: &'static str, path: &'static str, title: SharedString, desc: SharedString, formats: &'static [&'static str], enabled: bool| {
            div()
                .id(id)
                .group(id)
                .relative()
                .min_w_0()
                .when(stacked, |card| card.w_full().flex_none())
                .when(!stacked, |card| card.flex_1().flex_basis(px(0.0)))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .p(px(16.0))
                .rounded(px(14.0))
                .overflow_hidden()
                .border_1()
                .border_color(alpha(Theme::border_default(), 0.8))
                .bg(alpha(Theme::surface_inset(), if enabled { 0.3 } else { 0.2 }))
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5))))
                .child(icon(path, 32.0, if enabled { Theme::text_tertiary() } else { Theme::text_muted() }))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .w_full()
                                .text_center()
                                .whitespace_normal()
                                .text_size(px(13.0))
                                .line_height(px(19.5))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(title),
                        )
                        .child(
                            div()
                                .w_full()
                                .mt(px(2.0))
                                .text_center()
                                .whitespace_normal()
                                .text_size(px(11.0))
                                .line_height(px(17.9))
                                .text_color(Theme::text_muted())
                                .child(desc),
                        ),
                )
                .child(div().w_full().min_w_0().flex().flex_wrap().justify_center().gap(px(4.0)).children(formats.iter().map(|format| {
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(8.0))
                        .bg(alpha(Theme::surface_overlay(), 0.6))
                        .border_1()
                        .border_color(alpha(Theme::border_default(), 0.5))
                        .text_size(px(9.0))
                        .line_height(px(13.5))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(format!(".{}", format.to_lowercase())))
                })))
        };
        let normal = card(
            "upload-normal",
            "icons/lucide-image-plus.svg",
            t("profile.normalImage"),
            t("profile.normalImageDesc"),
            &["JPG", "PNG", "WebP"],
            true,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.profile_choose_file(avatar, false, cx)));
        let mut animated = card(
            "upload-animated",
            "icons/solar-play-circle-bold-duotone.svg",
            t("profile.animatedImage"),
            t("profile.animatedImageDesc"),
            &["GIF"],
            has_nexus,
        );
        if has_nexus {
            animated = animated.on_click(cx.listener(move |this, _, _, cx| this.profile_choose_file(avatar, true, cx)));
        } else {
            animated = animated
                .child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .size(px(20.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alpha(Theme::surface_overlay(), 0.9))
                        .border_1()
                        .border_color(alpha(Theme::border_default(), 0.6))
                        .child(icon("icons/solar-lock-bold.svg", 10.0, Theme::text_muted())),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(14.0))
                        .bg(alpha(Theme::surface_base(), 0.8))
                        .opacity(0.0)
                        .group_hover("upload-animated", |s| s.opacity(1.0))
                        .child(
                            div()
                                .id("upload-unlock")
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded_full()
                                .bg(Theme::accent_primary())
                                .text_size(px(11.0))
                                .line_height(px(16.5))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::on_accent_button())
                                .cursor_pointer()
                                .child(icon("icons/solar-crown-bold.svg", 12.0, Theme::on_accent_button()))
                                .child(div().flex_none().whitespace_nowrap().child(t("profile.unlockWithNexus")))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.profile_close_dialog(cx);
                                    this.settings_user_select_tab(crate::user_settings::Tab::Subscription, cx);
                                })),
                        ),
                );
        }
        Dialog::new("profile-upload-type")
            .max_width(448.0)
            .on_dismiss(move |_, cx| {
                let _ = view.update(cx, |this, cx| this.profile_close_dialog(cx));
            })
            .child(
                dialog_header()
                    .px(px(20.0))
                    .pr(px(56.0))
                    .pt(px(20.0))
                    .pb(px(16.0))
                    .gap(px(6.0))
                    .child(dialog_title(t(if avatar { "profile.chooseAvatarType" } else { "profile.chooseBannerType" }), 18.0))
                    .child(dialog_description(t(if avatar { "profileExtras.avatarHint" } else { "profile.chooseTypeDesc" }), 14.0)
                        .id(hint_id).debug_selector(move || hint_id.into())),
            )
            .child(
                div().w_full().min_w_0().px(px(20.0)).pb(px(20.0)).flex()
                    .when(stacked, |row| row.flex_col())
                    .gap(px(12.0)).child(normal).child(animated),
            )
            .child(
                div()
                    .px(px(20.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_base(), 0.5))
                    .flex()
                    .justify_center()
                    .child(div().text_size(px(11.0)).line_height(px(16.5)).text_color(Theme::text_muted()).child(t("profile.maxFileSize"))),
            )
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------
// Crop
// ---------------------------------------------------------------------------

/// Bounding box of the image rotated by `degrees`.
fn rotated_size(width: f32, height: f32, degrees: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (width * cos.abs() + height * sin.abs(), width * sin.abs() + height * cos.abs())
}

/// Bilinear sample of `src` at fractional coordinates; transparent outside.
fn sample(src: &RgbaImage, x: f32, y: f32) -> [f32; 4] {
    let (w, h) = (src.width() as i64, src.height() as i64);
    let (x0, y0) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let px = |ix: i64, iy: i64| -> [f32; 4] {
        if ix < 0 || iy < 0 || ix >= w || iy >= h {
            [0.0; 4]
        } else {
            let p = src.get_pixel(ix as u32, iy as u32).0;
            [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]
        }
    };
    let (a, b, c, d) = (px(x0, y0), px(x0 + 1, y0), px(x0, y0 + 1), px(x0 + 1, y0 + 1));
    let mut out = [0.0; 4];
    for i in 0..4 {
        out[i] = (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy;
    }
    out
}

/// The rotated image at `scale` (`rotation` in degrees, clockwise like CSS), as pixels.
fn render_rotated(src: &RgbaImage, degrees: f32, scale: f32) -> RgbaImage {
    let (rw, rh) = rotated_size(src.width() as f32, src.height() as f32, degrees);
    let (ow, oh) = (((rw * scale).round() as u32).max(1), ((rh * scale).round() as u32).max(1));
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (cx, cy) = (src.width() as f32 / 2.0, src.height() as f32 / 2.0);
    let mut out = RgbaImage::new(ow, oh);
    for v in 0..oh {
        for u in 0..ow {
            let (du, dv) = ((u as f32 + 0.5) / scale - rw / 2.0, (v as f32 + 0.5) / scale - rh / 2.0);
            let (x, y) = (cx + du * cos + dv * sin, cy - du * sin + dv * cos);
            let s = sample(src, x - 0.5, y - 0.5);
            out.put_pixel(u, v, image::Rgba([s[0] as u8, s[1] as u8, s[2] as u8, s[3] as u8]));
        }
    }
    out
}

impl CropState {
    fn can_commit(&self) -> bool {
        !self.saving && self.preview.as_ref().is_some_and(|preview| preview.rotation == self.rotation)
    }

    pub(crate) fn for_channel(channel: String, instance: gpui::EntityId, name: String, source: RgbaImage) -> Self {
        Self { channel: Some((channel, instance)), guild: None, orientation: None, group: false, server: false, avatar: true, name, source: Arc::new(source),
            aspect: 1.0, zoom: 1.0, rotation: 0.0, offset: (0.0, 0.0), drag: None, preview: None,
            preview_pending: false, saving: false }
    }
    /// The group DM avatar (`EditGroupDM` → `ImageCropModal aspect={1}`).
    pub(crate) fn for_group(name: String, source: RgbaImage) -> Self {
        Self { channel: None, guild: None, orientation: None, group: true, server: false, avatar: true, name, source: Arc::new(source),
            aspect: 1.0, zoom: 1.0, rotation: 0.0, offset: (0.0, 0.0), drag: None, preview: None,
            preview_pending: false, saving: false }
    }
    /// Displayed size of the rotated image at zoom 1 (`objectFit: contain` in the crop area).
    fn base_scale(&self) -> (f32, f32, f32) {
        let (rw, rh) = rotated_size(self.source.width() as f32, self.source.height() as f32, self.rotation);
        let scale = (CROP_W / rw).min(CROP_H / rh);
        (rw, rh, scale)
    }

    /// The crop frame: the largest rectangle of the aspect that fits in the displayed image.
    fn frame(&self) -> (f32, f32) {
        let (rw, rh, scale) = self.base_scale();
        let (dw, dh) = (rw * scale, rh * scale);
        let width = dw.min(dh * self.aspect);
        (width, width / self.aspect)
    }

    fn clamp_offset(&mut self) {
        let (rw, rh, scale) = self.base_scale();
        let (fw, fh) = self.frame();
        let (iw, ih) = (rw * scale * self.zoom, rh * scale * self.zoom);
        let (mx, my) = (((iw - fw) / 2.0).max(0.0), ((ih - fh) / 2.0).max(0.0));
        self.offset.0 = self.offset.0.clamp(-mx, mx);
        self.offset.1 = self.offset.1.clamp(-my, my);
    }

    /// The cropped pixels (web `getCroppedImg`), sampled from the original at full resolution.
    fn crop_pixels(&self) -> impl FnOnce() -> RgbaImage + Send + 'static {
        let (rw, rh, scale) = self.base_scale();
        let total = scale * self.zoom;
        let (fw, fh) = self.frame();
        // The frame in rotated-image pixels.
        let (out_w, out_h) = (((fw / total).round() as u32).max(1), ((fh / total).round() as u32).max(1));
        let (left, top) = (rw / 2.0 - self.offset.0 / total - out_w as f32 / 2.0, rh / 2.0 - self.offset.1 / total - out_h as f32 / 2.0);
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let (cx, cy) = (self.source.width() as f32 / 2.0, self.source.height() as f32 / 2.0);
        let source = self.source.clone();
        move || {
            let mut out = RgbaImage::new(out_w, out_h);
            for v in 0..out_h {
                for u in 0..out_w {
                    let (du, dv) = (left + u as f32 + 0.5 - rw / 2.0, top + v as f32 + 0.5 - rh / 2.0);
                    let (x, y) = (cx + du * cos + dv * sin, cy - du * sin + dv * cos);
                    let s = sample(&source, x - 0.5, y - 0.5);
                    out.put_pixel(u, v, image::Rgba([s[0] as u8, s[1] as u8, s[2] as u8, s[3] as u8]));
                }
            }
            out
        }
    }
}

fn to_render_image(pixels: RgbaImage) -> Arc<RenderImage> {
    let mut bgra = pixels;
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(bgra)]))
}

#[cfg(test)]
mod crop_preview_tests {
    use super::*;

    #[test]
    fn crop_uses_the_current_preview_and_freezes_the_confirmed_geometry() {
        let pixels = RgbaImage::from_fn(48, 32, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let mut crop = CropState::for_group("preview.png".into(), pixels);
        assert!(!crop.can_commit());

        crop.preview = Some(CropPreview {
            rotation: 0.0,
            scale: 1.0,
            image: to_render_image(crop.source.as_ref().clone()),
        });
        assert!(crop.can_commit());
        let confirmed = crop.crop_pixels();
        let expected = crop.crop_pixels()();

        crop.rotation = 90.0;
        assert!(!crop.can_commit());
        assert_ne!(expected, crop.crop_pixels()());
        assert_eq!(expected, confirmed());

        crop.preview.as_mut().unwrap().rotation = crop.rotation;
        assert!(crop.can_commit());
        crop.saving = true;
        assert!(!crop.can_commit());
    }
}

impl HomeView {
    pub(crate) fn sync_crop_preview_atlas(&mut self, window: &mut Window) {
        let current = self.crop_state().and_then(|state| state.preview.as_ref())
            .map(|preview| preview.image.clone());
        if let Some(previous) = self.crop_atlas_image.take() {
            if current.as_ref().is_none_or(|image| !Arc::ptr_eq(image, &previous)) {
                let _ = window.drop_image(previous);
            }
        }
        self.crop_atlas_image = current;
    }

    fn crop_state(&mut self) -> Option<&mut CropState> {
        if let Some(state) = self.server_settings.as_mut() {
            if state.general_crop.is_some() { return state.general_crop.as_mut(); }
        }
        if let Some(state) = self.edit_group.as_mut() {
            if let Some(crop) = crate::edit_group::crop_of(state) { return Some(crop); }
        }
        if let Some(state) = self.create_group.as_mut() {
            if let Some(crop) = crate::create_group::crop_of(state) { return Some(crop); }
        }
        if let Some(state) = self.channel_settings.as_mut() {
            if state.avatar_crop.is_some() { return state.avatar_crop.as_mut(); }
        }
        match self.settings.as_mut()?.profile_dialog.as_mut()? {
            ProfileDialog::Crop(state) => Some(state),
            _ => None,
        }
    }

    pub(crate) fn crop_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let test_started = self.bench.is_some().then(std::time::Instant::now);
        let t = |key: &'static str| SharedString::from(crate::i18n::tr(key).to_owned());
        let Some(state) = self.crop_state() else { return div().into_any_element() };
        let (rw, rh, scale) = state.base_scale();
        // Sample for the stage's physical pixel size. Grow in steps while zooming so
        // wheel and slider events can reuse the texture, and cap the largest preview.
        let preview_scale = (scale * window.scale_factor() * state.zoom.ceil()).min(1400.0 / rw.max(rh)).min(1.0);
        let needs_preview = state.preview.as_ref().is_none_or(|preview| {
            preview.rotation != state.rotation || preview.scale + f32::EPSILON < preview_scale
        });
        if needs_preview && !state.preview_pending && !state.saving {
            state.preview_pending = true;
            let source = state.source.clone();
            let rotation = state.rotation;
            let pixels = source.clone();
            let work = cx.background_spawn(async move {
                to_render_image(render_rotated(&pixels, rotation, preview_scale))
            });
            cx.spawn(async move |this, cx| {
                let image = work.await;
                let _ = this.update(cx, |this, cx| {
                    let Some(state) = this.crop_state().filter(|state| Arc::ptr_eq(&state.source, &source)) else {
                        return;
                    };
                    state.preview_pending = false;
                    if state.rotation == rotation {
                        state.preview = Some(CropPreview { rotation, scale: preview_scale, image });
                        if let Some(started) = test_started {
                            eprintln!("bench-crop-preview ready_ms={:.2}", started.elapsed().as_secs_f64() * 1000.0);
                        }
                    }
                    cx.notify();
                });
            }).detach();
        }
        state.clamp_offset();
        let (fw, fh) = state.frame();
        let preview = state.preview.as_ref().map(|preview| {
            let (rw, rh) = rotated_size(state.source.width() as f32, state.source.height() as f32, preview.rotation);
            let displayed = (CROP_W / rw).min(CROP_H / rh) * state.zoom;
            (preview.image.clone(), rw * displayed, rh * displayed)
        });
        let (zoom, rotation, offset, saving) = (state.zoom, state.rotation, state.offset, state.saving);
        let can_commit = state.can_commit();
        let avatar = state.avatar;

        let (cx0, cy0) = (CROP_W / 2.0, CROP_H / 2.0);
        let stage = div()
            .id("crop-stage")
            .relative()
            .w(px(CROP_W))
            .h(px(CROP_H))
            .rounded(px(14.0))
            .overflow_hidden()
            .bg(alpha(tw::black(), 0.5))
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if let Some(state) = this.crop_state() {
                        state.drag = Some(((f32::from(event.position.x), f32::from(event.position.y)), state.offset));
                        cx.notify();
                    }
                }),
            )
            .children(preview.map(|(image, iw, ih)| {
                img(image)
                    .absolute()
                    .left(px(cx0 - iw / 2.0 + offset.0))
                    .top(px(cy0 - ih / 2.0 + offset.1))
                    .w(px(iw))
                    .h(px(ih))
            }))
            .child(
                // The frame: a 3px accent border with everything around it dimmed.
                div()
                    .absolute()
                    .left(px(cx0 - fw / 2.0))
                    .top(px(cy0 - fh / 2.0))
                    .w(px(fw))
                    .h(px(fh))
                    .border_3()
                    .border_color(Theme::accent_primary())
                    .when(avatar, |d| d.rounded_full())
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::hsla(0.0, 0.0, 0.0, 0.5),
                        offset: point(px(0.0), px(0.0)),
                        blur_radius: px(0.0),
                        spread_radius: px(2000.0),
                    }]),
            );

        let slider = |id: &'static str, path: &'static str, label: SharedString, fraction: f32, value: String, which: Slider, cx: &mut Context<Self>| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_none()
                        .w(px(80.0))
                        .child(icon(path, 16.0, Theme::text_tertiary()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_tertiary())
                                .child(label),
                        ),
                )
                .child(
                    div().flex_1().min_w_0().child(
                        crate::ui::Slider::new(SharedString::from(format!("crop-track-{id}")), fraction)
                            .range(0.0, 1.0)
                            .on_change(cx.listener(move |this, fraction: &f32, _, cx| {
                                if let Some(state) = this.crop_state() {
                                    match which {
                                        Slider::Zoom => state.zoom = 1.0 + fraction * 2.0,
                                        Slider::Rotate => state.rotation = (fraction * 360.0).round(),
                                    }
                                    state.clamp_offset();
                                }
                                cx.notify();
                            })),
                    ),
                )
                .child(
                    div()
                        .w(px(40.0))
                        .text_right()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(value)),
                )
        };

        let view = cx.entity().downgrade();
        Dialog::new("profile-crop")
            .max_width(512.0)
            .on_dismiss(move |_, cx| {
                let _ = view.update(cx, |this, cx| this.profile_close_dialog(cx));
            })
            .child(
                dialog_header()
                    .px(px(20.0))
                    .pt(px(20.0))
                    .pb(px(16.0))
                    .gap(px(6.0))
                    .child(dialog_title(t("serverSettings.imageCrop.title"), 18.0))
                    .child(dialog_description(t("serverSettings.imageCrop.description"), 14.0)),
            )
            .child(
                div()
                    .id("crop-body")
                    .flex()
                    .flex_col()
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.crop_mouse_move(event, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.crop_mouse_up(cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.crop_mouse_up(cx)))
                    .child(div().mx(px(20.0)).child(stage))
                    .child(
                        div()
                            .px(px(20.0))
                            .py(px(16.0))
                            .flex()
                            .flex_col()
                            .gap(px(16.0))
                            .child(slider(
                                "zoom",
                                "icons/solar-magnifer-zoom-in-bold.svg",
                                t("socialRoom.zoom"),
                                ((zoom - 1.0) / 2.0).clamp(0.0, 1.0),
                                format!("{}%", (zoom * 100.0).round() as i32),
                                Slider::Zoom,
                                cx,
                            ))
                            .child(slider(
                                "rotate",
                                "icons/lucide-refresh-cw.svg",
                                t("serverSettings.imageCrop.rotate"),
                                (rotation / 360.0).clamp(0.0, 1.0),
                                format!("{}°", rotation.round() as i32),
                                Slider::Rotate,
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .px(px(20.0))
                    .py(px(16.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_base(), 0.5))
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .id("crop-save")
                            .h(px(40.0))
                            .px(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(8.0))
                            .rounded(px(10.0))
                            .bg(Theme::accent_primary())
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::on_accent_button())
                            .when(can_commit, |d| d.cursor_pointer().hover(|s| s.bg(Theme::accent_primary_hover())))
                            .when(!can_commit, |d| d.opacity(0.6))
                            .when(saving, |d| d.child(crate::ui::spinner("crop-spin", 16.0, Theme::on_accent_button())))
                            .child(t("serverSettings.imageCrop.cropAndSave"))
                            .when(can_commit, |d| d.on_click(cx.listener(|this, _, _, cx| this.crop_commit(cx)))),
                    ),
            )
            .into_any_element()
    }

    fn crop_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
        let drag = match self.crop_state() {
            Some(state) => state.drag,
            None => return,
        };
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if let Some(((sx, sy), (ox, oy))) = drag {
            if let Some(state) = self.crop_state() {
                state.offset = (ox + x - sx, oy + y - sy);
                state.clamp_offset();
            }
            cx.notify();
        }
    }

    fn crop_mouse_up(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.crop_state() {
            state.drag = None;
        }
        cx.notify();
    }

    /// Web `handleSave`: crop, encode, hand the file to the profile draft.
    fn crop_commit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.crop_state() else { return };
        if !state.can_commit() {
            return;
        }
        state.saving = true;
        let (avatar, name, server, group) = (state.avatar, state.name.clone(), state.server, state.group);
        let channel = state.channel.clone();
        let guild = state.guild.clone();
        let orientation = state.orientation.clone();
        let guide_banner = orientation.is_some();
        let source = state.source.clone();
        let crop = state.crop_pixels();
        cx.notify();
        let work = cx.background_spawn(async move {
            let cropped = crop();
            let mut bytes = Vec::new();
            if guide_banner {
                let scaled = image::imageops::resize(&cropped, 1600, 552, image::imageops::FilterType::Lanczos3);
                let rgb = image::DynamicImage::ImageRgba8(scaled).to_rgb8();
                let result = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90).encode_image(&rgb);
                return (result.ok().map(|_| bytes), None);
            }
            let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
            let result = image::ImageEncoder::write_image(encoder, cropped.as_raw(), cropped.width(), cropped.height(), image::ExtendedColorType::Rgba8);
            let preview = result.is_ok().then(|| to_render_image(cropped));
            (result.ok().map(|_| bytes), preview)
        });
        cx.spawn(async move |this, cx| {
            let (bytes, preview) = work.await;
            let _ = this.update(cx, |this, cx| {
                if !this.crop_state().is_some_and(|state| Arc::ptr_eq(&state.source, &source)) {
                    return;
                }
                let stem = std::path::Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("image").to_owned();
                if let Some(target) = orientation {
                    this.ss_orientation_cropped(target, bytes, cx);
                    return;
                }
                if let Some(target) = guild {
                    if let Some(state) = this.server_settings.as_mut().filter(|s| s.general_crop.as_ref().and_then(|crop| crop.guild.as_ref()) == Some(&target)) {
                        if let (Some(bytes), Some(preview)) = (bytes, preview) {
                            let media = &mut state.general.media[target.2];
                            media.upload = Some(Arc::new(crate::rest::Upload::new(format!("{stem}.png"), "image/png", bytes)));
                            media.preview = Some(preview.into());
                            media.removed = false;
                        }
                        state.general_crop = None;
                        cx.notify();
                    }
                    return;
                }
                if group {
                    if let (Some(bytes), Some(preview)) = (bytes, preview) {
                        let upload = Arc::new(crate::rest::Upload::new(format!("{stem}.png"), "image/png", bytes));
                        if let Some(state) = this.edit_group.as_mut().filter(|s| s.crop_open()) {
                            crate::edit_group::set_cropped(state, upload, preview);
                        } else if let Some(state) = this.create_group.as_mut() {
                            crate::create_group::set_cropped(state, upload, preview);
                        }
                    }
                    if this.edit_group.as_mut().is_none_or(|state| !crate::edit_group::close_crop(state)) {
                        if let Some(state) = this.create_group.as_mut() {
                            crate::create_group::close_crop(state);
                        }
                    }
                    cx.notify();
                    return;
                }
                if let Some((channel, instance)) = channel {
                    if let Some(state) = this.channel_settings.as_mut().filter(|s| s.channel_id == channel && s.name.entity_id() == instance && s.avatar_crop.is_some()) {
                        if let (Some(bytes), Some(preview)) = (bytes, preview) {
                            state.general.avatar_upload = Some(Arc::new(crate::rest::Upload::new(format!("{stem}.png"), "image/png", bytes)));
                            state.general.avatar_preview = Some(preview);
                            state.general.avatar_removed = false;
                        }
                        state.avatar_crop = None;
                        cx.notify();
                    }
                    return;
                }
                if server {
                    if let (Some(bytes), Some(preview), Some(draft)) =
                        (bytes, preview, this.settings.as_mut().and_then(|s| s.server_profile.as_mut())) {
                        let file = (format!("{stem}.png"), bytes);
                        if avatar {
                            draft.avatar_upload = Some(crate::user_settings::Picked { file, preview });
                            draft.avatar_removed = false;
                        } else {
                            draft.banner_upload = Some(crate::user_settings::Picked { file, preview });
                            draft.banner_removed = false;
                        }
                    }
                } else if let (Some(bytes), Some(preview), Some(draft)) =
                    (bytes, preview, this.settings.as_mut().and_then(|s| s.profile.as_mut())) {
                    let file = (format!("{stem}.png"), bytes);
                    if avatar {
                        draft.avatar_upload = Some(file);
                        draft.avatar_preview = Some(preview);
                        draft.avatar_removed = false;
                    } else {
                        draft.banner_upload = Some(file);
                        draft.banner_preview = Some(preview);
                        draft.banner_removed = false;
                        draft.banner.clear();
                    }
                }
                this.profile_close_dialog(cx);
            });
        })
        .detach();
    }
}

// ---------------------------------------------------------------------------
// Colour picker
// ---------------------------------------------------------------------------

pub(crate) fn parse_hex(text: &str) -> Option<(f32, f32, f32)> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some((((value >> 16) & 255) as f32 / 255.0, ((value >> 8) & 255) as f32 / 255.0, (value & 255) as f32 / 255.0))
}

fn rgb_to_hsv((r, g, b): (f32, f32, f32)) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (if hue < 0.0 { hue + 360.0 } else { hue }, if max == 0.0 { 0.0 } else { delta / max }, max)
}

fn hex_to_hsv(hex: &str) -> (f32, f32, f32) {
    rgb_to_hsv(parse_hex(hex).unwrap_or((0.39, 0.4, 0.95)))
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

fn hsv_to_hex(h: f32, s: f32, v: f32) -> String {
    let (r, g, b) = hsv_to_rgb(h, s, v);
    format!("#{:02x}{:02x}{:02x}", (r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

impl HomeView {
    fn color_state(&mut self) -> Option<&mut ColorState> {
        match self.settings.as_mut()?.profile_dialog.as_mut()? {
            ProfileDialog::Color(state) => Some(state),
            _ => None,
        }
    }

    /// The colour picker as a popover under the swatch (system-picker style: square, hue bar, hex, RGB).
    fn color_popover(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.color_state() else { return div().into_any_element() };
        let (hsv, hex_input, at, previous) = ((state.hue, state.sat, state.val), state.hex.clone(), state.at, state.previous);
        let view = cx.entity().downgrade();
        let close = view.clone();
        let position = crate::ui::anchor::trigger_at(at)
            .map(|bounds| point(bounds.left(), bounds.bottom() + px(6.0)))
            .unwrap_or_else(|| point(at.x - px(24.0), at.y + px(16.0)));
        crate::ui::popover(position)
            .width(px(272.0))
            .on_dismiss(move |_, cx| {
                let _ = close.update(cx, |this, cx| this.profile_close_dialog(cx));
            })
            .child(
                div().p(px(12.0)).child(
                    crate::ui::ColorPicker::new("profile-color", hsv)
                        .previous(previous)
                        .width(248.0)
                        .hex(crate::ui::Field::new("color-hex", &hex_input).box_height(36.0))
                        .on_change(move |(h, s, v), _, cx| {
                            let _ = view.update(cx, |this, cx| this.color_pick(h, s, v, cx));
                        }),
                ),
            )
            .into_any_element()
    }

    fn color_pick(&mut self, hue: f32, sat: f32, val: f32, cx: &mut Context<Self>) {
        let Some(state) = self.color_state() else { return };
        state.hue = hue;
        state.sat = sat;
        state.val = val;
        let input = state.hex.clone();
        let hex = hsv_to_hex(hue, sat, val);
        input.update(cx, |input, cx| input.set_text(&hex, cx));
        self.profile_apply_color(cx);
    }
}

#[allow(dead_code)]
fn _unused(_: Pixels) {}

// ---------------------------------------------------------------------------
// Username change
// ---------------------------------------------------------------------------

pub(crate) struct UsernameState {
    pub new: gpui::Entity<crate::input::TextInput>,
    pub password: gpui::Entity<crate::input::TextInput>,
    pub error: String,
    pub password_error: String,
    pub suggestions: Vec<String>,
    pub checking: bool,
    pub success: bool,
    pub submitting: bool,
    google_token: Option<String>,
    google_busy: bool,
    epoch: u64,
}

impl HomeView {
    pub(crate) fn profile_open_email(&mut self, cx: &mut Context<Self>) {
        self.open_change_email(cx);
    }

    pub(crate) fn profile_open_username(&mut self, cx: &mut Context<Self>) {
        let username = self.data().map(|d| d.me.username.clone()).unwrap_or_default();
        let new = cx.new(|cx| {
            let mut input = crate::input::TextInput::new(crate::i18n::tr("profile.newUsernamePlaceholder"), false, cx).with_lowercase();
            input.set_text(&username, cx);
            input
        });
        let password = cx.new(|cx| crate::input::TextInput::new(crate::i18n::tr("profile.currentPasswordPlaceholder"), true, cx));
        cx.subscribe(&new, |this, input, _: &crate::input::Edited, cx| {
            let text = input.read(cx).text().to_lowercase();
            this.username_edited(text, cx);
        })
        .detach();
        cx.subscribe(&password, |this, _, _: &crate::input::Edited, cx| {
            if let Some(ProfileDialog::Username(state)) = this.settings.as_mut().and_then(|s| s.profile_dialog.as_mut()) {
                state.password_error.clear();
                cx.notify();
            }
        })
        .detach();
        if let Some(state) = self.settings.as_mut() {
            state.profile_dialog = Some(ProfileDialog::Username(UsernameState {
                new,
                password,
                error: String::new(),
                password_error: String::new(),
                suggestions: Vec::new(),
                checking: false,
                success: false,
                submitting: false,
                google_token: None,
                google_busy: false,
                epoch: 0,
            }));
            cx.notify();
        }
    }

    fn username_state(&mut self) -> Option<&mut UsernameState> {
        match self.settings.as_mut()?.profile_dialog.as_mut()? {
            ProfileDialog::Username(state) => Some(state),
            _ => None,
        }
    }

    /// Web `handleUsernameChange` + the debounced `checkUsernameAvailability`.
    fn username_edited(&mut self, value: String, cx: &mut Context<Self>) {
        let own = self.data().map(|d| d.me.username.clone()).unwrap_or_default();
        let Some(state) = self.username_state() else { return };
        state.epoch += 1;
        let epoch = state.epoch;
        let input_id = state.new.entity_id();
        state.suggestions.clear();
        state.error.clear();
        let trimmed = value.trim().to_owned();
        if trimmed.is_empty() || trimmed == own {
            state.checking = false;
            cx.notify();
            return;
        }
        if let Some(message) = crate::rules::validate_username(&trimmed) {
            state.error = message;
            state.checking = false;
            cx.notify();
            return;
        }
        state.checking = true;
        cx.notify();
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
            let still_current = this
                .update(cx, |this, _| this.username_state().is_some_and(|s| s.epoch == epoch && s.new.entity_id() == input_id))
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let name = trimmed.clone();
            let work = cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::auth::check_username(&api, &name)
            });
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.username_state().filter(|s| s.epoch == epoch && s.new.entity_id() == input_id) else { return };
                state.checking = false;
                match result {
                    Ok(response) if response.available => {}
                    Ok(response) => {
                        state.error = crate::i18n::tr("profile.usernameAlreadyTaken").to_owned();
                        state.suggestions = response.suggestions;
                    }
                    Err(_) => state.error = crate::i18n::tr("profile.usernameCheckFailed").to_owned(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn username_submit(&mut self, cx: &mut Context<Self>) {
        let own = self.data().map(|d| d.me.username.clone()).unwrap_or_default();
        let has_password = self.data().and_then(|d| d.me.has_password).unwrap_or(true);
        let owner = self.data().map(|d| d.me.id);
        let generation = self.realtime.generation;
        let Some(state) = self.username_state() else { return };
        if state.submitting || state.checking || state.google_busy || !state.error.is_empty() {
            return;
        }
        let new = state.new.read(cx).text().trim().to_lowercase();
        let password = state.password.read(cx).text().trim().to_owned();
        if new.is_empty() {
            state.error = crate::i18n::tr("profile.usernameRequired").to_owned();
            cx.notify();
            return;
        }
        if has_password && password.is_empty() {
            state.password_error = crate::i18n::tr("profile.passwordRequired").to_owned();
            cx.notify();
            return;
        }
        if let Some(message) = crate::rules::validate_username(&new) {
            state.error = message;
            cx.notify();
            return;
        }
        if new == own {
            return;
        }
        if !has_password && state.google_token.is_none() {
            state.password_error = crate::i18n::tr("profile.googleVerifyRequired").to_owned();
            cx.notify();
            return;
        }
        state.submitting = true;
        let input_id = state.new.entity_id();
        let google_token = state.google_token.clone();
        cx.notify();
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let sent = new.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::auth::update_username(
                &api,
                &crate::rest::auth::AuthAPIUpdateUsernameData { username: sent, password: has_password.then_some(password), google_id_token: if has_password { None } else { google_token } },
            )
        });
        cx.spawn(async move |this, cx| {
            let ok = work.await.is_ok();
            let _ = this.update(cx, |this, cx| {
                if this.data().map(|d| d.me.id) != owner || this.realtime.generation != generation { return; }
                if ok {
                    if let Some(data) = this.data_mut() {
                        data.me.username = new.clone();
                    }
                }
                if let Some(state) = this.username_state().filter(|s| s.new.entity_id() == input_id) {
                    state.submitting = false;
                    state.success = ok;
                    if !ok && !has_password { state.google_token = None; }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn username_google_verify(&mut self, cx: &mut Context<Self>) {
        let generation = self.realtime.generation;
        let owner = self.data().map(|d| d.me.id);
        let Some(state) = self.username_state() else { return };
        if state.google_busy || state.submitting { return; }
        state.google_busy = true;
        state.password_error.clear();
        let input_id = state.new.entity_id();
        let work = cx.background_spawn(async move {
            let api = crate::api::Api::new().map_err(|e| e.to_string())?;
            let flow = crate::google::start()?;
            let code = flow.result.recv_timeout(std::time::Duration::from_secs(3 * 60)).map_err(|_| "timeout".to_owned())??;
            api.google_exchange(&code, &flow.redirect_uri, &flow.verifier).map_err(|e| e.message)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.data().map(|d| d.me.id) != owner { return; }
                let Some(state) = this.username_state().filter(|s| s.new.entity_id() == input_id) else { return };
                state.google_busy = false;
                match result {
                    Ok(token) => state.google_token = Some(token),
                    Err(_) => state.password_error = crate::i18n::tr("auth.google.error").to_owned(),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn username_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = |key: &'static str| SharedString::from(crate::i18n::tr(key).to_owned());
        let own = self.data().map(|d| d.me.username.clone()).unwrap_or_default();
        let has_password = self.data().and_then(|d| d.me.has_password).unwrap_or(true);
        let Some(state) = self.username_state() else { return div().into_any_element() };
        let (new, password) = (state.new.clone(), state.password.clone());
        let (error, password_error, suggestions, checking, success, submitting) =
            (state.error.clone(), state.password_error.clone(), state.suggestions.clone(), state.checking, state.success, state.submitting);
        let typed = new.read(cx).text().trim().to_owned();
        let pass = password.read(cx).text().trim().to_owned();
        let (google_busy, google_verified) = (state.google_busy, state.google_token.is_some());
        let disabled = typed.is_empty() || typed == own || !error.is_empty() || checking || (if has_password { pass.is_empty() } else { !google_verified }) || submitting || google_busy;
        let disabled_reason = if typed.is_empty() {
            t("profile.usernameRequired")
        } else if typed == own {
            crate::i18n::tr("profile.usernameUnchanged").into()
        } else if !error.is_empty() {
            error.clone().into()
        } else if has_password && pass.is_empty() {
            t("profile.passwordRequired")
        } else if !has_password && !google_verified {
            t("profile.googleVerifyRequired")
        } else {
            SharedString::default()
        };
        let view = cx.entity().downgrade();
        let label = |key: &'static str| {
            div()
                .mb(px(8.0))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_muted())
                .child(SharedString::from(crate::i18n::tr(key).to_owned()))
        };
        let help = |text: String| {
            div()
                .mt(px(8.0))
                .px(px(2.0))
                .text_size(px(11.0))
                .line_height(px(16.5))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(tw::red_400())
                .child(SharedString::from(text))
        };
        let dialog = Dialog::new("profile-username").max_width(512.0).on_dismiss(move |_, cx| {
            let _ = view.update(cx, |this, cx| this.profile_close_dialog(cx));
        });
        if success {
            return dialog
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(40.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(56.0))
                                .rounded_full()
                                .bg(alpha(tw::green_500(), 0.15))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("icons/solar-check-circle-bold.svg", 32.0, tw::green_400())),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(19.25))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_primary())
                                        .child(t("profile.usernameChanged")),
                                )
                                .child(
                                    div()
                                        .mt(px(4.0))
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(Theme::text_tertiary())
                                        .child(SharedString::from(format!("@{typed}"))),
                                ),
                        ),
                )
                .into_any_element();
        }
        let status_icon: Option<AnyElement> = if checking {
            Some(crate::ui::spinner("username-check", 16.0, Theme::text_muted()).into_any_element())
        } else if !typed.is_empty() && error.is_empty() {
            Some(icon("icons/solar-check-circle-bold.svg", 16.0, tw::green_400()).into_any_element())
        } else if !error.is_empty() {
            Some(icon("icons/lucide-x.svg", 16.0, tw::red_400()).into_any_element())
        } else {
            None
        };
        dialog
            .child(
                dialog_header()
                    .px(px(20.0))
                    .pt(px(20.0))
                    .pb(px(16.0))
                    .gap(px(6.0))
                    .child(dialog_title(t("profile.changeUsername"), 18.0))
                    .child(dialog_description(t("profile.changeUsernameDesc"), 14.0)),
            )
            .child(
                div()
                    .px(px(20.0))
                    .pb(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .child(label("profile.newUsername"))
                            .child(
                                div()
                                    .relative()
                                    .child(crate::ui::Field::new("profile-new-username", &new).icon("icons/solar-user-bold-duotone.svg"))
                                    .children(status_icon.map(|el| div().absolute().top_0().bottom_0().right(px(12.0)).flex().items_center().child(el))),
                            )
                            .children((!error.is_empty()).then(|| help(error.clone()))),
                    )
                    .children((!suggestions.is_empty()).then(|| {
                        div().child(label("profile.suggestedUsernames")).child(div().flex().flex_wrap().gap(px(6.0)).children(
                            suggestions.iter().map(|suggestion| {
                                let value = suggestion.clone();
                                div()
                                    .id(SharedString::from(format!("suggest-{suggestion}")))
                                    .flex()
                                    .items_center()
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded_full()
                                    .bg(alpha(Theme::surface_inset(), 0.5))
                                    .text_size(px(13.0))
                                    .line_height(px(19.5))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Theme::surface_inset()).text_color(Theme::text_primary()))
                                    .child(SharedString::from(format!("@{suggestion}")))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(state) = this.username_state() {
                                            let input = state.new.clone();
                                            input.update(cx, |input, cx| input.set_text(&value, cx));
                                            this.username_edited(value.clone(), cx);
                                        }
                                    }))
                            }),
                        ))
                    }))
                    .children(has_password.then(|| div()
                        .child(label("profile.currentPassword"))
                        .child(crate::ui::Field::new("profile-username-password", &password).password())
                        .children((!password_error.is_empty()).then(|| help(password_error.clone())))))
                    .children((!has_password).then(|| div().w_full().flex().flex_col().gap(px(8.0))
                        .child(dialog_description(t("profile.googleAccountVerifyHint"), 13.0))
                        .child(crate::ui::Btn::new("username-google-verify", if google_verified { t("profile.googleVerified") } else { t("profile.googleVerifyRequired") })
                            .kind(crate::ui::BtnKind::Secondary).loading(google_busy).disabled(google_verified || submitting)
                            .disabled_reason(t("profile.googleVerified"))
                            .on_click(cx.listener(|this, _, _, cx| this.username_google_verify(cx))))
                        .children((!password_error.is_empty()).then(|| help(password_error.clone()))))),
            )
            .child(
                div()
                    .px(px(20.0))
                    .py(px(16.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_base(), 0.5))
                    .flex()
                    .justify_end()
                    .child(
                        div().w(px(144.0)).child(crate::ui::Btn::new("username-submit", t("profile.change"))
                            .height(40.0).disabled(disabled).loading(submitting || google_busy)
                            .when(!disabled_reason.is_empty(), |button| button.disabled_reason(disabled_reason))
                            .on_click(cx.listener(|this, _, _, cx| this.username_submit(cx)))),
                    ),
            )
            .into_any_element()
    }
}
