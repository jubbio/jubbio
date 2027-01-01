//! The conversation cards of the home sidebar (`home_sidebar.slint` `DmCard`, `dashboard.rs` `sidebar`):
//! avatar with presence ring and badge, name with bot / pin marks, subtitle (blocked > activity >
//! last message; a custom status is never shown in the list, matching React `DMItem`), time, and
//! the unread badge or the hover arrow.
pub(crate) mod menu;
mod notifications;
pub(crate) use notifications::direct_mention;
use crate::app_api::DMChannel;
use crate::chat::emoji::{self, Segment};
use crate::home::{dm_title, HomeView};
use crate::theme::{alpha, mix, tw, Theme};
use crate::ui::presence::{presence_badge, status_color};
use crate::ui::{icon, GifHover, SimpleTooltip};
use gpui::{
    div, img, prelude::*, px, AnyElement, Context, ElementId, FontWeight, ObjectFit, Rgba, SharedString,
};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::rc::Rc;

const PIN_ICON: &str = "icons/solar-pin-bold.svg";

/// ISO string or unix seconds / milliseconds to milliseconds (web: `toMs`).
pub(crate) fn to_ms(value: &str) -> i64 {
    if let Ok(number) = value.parse::<f64>() {
        return if number.abs() < 1e12 { (number * 1000.0) as i64 } else { number as i64 };
    }
    chrono::DateTime::parse_from_rfc3339(value).map_or(0, |date| date.timestamp_millis())
}

/// Sidebar order (web: `orderPinnedDMs`): pinned conversations first, most recently pinned on top.
pub(crate) fn sidebar_order(channels: &[DMChannel]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..channels.len()).collect();
    let pinned = |dm: &DMChannel| dm.pinned_at.as_deref().is_some_and(|at| !at.is_empty());
    let pin_time = |dm: &DMChannel| dm.pinned_at.as_deref().map_or(0, to_ms);
    order.sort_by_cached_key(|index| {
        let dm = &channels[*index];
        (Reverse(pinned(dm)), Reverse(pin_time(dm)))
    });
    order
}

#[derive(Default)]
pub(crate) struct DmRowOrder {
    keys: Vec<(Option<String>, bool)>,
    rows: Rc<Vec<usize>>,
}

impl DmRowOrder {
    fn visible(dm: &DMChannel) -> bool {
        dm.is_group || dm.participant.is_some()
    }

    fn matches(&self, channels: &[DMChannel]) -> bool {
        self.keys.len() == channels.len() && self.keys.iter().zip(channels).all(|(key, dm)| {
            key.0 == dm.pinned_at && key.1 == Self::visible(dm)
        })
    }

    fn new(channels: &[DMChannel]) -> Self {
        let keys = channels.iter().map(|dm| {
            (dm.pinned_at.clone(), Self::visible(dm))
        }).collect();
        let rows = sidebar_order(channels).into_iter().filter(|&index| Self::visible(&channels[index])).collect();
        Self { keys, rows: Rc::new(rows) }
    }
}

/// DMItem `getColorForId`: Tailwind 400 text on the 500/20 background, picked by a string hash.
fn tint(id: &str) -> (Rgba, Rgba) {
    const PALETTE: [(u32, u32); 14] = [
        (0xf43f5e, 0xfb7185),
        (0xf97316, 0xfb923c),
        (0xf59e0b, 0xfbbf24),
        (0x84cc16, 0xa3e635),
        (0x10b981, 0x34d399),
        (0x14b8a6, 0x2dd4bf),
        (0x06b6d4, 0x22d3ee),
        (0x0ea5e9, 0x38bdf8),
        (0x3b82f6, 0x60a5fa),
        (0x6366f1, 0x818cf8),
        (0x8b5cf6, 0xa78bfa),
        (0xa855f7, 0xc084fc),
        (0xd946ef, 0xe879f9),
        (0xec4899, 0xf472b6),
    ];
    let hash = id
        .encode_utf16()
        .fold(0i32, |hash, unit| hash.wrapping_shl(5).wrapping_sub(hash).wrapping_add(unit as i32));
    let (background, foreground) = PALETTE[hash.unsigned_abs() as usize % PALETTE.len()];
    (alpha(gpui::rgb(background), 0.2), gpui::rgb(foreground))
}

/// The `message_type` a card's last message gets the moment it is deleted: the card says so (`chat.messageDeleted`, in every language)
/// until the message before it has been fetched. The server never sends this value.
pub(crate) const DELETED_PREVIEW: &str = "local:deleted";

