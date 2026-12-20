//! The server card of the interactive overlay: a server picked in the top bar opens as a floating card that shows the
//! application's own server page (the channel sidebar and the chat, `HomeView::server_page`).
use crate::home::HomeView;
use gpui::Context;

impl HomeView {
    /// A server of the top bar was picked: it opens in the application and its page shows in the card.
    pub(crate) fn overlay_card_open(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(guild) = self.data().and_then(|data| data.guilds.get(index)).map(|guild| guild.id.clone()) else { return };
        self.select(Some(index), cx);
        self.overlay.card = Some(guild);
        cx.notify();
    }

    pub(crate) fn overlay_card_close(&mut self, cx: &mut Context<Self>) {
        if self.overlay.card.take().is_some() {
            self.reaction_hover.dismiss();
            cx.notify();
        }
    }
}
