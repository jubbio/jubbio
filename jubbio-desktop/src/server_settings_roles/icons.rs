use super::*;
use crate::rest::Upload;
use crate::server_settings::UploadTarget;
use crate::ui::{Button, SimpleTooltip};
use image::{AnimationDecoder, ImageDecoder};
use std::io::{Cursor, Read};
use std::sync::Arc;

// SimpleTooltip also updates the GIF hover state using the same key.
const ROLE_EMOJI: &str = "ss-role-icon-emoji";
const MAX_BYTES: usize = 512 * 1024;
const MAX_SIDE: u32 = 256;
const MAX_FRAMES: usize = 24;

pub(crate) fn role_icon_limits() -> String {
    crate::i18n::format(
        "roles.iconLimits",
        &[("kb", &(MAX_BYTES / 1024).to_string()), ("side", &MAX_SIDE.to_string())],
    )
}

pub(crate) fn role_gif_description(unlocked: bool) -> String {
    crate::i18n::format(
        if unlocked {
            "roles.iconGif"
        } else {
            "roles.iconGifLocked"
        },
        &[("frames", &MAX_FRAMES.to_string())],
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RoleIcon {
    Emoji(String),
    Image(String),
}

impl RoleIcon {
    pub(crate) fn new(emoji: Option<&str>, url: Option<&str>) -> Option<Self> {
        if let Some(url) = url.filter(|url| valid_icon_url(url)) {
            return Some(Self::Image(url.to_owned()));
        }
        emoji.filter(|s| !s.is_empty()).map(|s| Self::Emoji(s.to_owned()))
    }
}

fn valid_icon_url(url: &str) -> bool {
    let Some((guild, file)) = url
        .strip_prefix("https://cdn.jubbio.com/role-icons/")
        .and_then(|s| s.split_once('/'))
    else {
        return false;
    };
    let Some(hash) = file.strip_suffix(".png").or_else(|| file.strip_suffix(".gif")) else {
        return false;
    };
    (1..=19).contains(&guild.len())
        && !guild.starts_with('0')
        && guild.bytes().all(|b| b.is_ascii_digit())
        && hash.len() == 32
        && hash.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl RoleForm {
    pub(super) fn icon_dirty(&self) -> bool {
        self.icon_upload.is_some() || self.icon.as_ref() != self.orig.as_ref().and_then(|r| r.icon.as_ref())
    }

    pub(super) fn icon_changes(&self) -> (Option<String>, Option<Upload>) {
        if self.orig.as_ref().is_some_and(Role::is_all) || !self.icon_dirty() {
            return (None, None);
        }
        if let Some(upload) = &self.icon_upload {
            return (None, Some(upload.file.clone()));
        }
        match &self.icon {
            Some(RoleIcon::Emoji(value)) => (Some(value.clone()), None),
            None => (Some(String::new()), None),
            Some(RoleIcon::Image(_)) => (None, None),
        }
    }
}

pub(crate) struct RoleIconUpload {
    file: Upload,
    preview: Arc<gpui::Image>,
    poster: Option<Arc<gpui::Image>>,
}

fn read_icon(path: &std::path::Path, animated: bool) -> Option<RoleIconUpload> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let format = check_icon(&bytes, &ext, animated)?;
    let preview = Arc::new(gpui::Image::from_bytes(format, bytes.clone()));
    let poster = if animated {
        let mut png = Cursor::new(Vec::new());
        image::load_from_memory(&bytes).ok()?.write_to(&mut png, image::ImageFormat::Png).ok()?;
        Some(Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png.into_inner())))
    } else {
        None
    };
    Some(RoleIconUpload {
        file: Upload::new(format!("icon.{ext}"), format!("image/{ext}"), bytes),
        preview,
        poster,
    })
}

