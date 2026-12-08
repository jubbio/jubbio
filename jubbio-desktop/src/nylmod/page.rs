//! The Mod Menü settings page: load `.nmd` files, switch mods on and off, remove them.
use super::{t, NylMod};
use crate::home::HomeView;
use crate::theme::{alpha, inter, tw, Theme};
use crate::ui::{icon, Button, ButtonSize, ButtonVariant, IosSwitch};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

fn chip(label: impl Into<SharedString>, color: gpui::Rgba) -> gpui::Div {
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded_full()
        .bg(alpha(color, 0.12))
        .border_1()
        .border_color(alpha(color, 0.25))
        .text_size(px(11.0))
        .font(inter(FontWeight::MEDIUM))
        .text_color(color)
        .child(label.into())
}

impl HomeView {
    pub(crate) fn settings_mods_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let open_folder = {
            let view = view.clone();
            Button::new("nylmod-folder", t("openFolder"))
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Sm)
                .icon("icons/solar-box-minimalistic-bold-duotone.svg")
                .on_click(move |_, _, cx| {
                    view.update(cx, |_, cx| {
                        if let Some(dir) = super::folder() {
                            let _ = std::fs::create_dir_all(&dir);
                            cx.open_with_system(&dir);
                        }
                    })
                })
        };
        let load = Button::new("nylmod-load", t("load"))
            .size(ButtonSize::Sm)
            .icon("icons/solar-upload-minimalistic-bold-duotone.svg")
            .on_click(move |_, _, cx| view.update(cx, |this, cx| this.nylmod_pick_file(cx)));

        let hero = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(16.0))
            .p(px(20.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(alpha(Theme::accent_primary(), 0.25))
            .bg(alpha(Theme::accent_primary(), 0.08))
            .child(
                div()
                    .size(px(52.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(14.0))
                    .bg(alpha(Theme::accent_primary(), 0.18))
                    .child(icon(
                        "icons/solar-magic-stick-3-bold-duotone.svg",
                        28.0,
                        Theme::accent_primary(),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font(inter(FontWeight::BOLD))
                            .text_color(Theme::text_primary())
                            .child(t("title")),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(Theme::text_secondary())
                            .child(t("subtitle")),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(open_folder)
                    .child(load),
            );

        let mods = super::mods();
        let rows: Vec<AnyElement> = mods.into_iter().map(|entry| self.nylmod_row(entry, cx)).collect();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(hero)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        crate::ui::SectionHeader::new(t("installed"))
                            .icon("icons/solar-checklist-minimalistic-bold-duotone.svg")
                            .description(t("installedDesc"))
                            .mb(16.0)
                            .element(),
                    )
                    .child(div().flex().flex_col().gap(px(10.0)).children(rows)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(icon(
                        "icons/solar-file-text-bold-duotone.svg",
                        14.0,
                        Theme::text_muted(),
                    ))
                    .child(t("formatHint")),
            )
            .into_any_element()
    }

    fn nylmod_row(&mut self, entry: NylMod, cx: &mut Context<Self>) -> AnyElement {
        let id = entry.id.clone();
        let enabled = entry.enabled;
        let accent = if enabled {
            Theme::accent_primary()
        } else {
            Theme::text_muted()
        };
        let switch_id = SharedString::from(format!("nylmod-switch-{}", entry.id));
        let toggle_id = id.clone();
        let switch = {
            let view = cx.entity();
            IosSwitch::new(switch_id, enabled).on_toggle(move |_, _, cx| {
                let id = toggle_id.clone();
                view.update(cx, |this, cx| this.nylmod_set_enabled(&id, !enabled, cx));
            })
        };
        let mut meta = Vec::new();
        if !entry.version.is_empty() {
            meta.push(format!("v{}", entry.version));
        }
        if !entry.author.is_empty() {
            meta.push(format!("{} {}", t("by"), entry.author));
        }
        let mut chips: Vec<AnyElement> = entry
            .features
            .iter()
            .filter(|(_, on)| *on)
            .map(|(key, _)| chip(super::feature_label(key), tw::emerald_400()).into_any_element())
            .collect();
        if entry.theme.is_some() {
            chips.push(chip(t("theme"), tw::violet_400()).into_any_element());
        }
        chips.extend(
            entry
                .unknown
                .iter()
                .map(|key| chip(format!("{key} · {}", t("unsupported")), tw::amber_400()).into_any_element()),
        );
        let remove = (!entry.builtin).then(|| {
            let view = cx.entity();
            let id = id.clone();
            Button::new(SharedString::from(format!("nylmod-remove-{}", entry.id)), t("remove"))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                .on_click(move |_, _, cx| {
                    let id = id.clone();
                    view.update(cx, |this, cx| this.nylmod_remove(&id, cx))
                })
        });
        div()
            .id(SharedString::from(format!("nylmod-row-{}", entry.id)))
            .w_full()
            .flex()
            .items_start()
            .gap(px(14.0))
            .p(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(if enabled {
                alpha(Theme::accent_primary(), 0.3)
            } else {
                Theme::border_default()
            })
            .bg(alpha(Theme::surface_overlay(), if enabled { 0.55 } else { 0.3 }))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.0))
                    .bg(alpha(accent, 0.14))
                    .child(icon(
                        if entry.builtin {
                            "icons/solar-eye-bold-duotone.svg"
                        } else {
                            "icons/solar-magic-stick-3-bold-duotone.svg"
                        },
                        20.0,
                        accent,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font(inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(entry.name.clone())),
                            )
                            .when(entry.builtin, |row| {
                                row.child(chip(t("builtin"), Theme::accent_primary()))
                            })
                            .when(!meta.is_empty(), |row| {
                                row.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(meta.join(" · "))),
                                )
                            }),
                    )
                    .when(!entry.description.is_empty(), |column| {
                        column.child(
                            div()
                                .text_size(px(13.0))
                                .line_height(px(19.0))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(entry.description.clone())),
                        )
                    })
                    .when(!chips.is_empty(), |column| {
                        column.child(div().mt(px(4.0)).flex().flex_wrap().gap(px(6.0)).children(chips))
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(remove)
                    .child(switch),
            )
            .into_any_element()
    }

    fn nylmod_pick_file(&mut self, cx: &mut Context<Self>) {
        let filters = vec![(t("fileFilter").into(), vec![super::EXTENSION.into()])];
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
            filters,
        });
        cx.spawn(async move |this, cx| {
            let paths = match prompt.await {
                Ok(Ok(Some(paths))) => paths,
                _ => return,
            };
            let results = cx
                .background_spawn(async move { paths.iter().map(|path| super::install(path)).collect::<Vec<_>>() })
                .await;
            let _ = this.update(cx, |this, cx| {
                for result in results {
                    match result {
                        Ok(installed) => this.toast(crate::auth::ToastKind::Success, t("loaded"), &installed.name, cx),
                        Err(error) => this.toast(crate::auth::ToastKind::Error, t("loadFailed"), &error, cx),
                    }
                }
                this.nylmod_changed(cx);
            });
        })
        .detach();
    }

    fn nylmod_set_enabled(&mut self, id: &str, enabled: bool, cx: &mut Context<Self>) {
        super::set_enabled(id, enabled);
        self.nylmod_changed(cx);
    }

    fn nylmod_remove(&mut self, id: &str, cx: &mut Context<Self>) {
        match super::remove(id) {
            Ok(()) => self.toast(crate::auth::ToastKind::Success, t("removed"), "", cx),
            Err(error) => self.toast(crate::auth::ToastKind::Error, &error, "", cx),
        }
        self.nylmod_changed(cx);
    }

    /// A mod came, went or was switched: its theme and the open chat follow at once.
    fn nylmod_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(data) = self.data() {
            crate::theme::apply_settings(&data.me.settings, crate::theme::system_is_light(cx.window_appearance()));
        }
        if !super::show_deleted_messages() {
            if let Some(rows) = self.open_rows_mut() {
                rows.retain(|row| row.deleted_at.is_none() || row.ephemeral);
            }
        }
        cx.refresh_windows();
        cx.notify();
    }
}
