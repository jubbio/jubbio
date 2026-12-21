use super::{api, badge, cache};
use crate::{
    auth::ToastKind,
    home::HomeView,
    i18n::tr,
    theme::{alpha, Theme},
    ui::{icon, SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

#[derive(Default)]
pub(crate) struct Picker {
    open: bool,
    saving: bool,
    request: u64,
    options: Option<Vec<api::OptionRow>>,
}

impl Picker {
    pub(super) fn remove_design(&mut self, guild: &str) {
        if let Some(options) = &mut self.options {
            options.retain(|o| o.identity.guild_id != guild);
        }
    }

    pub(super) fn update_design(&mut self, guild: &str, style: &api::Style, revision: Option<&str>) {
        if let Some(option) = self.options.iter_mut().flatten().find(|o| o.identity.guild_id == guild) {
            option.identity.style.clone_from(style);
            if let Some(revision) = revision {
                option.revision = revision.to_owned();
            }
        }
    }
}

impl HomeView {
    pub(super) fn refresh_tag_choices(&mut self, cx: &mut Context<Self>) {
        if self
            .settings
            .as_ref()
            .is_some_and(|s| s.tag_picker.open && !s.tag_picker.saving)
        {
            self.load_guild_tags(true, cx);
        }
    }

    // The picker and the two server-name surfaces use the same membership list.
    pub(crate) fn load_guild_tags(&mut self, force: bool, cx: &mut Context<Self>) {
        let Some(data) = self.data() else { return };
        if !force && data.guilds.is_empty() {
            return;
        }
        let me = data.me.id;
        let Some(token) = cache::begin_guilds(force) else {
            return;
        };
        if let Some(state) = self
            .settings
            .as_mut()
            .map(|s| &mut s.tag_picker)
            .filter(|s| s.open && !s.saving)
        {
            // Keep the existing rows visible while reconciling a live update.
            state.request = token;
        }
        self.run_in_background(
            |client| api::options(&client),
            move |this, result, cx| {
                let Some(changed) = cache::finish_guilds(token, result.as_deref().ok()) else {
                    return;
                };
                if changed {
                    this.invalidate_home_panes(cx);
                    cx.notify();
                }
                let Some(state) = this
                    .settings
                    .as_mut()
                    .map(|s| &mut s.tag_picker)
                    .filter(|s| s.open && !s.saving && s.request == token)
                else {
                    return;
                };
                match result {
                    Ok(options) => {
                        cache::set(me, options.iter().find(|o| o.selected).map(|o| o.identity.clone()));
                        state.options = Some(options);
                    }
                    Err(_) if state.options.is_none() => {
                        state.open = false;
                        this.toast(ToastKind::Error, tr("serverTag.error"), "", cx);
                    }
                    Err(_) => return,
                }
                this.invalidate_dm_sidebar(cx);
                cx.notify();
            },
            cx,
        );
        if force {
            cx.notify();
        }
    }

    fn choose_tag(&mut self, option: Option<api::OptionRow>, cx: &mut Context<Self>) {
        let Some(me) = self.data().map(|d| d.me.id) else { return };
        let Some(state) = self.settings.as_mut().map(|s| &mut s.tag_picker) else {
            return;
        };
        if state.saving || (state.open && state.options.is_none()) {
            return;
        }
        let token = crate::navigation::next_request_epoch();
        state.saving = true;
        state.request = token;
        self.run_in_background(
            move |client| api::choose(&client, option),
            move |this, result, cx| {
                let current = this
                    .settings
                    .as_mut()
                    .map(|s| &mut s.tag_picker)
                    .filter(|s| s.request == token);
                if let Some(state) = current {
                    *state = Picker::default();
                    match result {
                        Ok(tag) => cache::set(me, tag),
                        Err(_) => {
                            cache::invalidate(me);
                            this.toast(ToastKind::Error, tr("serverTag.unavailable"), "", cx);
                        }
                    }
                } else {
                    // The panel was closed while the write was running.
                    cache::invalidate(me);
                }
                this.invalidate_dm_sidebar(cx);
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn server_tag_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref().map(|s| &s.tag_picker) else {
            return div().into_any_element();
        };
        let current = self.data().and_then(|d| cache::lookup(d.me.id));
        let mut row = div().flex().items_center().w_full().gap(px(8.)).child(
            div()
                .id("tag-choice")
                .debug_selector(|| "tag-choice".into())
                .flex_1()
                .flex()
                .min_w_0()
                .items_center()
                .gap(px(8.))
                .h(px(42.))
                .px(px(12.))
                .rounded(px(12.))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_inset(), 0.5))
                .text_color(Theme::text_secondary())
                .cursor_pointer()
                .hover(|s| s.bg(Theme::surface_overlay()))
                .children(current.as_ref().map(|t| badge(&t.style)))
                .child(
                    div().flex_1().min_w_0().truncate().child(
                        current
                            .as_ref()
                            .map_or_else(|| tr("serverTag.select").to_owned(), |t| t.name.clone()),
                    ),
                )
                .child(icon("icons/solar-alt-arrow-down-linear.svg", 16., Theme::text_muted()))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.settings.as_mut().map(|s| &mut s.tag_picker).filter(|p| !p.saving) {
                        *p = Picker {
                            open: !p.open,
                            ..Default::default()
                        };
                        this.refresh_tag_choices(cx);
                        cx.notify();
                    }
                })),
        );
        if current.is_some() {
            row = row.child(
                div()
                    .id("tag-remove")
                    .size(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_overlay()))
                    .child(icon("icons/lucide-x.svg", 16., Theme::text_secondary()))
                    .on_click(cx.listener(|this, _, _, cx| this.choose_tag(None, cx)))
                    .simple_tooltip("tag-remove-hint", tr("serverTag.remove")),
            );
        }
        let mut section = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(px(8.))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(Theme::text_muted())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(16.))
                    .text_color(Theme::text_secondary())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon("icons/solar-tag-bold-duotone.svg", 16., Theme::text_tertiary()))
                    .child(tr("serverTag.title")),
            )
            .child(tr("serverTag.personal"))
            .child(row.when(state.saving, |s| s.opacity(0.55)));
        if state.open {
            let mut list = div()
                .id("tag-options")
                .w_full()
                .max_h(px(240.))
                .overflow_y_scroll()
                .rounded(px(12.))
                .border_1()
                .border_color(Theme::border_default())
                .p(px(4.))
                .bg(Theme::surface_raised());
            let options = state.options.clone().unwrap_or_default();
            if options.is_empty() {
                list = list.child(div().p(px(12.)).child(tr(if state.options.is_none() {
                    "common.loading"
                } else {
                    "serverTag.empty"
                })));
            }
            for option in options {
                let id = &option.identity.guild_id;
                let guild = self.data().and_then(|d| d.guilds.iter().find(|g| g.id == *id));
                let url = guild.and_then(|g| g.avatar_url.clone()).filter(|u| !u.is_empty());
                let name = guild
                    .map(|g| &g.name)
                    .filter(|n| !n.is_empty())
                    .unwrap_or(&option.identity.name)
                    .clone();
                let avatar = self.avatar_shaped(url.as_deref(), &name, 28., 12., Some(8.), cx);
                list = list.child(
                    div()
                        .id(SharedString::from(format!("tag-option-{}", option.identity.guild_id)))
                        .flex()
                        .w_full()
                        .items_center()
                        .gap(px(8.))
                        .px(px(12.))
                        .h(px(44.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_overlay()))
                        .when(option.selected, |s| s.bg(alpha(Theme::accent_primary(), 0.08)))
                        .child(
                            div()
                                .debug_selector(|| format!("tag-option-avatar-{id}"))
                                .flex_none()
                                .size(px(28.))
                                .child(avatar),
                        )
                        .child(
                            div()
                                .debug_selector(|| format!("tag-option-name-{id}"))
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .text_color(Theme::text_primary())
                                .child(name),
                        )
                        .when(option.selected, |s| {
                            s.child(icon("icons/lucide-check.svg", 16., Theme::accent_primary_text()))
                        })
                        .child(badge(&option.identity.style).debug_selector(|| format!("tag-option-badge-{id}")))
                        .on_click(cx.listener(move |this, _, _, cx| this.choose_tag(Some(option.clone()), cx))),
                );
            }
            section = section.child(list);
        }
        section.into_any_element()
    }
}
