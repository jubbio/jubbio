//! The conversation cards of the home sidebar (`home_sidebar.slint` `DmCard`, `dashboard.rs` `sidebar`):
//! avatar with presence ring and badge, name with bot / pin marks, subtitle (blocked > activity >
//! last message; a custom status is never shown in the list, matching React `DMItem`), time, and
//! the unread badge or the hover arrow.
pub(crate) mod menu;
mod notifications;
pub(crate) use notifications::direct_mention;
use crate::app_api::DMChannel;
use crate::home::{dm_title, HomeView};
use crate::theme::{alpha, mix, tw, Theme};
use crate::ui::presence::{presence_badge, status_color};
use crate::ui::{icon, GifHover, SimpleTooltip};
use gpui::{
    div, img, prelude::*, px, AnyElement, Context, ElementId, FontWeight, ObjectFit, Rgba, SharedString,
};
use std::cmp::Reverse;
use std::rc::Rc;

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

/// `buildLastMessageSubtitle` of `HomeSidebar.tsx` (the "you:" prefix is drawn separately).
/// The `message_type` a card's last message gets the moment it is deleted: the card says so (`chat.messageDeleted`, in every language)
/// until the message before it has been fetched. The server never sends this value.
pub(crate) const DELETED_PREVIEW: &str = "local:deleted";

fn preview(dm: &DMChannel, current_user: Option<i64>, me_name: Option<&str>) -> String {
    const PREVIEW_CHARS: usize = 50;
    let Some(message) = &dm.last_message else { return String::new() };
    if message.message_type == DELETED_PREVIEW {
        return crate::i18n::tr("chat.messageDeleted").to_owned();
    }
    let name = message.author.as_ref().map_or("", |author| {
        author.display_name.as_deref().filter(|name| !name.is_empty()).unwrap_or(&author.username)
    });
    let own = message.author.as_ref().is_some_and(|author| Some(author.id) == current_user);
    // React `buildLastMessageSubtitle`: "You: " for own messages, "Name: " in groups, else nothing.
    // The prefix is part of the SAME string / colour as the body (not a separate tinted run).
    let prefix = if own {
        format!("{}: ", crate::i18n::tr("dm.you"))
    } else if dm.is_group && !name.is_empty() {
        format!("{name}: ")
    } else {
        String::new()
    };
    // A system message (pin, call, join…) carries a machine value as its content (the pinned message's id, a call's
    // duration): show the sentence the chat shows for it instead. (React's sidebar prints the raw content.)
    if let Some(sentence) = system_preview(message, name) {
        return sentence;
    }
    if message.message_type == "invite" {
        return format!("{prefix}{}", crate::i18n::tr("dm.sentInvite"));
    }
    if message.content.is_empty() {
        return if message.has_attachments == Some(true) {
            format!("{prefix}{}", crate::i18n::tr("chat.file"))
        } else {
            String::new()
        };
    }
    let users = message.mentions.get("users").unwrap_or(&message.mentions);
    let mut text = message.content.clone();
    for user in users.as_array().into_iter().flatten() {
        let id = user["id"].as_str().map(str::to_owned).or_else(|| user["id"].as_i64().map(|id| id.to_string()));
        if let (Some(id), Some(username)) = (id, user["username"].as_str()) {
            text = text.replace(&format!("<@{id}>"), &format!("@{username}"));
        }
    }
    // The message's own mention list can be missing (a message you just sent): resolve the DM's people too.
    for person in dm.participant.iter().chain(dm.participants.iter()) {
        let name = if person.username.is_empty() { &person.display_name } else { &person.username };
        text = text.replace(&format!("<@{}>", person.user_id), &format!("@{name}"));
    }
    // ...and the account itself (a DM's participant list names the other side only)
    if let (Some(id), Some(name)) = (current_user, me_name.filter(|name| !name.is_empty())) {
        text = text.replace(&format!("<@{id}>"), &format!("@{name}"));
    }
    let text: String = crate::chat::emoji::parse_shortcodes(&text).replace(['\r', '\n'], " ");
    let short: String = text.chars().take(PREVIEW_CHARS).collect();
    let ellipsis = if short.len() < text.len() { "…" } else { "" };
    format!("{prefix}{short}{ellipsis}")
}

