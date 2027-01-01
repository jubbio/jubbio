//! Local-only conveniences. Pins change the order of existing rows, never
//! channel visibility or the original indices used by channel actions.
use super::*;
use crate::app_api::Channel;

pub(crate) fn ban_active(value: Option<&str>) -> bool {
    matches!(deadline(value, chrono::Utc::now()), Deadline::Remaining { .. })
}

pub(crate) fn ban_timestamp(value: &str) -> Option<String> {
    let date = chrono::DateTime::parse_from_rfc3339(value).ok()?.with_timezone(&chrono::Local);
    Some(crate::dates::date_time(&date, crate::dates::DateStyle::Medium))
}

pub(crate) fn ban_deadline(value: Option<&str>) -> AnyElement {
    let label = match deadline(value, chrono::Utc::now()) {
        Deadline::Permanent => {
            return div().flex().items_start().child(
                row().debug_selector(|| "ban-deadline-permanent".into())
                .flex_none()
                .gap(px(6.))
                .rounded(px(6.))
                .bg(crate::theme::alpha(Theme::surface_inset(), 0.7))
                .px(px(8.)).py(px(4.))
                .child(crate::ui::icon("icons/solar-forbidden-bold-duotone.svg", 14., Theme::text_secondary()))
                .child(note(tr("guildTools.permanent")).text_size(px(12.)).line_height(px(16.))))
                .into_any_element();
        }
        Deadline::Expired => tr("guildTools.expired").to_owned(),
        Deadline::Remaining { days, clock } => {
            let duration = if days == 0 { clock } else {
                let units = translate("common.time.daysLong", &[("count", &days.to_string())]);
                format!("{units} {clock}")
            };
            translate("guildTools.remaining", &[("duration", &duration)])
        }
        Deadline::Invalid => return note("—").into_any_element(),
    };
    div().flex().flex_col().gap(px(4.)).min_w_0().debug_selector(|| "ban-deadline-dated".into())
        .child(note(value.and_then(ban_timestamp).unwrap_or_default()).text_size(px(14.)))
        .child(note(label).font(crate::theme::tabular(crate::theme::inter(gpui::FontWeight::NORMAL)))
            .text_size(px(12.)).text_color(Theme::text_tertiary()))
        .into_any_element()
}

pub(crate) fn styled_name(name: &str, first: u32, second: Option<u32>, hover: &str) -> AnyElement {
    let text = SharedString::from(name.to_owned());
    let label = div().min_w_0().truncate();
    if let Some(end) = second.filter(|color| *color != first && *color <= 0xffffff) {
        let hovered = crate::ui::gif::hovered(hover);
        return label.child(crate::name_style::role_label(text, first, end, hovered)).into_any_element();
    }
    label.child(text).into_any_element()
}

// Match the create form. IDs, members, default assignment, owner-only settings
// and uploaded images never enter the draft.
struct RoleCopy {
    name: String,
    color: u32,
    icon: Option<crate::server_settings_roles::RoleIcon>,
    hoist: bool,
    mentionable: bool,
    permissions: u64,
}

fn role_copy(role: &crate::server_settings_roles::Role, suffix: &str, names: &[String]) -> Option<RoleCopy> {
    use crate::server_settings_roles::RoleIcon;
    if role.position <= 0 || matches!(role.name.as_str(), "all" | "@all" | "@everyone") {
        return None;
    }
    Some(RoleCopy {
        name: duplicate_name(&role.name, suffix, names),
        color: role.color.clamp(0, 0xffffff) as u32,
        icon: role.icon.as_ref().filter(|icon| matches!(icon, RoleIcon::Emoji(_))).cloned(),
        hoist: role.hoist,
        mentionable: role.mentionable,
        permissions: role.permissions,
    })
}