#[derive(Default)]
struct DmPreview {
    sender: String,
    text: String,
    mentions: HashMap<String, String>,
}

impl DmPreview {
    fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
}

fn preview(dm: &DMChannel, current_user: Option<i64>, me_name: Option<&str>) -> DmPreview {
    let Some(message) = &dm.last_message else { return DmPreview::default() };
    if message.message_type == DELETED_PREVIEW {
        return DmPreview::plain(crate::i18n::tr("chat.messageDeleted"));
    }
    let name = message.author.as_ref().map_or("", |author| {
        author.display_name.as_deref().map(str::trim).filter(|name| !name.is_empty()).unwrap_or(author.username.trim())
    });
    let own = message.author.as_ref().is_some_and(|author| Some(author.id) == current_user);
    let sender = if own {
        format!("{}:", crate::i18n::tr("dm.you"))
    } else if dm.is_group && !name.is_empty() {
        format!("{name}:")
    } else {
        String::new()
    };
    // System messages carry machine values such as the pinned message's id.
    let author = if name.is_empty() { "???" } else { name };
    if let Some(sentence) = crate::chat::message_policy::system_text(&message.message_type, &message.content, author) {
        return DmPreview::plain(sentence);
    }
    if message.message_type == "invite" {
        return DmPreview { sender, ..DmPreview::plain(crate::i18n::tr("dm.sentInvite")) };
    }
    if message.content.trim().is_empty() {
        return if message.has_attachments == Some(true) {
            DmPreview { sender, ..DmPreview::plain(crate::i18n::tr("chat.file")) }
        } else {
            DmPreview::default()
        };
    }
    let users = message.mentions.get("users").unwrap_or(&message.mentions);
    let mut text = message.content.trim().to_owned();
    // Pre-upgrade READY previews could stop inside a token after 100 code points.
    if text.len() >= 100 && text.chars().count() == 100 {
        static PARTIAL: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let pattern = PARTIAL.get_or_init(|| regex::Regex::new(r"<(?:a?:\w*(?::\d*)?|@!?\d*)$|:(?:jubik|fasul|topalak)_\w*$").unwrap());
        if let Some(partial) = pattern.find(&text) {
            text.truncate(partial.start());
            text.push('…');
        }
    }
    // Keep the wire token until layout so spaces, Unicode and emoji in a display name
    // remain part of a single chip. A send response can precede mention enrichment.
    let mut mentions = HashMap::new();
    if text.contains("<@") {
        for person in dm.participant.iter().chain(dm.participants.iter()) {
            let display = person.display_name.trim();
            let name = if display.is_empty() { person.username.trim() } else { display };
            if !name.is_empty() {
                mentions.insert(person.user_id.to_string(), name.to_owned());
            }
        }
        if let (Some(id), Some(name)) = (current_user, me_name.map(str::trim).filter(|name| !name.is_empty())) {
            mentions.insert(id.to_string(), name.to_owned());
        }
        for user in users.as_array().into_iter().flatten() {
            let Some(id) = crate::wire::id(&user["user_id"]).or_else(|| crate::wire::id(&user["id"])) else { continue };
            if let Some(display) = user["display_name"].as_str().map(str::trim).filter(|name| !name.is_empty()) {
                mentions.insert(id, display.to_owned());
            } else if let Some(handle) = user["username"].as_str().map(str::trim).filter(|name| !name.is_empty()) {
                mentions.entry(id).or_insert_with(|| handle.to_owned());
            }
        }
    }
    DmPreview { sender, text: emoji::parse_shortcodes(&text).replace(['\r', '\n'], " "), mentions }
}

/// Keep each image atomic. Local characters and native emoji use the same parser as chat.
fn preview_segments(text: &str) -> Vec<Segment<'_>> {
    let mut segments = Vec::new();
    for segment in emoji::segments(text) {
        let Segment::Text(mut rest) = segment else {
            segments.push(segment);
            continue;
        };
        let mut offset = 0;
        while let Some(index) = rest[offset..].find('<') {
            let at = offset + index;
            if let Some(len) = emoji::guild_emoji_end(&rest[at..]) {
                if at > 0 {
                    segments.push(Segment::Text(&rest[..at]));
                }
                segments.push(Segment::Emoji(&rest[at..at + len]));
                rest = &rest[at + len..];
                offset = 0;
            } else {
                offset = at + 1;
            }
        }
        if !rest.is_empty() {
            segments.push(Segment::Text(rest));
        }
    }
    segments
}

