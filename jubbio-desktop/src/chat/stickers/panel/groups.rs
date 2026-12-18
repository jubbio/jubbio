use super::*;

impl HomeView {
    pub(super) fn sticker_pack_limit(&self) -> usize {
        if self.has_nexus() {
            60
        } else {
            30
        }
    }

    pub(super) fn group_title(
        &self,
        key: &str,
        title: String,
        count: Option<String>,
        closed: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let key = key.to_owned();
        let glyph = if closed {
            "icons/lucide-chevron-right.svg"
        } else {
            "icons/lucide-chevron-down.svg"
        };
        div()
            .id(SharedString::from(format!("sticker-heading-{key}")))
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(Theme::text_secondary())
            .hover(|s| s.text_color(Theme::text_primary()))
            .child(icon(glyph, 14., Theme::text_muted()))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                    .child(title),
            )
            .when_some(count, |d, n| {
                d.child(div().text_size(px(11.)).text_color(Theme::text_muted()).child(n))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                let owner = this.data().map(|d| d.me.id);
                if let Some(panel) = this.message_ui.sticker_panel.as_mut() {
                    let keys = Arc::make_mut(&mut panel.collapsed);
                    if !keys.remove(&key) {
                        if keys.len() >= 256 {
                            if let Some(old) = keys.iter().next().cloned() {
                                keys.remove(&old);
                            }
                        }
                        keys.insert(key.clone());
                    }
                    if let Some(id) = owner {
                        prefs::save_collapsed_stickers(id, keys);
                    }
                    cx.notify();
                }
            }))
    }

    pub(super) fn pack_star(&self, key: &str, cx: &Context<Self>) -> Stateful<Div> {
        let active = self
            .message_ui
            .sticker_panel
            .as_ref()
            .is_some_and(|p| p.stars.contains(key));
        let key = key.to_owned();
        let (glyph, ink, label) = if active {
            ("icons/solar-star-bold.svg", gpui::rgb(0xfbbf24), "stickers.unstarPack")
        } else {
            ("icons/lucide-star.svg", Theme::text_muted(), "stickers.starPack")
        };
        div()
            .id(SharedString::from(format!("sticker-star-{key}")))
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .rounded(px(8.))
            .hover(|s| s.bg(Theme::surface_inset()))
            .simple_tooltip(format!("star-tip-{key}"), tr(label))
            .child(icon(glyph, 16., ink))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_pack_star(key.clone(), cx)))
    }

    fn toggle_pack_star(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(owner) = self.data().map(|d| d.me.id) else {
            return;
        };
        let Some(p) = self.message_ui.sticker_panel.as_mut() else {
            return;
        };
        if p.starring || p.busy || p.library.busy {
            return;
        }
        p.starring = true;
        let active = !p.stars.remove(&key);
        if active {
            p.stars.insert(key.clone());
        }
        cx.notify();
        let body = serde_json::json!({"action":"star","item":key,"starred":active});
        self.run_in_background(
            move |api| api.change_pack("", body),
            move |this, result, cx| {
                if this.data().map(|d| d.me.id) != Some(owner) {
                    return;
                }
                if let Some(cache) = this.message_ui.sticker_catalog.as_mut().filter(|c| c.owner == owner) {
                    if result.is_ok() {
                        if active {
                            cache.stars.insert(key.clone());
                        } else {
                            cache.stars.remove(&key);
                        }
                    }
                }
                if let Some(panel) = this.message_ui.sticker_panel.as_mut() {
                    panel.starring = false;
                    if result.is_err() {
                        panel.library.notice = Some("stickers.packFailed");
                    }
                    let starred = if result.is_ok() { active } else { !active };
                    if starred {
                        panel.stars.insert(key);
                    } else {
                        panel.stars.remove(&key);
                    }
                    cx.notify();
                }
            },
            cx,
        )
    }

    pub(super) fn pack_renewal(&self, pack: &UserPack, limit: usize, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id(SharedString::from(format!("renew-sticker-pack-{}", pack.id)))
            .h(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .px(px(8.))
            .bg(gpui::rgba(0xa78bfa1a))
            .hover(|s| s.bg(gpui::rgba(0xa78bfa33)))
            .text_color(gpui::rgb(0xa78bfa))
            .text_size(px(12.))
            .cursor_pointer()
            .simple_tooltip(format!("renew-pack-tip-{}", pack.id), tr("stickers.overLimitHint"))
            .child(
                div()
                    .flex_none()
                    .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                    .child(format!("{}/{limit}", pack.count)),
            )
            .child("·")
            .child(div().min_w_0().truncate().child(tr("stickers.renewForPack")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_emoji_picker(cx);
                this.open_nexus_by_user(cx);
            }))
    }

    pub(super) fn pack_limit_notice(
        &self,
        quota: PackQuota,
        installing: bool,
        oversized: Option<&UserPack>,
        cx: &Context<Self>,
    ) -> Div {
        let PackQuota { used, limit } = quota;
        let title = div()
            .min_w_0()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_color(gpui::rgb(0xfbbf24))
            .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD));
        let title = if quota.full() {
            title.child(crate::i18n::format(
                if installing {
                    "stickers.installedPacks"
                } else {
                    "stickers.createdPacks"
                },
                &[("used", &used.to_string()), ("limit", &limit.to_string())],
            ))
        } else if let Some(pack) = oversized {
            title
                .child(
                    div()
                        .truncate()
                        .text_color(Theme::text_primary())
                        .child(pack.name.clone()),
                )
                .child(div().flex_none().child(format!("{}/{limit}", pack.count)))
        } else {
            title.child(tr("stickers.packCreationBlocked"))
        };
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(title)
            .when(limit == 30, |d| {
                d.child(
                    div()
                        .id("upgrade-pack-limit")
                        .flex_none()
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                        .text_color(gpui::rgb(0xa78bfa))
                        .bg(gpui::rgba(0xa78bfa1a))
                        .cursor_pointer()
                        .hover(|s| s.bg(gpui::rgba(0xa78bfa33)))
                        .child(tr(if quota.full() {
                            "stickers.packPlanUpgrade"
                        } else {
                            "stickers.renewPackPlan"
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.dismiss_shared_pack(cx) {
                                this.close_emoji_picker(cx);
                            }
                            this.open_nexus_by_user(cx);
                        })),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .mt(px(8.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(12.))
            .bg(Theme::surface_inset())
            .text_color(Theme::text_secondary())
            .text_size(px(12.))
            .line_height(px(16.))
            .child(header)
            .when(quota.full(), |d| {
                d.child(crate::i18n::format(
                    if installing {
                        "stickers.installPackLimit"
                    } else {
                        "stickers.createPackLimit"
                    },
                    &[("remove", &(used - limit + 1).to_string())],
                ))
            })
            .when(oversized.is_some(), |d| d.child(tr("stickers.oversizedPack")))
    }

    pub(super) fn pack_perks(&self, quota: PackQuota, cx: &Context<Self>) -> impl IntoElement {
        let nexus = self.has_nexus();
        let PackQuota { used: owned, limit } = quota;
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt(px(6.))
            .text_size(px(11.))
            .text_color(Theme::text_muted())
            .child(crate::i18n::format(
                "stickers.createdPacks",
                &[("used", &owned.to_string()), ("limit", &limit.to_string())],
            ))
            .child(
                div()
                    .id("sticker-perks")
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .bg(gpui::rgba(0xa78bfa1a))
                    .text_color(gpui::rgb(0xa78bfa))
                    .font(crate::theme::inter(gpui::FontWeight::SEMIBOLD))
                    .simple_tooltip(
                        "sticker-perks-tip",
                        tr(if nexus {
                            "stickers.packPerks"
                        } else {
                            "stickers.packUpgrade"
                        }),
                    )
                    .child(if nexus { "Nexus" } else { tr("stickers.doubleCapacity") })
                    .when(!nexus, |d| {
                        d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                            this.close_emoji_picker(cx);
                            this.open_nexus_by_user(cx);
                        }))
                    }),
            )
    }
}
