//! Application translation adapter; layout, interaction and rendering live in `jubbio-ui`.
pub struct ConfirmDialog;

impl ConfirmDialog {
    pub fn new(id: &'static str, title: impl Into<gpui::SharedString>) -> jubbio_ui::ConfirmDialog {
        jubbio_ui::ConfirmDialog::new(id, title,
            crate::i18n::tr("common.confirm").to_owned(),
            crate::i18n::tr("common.cancel").to_owned())
    }
}