/// `formatMessageTime` of `DMItem.tsx`.
fn time_label(value: &str) -> String {
    use crate::dates::{label, DateStyle, Ymd};
    use chrono::{Datelike, Local, TimeZone};
    let ms = to_ms(value);
    let Some(date) = Local.timestamp_millis_opt(ms).single().filter(|_| ms != 0) else {
        return String::new();
    };
    let now = Local::now();
    let days = (now.date_naive() - date.date_naive()).num_days();
    let value = Ymd { y: date.year(), m: date.month(), d: date.day() };
    match days {
        ..=0 => date.format("%H:%M").to_string(),
        1 => crate::i18n::tr("chat.yesterday").into(),
        2..=6 => label(value, DateStyle::WeekdayShort),
        _ if date.year() == now.year() => label(value, DateStyle::DayMonth),
        _ => label(value, DateStyle::Medium),
    }
}

pub(crate) struct Dm {
    staff: Option<(String, String)>,
    typing: bool,
    call_count: Option<usize>,
    index: usize,
    name: String,
    /// The other person of a one-to-one conversation (their name style applies).
    person_id: Option<i64>,
    avatar: Option<String>,
    group: bool,
    presence: i32,
    mobile_online: bool,
    blocked: bool,
    bot: bool,
    pinned: bool,
    notification: Option<notifications::Indicator>,
    subtitle: DmPreview,
    /// A game the participant is playing (React DMItem `userActivity`): drawn as the gamepad +
    /// italic row instead of the last-message subtitle. Custom status is never shown in the list.
    activity: bool,
    activity_name: String,
    time: String,
    unread: u64,
    tint: (Rgba, Rgba),
    channel_id: String,
}

impl HomeView {
    fn dm_data(&self, index: usize, dm: &DMChannel) -> Dm {
        let person = dm.participant.as_ref();
        let me = self.display_me().map(|me| me.id);
        let me_name = self.display_me().map(|me| {
            me.display_name.as_deref().map(str::trim).filter(|name| !name.is_empty()).unwrap_or(&me.username)
        });
        let avatar = if dm.is_group { dm.icon.clone() } else { person.and_then(|p| p.avatar_url.clone()) };
        let blocked_by_me = person.is_some_and(|p| p.is_blocked_by_me == Some(true) || p.is_blocked == Some(true) || self.profile_blocked(p.user_id));
        let blocking_me = person.is_some_and(|p| p.is_blocking_me == Some(true) || p.is_blocked_by == Some(true));
        // Subtitle priority (React DMItem: blocked > activity > last-message preview). A custom
        // status is NOT shown in the DM list, so it never reaches the subtitle here.
        // The activity row is drawn separately (gamepad + italic), like the friend cards.
        let activity = (!dm.is_group && !blocked_by_me && !blocking_me)
            .then(|| {
                let live = person.and_then(|p| self.display_stores().presence.get(&p.user_id.to_string()));
                crate::friends::status::status_line(live, None, None)
            })
            .filter(|line| line.activity);
        let subtitle = if blocked_by_me {
            DmPreview::plain(crate::i18n::tr("dm.blockedUser"))
        } else if blocking_me {
            DmPreview::plain(crate::i18n::tr("friends.userBlockedYou"))
        } else {
            preview(dm, me, me_name)
        };
        let activity_name = activity
            .as_ref()
            .map(|line| {
                let name = &line.activity_name;
                let short: String = name.chars().take(50).collect();
                if short.len() < name.len() { format!("{short}…") } else { short }
            })
            .unwrap_or_default();

        let presence = person.and_then(|p| p.presence.as_ref());
        Dm {
            staff: person.and_then(|p| p.staff_badge.as_ref()).and_then(|badge| {
                Some((badge["name"].as_str()?.to_owned(), badge["icon_url"].as_str()?.to_owned()))
            }),
            typing: self.typing.get(&dm.channel_id).is_some_and(|users| users.iter().any(|(user, at)| Some(user.as_str()) != me.map(|id| id.to_string()).as_deref() && at.elapsed().as_secs() < 10)),
            call_count: dm.active_call.as_ref().filter(|call| call["status"] == "active")
                .and_then(|call| call["participant_ids"].as_array())
                .filter(|ids| person.is_some_and(|p| ids.iter().any(|id| crate::wire::id(id).as_deref() == Some(p.user_id.to_string().as_str()))))
                .map(Vec::len),
            index,
            name: dm_title(dm),
            person_id: person.map(|p| p.user_id).filter(|_| !dm.is_group),
            avatar,
            group: dm.is_group,
            presence: match presence.map(|p| p.status.as_str()) {
                Some("online") => 1,
                Some("idle") => 2,
                Some("dnd") => 3,
                _ => 0,
            },
            mobile_online: presence.is_some_and(|p| p.mobile_online == Some(true)),
            blocked: blocked_by_me || blocking_me,
            bot: person.is_some_and(crate::chat::conversation_tools::bot),
            notification: notifications::indicator(dm.notification_settings.unwrap_or_default()),
            pinned: dm.pinned_at.as_ref().is_some_and(|value| !value.is_empty()),
            subtitle,
            activity: activity.is_some(),
            activity_name,
            time: dm.last_message_at.as_deref().map(time_label).unwrap_or_default(),
            unread: self.display_unread().channel(&dm.channel_id).unread,
            tint: tint(&dm.channel_id),
            channel_id: dm.channel_id.clone(),
        }
    }

