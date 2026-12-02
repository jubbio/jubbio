//! Category General: the same field component and validation as channel General.
use super::*;

impl HomeView {
    pub(super) fn cats_general(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.category_settings.as_ref().expect("open");
        if !state.general_loaded {
            return div()
                .py(px(48.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("cats-gen-load", 28.0, Theme::text_muted()))
                .into_any_element();
        }
        let name_len = state.name.read(cx).text().encode_utf16().count();
        let name_input = state.name.clone();
        let error = crate::settings_permissions::name_error(name_input.read(cx).text(), true);
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(crate::ui::SectionHeader::new(&crate::i18n::tr("serverSettings.categorySettings.categoryName")).icon("icons/solar-folder-bold-duotone.svg").description(&crate::i18n::tr("serverSettings.categorySettings.categoryNameDesc")).mb(8.0).element())
            .child(
                crate::ui::Field::new("category-name", &name_input)
                    .label(crate::i18n::tr("serverSettings.categorySettings.nameLabel"))
                    .box_height(36.0)
                    .error(error.unwrap_or_default()),
            )
            .child(counter(name_len, NAME_MAX))
            .into_any_element()
    }
}
