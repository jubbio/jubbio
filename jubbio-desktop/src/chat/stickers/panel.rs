use super::super::emoji_picker::{picker_header, picker_search, prefs, COMPOSER_WIDTH, TAB_CLEARANCE};
use super::*;
use crate::{
    app_api::stickers::{Change, UserPack},
    input::{Edited, TextInput},
    rest::{Multipart, Upload},
    server_settings_emojis::expression,
};
use gpui::{Div, Entity, Stateful};

mod klipy;
mod personal;
mod groups;
use std::collections::HashSet;
use super::links::{looks_like_link, pack_token, pack_url};
mod upload;

#[derive(Clone, Copy)]
struct PackQuota {
    used: usize,
    limit: usize,
}

impl PackQuota {
    fn full(self) -> bool {
        self.used >= self.limit
    }
}

const TILE_H: f32 = 86.0;
const GAP: f32 = 5.0;

type Settings = Option<(String, u64)>;

// Artwork ships with the client. Show it even while the remote catalog is loading.
// An explicit server entry (including available=false) always takes precedence.
fn picker_catalog(mut rows: Vec<Sticker>) -> Vec<Sticker> {
    static PACK: OnceLock<Vec<Sticker>> = OnceLock::new();
    let pack = PACK.get_or_init(|| {
        let mut items: Vec<Sticker> = serde_json::from_str(include_str!(concat!(
            env!("JUBBIO_SHARED_SRC"),
            "/data/stickers/catalog.json"
        )))
        .expect("invalid bundled sticker catalog");
        for item in &mut items {
            item.standard = true;
            item.available = Some(true);
        }
        items
    });
    for sticker in pack {
        if !rows.iter().any(|row| row.id == sticker.id) {
            rows.push(sticker.clone());
        }
    }
    rows
}

#[test]
fn picker_shows_bundled_stickers_once_without_overriding_server_availability() {
    let pack = picker_catalog(vec![]);
    assert_eq!(pack.len(), STANDARD.len());
    for (i, item) in pack.iter().enumerate() {
        assert_eq!(item.id, (i + 1).to_string());
        assert!(item.standard && item.sound_url.is_none());
        assert_eq!(item.animated, matches!(STANDARD[i].art, Artwork::Apng(_)));
    }
    let mut old = pack[..9].to_vec();
    old[0].available = Some(false);
    let merged = picker_catalog(old);
    assert_eq!(merged.len(), pack.len());
    assert_eq!(merged[0].available, Some(false));
    assert_eq!(merged[14].name, "Typing");
}

// Only one account/session snapshot, never stored on disk. Management always revalidates.
pub(crate) struct Catalog {
    owner: i64,
    loaded: std::time::Instant,
    rows: Arc<[Sticker]>,
    packs: Arc<Vec<UserPack>>,
    stars: HashSet<String>,
}

impl Catalog {
    fn fresh(&self, owner: i64) -> bool {
        self.owner == owner && self.loaded.elapsed() < std::time::Duration::from_secs(60)
    }
}

#[test]
fn sticker_catalog_is_short_lived_and_account_scoped() {
    let mut cache = Catalog {
        owner: 5,
        packs: Arc::default(),
        stars: HashSet::new(),
        loaded: std::time::Instant::now(),
        rows: picker_catalog(vec![]).into(),
    };
    assert!(cache.fresh(5));
    assert!(!cache.fresh(6));
    cache.loaded -= std::time::Duration::from_secs(61);
    assert!(!cache.fresh(5));
}

pub(crate) struct Panel {
    settings: Settings,
    epoch: u64,
    rows: Arc<[Sticker]>,
    packs: Arc<Vec<UserPack>>,
    stars: HashSet<String>,
    collapsed: Arc<HashSet<String>>,
    starring: bool,
    klipy: klipy::Results,
    search: Entity<TextInput>,
    scroll: gpui::ScrollHandle,
    jump: Option<String>,
    slots: gpui::UniformListScrollHandle,
    busy: bool,
    error: Option<String>,
    file_error: Option<String>,
    pack_copy: Option<bool>,
    pack_pending: bool,
    pack_failed: bool,
    library: personal::Library,
    direct: bool,
    draft: Option<(Entity<TextInput>, Vec<Sticker>)>,
    removing: Option<String>,
    editor: Option<Editor>,
    selected: Option<Vec<Sticker>>,
    recent: Vec<String>,
}

enum Preview {
    Image(Arc<gpui::Image>),
    Video(String),
}

struct Editor {
    id: Option<String>,
    name: Entity<TextInput>,
    emoji: Entity<TextInput>,
    description: Entity<TextInput>,
    media: Option<(Arc<Upload>, Preview)>,
}

impl Editor {
    fn valid(&self, cx: &Context<HomeView>) -> bool {
        (self.id.is_some() || self.media.is_some())
            && (2..=30).contains(&self.name.read(cx).text().trim().chars().count())
            && !self.emoji.read(cx).text().trim().is_empty()
    }
}

fn editor_input(max: usize, value: &str, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let mut input = TextInput::new("", false, cx).with_max_len(max).with_text_size(14.0);
        input.set_text(value, cx);
        input
    });
    cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
    cx.subscribe(&input, |this, _, _: &crate::input::Submit, cx| this.save_sticker(cx))
        .detach();
    input
}

fn field(label: &'static str, text: &str, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    cx.new(|cx| {
        let mut input = TextInput::new(tr(label), false, cx).with_text_size(13.0);
        input.set_text(text, cx);
        input
    })
}

fn button(id: impl Into<SharedString>, label: &'static str) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex_none()
        .rounded(px(7.0))
        .px(px(10.0))
        .py(px(6.0))
        .cursor_pointer()
        .bg(Theme::surface_inset())
        .text_color(Theme::text_secondary())
        .text_size(px(12.0))
        .hover(|s| s.bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text()))
        .child(tr(label))
}