    /// Order the source indices without formatting previews or resolving profiles
    /// for conversations outside the viewport.
    pub(crate) fn dm_row_indices(&mut self) -> Rc<Vec<usize>> {
        let channels = self.display_dms();
        if !self.dm_row_order.matches(channels) {
            self.dm_row_order = DmRowOrder::new(channels);
        }
        self.dm_row_order.rows.clone()
    }

    pub(crate) fn dm_row_data(&self, index: usize) -> Option<Dm> {
        let dm = self.display_dms().get(index)?;
        Some(self.dm_data(index, dm))
    }

    /// The currently open DM's channel index, used to mark the active card.
    pub fn dm_open_index(&self) -> Option<usize> {
        self.dm.as_ref().map(|state| state.index)
    }

    /// A single line of text, emoji and mention chips, as in DMLastMessage.
    fn dm_preview(&mut self, preview: &DmPreview, color: Rgba, k: f32, cx: &mut Context<Self>) -> AnyElement {
        let text = preview.text.as_str();
        let size = 12.0 * k;
        let segments = preview_segments(text);
        if !text.contains('@') && matches!(segments.as_slice(), [Segment::Text(_)]) {
            return div().w_full().truncate().text_size(px(size)).line_height(px(16.0 * k))
                .text_color(color).child(SharedString::from(text.to_owned())).into_any_element();
        }
        let mut runs: Vec<AnyElement> = Vec::new();
        let plain = |text: String| div().flex_none().child(SharedString::from(text)).into_any_element();
        let mention_chip = |text: String| div().flex_none().px(px(2.0)).rounded(px(4.0))
            .bg(alpha(Theme::accent_primary(), 0.1)).text_color(Theme::accent_primary_text())
            .font(crate::theme::inter(gpui::FontWeight::MEDIUM)).child(SharedString::from(text)).into_any_element();
        // splits a stretch without guild emoji into plain text and mention chips
        let push_text = |runs: &mut Vec<AnyElement>, text: &str, at_start: bool| {
            let mut plain_start = 0;
            static MENTION: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
            let pattern = MENTION.get_or_init(|| regex::Regex::new(r"<@!?([0-9]+)>|@[A-Za-z0-9_.]+").unwrap());
            for capture in pattern.captures_iter(text) {
                let token = capture.get(0).unwrap();
                let at = token.start();
                let label = if let Some(id) = capture.get(1) {
                    let name = preview.mentions.get(id.as_str()).map(String::as_str)
                        .unwrap_or_else(|| crate::i18n::tr("mention.unknownUser"));
                    format!("@{name}")
                } else if text[..at].chars().next_back().map_or(at_start, char::is_whitespace) {
                    token.as_str().to_owned()
                } else {
                    continue;
                };
                if plain_start < at { runs.push(plain(text[plain_start..at].to_owned())); }
                runs.push(mention_chip(label));
                plain_start = token.end();
            }
            if plain_start < text.len() { runs.push(plain(text[plain_start..].to_owned())); }
        };
        let mut at_start = true;
        let side = 14.0 * k;
        for segment in segments {
            if runs.len() >= 48 {
                runs.push(plain("…".to_owned()));
                break;
            }
            match segment {
                Segment::Text(part) => push_text(&mut runs, part, at_start),
                Segment::Emoji(token) => {
                    let url = match emoji::guild_emoji(token) {
                        Some((id, animated, _)) => emoji::guild_emoji_url(id, animated),
                        None => emoji::twemoji_url(token),
                    };
                    runs.push(match self.images.get(&url, side.round() as u32, cx) {
                        Some(image) => img(image)
                            .size(px(side))
                            .flex_none()
                            .object_fit(ObjectFit::Contain)
                            .mx(px(1.0))
                            .into_any_element(),
                        None => icon(crate::ui::action_icons::EMOJI, side, color).flex_none().into_any_element(),
                    });
                    at_start = false;
                }
            }
        }
        div()
            .w_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .text_size(px(12.0 * k))
            .line_height(px(16.0 * k))
            .text_color(color)
            .children(runs)
            .into_any_element()
    }