fn check_icon(bytes: &[u8], ext: &str, animated: bool) -> Option<gpui::ImageFormat> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return None;
    }
    let reader = Cursor::new(bytes);
    let fits = |(w, h)| (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h);
    let format = match (animated, ext, image::guess_format(bytes).ok()?) {
        (true, "gif", image::ImageFormat::Gif) => {
            let decoder = image::codecs::gif::GifDecoder::new(reader).ok()?;
            if !fits(decoder.dimensions()) {
                return None;
            }
            let mut count = 0;
            for frame in decoder.into_frames() {
                frame.ok()?;
                count += 1;
                if count > MAX_FRAMES {
                    return None;
                }
            }
            return (count > 0).then_some(gpui::ImageFormat::Gif);
        }
        (false, "png", image::ImageFormat::Png) => {
            let decoder = image::codecs::png::PngDecoder::new(reader).ok()?;
            if !fits(decoder.dimensions()) || decoder.is_apng().ok()? {
                return None;
            }
            gpui::ImageFormat::Png
        }
        (false, "webp", image::ImageFormat::WebP) => {
            let decoder = image::codecs::webp::WebPDecoder::new(reader).ok()?;
            if !fits(decoder.dimensions()) || decoder.has_animation() {
                return None;
            }
            gpui::ImageFormat::Webp
        }
        _ => return None,
    };
    image::load_from_memory(bytes).ok()?;
    Some(format)
}

// Grouped roles decorate headings. Messages can show the highest icon of either kind.
fn ranked_icon<'a>(
    catalog: &std::collections::HashMap<String, serde_json::Value>,
    ids: impl IntoIterator<Item = &'a str>,
    hoist: Option<bool>,
) -> Option<(RoleIcon, String)> {
    ids.into_iter()
        .filter_map(|id| {
            let role = catalog.get(id)?;
            let position = crate::wire::uint(&role["position"])?;
            if position == 0 || hoist.is_some_and(|h| h != (role["hoist"] == true)) {
                return None;
            }
            let icon = RoleIcon::new(role["unicode_emoji"].as_str(), role["icon_url"].as_str())?;
            Some(((position, id.len(), id), icon, role))
        })
        .min_by_key(|(rank, _, _)| *rank)
        .map(|(_, icon, role)| {
            (
                icon,
                crate::server_settings::decode_entities(role["name"].as_str().unwrap_or_default()),
            )
        })
}

fn play_role_icon(row: &str) -> bool {
    (crate::profile_effects::role_icon_autoplay() || crate::ui::gif::hovered(row)) && crate::navigation::animations_enabled()
}

