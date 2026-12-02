//! Partial gateway updates: an omitted image is unchanged; an explicit null removes it.
use serde_json::Value;

pub(crate) fn fields(data: &Value) -> &Value {
    data.get("changes").filter(|value| value.is_object()).unwrap_or(data)
}

pub(crate) fn image(current: &mut Option<String>, patch: &Value, key: &str) {
    match patch.get(key) {
        Some(Value::Null) => *current = None,
        Some(Value::String(value)) => *current = (!value.is_empty()).then(|| value.clone()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn partial_updates_preserve_images_until_explicitly_removed() {
        let mut avatar = Some("https://cdn/avatar.png".into());
        image(&mut avatar, fields(&json!({"changes":{"is_live":true}})), "avatar_url");
        assert_eq!(avatar.as_deref(), Some("https://cdn/avatar.png"));
        image(
            &mut avatar,
            fields(&json!({"avatar_url":"https://cdn/new.png"})),
            "avatar_url",
        );
        assert_eq!(avatar.as_deref(), Some("https://cdn/new.png"));
        image(
            &mut avatar,
            fields(&json!({"changes":{"avatar_url":null}})),
            "avatar_url",
        );
        assert!(avatar.is_none());
    }
}