    pub(crate) fn dm_card(&mut self, dm: &Dm, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let index = dm.index;
        let row_key = format!("dm-row-{index}");
        let group_name = SharedString::from(format!("dm-card-{index}"));
        let blocked_bg = mix(Theme::surface_raised(), tw::red_500(), 0.1);
        let context_open = self.dm_card_menu_open(&dm.channel_id);
        let menu_channel = dm.channel_id.clone();
        let surface = if dm.blocked {
            blocked_bg
        } else if active {
            Theme::interactive_hover()
        } else if context_open {
            Theme::interactive_muted()
        } else {
            Theme::surface_raised()
        };

        // Layout stays at its final size; press_scale transforms the painted subtree.
        let k = 1.0_f32;

        // picture (or the group icon / initial) inside the presence ring
        let playing = !dm.blocked && crate::ui::gif::hovered(&row_key);
        let effects = crate::profile_effects::visible(if dm.group || dm.bot || dm.blocked { 0 } else { dm.person_id.unwrap_or_default() });
        // Muted words turn a step brighter over a scene, like the web's `.mini-label`.
        let muted = if effects.0[0].is_some() { Theme::text_secondary() } else { Theme::text_muted() };
        let picture = dm
            .avatar
            .as_deref()
            .and_then(|url| self.images.get_playing(url, 36, playing, cx));
        let face: AnyElement = match picture {
            Some(picture) => crate::media::picture(picture, format!("dm-pic-{index}"))
                .size(px(36.0 * k))
                .flex_none()
                .object_fit(ObjectFit::Cover)
                .map(|picture| if dm.group { picture.rounded(px(6.0 * k)) } else { picture.rounded_full() })
                .when(dm.blocked, |i| i.opacity(0.5))
                .into_any_element(),
            None if dm.group => icon("icons/solar-users-group-rounded-bold-duotone.svg", 24.0 * k, Theme::text_secondary())
                .into_any_element(),
            None => div()
                .text_size(px(14.0 * k))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(crate::home::initial(&dm.name))
                .into_any_element(),
        };
        let decorated = effects.0[1].is_some();
        let ring = if !decorated && !dm.group && !dm.blocked && matches!(dm.presence, 1..=3) {
            status_color(dm.presence, Theme::surface_inset())
        } else {
            Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }
        };
        let (outer_radius, inner_radius) = if dm.group { (8.0, 6.0) } else { (20.0, 18.0) };
        let avatar = div()
            .absolute()
            .left(px(8.0 * k))
            .top(px(6.0 * k))
            .size(px(40.0 * k))
            .rounded(px(outer_radius * k))
            .bg(ring)
            .child(
                div()
                    .absolute()
                    .left(px(2.0 * k))
                    .top(px(2.0 * k))
                    .size(px(36.0 * k))
                    .rounded(px(inner_radius * k))
                    .overflow_hidden()
                    .when(!decorated, |surface| surface.bg(Theme::surface_overlay()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(gpui::uniform_scale(face, crate::profile_effects::portrait_scale(effects)))
                    .when(!decorated, |picture| picture.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .rounded(px(inner_radius * k))
                            .border_2()
                            .border_color(Theme::surface_raised()),
                    )),
            )
            .when_some(crate::profile_effects::frame(effects, 36.0 * k, playing), |avatar, frame| {
                avatar.child(div().absolute().left(px(2. * k)).top(px(2. * k)).size(px(36. * k)).child(frame))
            })
            .when(!dm.group && !dm.blocked, |a| {
                a.child(
                    div()
                        .absolute()
                        .left(px(27.0 * k))
                        .top(px(27.0 * k))
                        .child(presence_badge(dm.presence, dm.mobile_online, 15.0 * k, 2.0 * k, surface)),
                )
            })
            .when(!dm.group && dm.blocked, |a| {
                a.child(
                    div()
                        .absolute()
                        .left(px(27.0 * k))
                        .top(px(27.0 * k))
                        .size(px(15.0 * k))
                        .rounded_full()
                        .border_2()
                        .border_color(surface)
                        .bg(alpha(tw::red_500(), 0.2))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/lucide-ban.svg", 8.0 * k, tw::red_400())),
                )
            });

        // name, marks and subtitle
        // The arrow keeps its space while hidden. A date of another year is wider than the usual
        // column; it stays on one line and the texts give way, like on the web.
        let side_width = if !dm.time.is_empty() || dm.unread > 0 { 50.0 * k } else { 30.0 * k };
        let subtitle_color = if dm.blocked {
            tw::red_400()
        } else if dm.unread > 0 {
            Theme::text_secondary()
        } else {
            Theme::text_tertiary()
        };
        let staff = dm.staff.as_ref().and_then(|(label, url)| self.images.get_fit(url, 16, cx).map(|image| {
            div().id(gpui::ElementId::Name(format!("dm-staff-{index}").into())).size(px(16.0)).ml(px(4.0)).flex_none()
                .child(crate::media::picture(image, format!("dm-staff-image-{index}")).size_full().object_fit(ObjectFit::Contain))
                .simple_tooltip(format!("dm-staff-tooltip-{index}"), label.clone()).into_any_element()
        }));
        let name_row = div()
            .flex()
            .items_center()
            .gap(px(4.0 * k))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0 * k))
                    // GPUI's default line box is `phi()` (1.618x font size, ~22.6px at 14px), which
                    // pushes the two lines far apart. Pin it to React's Tailwind `text-sm` leading
                    // (14px/20px) so the name and subtitle sit tight, as in DMItem.
                    .line_height(px(20.0 * k))
                    .font(crate::theme::inter(if dm.unread > 0 { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }))
                    .text_color(if dm.blocked { Theme::text_tertiary() } else { Theme::text_primary() })
                    .child(self.display_name(dm.person_id, dm.name.clone())),
            )
            .when(dm.bot && !dm.blocked, |row| {
                row.children(dm.person_id.and_then(|id| self.bot_name_mark(id, &format!("dm-card-{}", dm.channel_id), 14. * k, cx))).child(
                    div()
                        .px(px(6.0 * k))
                        .h(px(18.0 * k))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.0 * k))
                        .rounded(px(5.0 * k))
                        .bg(alpha(tw::emerald_500(), 0.15))
                        .child(icon("icons/dm-app-badge.svg", 12.0 * k, tw::emerald_400()))
                        .child(
                            div()
                                .text_size(px(9.0 * k))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::emerald_400())
                                .child(SharedString::from(crate::i18n::tr("userDetailsPopover.app"))),
                        ),
                )
            })
            .when_some(dm.notification, |row, status| {
                row.child(status.render(&dm.channel_id, 16.0 * k))
            })
            .when(dm.pinned, |row| {
                row.child(notifications::Indicator::Pinned.render(&dm.channel_id, 16.0 * k))
            }).children(staff);
        let subtitle: Option<AnyElement> = if !dm.blocked && (dm.typing || dm.call_count.is_some()) {
            let label = if let Some(count) = dm.call_count {
                crate::i18n::tr(if count == 1 { "dm.soloInCall" } else { "dm.activeInCall" }).to_owned()
            } else { crate::i18n::tr("dm.isTyping").to_owned() };
            Some(div().w_full().truncate().text_size(px(12.0)).line_height(px(16.0))
                .text_color(if dm.call_count.is_some() { tw::green_500() } else { muted })
                .child(SharedString::from(label)).into_any_element())
        } else if dm.activity {
            // Activity row (React DMItem `userActivity`): gamepad + italic, with the game name
            // picked out of the `member.playing` format. Split on `{{name}}` like the friend cards.
            let (prefix, suffix) = crate::i18n::tr("member.playing").split_once("{{name}}").unwrap_or_default();
            Some(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .gap(px(4.0 * k))
                    .text_size(px(12.0 * k))
                    .line_height(px(16.0 * k))
                    .child(icon("icons/solar-gamepad-bold.svg", 14.0 * k, tw::emerald_500()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .italic()
                            .child(div().flex_none().text_color(muted).child(SharedString::from(prefix.to_owned())))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(dm.activity_name.clone())),
                            )
                            .child(div().flex_none().text_color(muted).child(SharedString::from(suffix.to_owned()))),
                    )
                    .into_any_element(),
            )
        } else {
            (!dm.subtitle.text.is_empty()).then(|| {
                let body = self.dm_preview(&dm.subtitle, subtitle_color, k, cx);
                if dm.subtitle.sender.is_empty() {
                    return body;
                }
                div().w_full().flex().items_center().gap(px(4. * k))
                    .child(div().max_w(gpui::relative(0.4)).flex_none().truncate()
                        .text_size(px(12. * k)).line_height(px(16. * k)).text_color(subtitle_color)
                        .child(SharedString::from(dm.subtitle.sender.clone())))
                    .child(div().flex_1().min_w_0().overflow_hidden().child(body))
                    .into_any_element()
            })
        };
        // The text column sits against the (scaled) avatar and fills the body height, so its own
        // left tracks the avatar's right edge (`8 + 40 = 48`, + an 8px gap = 56) as that shrinks,
        // and its height follows the body so `justify_center` keeps the two lines centred.
        let text = div()
            .debug_selector(|| {
                let subtitle = if dm.typing {
                    "typing"
                } else if !dm.activity && dm.subtitle.text == crate::i18n::tr("chat.messageDeleted") {
                    "deleted-preview"
                } else {
                    "preview"
                };
                format!("dm-card-{}-{subtitle}", dm.channel_id)
            })
            .flex_1()
            .min_w_0()
            .h(px(52.0 * k))
            .flex()
            .flex_col()
            .justify_center()
            .child(name_row)
            .children(subtitle);

        // time, and the unread badge or the arrow that shows on hover
        let side = div()
            .flex_none()
            .min_w(px(side_width))
            .h(px(52.0 * k))
            .flex()
            .flex_col()
            .items_end()
            .justify_center()
            .gap(px(4.0 * k))
            .when(!dm.time.is_empty(), |col| {
                col.child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(11.0 * k))
                        .font(crate::theme::inter(if dm.unread > 0 { FontWeight::MEDIUM } else { FontWeight::NORMAL }))
                        .text_color(if dm.unread > 0 { Theme::text_secondary() } else { muted })
                        .child(SharedString::from(dm.time.clone())),
                )
            })
            .when(dm.unread == 0, |col| {
                let arrow = div()
                    .size(px(24.0 * k))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(dm.tint.0)
                    .child(icon("icons/lucide-arrow-right.svg", 14.0 * k, dm.tint.1));
                col.child(if active {
                    arrow
                } else {
                    arrow.opacity(0.0).group_hover(group_name.clone(), |style| style.opacity(1.0))
                })
            })
            .when(dm.unread > 0, |col| {
                col.child(
                    crate::ui::UnreadBadge::new(0, dm.unread as u64).cap(9)
                        .metrics(20.0 * k, 20.0 * k, 12.0 * k, 0.0)
                        .fixed_width(if dm.unread > 9 { 26.0 * k } else { 20.0 * k })
                        .bold()
                        .ring(if active { Theme::surface_overlay() } else { Theme::surface_base() }, 2.0)
                        .text_color(Theme::text_primary()),
                )
            });

        let _ = &dm.channel_id;
        // Keep the row footprint fixed while its complete body scales, matching React DMItem.
        div()
            .id(ElementId::Integer(10_000 + index as u64))
            .group(group_name)
            .gif_hover(row_key)
            .relative()
            .w_full()
            .h(px(54.0))
            .flex_none()
            .child(
                div()
                    .id(ElementId::Name(format!("dm-card-body-{index}").into()))
                    .absolute()
                    .left(px(12.0))
                    .right(px(12.0))
                    .top(px(1.0))
                    .h(px(52.0))
                    .rounded(px(12.0))
                    .bg(surface)
                    .overflow_hidden()
                    .cursor_pointer()
                    .when(!dm.blocked && !active && !context_open, |card| {
                        card.hover(|s| s.bg(Theme::interactive_muted()))
                    })
                    .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_dm_card_menu(&menu_channel, event.position, window, cx);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_dm_by_user(index, cx)))
                    .children(crate::profile_effects::mini(effects, 52.0, true, playing))
                    .child(avatar)
                    .child(
                        div()
                            .absolute()
                            .left(px(56.0 * k))
                            .right(px(10.0 * k))
                            .top_0()
                            .flex()
                            .gap(px(4.0 * k))
                            .child(text)
                            .child(side),
                    )
                    .when(self.startup_shell(), |row| {
                        row.child(self.startup_target(crate::navigation::Route::Dm(dm.channel_id.clone()), cx))
                    }),
            )
            .into_any_element()
    }
}