#[cfg(test)]
#[test]
fn role_copy_preserves_editable_settings_and_drops_uploaded_images_and_defaults() {
    use crate::server_settings_roles::{Role, RoleIcon};
    let mut role = Role {
        id: "123".into(), name: "Editor".into(), color: 0x502ddd, position: 3,
        permissions: (1 << 52) | (1 << 32), hoist: true, mentionable: true, is_default: true,
        icon: Some(RoleIcon::Image("https://cdn.jubbio.com/role-icons/123/abc.png".into())),
    };
    let copy = role_copy(&role, "copy", &["editor copy".into()]).unwrap();
    assert_eq!(copy.name, "Editor copy 2");
    assert_eq!(copy.color, 0x502ddd);
    assert_eq!(copy.permissions, role.permissions);
    assert!(copy.hoist && copy.mentionable && copy.icon.is_none());
    role.icon = Some(RoleIcon::Emoji("⭐".into()));
    assert_eq!(role_copy(&role, "copy", &[]).unwrap().icon, role.icon);
    role.position = 0;
    assert!(role_copy(&role, "copy", &[]).is_none());
}

impl HomeView {
    pub(crate) fn ban_countdown_tick(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.server_settings.as_ref().map(|s| s.instance) else {
            return;
        };
        if self.guild_admin_tools.ban_timer == Some(instance) {
            return;
        }
        self.guild_admin_tools.ban_timer = Some(instance);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
            let _ = this.update(cx, |this, cx| {
                if this.guild_admin_tools.ban_timer != Some(instance) { return; }
                this.guild_admin_tools.ban_timer = None;
                if this
                    .server_settings
                    .as_ref()
                    .is_some_and(|s| s.instance == instance && s.active == "bans")
                {
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(crate) fn duplicate_role_draft(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(s) = self
            .server_settings
            .as_ref()
            .filter(|s| s.active == "roles" && self.resolved_guild_access(&s.guild_id).has(1 << 41))
        else {
            return;
        };
        let Some(roles) = s.roles.as_ref()
            .filter(|r| r.form.is_none() && r.reordering.is_none() && r.confirm_delete.is_none() && r.deleting.is_none())
            .and_then(|r| r.roles.as_deref()) else {
            return;
        };
        let Some(role) = roles.iter().find(|r| r.id == id) else { return };
        let names = roles.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
        let Some(copy) = role_copy(role, tr("guildTools.copySuffix"), &names) else { return };
        self.ss_role_open_create(cx);
        if let Some(form) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.roles.as_mut())
            .and_then(|r| r.form.as_mut())
        {
            form.icon = copy.icon;
            form.color = copy.color;
            form.hoist = copy.hoist;
            form.mentionable = copy.mentionable;
            form.permissions = copy.permissions;
            form.name.update(cx, |input, cx| input.set_text(&copy.name, cx));
            cx.notify();
        }
    }
    fn member_gradient(&self, roles: &[String], ink: Option<u32>) -> Option<(u32, u32)> {
        let guild = self.channel_sidebar_guild()?;
        let (id, first) = color_role(roles, self.stores.guild_roles.get(&guild)?, ink)?;
        let second = self.admin_for(&guild)?.role(id)?.secondary_color?;
        Some((first, second))
    }
    pub(crate) fn member_gradient_header(&self, key: &str, title: String) -> AnyElement {
        let color = key
            .split_once(':')
            .and_then(|(_, id)| self.member_gradient(&[id.to_owned()], None));
        if let Some((first, second)) = color {
            return styled_name(&title, first, Some(second), &format!("member-header-{key}"));
        }
        SharedString::from(title).into_any_element()
    }
    pub(crate) fn guild_role_name(
        &self,
        guild: &str,
        user: i64,
        name: String,
        roles: &[String],
        hovered: bool,
    ) -> AnyElement {
        let color = self.stores.guild_roles.get(guild).and_then(|catalog| color_role(roles, catalog, None));
        let Some((id, first)) = color else {
            return crate::name_style::name(user, name);
        };
        let second = self.admin_for(guild).and_then(|data| data.role(id)).and_then(|role| role.secondary_color);
        crate::name_style::NameText::role(user, name.into(), first, second, hovered)
    }
    pub(crate) fn admin_secondary_color(&self, id: &str) -> Option<u32> {
        self.admin_for(&self.guild_admin_tools.guild).or_else(|| self.role_display_tools())?.role(id)?.secondary_color.filter(|color| *color <= 0xffffff)
    }
    pub(crate) fn admin_role_name(&self, id: &str, name: &str, first: u32) -> AnyElement {
        let second = self.admin_secondary_color(id);
        styled_name(name, first, second, &format!("ss-role-{id}"))
    }
    fn admin_channel(&self, guild: &str, id: &str) -> Option<(&str, &Channel)> {
        if self.channel_sidebar_guild().as_deref() != Some(guild)
            || self.guild_admin_tools.guild != guild
            || self.data()?.me.id != self.guild_admin_tools.account
        {
            return None;
        }
        let Fetch::Ready(groups) = &self.server.as_ref()?.channels else {
            return None;
        };
        groups.iter().find_map(|g| {
            g.channels
                .iter()
                .find(|c| {
                    c.id == id
                        && c.channel_type != "url"
                        && c.effective_permissions
                            .is_none_or(|bits| crate::permissions::has(bits, crate::permissions::VIEW_CHANNEL))
                })
                .map(|c| (g.category_id.as_str(), c))
        })
    }
    pub(crate) fn admin_channel_pinned(&self, id: &str) -> bool {
        self.admin_channel(&self.guild_admin_tools.guild, id)
            .is_some_and(|(category, _)| self.guild_admin_tools.pins.has(category, id))
    }
    pub(crate) fn admin_order_channels<'a>(
        &self,
        guild: &str,
        category: &str,
        items: &'a [Channel],
    ) -> Vec<(usize, &'a Channel)> {
        let mut rows = items.iter().enumerate().collect::<Vec<_>>();
        if self.guild_admin_tools.guild == guild {
            self.guild_admin_tools
                .pins
                .reorder(category, &mut rows, |channel| channel.id.as_str());
        }
        rows
    }
    pub(crate) fn admin_channel_action(&mut self, guild: &str, id: &str, pin: bool, cx: &mut Context<Self>) {
        let Some((category, channel)) = self.admin_channel(guild, id) else {
            return;
        };
        if !pin {
            if let Some(url) = link(guild, id) {
                cx.write_to_clipboard(ClipboardItem::new_string(url));
                self.toast(crate::auth::ToastKind::Success, tr("guildTools.linkCopied"), "", cx);
            } else {
                self.toast(crate::auth::ToastKind::Error, tr("guildTools.linkError"), "", cx);
            }
            return;
        }
        if !matches!(
            channel.channel_type.as_str(),
            "text" | "voice" | "announcement" | "stage"
        ) {
            return;
        }
        let category = category.to_owned();
        let state = &mut self.guild_admin_tools;
        if crate::platform::prefs_dir()
            .is_some_and(|base| state.pins.toggle(&base, state.account, guild, &category, id).is_ok())
        {
            if let Some(server) = self.server.as_mut() {
                server.sidebar_layout = None
            }
            cx.notify();
        } else {
            self.toast(crate::auth::ToastKind::Error, tr("common.error"), "", cx);
        }
    }
}

#[cfg(all(test, debug_assertions))]
#[gpui::test]
fn countdown_waits_a_second_and_stops_refreshing_after_leaving_bans(cx: &mut gpui::TestAppContext) {
    use std::{cell::Cell, rc::Rc, time::Duration};
    let view = cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |home, cx| {
            home.ss_fixture(cx);
            home.server_settings.as_mut().unwrap().active = "bans";
            home.ban_countdown_tick(cx);
        });
        view
    });
    cx.run_until_parked();
    let redraws = Rc::new(Cell::new(0));
    let count = redraws.clone();
    let _observer = cx.update(|app| app.observe(&view, move |_, _| count.set(count.get() + 1)));
    cx.executor().advance_clock(Duration::from_millis(999));
    cx.run_until_parked();
    assert_eq!(redraws.get(), 0);
    // Repainting while the first timer is running must not schedule another.
    view.update(cx, |home, cx| {
        assert!(home.guild_admin_tools.ban_timer.is_some());
        home.ban_countdown_tick(cx);
    });
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(redraws.get(), 1);
    view.update(cx, |home, cx| {
        assert!(home.guild_admin_tools.ban_timer.is_none());
        home.ban_countdown_tick(cx);
        home.server_settings.as_mut().unwrap().active = "roles";
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(redraws.get(), 1);
    cx.read(|app| assert!(view.read(app).guild_admin_tools.ban_timer.is_none()));
}
