use std::collections::{HashMap, VecDeque};

#[derive(Default)]
struct Receipt {
    unread: bool,
    mention: bool,
    read: bool,
    notified: bool,
}

#[derive(Default)]
pub(super) struct MessageReceipts {
    entries: HashMap<(String, String), Receipt>,
    order: VecDeque<(String, String)>,
}

impl MessageReceipts {
    /// (increment unread, upgrade mention, show notification).
    pub(super) fn observe(&mut self, channel: &str, message: &str, mention: bool,
        viewing: bool, may_notify: bool) -> (bool, bool, bool) {
        let key = (channel.to_owned(), message.to_owned());
        if !self.entries.contains_key(&key) {
            self.order.push_back(key.clone());
            self.entries.insert(key.clone(), Receipt::default());
            while self.order.len() > 4096 {
                if let Some(oldest) = self.order.pop_front() {
                    self.entries.remove(&oldest);
                }
            }
        }
        let receipt = self.entries.get_mut(&key).unwrap();
        receipt.read |= viewing;
        let unread = !receipt.read && !receipt.unread;
        let upgrade = !receipt.read && receipt.unread && mention && !receipt.mention;
        let notify = !receipt.read && !receipt.notified && may_notify;
        receipt.unread |= unread;
        receipt.mention |= mention;
        receipt.notified |= notify;
        (unread, upgrade, notify)
    }

    pub(super) fn mark_read(&mut self, channel: &str) {
        for ((seen_channel, _), receipt) in &mut self.entries {
            if seen_channel == channel { receipt.read = true; }
        }
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_then_mention_increments_once_and_upgrades_the_badge() {
        let mut receipts = MessageReceipts::default();
        assert_eq!(receipts.observe("channel", "message", false, false, true), (true, false, true));
        assert_eq!(receipts.observe("channel", "message", true, false, true), (false, true, false));
        assert_eq!(receipts.observe("channel", "message", true, false, true), (false, false, false));
    }

    #[test]
    fn mention_then_created_keeps_one_unread_and_one_popup() {
        let mut receipts = MessageReceipts::default();
        assert_eq!(receipts.observe("channel", "message", true, false, true), (true, false, true));
        assert_eq!(receipts.observe("channel", "message", false, false, true), (false, false, false));
    }

    #[test]
    fn eligible_notification_can_follow_a_created_event_without_permission() {
        let mut receipts = MessageReceipts::default();
        assert_eq!(receipts.observe("channel", "message", false, false, false), (true, false, false));
        assert_eq!(receipts.observe("channel", "message", true, false, true), (false, true, true));
    }

    #[test]
    fn viewing_and_acknowledging_suppress_late_notifications() {
        let mut receipts = MessageReceipts::default();
        assert_eq!(receipts.observe("channel", "viewed", false, true, true), (false, false, false));
        assert_eq!(receipts.observe("channel", "viewed", true, false, true), (false, false, false));
        receipts.observe("channel", "unread", false, false, false);
        receipts.mark_read("channel");
        assert_eq!(receipts.observe("channel", "unread", true, false, true), (false, false, false));
        assert_eq!(receipts.observe("channel", "new", true, false, true), (true, false, true));
    }

    #[test]
    fn cache_is_bounded_and_reset_for_a_new_session() {
        let mut receipts = MessageReceipts::default();
        for id in 0..5000 { receipts.observe("channel", &id.to_string(), false, false, true); }
        assert_eq!(receipts.entries.len(), 4096);
        assert_eq!(receipts.order.len(), 4096);
        receipts.clear();
        assert_eq!(receipts.observe("channel", "4999", false, false, true), (true, false, true));
    }
}