#[cfg(test)]
mod deleted_preview_tests {
    use super::*;
    use crate::app_api::{DMChannel, DMLastMessage};

    /// A deleted last message is shown as the sentence of \`chat.messageDeleted\`, whatever its text was.
    #[test]
    fn a_deleted_last_message_reads_as_deleted() {
        let dm = DMChannel {
            last_message: Some(DMLastMessage { id: "9".into(), content: "gizli içerik".into(), message_type: DELETED_PREVIEW.into(), ..Default::default() }),
            ..Default::default()
        };
        let text = preview(&dm, Some(1), None).text;
        assert_eq!(text, crate::i18n::tr("chat.messageDeleted"));
        assert!(!text.contains("gizli"));
    }

    #[test]
    fn dm_preview_keeps_all_five_character_images_and_both_kinds_of_guild_emoji() {
        let content = ":fasul_love::fasul_wow::topalak_wink::topalak_wink::topalak_wink:<:sun:123><a:wave:456>👩‍💻";
        let dm = DMChannel {
            last_message: Some(DMLastMessage { content: content.into(), ..Default::default() }),
            ..Default::default()
        };
        let line = preview(&dm, Some(1), None);
        let segments = preview_segments(&line.text);
        assert_eq!(segments.len(), 8);
        assert!(segments.iter().all(|s| matches!(s, Segment::Emoji(_))));
        assert_eq!(segments[4], Segment::Emoji(":topalak_wink:"));
        assert_eq!(segments[6], Segment::Emoji("<a:wave:456>"));
    }