fn tool(id: &'static str, label: &'static str, glyph: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(36.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(|s| s.bg(Theme::surface_inset()))
        .simple_tooltip(format!("{id}-tip"), tr(label))
        .child(icon(glyph, 20.0, Theme::text_secondary()))
}

impl HomeView {
    pub(crate) fn open_sticker_panel(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.init_sticker_panel(settings, false, cx);
    }

    fn init_sticker_panel(&mut self, settings: Settings, direct: bool, cx: &mut Context<Self>) {
        let raw = self.composer.read(cx).text().trim();
        let suggestion = if settings.is_none() && raw.chars().count() <= 4 && raw.chars().any(|ch| ch as u32 >= 0x1f000)
        {
            raw.to_owned()
        } else {
            String::new()
        };
        let search = cx.new(|cx| {
            let mut input = super::super::emoji_picker::picker_input(tr("stickers.search"), cx);
            input.set_text(&suggestion, cx);
            input
        });
        let scroll = gpui::ScrollHandle::new();
        let search_scroll = scroll.clone();
        cx.subscribe(&search, move |this, _, _: &Edited, cx| {
            this.pack_search_changed(cx);
            this.request_klipy(true, cx);
            search_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
            cx.notify();
        })
        .detach();
        let owner = self.data().map(|d| d.me.id);
        let (recent, collapsed) = owner.map(prefs::sticker_preferences).unwrap_or_default();
        let cached = self
            .message_ui
            .sticker_catalog
            .as_ref()
            .filter(|c| settings.is_none() && owner.is_some_and(|id| c.fresh(id)))
            .map(|c| (c.rows.clone(), c.packs.clone(), c.stars.clone()));
        let refresh = cached.is_none();
        self.message_ui.sticker_panel = Some(Panel {
            library: personal::Library::new(cx),
            direct,
            draft: None,
            settings,
            epoch: crate::navigation::next_request_epoch(),
            stars: cached.as_ref().map(|c| c.2.clone()).unwrap_or_default(),
            collapsed: Arc::new(collapsed),
            starring: false,
            packs: cached.as_ref().map(|c| c.1.clone()).unwrap_or_default(),
            rows: cached.map(|c| c.0).unwrap_or_else(|| picker_catalog(vec![]).into()),
            klipy: klipy::Results::default(),
            search,
            scroll,
            jump: None,
            slots: gpui::UniformListScrollHandle::default(),
            busy: false,
            error: None,
            file_error: None,
            pack_copy: None,
            pack_pending: false,
            pack_failed: false,
            editor: None,
            removing: None,
            selected: None,
            recent,
        });
        if direct {
            return;
        }
        if refresh {
            self.fetch_stickers(None, cx);
        }
        if self
            .message_ui
            .sticker_panel
            .as_ref()
            .is_some_and(|p| p.settings.is_some())
        {
            self.sync_pack_copy(None, cx);
        }
        if self
            .message_ui
            .sticker_panel
            .as_ref()
            .is_some_and(|p| p.settings.is_none())
        {
            self.ensure_sticker_preferences(true, cx);
            self.load_recent_klipy(cx);
            self.request_klipy(true, cx);
        }
    }

    pub(crate) fn open_shared_pack(&mut self, token: String, cx: &mut Context<Self>) {
        if self.data().is_none() || pack_token(&token).as_deref() != Some(token.as_str()) {
            return;
        }
        self.message_ui.emoji_picker = None;
        self.init_sticker_panel(None, true, cx);
        self.preview_user_pack(token, cx);
    }

    pub(crate) fn dismiss_shared_pack(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.message_ui.sticker_panel.as_ref().is_some_and(|p| p.direct) {
            return false;
        }
        self.message_ui.sticker_panel = None;
        cx.notify();
        true
    }

    pub(crate) fn shared_pack_dialog(&mut self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.message_ui.sticker_panel.as_ref()?;
        if !panel.direct || !panel.previewing_pack() {
            return None;
        }
        let view = cx.entity();
        let height = (f32::from(window.viewport_size().height) * 0.8).min(480.);
        Some(
            crate::ui::Dialog::new("shared-pack")
                .max_width(510.)
                .show_close(false)
                .on_dismiss(move |_, cx| {
                    view.update(cx, |this, cx| {
                        this.dismiss_shared_pack(cx);
                    })
                })
                .child(
                    div()
                        .h(px(height))
                        .w_full()
                        .child(self.sticker_panel_body(None, window, cx)),
                )
                .into_any_element(),
        )
    }

    fn fetch_stickers(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        let Some(owner) = self.data().map(|d| d.me.id) else {
            return;
        };
        let Some(panel) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        if panel.busy {
            return;
        }
        let epoch = crate::navigation::next_request_epoch();
        let guild = panel.settings.as_ref().map(|(id, _)| id.clone());
        let upload = change.is_some() && guild.is_none();
        if change.is_some() {
            self.message_ui.sticker_catalog = None;
        }
        panel.epoch = epoch;
        panel.busy = true;
        panel.error = None;
        panel.file_error = None;
        self.run_in_background(
            move |api| {
                if let Some(change) = change {
                    api.change_sticker(guild.as_deref(), change)?;
                }
                api.stickers()
            },
            move |this, result, cx| {
                if this.data().map(|d| d.me.id) != Some(owner) {
                    return;
                }
                if let Some(panel) = this.message_ui.sticker_panel.as_mut().filter(|p| p.epoch == epoch) {
                    panel.busy = false;
                    panel.removing = None;
                    match result {
                        Ok((rows, packs, stars)) => {
                            panel.stars = stars;
                            panel.packs = Arc::new(packs);
                            panel.rows = picker_catalog(rows).into();
                            this.message_ui.sticker_catalog =
                                (panel.rows.len() + panel.packs.iter().map(|p| p.items.len()).sum::<usize>() <= 2048)
                                    .then(|| Catalog {
                                        owner,
                                        loaded: std::time::Instant::now(),
                                        rows: panel.rows.clone(),
                                        packs: panel.packs.clone(),
                                        stars: panel.stars.clone(),
                                    });
                            panel.editor = None;
                            if upload {
                                panel.search.update(cx, |input, cx| input.set_text("", cx));
                                panel.jump = panel.library.focus.as_ref().map(|p| p.id.clone());
                                panel.library = personal::Library::new(cx);
                                this.request_klipy(true, cx);
                            }
                        }
                        Err(err) => {
                            panel.error = Some(match err.message.as_str() {
                                "INVALID_STICKER_IMAGE" => tr("stickers.imageError").into(),
                                "INVALID_STICKER_METADATA" => tr("stickers.metadataError").into(),
                                "STICKER_UNAVAILABLE" => tr("stickers.unavailable").into(),
                                "INVALID_STICKER_VIDEO" => tr("stickers.videoError").into(),
                                "STICKER_ENCODER_BUSY" => tr("stickers.encoderBusy").into(),
                                "CREATED_PACK_LIMIT" => tr("stickers.packCreationBlocked").into(),
                                "OWNED_PACK_OVER_LIMIT" => tr("stickers.oversizedPack").into(),
                                "PACK_FULL" => tr("stickers.packFull").into(),
                                "PACK_UNAVAILABLE" => tr("stickers.packFailed").into(),
                                "STICKER_LIMIT" => tr("stickers.quota").into(),
                                "STICKER_NAME_TAKEN" => tr("stickers.taken").into(),
                                _ if panel.editor.is_some() => tr("stickers.uploadError").into(),
                                _ => tr("stickers.failed").into(),
                            })
                        }
                    }
                    cx.notify();
                }
            },
            cx,
        );
    }

    fn select_sticker(&mut self, item: Sticker, cx: &mut Context<Self>) {
        let Some(panel) = self.message_ui.sticker_panel.as_ref() else {
            return;
        };
        if panel.library.busy {
            return;
        }
        let collecting = panel.library.collect;
        let limit = self.sticker_pack_limit();
        let cap = panel.library.cap(limit);
        if let Some(selected) = self.message_ui.sticker_panel.as_mut().and_then(|p| p.selected.as_mut()) {
            if let Some(i) = selected.iter().position(|r| {
                if collecting {
                    personal::source_id(r) == personal::source_id(&item)
                } else {
                    r.id == item.id
                }
            }) {
                selected.remove(i);
            } else if selected.len() < cap {
                selected.push(item);
            }
            cx.notify();
        } else {
            self.send_sticker_selection(vec![item], cx);
        }
    }

    fn send_sticker_selection(&mut self, items: Vec<Sticker>, cx: &mut Context<Self>) {
        if let Some(picker) = self.message_ui.emoji_picker.as_ref() {
            if let crate::chat::emoji_picker::Source::Tuval(token) = picker.source {
                let external = items.iter().any(|item| item.external_to(picker.guild.as_deref()));
                if (1..=3).contains(&items.len()) && self.tuval_stickers_allowed(external) {
                    if let Some(data) = self.data() {
                        prefs::remember_stickers(data.me.id, items.iter().map(|s| s.id.clone()).collect());
                    }
                    self.tuval_stickers(token, items, cx);
                }
                return;
            }
        }
        if items.len() > 3
            || items.is_empty()
            || self.editing.is_some()
            || !self.message_channel_permission(crate::permissions::SEND_STICKERS)
        {
            return;
        }
        let Some(picker) = self.message_ui.emoji_picker.as_ref() else {
            return;
        };
        if items.iter().any(|item| item.external_to(picker.guild.as_deref()))
            && !self.message_channel_permission(crate::permissions::USE_EXTERNAL_STICKERS)
        {
            return;
        }
        if self.open_scope() != Some((picker.guild.clone(), picker.channel.clone())) {
            return;
        }
        if let Some(data) = self.data() {
            prefs::remember_stickers(data.me.id, items.iter().map(|s| s.id.clone()).collect());
        }
        for item in items.iter().filter(|s| s.id.starts_with("klipy:")) {
            let id = item.id.clone();
            let query = item.search_query.clone();
            self.run_in_background(move |api| api.register_sticker_share(&id, &query), |_, _, _| {}, cx);
        }
        self.close_emoji_picker(cx);
        self.send_with_stickers(items, cx);
    }

    pub(crate) fn sticker_panel_body(
        &mut self,
        settings: Settings,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self
            .message_ui
            .sticker_panel
            .as_ref()
            .is_none_or(|p| p.settings != settings)
        {
            self.open_sticker_panel(settings.clone(), cx);
        }
        let panel = self.message_ui.sticker_panel.as_ref().unwrap();

        let mut view = div()
            .flex()
            .flex_col()
            .when(panel.settings.is_some(), |v| v.gap(px(8.0)).p(px(12.0)))
            .text_size(px(13.0))
            .text_color(Theme::text_secondary())
            .when(settings.is_none(), |v| v.size_full());
        if panel.busy && panel.settings.is_some() {
            return view
                .child(crate::ui::spinner("stickers-busy", 20.0, Theme::text_muted()))
                .into_any_element();
        }
        if let Some(error) = panel.error.as_ref().filter(|_| panel.editor.is_none()) {
            view = view.child(div().flex().items_center().gap(px(6.0)).child(error.clone()).when(
                panel.editor.is_none(),
                |d| {
                    d.child(
                        button("sticker-refresh", "stickers.retry")
                            .on_click(cx.listener(|this, _, _, cx| this.fetch_stickers(None, cx))),
                    )
                },
            ));
        }
        if panel.settings.is_some() {
            if let Some(problem) = &panel.file_error {
                view = view.child(upload::warning(problem));
            }
            return view.child(self.sticker_management(cx)).into_any_element();
        }
        let scroll = panel.scroll.clone();
        let guild = self.message_ui.emoji_picker.as_ref().and_then(|p| p.guild.clone());
        let channel = self
            .message_ui
            .emoji_picker
            .as_ref()
            .map(|p| p.channel.clone())
            .unwrap_or_default();
        let query = panel
            .search
            .read(cx)
            .text()
            .trim()
            .to_lowercase()
            .replace('\u{fe0f}', "");
        let selected = panel.selected.clone();
        let lib = &panel.library;
        let saving = lib.busy && lib.collect;
        let preview = panel.previewing_pack();
        let allow_moves = !preview && selected.is_none() && lib.can_reorder() && !panel.busy;
        let editing_id = lib
            .focus
            .as_ref()
            .filter(|_| lib.editing && !lib.collect && !preview)
            .map(|p| p.id.clone());
        let packs = panel.packs.clone();
        let preview_pack = lib.focus.as_ref().filter(|_| preview).cloned();
        let existing: std::collections::HashSet<String> = lib
            .focus
            .iter()
            .flat_map(|p| &p.items)
            .map(|s| personal::source_id(s).to_owned())
            .collect();
        let collecting = panel.library.collect;
        let limit = self.sticker_pack_limit();
        let cap = panel.library.cap(limit);
        let creating = collecting && lib.focus.is_none();
        let oversized = if creating { panel.oversized_owned_pack(limit) } else { None };
        let quota = panel.creation_quota(limit);
        let blocked_reason = creating.then(|| panel.creation_block_reason(quota)).flatten();
        let link_only = blocked_reason.is_some();
        // Borrow the catalog; duplicate metadata only for tiles that enter the viewport.
        let catalog = panel.rows.clone();
        let provider = panel.klipy.items.clone();
        let provider_recent = panel.klipy.recent.clone();
        let saved = self.message_ui.sticker_prefs.favorites.clone();
        let stars = panel.stars.clone();
        let collapsed = panel.collapsed.clone();
        let folded = |key: &str| collapsed.contains(key);
        let mut groups: Vec<(String, String, Vec<&Sticker>, Option<&UserPack>)> = vec![];
        let external = if self.message_ui.emoji_picker.as_ref().is_some_and(|picker| matches!(picker.source, crate::chat::emoji_picker::Source::Tuval(_))) {
            self.tuval_stickers_allowed(true)
        } else {
            guild.is_none() || self.message_channel_permission(crate::permissions::USE_EXTERNAL_STICKERS)
        };
        let matches = |s: &&Sticker| {
            if !external && s.external_to(guild.as_deref()) {
                return false;
            }
            (s.standard || guild.is_none() || s.guild_id.is_some())
                && (query.is_empty()
                    || (s.standard && !s.id.starts_with("klipy:") && "jubbio".contains(&query))
                    || [&s.name, &s.emoji, &s.description, &s.guild_name, &s.pack_name]
                        .iter()
                        .any(|s| s.to_lowercase().replace('\u{fe0f}', "").contains(&query)))
        };
        if preview {
            if let Some(pack) = &preview_pack {
                groups.push((
                    "preview".into(),
                    String::new(),
                    pack.items.iter().filter(|s| s.available != Some(false)).collect(),
                    None,
                ));
            }
        } else {
            // Resolve recent and favorite entries against the same snapshot as the pack groups.
            let lookup: std::collections::HashMap<_, _> = catalog
                .iter()
                .chain(packs.iter().flat_map(|pack| &pack.items))
                .chain(&provider_recent)
                .filter(|item| item.available != Some(false))
                .map(|item| (item.id.as_str(), item))
                .collect();
            let favorites: Vec<_> = saved
                .iter()
                .map(|s| {
                    if s.official() {
                        lookup.get(s.id.as_str()).copied().unwrap_or(s)
                    } else {
                        s
                    }
                })
                .filter(matches)
                .collect();
            if !favorites.is_empty() {
                groups.push(("favorites".into(), tr("chat.favorites").into(), favorites, None));
            }
            let mut rows: Vec<_> = catalog.iter().filter(matches).collect();
            rows.sort_by_key(|s| {
                (
                    !s.pack_id.starts_with("u:"),
                    s.standard || s.guild_id != guild,
                    !s.standard,
                    s.official(),
                )
            });
            if query.is_empty() {
                let recent: Vec<_> = panel
                    .recent
                    .iter()
                    .filter(|id| !self.message_ui.sticker_prefs.saved(id))
                    .filter_map(|id| lookup.get(id.as_str()).copied())
                    .filter(matches)
                    .collect();
                if !recent.is_empty() {
                    groups.push(("recent".into(), tr("stickers.recent").into(), recent, None));
                }
            }
            for pack in packs.iter() {
                let rows: Vec<_> = pack
                    .items
                    .iter()
                    .filter(|s| {
                        if s.available == Some(false) {
                            query.is_empty() && pack.owned && selected.is_none()
                        } else {
                            matches(s) || (query.is_empty() && pack.owned && editing_id.as_ref() == Some(&pack.id))
                        }
                    })
                    .collect();
                if rows.is_empty()
                    && (selected.is_some() || (!query.is_empty() && !pack.name.to_lowercase().contains(&query)))
                {
                    continue;
                }
                groups.push((format!("u:{}", pack.id), pack.name.clone(), rows, Some(pack)));
            }
            let mut previous = None;
            for row in rows {
                let group = (row.standard, row.guild_id.as_deref(), row.pack_id.as_str());
                if previous != Some(group) {
                    previous = Some(group);
                    let title = if row.pack_id.starts_with("u:") {
                        row.pack_name.clone()
                    } else if row.official() {
                        format!("Jubbio · {}", row.pack_name)
                    } else if row.standard {
                        "Jubbio".into()
                    } else if row.guild_id.is_none() {
                        tr("stickers.personal").into()
                    } else {
                        row.guild_name.clone()
                    };
                    let key = if row.official() {
                        format!("pack:{}", row.pack_id)
                    } else if row.standard {
                        "standard".into()
                    } else {
                        format!("guild:{}", row.guild_id.as_deref().unwrap_or_default())
                    };
                    groups.push((key, title, vec![], None));
                }
                groups.last_mut().unwrap().2.push(row);
            }
            if !panel.klipy.items.is_empty() {
                groups.push(("klipy".into(), "Powered by KLIPY".into(), provider.iter().collect(), None));
            }
        }
        groups.sort_by_key(|(key, ..)| match key.as_str() {
            "favorites" | "recent" => 0,
            _ if stars.contains(key) => 1,
            _ => 2,
        });
        let show_provider = !preview && !folded("klipy");
        let loading = show_provider && panel.klipy.loading;
        let more = show_provider && !panel.klipy.next.is_empty();
        let failed = show_provider && panel.klipy.failed;
        let multi = selected.is_some();
        let mut header = picker_header().child(picker_search(&panel.search, None, window, cx));
        if !preview {
            if !collecting && selected.iter().flatten().all(personal::can_collect) {
                header = header.child(
                    tool("pack-compose", "stickers.newPack", "icons/lucide-plus.svg")
                        .on_click(cx.listener(|this, _, window, cx| this.begin_collection(true, window, cx))),
                );
            }
            header = header.child(
                tool(
                    "sticker-multi",
                    if multi { "stickers.cancel" } else { "stickers.multi" },
                    if multi {
                        "icons/lucide-x.svg"
                    } else {
                        "icons/lucide-layers.svg"
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.message_ui.sticker_panel.as_mut() {
                        if p.library.busy {
                            return;
                        }
                        p.selected = p.selected.is_none().then(Vec::new);
                        p.library = personal::Library::new(cx);
                    }
                    cx.notify();
                })),
            );
            if let Some(items) = selected.clone().filter(|_| !collecting) {
                header = header.child(
                    div()
                        .id("sticker-send")
                        .flex_none()
                        .flex()
                        .gap(px(8.0))
                        .h(px(36.0))
                        .px(px(10.0))
                        .items_center()
                        .rounded(px(8.0))
                        .bg(Theme::accent_subtle())
                        .text_color(Theme::accent_primary_text())
                        .simple_tooltip("sticker-send-tip", tr("stickers.send"))
                        .child(format!("{}/{cap}", items.len()))
                        .child(icon(
                            "icons/solar-plain-bold-duotone.svg",
                            16.0,
                            Theme::accent_primary_text(),
                        ))
                        .when(items.is_empty(), |d| d.opacity(0.6))
                        .when(!items.is_empty(), |d| {
                            d.cursor_pointer().on_click(
                                cx.listener(move |this, _, _, cx| this.send_sticker_selection(items.clone(), cx)),
                            )
                        }),
                );
            }
        }
        if !panel.direct && panel.draft.is_none() {
            view = view.child(header);
        }
        if let Some(problem) = &panel.file_error {
            view = view.child(upload::warning(problem));
        }
        if collecting {
            let count = selected.as_ref().map_or(0, Vec::len);
            let value = lib.name.read(cx).text().trim();
            let token = lib.focus.is_none() && pack_token(value).is_some();
            let as_link = token || (lib.focus.is_none() && looks_like_link(value));
            let issue = if as_link && !token {
                Some("stickers.invalidPackLink")
            } else if !as_link && !link_only && value.chars().count() > 40 {
                Some("stickers.packNameLimit")
            } else {
                None
            };
            let enabled = !saving
                && (token || (!panel.busy && panel.error.is_none() && !link_only))
                && (as_link || count <= cap)
                && issue.is_none()
                && if lib.focus.is_some() {
                    count > 0
                } else {
                    !value.is_empty()
                };
            let label = if lib.focus.is_some() {
                "stickers.toPack"
            } else if as_link {
                "stickers.previewPack"
            } else {
                "stickers.newPack"
            };
            let name = div().flex_1().min_w_0().text_color(Theme::text_primary());
            let name = if saving {
                name.truncate().child("…")
            } else if let Some(pack) = &lib.focus {
                name.truncate().child(pack.name.clone())
            } else {
                name.child(lib.name.clone())
            };
            let bar = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(12.))
                .bg(Theme::accent_subtle())
                .border_1()
                .border_color(Theme::accent_border())
                .p(px(6.))
                .pl(px(12.))
                .child(icon(
                    "icons/solar-box-minimalistic-bold-duotone.svg",
                    20.,
                    Theme::accent_primary_text(),
                ))
                .child(name)
                .when(!as_link && !link_only, |bar| bar.child(format!("{}/{limit}", limit - cap + count)))
                .child(
                    button("save-sticker-pack", label)
                        .text_color(Theme::accent_primary_text())
                        .when(!enabled, |d| d.opacity(0.5).cursor_default())
                        .when(enabled, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| this.finish_collection(cx)))
                        }),
                );
            view = view.child(
                div()
                    .flex_none()
                    .mx(px(12.))
                    .mt(px(10.))
                    .child(bar)
                    .when(!as_link && !link_only, |d| d.child(self.pack_perks(quota, cx)))
                    .when(!as_link && link_only, |d| d.child(self.pack_limit_notice(quota, false, oversized, cx)))
                    .when_some(issue.or(lib.notice.filter(|_| !link_only)), |d, key| {
                        d.child(div().pt(px(6.)).text_size(px(12.)).child(tr(key)))
                    }),
            );
        } else if let Some(bar) = self.pack_prompt(cx) {
            view = view.child(bar);
        }
        let nexus = self.has_nexus();
        let mut list = div()
            .id("sticker-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .px(px(12.0))
            .pb(px(if panel.direct { 12. } else { TAB_CLEARANCE }));
        if allow_moves {
            list = self.pack_drag_scroll(list, cx);
        }
        if groups.is_empty() && !loading && !failed && !preview {
            list = list.child(tr("stickers.empty"));
        }
        // Keep full scroll extents, but request artwork only for the viewport and a row on either side.
        const TILE_W: f32 = 86.0;
        const HEADER: f32 = 36.0;
        const RENEWAL: f32 = 32.0;
        let show_renewal = |pack: &UserPack| !link_only && pack.owned && !nexus && pack.count > limit;
        let bounds = scroll.bounds().size;
        let width = if bounds.width > px(1.0) {
            f32::from(bounds.width)
        } else {
            (f32::from(window.viewport_size().width) - 32.0).min(COMPOSER_WIDTH) - 2.0
        };
        let columns = (((width - 24.0 + GAP) / (TILE_W + GAP)).floor() as usize).max(1);
        let jump = self.message_ui.sticker_panel.as_mut().and_then(|panel| {
            panel.klipy.columns = columns;
            if !panel.busy && !preview {
                panel.jump.take()
            } else {
                None
            }
        });
        if let Some(id) = jump {
            let mut offset = 0.;
            for (key, _, rows, pack) in &groups {
                if pack.is_some_and(|pack| pack.id == id) {
                    scroll.set_offset(gpui::point(px(0.), px(-offset)));
                    break;
                }
                offset += HEADER;
                if !folded(key) {
                    if pack.is_some_and(show_renewal) {
                        offset += RENEWAL;
                    }
                    offset += (rows.len().div_ceil(columns) as f32 * (TILE_H + GAP) - GAP).max(0.);
                }
            }
        }
        let top = (-f32::from(scroll.offset().y)).max(0.0);
        let bottom = top
            + if bounds.height > px(1.0) {
                f32::from(bounds.height)
            } else {
                470.0
            };
        let mut y = 0.0;
        for (index, (key, title, rows, pack)) in groups.into_iter().enumerate() {
            let closed = folded(&key);
            let editing = pack.is_some_and(|p| Some(&p.id) == editing_id.as_ref());
            let draggable = allow_moves && packs.len() > 1;
            if preview {
                // The preview already has a fixed heading above the scroll area.
                list = list.child(div().h(px(12.)));
            } else if let Some(pack) = pack {
                let renewal = !closed && show_renewal(pack);
                let count = if renewal {
                    None
                } else if pack.owned && pack.count >= limit {
                    Some(format!("{}/{limit}", pack.count))
                } else {
                    Some(pack.count.to_string())
                };
                let heading = self.pack_heading(pack, multi, editing, draggable, closed, count, cx).h(px(HEADER));
                list = list.child(if draggable {
                    self.pack_drop_target(heading, pack.id.clone(), cx)
                } else {
                    heading
                });
                if renewal {
                    list = list.child(
                        div().flex_none().h(px(RENEWAL)).flex().child(self.pack_renewal(pack, limit, cx)),
                    );
                    y += RENEWAL;
                }
            } else {
                let premium = key.starts_with("pack:") && rows.first().is_some_and(|s| s.nexus_only);
                let mut heading = div().h(px(HEADER)).flex().items_center().gap(px(6.))
                    .child(self.group_title(&key, title, None, closed, cx));
                if premium {
                    heading = heading.child(div().text_size(px(11.)).text_color(gpui::rgb(0xa78bfa)).child("Nexus"));
                }
                if key == "standard" || key.starts_with("pack:") {
                    heading = heading.child(self.pack_star(&key, cx));
                }
                list = list.child(heading);
            }
            y += if preview { 12. } else { HEADER };
            if closed {
                continue;
            }
            let height = (rows.len().div_ceil(columns) as f32 * (TILE_H + GAP) - GAP).max(0.);
            let mut grid = div().relative().w_full().h(px(height));
            for (slot, item) in rows.into_iter().enumerate() {
                let row = (slot / columns) as f32 * (TILE_H + GAP);
                if y + row + TILE_H < top - TILE_H || y + row > bottom + TILE_H {
                    continue;
                }
                let item = item.clone();
                let left = (slot % columns) as f32 * (TILE_W + GAP);
                let disabled = saving
                    || link_only
                    || (editing && !external && item.external_to(guild.as_deref()))
                    || item.available == Some(false)
                    || collecting && (!personal::can_collect(&item) || existing.contains(personal::source_id(&item)));
                let locked = item.nexus_only && !nexus;
                let order = selected.as_ref().and_then(|items| {
                    items.iter().position(|s| {
                        if collecting {
                            personal::source_id(s) == personal::source_id(&item)
                        } else {
                            s.id == item.id
                        }
                    })
                });
                let full = selected.as_ref().is_some_and(|v| v.len() >= cap) && order.is_none();
                let group = SharedString::from(format!("pick-{index}-{}", item.id));
                let copy_item = item.clone();
                let art = if item.available == Some(false) {
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            "icons/solar-link-broken-bold-duotone.svg",
                            24.,
                            Theme::text_muted(),
                        ))
                        .into_any_element()
                } else {
                    self.sticker_art(&item, 78, &format!("pick-{index}"), cx)
                };
                grid = grid.child(
                    div()
                        .id(group.clone())
                        .group(group.clone())
                        .simple_tooltip(
                            format!("pick-tip-{index}-{}", item.id),
                            if let Some(reason) = blocked_reason {
                                tr(reason).to_owned()
                            } else if disabled {
                                tr("stickers.unavailable").to_owned()
                            } else if locked {
                                tr("stickers.locked").to_owned()
                            } else {
                                format!("{} {}", item.emoji, item.name)
                            },
                        )
                        .absolute()
                        .top(px(row))
                        .left(px(left))
                        .flex()
                        .flex_col()
                        .items_center()
                        .w(px(TILE_W))
                        .h(px(TILE_H))
                        .p(px(4.0))
                        .rounded(px(12.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_inset()))
                        .when(disabled || locked || full, |d| d.opacity(0.5))
                        .when(order.is_some(), |d| d.bg(Theme::accent_subtle()))
                        .child(art)
                        .when(locked || disabled, |d| {
                            d.child(div().absolute().bottom(px(4.0)).right(px(4.0)).child(icon(
                                "icons/solar-lock-bold.svg",
                                16.0,
                                Theme::text_primary(),
                            )))
                        })
                        .when(order.is_some(), |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px(12.0))
                                    .border_2()
                                    .border_color(Theme::accent_primary()),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(4.0))
                                    .left(px(4.0))
                                    .rounded_full()
                                    .bg(Theme::surface_raised())
                                    .child(icon("icons/solar-check-circle-bold.svg", 20.0, Theme::accent_primary())),
                            )
                        })
                        .when_some(
                            sticker_sound(&item, guild.is_none()).filter(|_| !locked && !disabled),
                            |d, sound| {
                                d.child(self.sticker_audio_button(
                                    format!("preview-{group}"),
                                    channel.clone(),
                                    sound,
                                    true,
                                    cx,
                                ))
                            },
                        )
                        .when(!preview && item.available != Some(false), |d| {
                            d.child(self.favorite_button(&item, group, cx))
                        })
                        .when_some(pack.filter(|_| allow_moves), |d, p| {
                            self.pack_tile(d, p, &item, editing, cx)
                        })
                        .on_mouse_down(
                            gpui::MouseButton::Right,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                if preview || copy_item.available == Some(false) {
                                    return;
                                }
                                let entries = this.sticker_menu_entries(&copy_item);
                                this.show_menu(
                                    crate::menus::Owner::Sticker(copy_item.clone()),
                                    entries,
                                    vec![],
                                    event.position,
                                    window,
                                    cx,
                                );
                            }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if preview || editing || disabled || full {
                                return;
                            }
                            if locked {
                                this.close_emoji_picker(cx);
                                this.open_nexus_by_user(cx);
                            } else {
                                this.select_sticker(item.clone(), cx)
                            }
                        })),
                );
            }
            y += height;
            if let Some(pack) = pack.filter(|_| draggable) {
                list = list.child(self.pack_drop_target(
                    grid.id(SharedString::from(format!("pack-grid-{}", pack.id))),
                    pack.id.clone(),
                    cx,
                ));
            } else {
                list = list.child(grid);
            }
        }
        let near_end = more && !failed && !loading && y <= bottom + 2.0 * (TILE_H + GAP);
        if near_end {
            self.request_klipy(false, cx);
        }
        if loading || near_end || failed {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .py(px(8.0))
                    .when(loading || near_end, |d| {
                        d.child(crate::ui::spinner("klipy-busy", 18.0, Theme::text_muted()))
                    })
                    .when(failed, |d| d.child(tr("stickers.klipyFailed")))
                    .when(failed, |d| {
                        d.child(
                            button("klipy-retry", "stickers.retry")
                                .on_click(cx.listener(|this, _, _, cx| this.request_klipy(false, cx))),
                        )
                    }),
            );
        }
        view.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(crate::ui::scrollbar::div_scrollbar("sticker-scrollbar", &scroll)),
        )
        .into_any_element()
    }

    fn edit_sticker(&mut self, item: Option<&Sticker>, suggested: &str, cx: &mut Context<Self>) {
        let Some(panel) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        panel.epoch = crate::navigation::next_request_epoch();
        panel.error = None;
        panel.file_error = None;
        panel.editor = Some(Editor {
            id: item.map(|s| s.id.clone()),
            media: None,
            name: editor_input(30, item.map_or(suggested, |s| &s.name), cx),
            emoji: editor_input(32, item.map_or("", |s| &s.emoji), cx),
            description: editor_input(100, item.map_or("", |s| &s.description), cx),
        });
        cx.notify();
    }

    fn save_sticker(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        let Some(editor) = panel.editor.as_ref() else { return };
        if panel.busy || !editor.valid(cx) {
            return;
        }
        let name = editor.name.read(cx).text().trim().to_owned();
        let emoji = editor.emoji.read(cx).text().trim().to_owned();
        let description = editor.description.read(cx).text().trim().to_owned();
        let change = if let Some(id) = &editor.id {
            Change::Update(
                id.clone(),
                serde_json::json!({"name":name,"emoji":emoji,"description":description}),
            )
        } else if let Some((file, _)) = &editor.media {
            let form = Multipart::new()
                .text("name", name)
                .text("emoji", emoji)
                .text("description", description)
                .file("image", file.as_ref().clone());
            let form = if panel.settings.is_none() {
                let Some(pack) = &panel.library.focus else { return };
                form.text("pack_id", pack.id.clone())
            } else {
                form
            };
            Change::Create(form)
        } else {
            panel.error = Some(tr("stickers.choose").into());
            cx.notify();
            return;
        };
        self.fetch_stickers(Some(change), cx);
    }

    fn sticker_pick_file(&mut self, cx: &mut Context<Self>) {
        let Some((epoch, pack)) = self
            .message_ui
            .sticker_panel
            .as_ref()
            .map(|p| (p.epoch, p.library.focus.as_ref().map(|pack| pack.id.clone())))
        else {
            return;
        };
        let extensions = ["png", "apng", "webm", "mp4"];
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters: vec![(
                tr("stickers.choose").into(),
                extensions.into_iter().map(Into::into).collect(),
            )],
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let suggested = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .chars()
                .take(30)
                .collect::<String>();
            let file = cx.background_spawn(async move { upload::read_sticker(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                if !this.message_ui.sticker_panel.as_ref().is_some_and(|p| {
                    p.epoch == epoch
                        && (p.settings.is_some()
                            || (!p.library.collect
                                && !p.previewing_pack()
                                && p.library
                                    .focus
                                    .as_ref()
                                    .is_some_and(|f| f.owned && pack.as_ref() == Some(&f.id))))
                }) {
                    return;
                }
                let file = match file {
                    Ok(file) => Arc::new(file),
                    Err(problem) => {
                        if let Some(panel) = this.message_ui.sticker_panel.as_mut() {
                            panel.file_error = Some(problem);
                        }
                        cx.notify();
                        return;
                    }
                };
                let preview = if file.content_type.starts_with("video/") {
                    Preview::Video(crate::video::sticker_preview::register(&file))
                } else {
                    Preview::Image(Arc::new(gpui::Image::from_bytes(
                        gpui::ImageFormat::Png,
                        file.bytes.clone(),
                    )))
                };
                this.edit_sticker(None, &suggested, cx);
                if let Some(editor) = this.message_ui.sticker_panel.as_mut().and_then(|p| p.editor.as_mut()) {
                    editor.media = Some((file, preview));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn close_sticker_dialog(&mut self, settings: bool, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.message_ui.sticker_panel.as_mut() else {
            return false;
        };
        if panel.settings.is_some() != settings || (panel.editor.is_none() && panel.removing.is_none()) {
            return false;
        }
        if !panel.busy {
            panel.epoch = crate::navigation::next_request_epoch();
            panel.editor = None;
            panel.removing = None;
            panel.error = None;
            cx.notify();
        }
        true
    }

    fn dismiss_sticker_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = &self.message_ui.sticker_panel {
            self.close_sticker_dialog(panel.settings.is_some(), cx);
        }
    }

    pub(crate) fn sticker_dialog(&mut self, settings: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.message_ui.sticker_panel.as_ref()?;
        if panel.settings.is_some() != settings {
            return None;
        }
        let busy = panel.busy;
        if let Some(id) = panel.removing.clone() {
            let name = panel.rows.iter().find(|s| s.id == id)?.name.clone();
            let view = cx.entity();
            return Some(
                crate::ui::ConfirmDialog::new("sticker-delete", tr("stickers.confirm"))
                    .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                    .subtitle(name)
                    .confirm_label(tr("stickers.remove"))
                    .danger()
                    .loading(busy)
                    .cancel_disabled(busy)
                    .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.dismiss_sticker_dialog(cx)))
                    .on_cancel(cx.listener(|this, _, _, cx| this.dismiss_sticker_dialog(cx)))
                    .on_confirm(
                        cx.listener(move |this, _, _, cx| this.fetch_stickers(Some(Change::Delete(id.clone())), cx)),
                    )
                    .into_any_element(),
            );
        }
        let editor = panel.editor.as_ref()?;
        let new = editor.id.is_none();
        let mut fields = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(expression::input_field(tr("stickers.name"), &editor.name, false).flex_1())
                    .child(expression::input_field(tr("stickers.emoji"), &editor.emoji, false).w(px(106.0))),
            )
            .child(expression::input_field(
                tr("stickers.description"),
                &editor.description,
                false,
            ));
        if matches!(editor.media, Some((_, Preview::Video(_)))) {
            fields = fields.child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_secondary())
                    .child(tr("stickers.videoHint")),
            );
        }
        if let Some(error) = &panel.error {
            fields = fields.child(upload::warning(error));
        }
        let dialog = expression::UploadDialog {
            id: "sticker-editor",
            title: tr(if new { "stickers.add" } else { "stickers.editTitle" }),
            action: tr(if new { "stickers.upload" } else { "stickers.save" }),
            valid: editor.valid(cx),
            busy,
            close: Self::dismiss_sticker_dialog,
            save: Self::save_sticker,
        };
        let preview = if let Some((_, preview)) = &editor.media {
            match preview {
                Preview::Image(image) => gpui::img(image.clone())
                    .size(px(64.0))
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element(),
                Preview::Video(source) => {
                    let source = source.clone();
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            crate::video::place_chat_media(window, cx, &source, bounds);
                        },
                    )
                    .size(px(64.0))
                    .into_any_element()
                }
            }
        } else {
            let item = panel.rows.iter().find(|s| Some(&s.id) == editor.id.as_ref())?.clone();
            self.sticker_art(&item, 64, "edit", cx)
        };
        Some(dialog.render(preview, fields, cx))
    }

    fn sync_pack_copy(&mut self, value: Option<bool>, cx: &mut Context<Self>) {
        let Some(panel) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        let Some(settings) = panel.settings.clone() else { return };
        if panel.pack_pending {
            return;
        }
        panel.pack_pending = true;
        panel.pack_failed = false;
        let guild = settings.0.clone();
        self.run_in_background(
            move |api| api.sticker_pack_copy(&guild, value),
            move |this, result, cx| {
                if let Some(panel) = this
                    .message_ui
                    .sticker_panel
                    .as_mut()
                    .filter(|p| p.settings.as_ref() == Some(&settings))
                {
                    panel.pack_pending = false;
                    panel.pack_failed = result.is_err();
                    if let Ok(enabled) = result {
                        panel.pack_copy = Some(enabled);
                        if value.is_some() {
                            this.message_ui.sticker_catalog = None;
                        }
                    }
                    cx.notify();
                }
            },
            cx,
        );
        cx.notify();
    }

    fn sticker_management(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let panel = self.message_ui.sticker_panel.as_ref().unwrap();
        let guild = panel.settings.as_ref().map(|(g, _)| g.clone());
        let rows: Vec<_> = panel
            .rows
            .iter()
            .filter(|s| !s.standard && s.guild_id == guild)
            .cloned()
            .collect();
        let limit = guild.as_ref().map_or(30, |g| {
            match self
                .stores
                .guild_fuel
                .get(g)
                .and_then(|f| crate::wire::uint(&f["boost_tier"]))
            {
                Some(1) => 15,
                Some(2) => 30,
                Some(3) => 60,
                _ => 5,
            }
        });
        let enabled = panel.pack_copy.unwrap_or(false);
        let mut body = div().flex().flex_col().gap(px(12.0)).w_full();
        if panel.pack_failed {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(tr("stickers.packCopyError"))
                    .child(
                        button("retry-pack-copy", "stickers.retry")
                            .on_click(cx.listener(|this, _, _, cx| this.sync_pack_copy(None, cx))),
                    ),
            );
        }
        body = body.child(
            jubbio_ui::SwitchCard::new("sticker-pack-copy", tr("stickers.packCopy"), enabled)
                .description(tr("stickers.packCopyHint"))
                .disabled(panel.pack_pending || panel.pack_copy.is_none())
                .on_toggle(cx.listener(move |this, _, _, cx| this.sync_pack_copy(Some(!enabled), cx))),
        );
        let title = tr("stickers.title");
        let manage_all = guild
            .as_ref()
            .is_some_and(|g| self.resolved_guild_access(g).has(1 << 42));
        let count = rows.len();
        let items: Vec<_> = rows.into_iter().map(Some).chain((count..limit).map(|_| None)).collect();
        let n = items.len().div_ceil(expression::COLS);
        let scroll = panel.slots.clone();
        let list = gpui::uniform_list(
            "sticker-slots",
            n,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                range
                    .map(|i| {
                        let mut row = div()
                            .w_full()
                            .h(px(expression::ROW_HEIGHT))
                            .flex()
                            .flex_none()
                            .when(i + 1 < n, |d| d.border_b_1().border_color(Theme::border_default()));
                        for col in 0..expression::COLS {
                            let slot = i * expression::COLS + col;
                            let mut cell = expression::cell(col);
                            match items.get(slot) {
                                Some(Some(item)) => {
                                    let group = SharedString::from(format!("sticker-slot-{}", item.id));
                                    cell = cell
                                        .group(group.clone())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(this.sticker_art(item, 48, "manage", cx));
                                    if manage_all {
                                        let target = item.clone();
                                        let id = item.id.clone();
                                        cell =
                                            cell.child(
                                                div()
                                                    .absolute()
                                                    .inset_0()
                                                    .flex()
                                                    .flex_col()
                                                    .justify_between()
                                                    .invisible()
                                                    .group_hover(group, |d| d.visible())
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .justify_end()
                                                            .gap(px(4.0))
                                                            .p(px(4.0))
                                                            .child(
                                                                expression::action(format!("edit-{id}"), false)
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        this.edit_sticker(Some(&target), "", cx)
                                                                    })),
                                                            )
                                                            .child(
                                                                expression::action(format!("remove-{id}"), true)
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        if let Some(p) =
                                                                            this.message_ui.sticker_panel.as_mut()
                                                                        {
                                                                            p.removing = Some(id.clone());
                                                                        }
                                                                        cx.notify();
                                                                    })),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .px(px(4.0))
                                                            .truncate()
                                                            .text_size(px(12.0))
                                                            .text_color(Theme::text_primary())
                                                            .bg(crate::theme::alpha(crate::theme::tw::black(), 0.8))
                                                            .child(item.name.clone()),
                                                    ),
                                            );
                                    }
                                }
                                Some(None) => {
                                    cell = cell.child(
                                        expression::add_slot(format!("add-sticker-{slot}").into())
                                            .simple_tooltip(format!("add-sticker-tip-{slot}"), tr("stickers.add"))
                                            .on_click(cx.listener(|this, _, _, cx| this.sticker_pick_file(cx))),
                                    );
                                }
                                None => {}
                            }
                            row = row.child(cell);
                        }
                        row.into_any_element()
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(scroll.clone())
        .size_full();
        body.child(expression::header(
            title,
            tr("stickers.image"),
            Some("icons/sticker.svg"),
            count,
            limit,
        ))
        .child(
            expression::grid((n as f32 * expression::ROW_HEIGHT).min(360.0) + 2.0)
                .child(list)
                .child(crate::ui::scrollbar(
                    "sticker-slot-scrollbar",
                    crate::ui::ScrollMetrics::from_uniform(&scroll),
                    crate::ui::ScrollTarget::Uniform(scroll),
                )),
        )
        .into_any_element()
    }
}