/// The chat's own sentence for a system message, for the card's last-message line.
fn system_preview(message: &crate::app_api::DMLastMessage, author: &str) -> Option<String> {
    use crate::i18n::{format, tr_dynamic};
    const PREVIEW_CHARS: usize = 50;
    let key = match message.message_type.as_str() {
        "member_join" => "memberJoin",
        "member_leave" => "memberLeave",
        "boost" => "boost",
        "call_started" => "callStarted",
        "call_missed" => "callMissed",
        "call_ended" => "callEnded",
        "message_pinned" => "messagePinned",
        _ => return None,
    };
    let content = message.content.as_str();
    let templated = ["WELCOME_", "LEAVE_", "BOOST_", "TIER_UP_"].iter().any(|prefix| {
        content.strip_prefix(prefix).is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
    }) && !tr_dynamic(&format!("systemMessages.{content}")).is_empty();
    let key = if templated { format!("systemMessages.{content}") } else { format!("systemMessages.{key}") };
    let duration = content.split_once("duration:").and_then(|(_, tail)| {
        tail.split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<u64>().ok()
    }).map(|seconds| format!("{}:{:02}", seconds / 60, seconds % 60)).unwrap_or_default();
    let name = if author.is_empty() { "???" } else { author };
    let text = format(&key, &[("username", name), ("duration", &duration)]);
    let short: String = text.chars().take(PREVIEW_CHARS).collect();
    let ellipsis = if short.len() < text.len() { "…" } else { "" };
    Some(format!("{short}{ellipsis}"))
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
        _ => label(value, DateStyle::Long),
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
    notification_icon: Option<&'static str>,
    subtitle: String,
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
        let me_name = self.display_me().map(|me| me.username.clone());
        let avatar = if dm.is_group { dm.icon.clone() } else { person.and_then(|p| p.avatar_url.clone()) };
        let blocked_by_me = person.is_some_and(|p| p.is_blocked_by_me == Some(true));
        let blocking_me = person.is_some_and(|p| p.is_blocking_me == Some(true));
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
            crate::i18n::tr("dm.blockedUser").to_string()
        } else if blocking_me {
            crate::i18n::tr("friends.userBlockedYou").to_string()
        } else {
            preview(dm, me, me_name.as_deref())
        };
        // React slices the message at 50 chars; apply the same cap to the game name.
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
            bot: person.is_some_and(|p| p.is_bot == Some(true)),
            notification_icon: notifications::indicator(dm.notification_settings.unwrap_or_default()),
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

    /// The last-message preview with the web's inline guild emoji and mention chips (`DMItem` `parsedSubtitle`).
    fn dm_preview(&mut self, text: &str, color: Rgba, k: f32, cx: &mut Context<Self>) -> AnyElement {
        let size = 12.0 * k;
        if !text.contains("<:") && !text.contains("<a:") && !text.contains('@') {
            return div().w_full().truncate().text_size(px(size)).line_height(px(16.0 * k))
                .text_color(color).child(SharedString::from(text.to_owned())).into_any_element();
        }
        let mut runs: Vec<AnyElement> = Vec::new();
        let plain = |text: String| div().flex_none().child(SharedString::from(text)).into_any_element();
        // React: `(^|s)(@w+)` (ASCII word characters) becomes
        // `text-accent-primary-text/70 bg-accent-primary/10 rounded px-0.5 font-medium`.
        let mention_chip = |text: String| div().flex_none().px(px(2.0)).rounded(px(4.0))
            .bg(alpha(Theme::accent_primary(), 0.1)).text_color(alpha(Theme::accent_primary_text(), 0.7))
            .font(crate::theme::inter(gpui::FontWeight::MEDIUM)).child(SharedString::from(text)).into_any_element();
        // splits a stretch without guild emoji into plain text and mention chips
        let push_text = |runs: &mut Vec<AnyElement>, text: &str, at_start: bool| {
            let mut plain_start = 0;
            let mut previous: Option<char> = None;
            let mut iter = text.char_indices().peekable();
            while let Some((at, ch)) = iter.next() {
                let boundary = match previous { None => at_start, Some(prev) => prev.is_whitespace() };
                if ch == '@' && boundary {
                    let end = text[at + 1..].char_indices()
                        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_')).map_or(text.len(), |(n, _)| at + 1 + n);
                    if end > at + 1 {
                        if plain_start < at { runs.push(plain(text[plain_start..at].to_owned())); }
                        runs.push(mention_chip(text[at..end].to_owned()));
                        plain_start = end;
                        while iter.peek().is_some_and(|(next, _)| *next < end) { iter.next(); }
                        previous = text[..end].chars().next_back();
                        continue;
                    }
                }
                previous = Some(ch);
            }
            if plain_start < text.len() { runs.push(plain(text[plain_start..].to_owned())); }
        };
        let mut pending = String::new();
        let mut at_start = true;
        let mut rest = text;
        while let Some(at) = rest.find('<') {
            let (head, tail) = rest.split_at(at);
            pending.push_str(head);
            match crate::chat::emoji::guild_emoji(tail) {
                Some((id, animated, len)) => {
                    if !pending.is_empty() {
                        let run = std::mem::take(&mut pending);
                        push_text(&mut runs, &run, at_start);
                    }
                    let url = crate::chat::emoji::guild_emoji_url(id, animated);
                    runs.push(match self.images.get(&url, size.round() as u32, cx) {
                        Some(image) => img(image)
                            .size(px(size))
                            .flex_none()
                            .object_fit(ObjectFit::Contain)
                            .mx(px(1.0))
                            .into_any_element(),
                        None => div().size(px(size)).flex_none().into_any_element(),
                    });
                    at_start = false; // an emoji is not whitespace: `emoji@name` is not a mention
                    rest = &tail[len..];
                }
                None => {
                    pending.push('<');
                    rest = &tail[1..];
                }
            }
        }
        pending.push_str(rest);
        if !pending.is_empty() {
            push_text(&mut runs, &pending, at_start);
        }
        // React truncates the string itself, so the row only clips; it does not need to ellipsize.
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
        let playing = crate::ui::gif::hovered(&row_key);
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
        let ring = if !dm.group && !dm.blocked && matches!(dm.presence, 1..=3) {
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
                    .bg(Theme::surface_overlay())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(face)
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .rounded(px(inner_radius * k))
                            .border_2()
                            .border_color(Theme::surface_raised()),
                    ),
            )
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
        let right_gap = if !dm.time.is_empty() || dm.unread > 0 { 64.0 } else { 10.0 };
        let subtitle_color = if dm.blocked {
            tw::red_400()
        } else if dm.unread > 0 {
            Theme::text_secondary()
        } else {
            Theme::text_muted()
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
            .when(dm.bot, |row| {
                row.child(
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
            .when_some(dm.notification_icon, |row, path| {
                row.child(icon(path, 14.0 * k, Theme::text_secondary()))
            })
            .when(dm.pinned, |row| {
                row.child(icon("icons/solar-pin-bold-duotone.svg", 16.0 * k, Theme::text_secondary()))
            }).children(staff);
        let subtitle: Option<AnyElement> = if !dm.blocked && (dm.typing || dm.call_count.is_some()) {
            let label = if let Some(count) = dm.call_count {
                crate::i18n::tr(if count == 1 { "dm.soloInCall" } else { "dm.activeInCall" }).to_owned()
            } else { crate::i18n::tr("dm.isTyping").to_owned() };
            Some(div().w_full().truncate().text_size(px(12.0)).line_height(px(16.0))
                .text_color(if dm.call_count.is_some() { tw::green_500() } else { Theme::text_muted() })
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
                            .child(div().flex_none().text_color(Theme::text_muted()).child(SharedString::from(prefix.to_owned())))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(dm.activity_name.clone())),
                            )
                            .child(div().flex_none().text_color(Theme::text_muted()).child(SharedString::from(suffix.to_owned()))),
                    )
                    .into_any_element(),
            )
        } else {
            (!dm.subtitle.is_empty()).then(|| {
                // React renders ONE `<p className="truncate">`: the "You:"/author prefix is folded
                // into the subtitle string (see `preview`), one colour, one line. A single
                // `w_full` block (not a flex child) gives GPUI's `truncate()` a definite width, so
                // the ellipsis is laid out on width overflow — matching React's CSS `truncate`.
                // React renders the preview through `parsedSubtitle` into one truncated line.
                self.dm_preview(&dm.subtitle, subtitle_color, k, cx)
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
                } else if !dm.activity && dm.subtitle == crate::i18n::tr("chat.messageDeleted") {
                    "deleted-preview"
                } else {
                    "preview"
                };
                format!("dm-card-{}-{subtitle}", dm.channel_id)
            })
            .absolute()
            .left(px(56.0 * k))
            .right(px(right_gap))
            .top_0()
            .h(px(52.0 * k))
            .flex()
            .flex_col()
            .justify_center()
            .child(name_row)
            .children(subtitle);

        // time, and the unread badge or the arrow that shows on hover
        let side = div()
            .absolute()
            .right(px(10.0 * k))
            .top_0()
            .w(px(50.0 * k))
            .h(px(52.0 * k))
            .flex()
            .flex_col()
            .items_end()
            .justify_center()
            .gap(px(4.0 * k))
            .when(!dm.time.is_empty(), |col| {
                col.child(
                    div()
                        .text_size(px(11.0 * k))
                        .font(crate::theme::inter(if dm.unread > 0 { FontWeight::MEDIUM } else { FontWeight::NORMAL }))
                        .text_color(if dm.unread > 0 { Theme::text_secondary() } else { Theme::text_muted() })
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
                    .child(avatar)
                    .child(text)
                    .child(side)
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
        let text = preview(&dm, Some(1), None);
        assert_eq!(text, crate::i18n::tr("chat.messageDeleted"));
        assert!(!text.contains("gizli"));
    }
}