    #[test]
    fn dm_preview_prefers_participant_names_while_send_metadata_is_partial() {
        let mut dm = DMChannel {
            is_group: true,
            participants: vec![crate::app_api::DMParticipant {
                user_id: 4, username: "eren_005".into(), display_name: "Eren Soylu".into(), ..Default::default()
            }],
            last_message: Some(DMLastMessage {
                author: Some(crate::app_api::UserMeta { id: 7, username: "ben".into(), ..Default::default() }),
                content: "<@4> <@!4>\n<@7> <@99> @here".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        for mentions in [serde_json::Value::Null, serde_json::json!([{"id":"4", "username":"eren_005"}]),
                         serde_json::json!({"users":[{"user_id":4, "display_name": " Eren Soylu "}]})] {
            dm.last_message.as_mut().unwrap().mentions = mentions;
            let line = preview(&dm, Some(7), Some("Ada"));
            assert_eq!(line.sender, format!("{}:", crate::i18n::tr("dm.you")));
            assert_eq!(line.mentions["4"], "Eren Soylu");
            assert_eq!(line.mentions["7"], "Ada");
            assert!(!line.mentions.contains_key("99"));
            assert!(!line.text.contains('\n'));
        }
        let last = dm.last_message.as_mut().unwrap();
        last.content.clear();
        last.has_attachments = Some(true);
        assert_eq!(preview(&dm, Some(7), None).text, crate::i18n::tr("chat.file"));
        dm.last_message.as_mut().unwrap().message_type = "invite".into();
        assert_eq!(preview(&dm, Some(7), None).text, crate::i18n::tr("dm.sentInvite"));
    }

    #[test]
    fn dm_preview_isolates_long_names_and_handles_legacy_or_empty_rows() {
        let name = "Ada".repeat(20);
        let mut dm: DMChannel = serde_json::from_value(serde_json::json!({
            "is_group": true,
            "last_message": {
                "author": {"id": 42, "username": name},
                "content": format!("{}:fasul_w", "x".repeat(92))
            }
        })).unwrap();
        let line = preview(&dm, Some(1), None);
        assert_eq!(line.sender, format!("{name}:"));
        assert_eq!(line.text, format!("{}…", "x".repeat(92)));
        dm.last_message.as_mut().unwrap().content = "   ".into();
        let line = preview(&dm, Some(1), None);
        assert!(line.sender.is_empty() && line.text.is_empty());
    }
}