impl HomeView {
    pub(crate) fn member_role_icon<'a>(
        &mut self,
        guild: &str,
        ids: impl IntoIterator<Item = &'a str>,
        hoist: Option<bool>,
        row: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (icon, name) = ranked_icon(self.stores.guild_roles.get(guild)?, ids, hoist)?;
        let key = format!("{row}-role-icon");
        Some(
            div()
                .id(SharedString::from(key.clone()))
                .flex_none()
                .size(px(16.0))
                .simple_tooltip(key, name)
                .child(self.role_icon_image(&icon, 16.0, row, cx))
                .into_any_element(),
        )
    }

    pub(super) fn role_icon_image(&mut self, icon: &RoleIcon, size: f32, row: &str, cx: &mut Context<Self>) -> AnyElement {
        let emoji_url;
        let url = match icon {
            RoleIcon::Emoji(value) if value.starts_with("<a:") => {
                let id = value.trim_end_matches('>').rsplit(':').next().unwrap_or_default();
                if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
                    return div().size(px(size)).into_any_element();
                }
                emoji_url = crate::chat::emoji::guild_emoji_url(id, true);
                emoji_url.as_str()
            }
            RoleIcon::Emoji(value) => return self.emoji_picture(value, size, cx),
            RoleIcon::Image(url) => url.as_str(),
        };
        let playing = url.ends_with(".gif") && play_role_icon(row);
        div()
            .size(px(size))
            .flex_none()
            .children(
                self.images
                    .get_fit_playing(url, (size * 2.0) as u32, playing, cx)
                    .map(|image| {
                        crate::media::picture(image, url)
                            .size_full()
                            .object_fit(gpui::ObjectFit::Contain)
                    }),
            )
            .into_any_element()
    }

    pub(crate) fn ss_role_set_emoji(&mut self, editor: gpui::EntityId, value: String, cx: &mut Context<Self>) {
        let Some(form) = self
            .ss_role_form_mut()
            .filter(|f| f.name.entity_id() == editor && !f.saving)
        else {
            return;
        };
        form.icon_request = 0;
        form.icon_upload = None;
        form.icon = RoleIcon::new(Some(&value), None);
        cx.notify();
    }

    pub(crate) fn ss_role_pick_icon(&mut self, animated: bool, cx: &mut Context<Self>) {
        let Some(state) = self
            .server_settings
            .as_ref()
            .filter(|s| s.upload_picker == Some(UploadTarget::RoleIcon))
        else {
            return;
        };
        let guild = state.guild_id.clone();
        let tier = self
            .stores
            .guild_fuel
            .get(&guild)
            .and_then(|v| crate::wire::uint(&v["boost_tier"]))
            .unwrap_or(0);
        if !self.resolved_guild_access(&guild).has(1 << 41) || (animated && tier < 1) {
            return;
        }
        self.server_settings.as_mut().unwrap().upload_picker = None;
        cx.notify();
        let Some(form) = self
            .ss_role_form_mut()
            .filter(|f| !f.saving && !f.orig.as_ref().is_some_and(Role::is_all))
        else {
            return;
        };
        let request = crate::navigation::next_request_epoch();
        form.icon_request = request;
        let extensions = if animated {
            vec!["gif".into()]
        } else {
            vec!["png".into(), "webp".into()]
        };
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters: vec![(crate::i18n::tr("roles.icon").into(), extensions)],
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let icon = cx.background_spawn(async move { read_icon(&path, animated) }).await;
            let _ = this.update(cx, |this, cx| {
                let Some(form) = this
                    .ss_role_form_mut()
                    .filter(|f| f.icon_request == request && !f.saving)
                else {
                    return;
                };
                if let Some(icon) = icon {
                    form.icon = None;
                    form.icon_upload = Some(icon);
                } else {
                    this.toast(
                        crate::auth::ToastKind::Error,
                        crate::i18n::tr("roles.invalidIcon"),
                        "",
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn ss_role_icon_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let Some(form) = self.ss_role_form_mut() else {
            return div().into_any_element();
        };
        let editor = form.name.entity_id();
        let has_icon = form.icon_upload.is_some() || form.icon.is_some();
        let preview = if let Some(upload) = &form.icon_upload {
            let image = upload.poster.as_ref().filter(|_| !play_role_icon(ROLE_EMOJI)).unwrap_or(&upload.preview);
            gpui::img(image.clone())
                .size(px(28.0))
                .object_fit(gpui::ObjectFit::Contain)
                .into_any_element()
        } else if let Some(value) = form.icon.clone() {
            self.role_icon_image(&value, 28.0, ROLE_EMOJI, cx)
        } else {
            icon(
                "icons/solar-emoji-funny-circle-bold-duotone.svg",
                24.0,
                Theme::text_secondary(),
            )
            .into_any_element()
        };
        let emoji_button = div()
            .id(ROLE_EMOJI)
            .debug_selector(|| ROLE_EMOJI.into())
            .relative()
            .size(px(48.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_inset(), 0.5))
            .cursor_pointer()
            .hover(|s| s.border_color(Theme::accent_primary()).bg(Theme::accent_subtle()))
            .simple_tooltip(ROLE_EMOJI, tr("roles.chooseEmoji"))
            .child(crate::ui::anchor::probe(ROLE_EMOJI))
            .child(preview)
            .child(
                div()
                    .absolute()
                    .bottom(px(-4.0))
                    .right(px(-4.0))
                    .rounded_full()
                    .p(px(2.0))
                    .bg(Theme::surface_raised())
                    .child(icon(
                        if has_icon {
                            "icons/solar-pen-bold.svg"
                        } else {
                            "icons/lucide-plus.svg"
                        },
                        14.0,
                        Theme::text_secondary(),
                    )),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(anchor) = crate::ui::anchor::bounds(ROLE_EMOJI) {
                    this.open_role_icon_emoji(anchor, cx);
                }
            }));
        div()
            .w_full()
            .border_t_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .p(px(16.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(emoji_button)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("roles.icon")),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(Theme::text_tertiary())
                            .child(tr("roles.iconDescription")),
                    ),
            )
            .when(has_icon, |row| {
                row.child(
                    Button::frame("ss-role-icon-remove")
                        .flex_none()
                        .size(px(32.0))
                        .cursor_pointer()
                        .rounded(px(8.0))
                        .hover(|s| s.bg(alpha(tw::red_500(), 0.1)))
                        .simple_tooltip("ss-role-remove-tip", tr("roles.removeIcon"))
                        .child(icon(
                            "icons/solar-trash-bin-trash-bold-duotone.svg",
                            16.0,
                            tw::red_400(),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| this.ss_role_set_emoji(editor, String::new(), cx))),
                )
            })
            .child(
                Button::frame("ss-role-icon-upload")
                    .flex_none()
                    .whitespace_nowrap()
                    .h(px(32.0))
                    .px(px(12.0))
                    .gap(px(6.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .cursor_pointer()
                    .hover(|s| s.border_color(Theme::accent_primary()).bg(Theme::accent_subtle()))
                    .text_size(px(13.0))
                    .text_color(Theme::text_primary())
                    .child(icon(
                        "icons/solar-upload-minimalistic-bold-duotone.svg",
                        16.0,
                        Theme::text_secondary(),
                    ))
                    .child(tr("roles.uploadIcon"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.server_settings.as_mut() {
                            state.upload_picker = Some(UploadTarget::RoleIcon);
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[gpui::test]
    fn role_icon_can_be_changed_cleared_and_reset_in_the_editor(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
            let view = cx.new(|cx| HomeView::create(cx, false));
            view.update(cx, |view, cx| {
                view.ss_fixture(cx);
                view.ss_role_open_edit(
                    Role::from_api(&GetGuildRolesResponseRolesItem {
                        id: "2".into(),
                        position: 1,
                        name: "Design".into(),
                        unicode_emoji: Some("⭐".into()),
                        ..Default::default()
                    }),
                    cx,
                );
                let editor = view.ss_role_form_mut().unwrap().name.entity_id();
                assert!(!view.ss_roles_dirty(cx));
                view.ss_role_set_emoji(editor, "🎨".into(), cx);
                assert!(view.ss_roles_dirty(cx));
                assert_eq!(view.ss_role_form_mut().unwrap().icon_changes().0.as_deref(), Some("🎨"));
                view.ss_role_set_emoji(editor, String::new(), cx);
                assert_eq!(view.ss_role_form_mut().unwrap().icon_changes().0.as_deref(), Some(""));
                view.ss_roles_reset(cx);
                assert!(!view.ss_roles_dirty(cx));
                assert_eq!(
                    view.ss_role_form_mut().unwrap().icon,
                    Some(RoleIcon::Emoji("⭐".into()))
                );
                view.ss_role_open_create(cx);
                view.ss_role_set_emoji(editor, "🎨".into(), cx);
                assert!(view.ss_role_form_mut().unwrap().icon.is_none());
            });
        });
    }

    #[test]
    fn role_icon_checks_file_type_dimensions_and_frame_limit() {
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::new(256, 1)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert!(check_icon(png.get_ref(), "png", false).is_some());
        assert!(check_icon(png.get_ref(), "webp", false).is_none());
        assert!(check_icon(png.get_ref(), "png", true).is_none());
        png.get_mut().resize(MAX_BYTES + 1, 0);
        assert!(check_icon(png.get_ref(), "png", false).is_none());
        let mut wide = Cursor::new(Vec::new());
        image::RgbaImage::new(257, 1)
            .write_to(&mut wide, image::ImageFormat::WebP)
            .unwrap();
        assert!(check_icon(wide.get_ref(), "webp", false).is_none());
        let gif = |frames| {
            let mut bytes = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
            bytes.extend([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 68, 1, 0].repeat(frames));
            bytes.push(0x3b);
            bytes
        };
        assert!(check_icon(&gif(24), "gif", true).is_some());
        assert!(check_icon(&gif(25), "gif", true).is_none());
        assert!(check_icon(&gif(1), "gif", false).is_none());
    }

    #[test]
    fn role_icon_uses_the_catalog_and_filters_grouped_roles() {
        let mut stores = crate::gw_stores::GatewayStores::default();
        let url = "https://cdn.jubbio.com/role-icons/1/0123456789abcdef0123456789abcdef.gif";
        stores.snapshot(&json!({"guilds":[{"id":"1","roles":["3"],"guild_roles":[
            {"id":"2","position":1,"hoist":true,"icon_url":url},
            {"id":"3","position":2,"icon_url":"https://example.com/bad.png","unicode_emoji":"⭐"},
            {"id":"4","position":0,"unicode_emoji":"🎨"}
        ]}]}));
        let catalog = &stores.guild_roles["1"];
        let ids = ["4", "3", "2"];
        assert_eq!(ranked_icon(catalog, ids, None).unwrap().0, RoleIcon::Image(url.into()));
        assert_eq!(
            ranked_icon(catalog, ids, Some(false)).unwrap().0,
            RoleIcon::Emoji("⭐".into())
        );
        assert!(ranked_icon(catalog, ["3", "4"], Some(true)).is_none());
    }
}
