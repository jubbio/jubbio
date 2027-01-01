//! Installation destinations are independent. A server install never implies
//! permission to install a bot in a conversation or on a personal account.
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) fn valid_id(id: &str) -> bool {
    id.parse::<i64>()
        .is_ok_and(|value| value > 0 && value.to_string() == id)
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct Targets {
    pub guild: bool,
    pub group_dm: bool,
    pub personal: bool,
}

impl Targets {
    pub(crate) fn read(app: i64, response: &Value) -> Option<Self> {
        if app <= 0 || response["application_id"].as_str()? != app.to_string() {
            return None;
        }
        serde_json::from_value(response["targets"].clone()).ok()
    }

    pub(crate) fn flags(self) -> [bool; 3] {
        [self.guild, self.group_dm, self.personal]
    }

    pub(crate) fn toggle(&mut self, index: usize) {
        let flag = match index {
            0 => &mut self.guild,
            1 => &mut self.group_dm,
            2 => &mut self.personal,
            _ => return,
        };
        *flag = !*flag;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn installation_destinations_are_strict_and_independent() {
        let mut raw =
            json!({"application_id":"9007199254740993","targets":{"guild":true,"group_dm":false,"personal":true}});
        assert!(Targets::read(9, &raw).is_none());
        let app = 9007199254740993;
        let original = Targets::read(app, &raw).unwrap();
        for index in 0..=3 {
            let mut edited = original;
            edited.toggle(index);
            let flags = edited.flags();
            for (i, flag) in flags.into_iter().enumerate() {
                assert_eq!(flag, original.flags()[i] ^ (index == i));
            }
            edited.toggle(index);
            assert_eq!(edited, original);
        }
        assert_eq!(json!(original), raw["targets"]);
        raw["targets"]["personal"] = Value::Null;
        assert!(Targets::read(app, &raw).is_none());
    }
}
