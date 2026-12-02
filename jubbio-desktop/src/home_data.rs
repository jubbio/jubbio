//! Pure data transformations for the home view.
#[cfg(test)]
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(test)]
use std::collections::HashSet;

#[cfg(test)]
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Todo {
    pub id: String,
    pub title: String,
    pub done: bool,
    pub due: Option<String>,
}

pub fn show_friend_suggestions(settings: &Value) -> bool {
    settings
        .pointer("/mobile/home/showFriendSuggestions")
        .and_then(Value::as_bool)
        .or_else(|| settings.pointer("/home/showFriendSuggestions").and_then(Value::as_bool))
        .unwrap_or(true)
}

pub fn set_show_friend_suggestions(settings: &mut Value, show: bool) {
    let mut section = settings;
    for key in ["mobile", "home", "showFriendSuggestions"] {
        if !section.is_object() {
            *section = Value::Object(Default::default());
        }
        section = &mut section[key];
    }
    *section = Value::Bool(show);
}

#[cfg(test)]
pub fn dashboard(settings: &Value) -> (Vec<Todo>, String) {
    let raw = settings
        .pointer("/mobile/home/dashboard")
        .filter(|v| v.is_object())
        .or_else(|| settings.pointer("/home/dashboard"));
    let todos = raw.and_then(|v| v.get("todos")).and_then(Value::as_array);
    let mut seen = HashSet::new();
    let todos = todos
        .into_iter()
        .flatten()
        .take(100)
        .filter_map(|value| {
            let mut todo: Todo = serde_json::from_value(value.clone()).ok()?;
            if todo.id.is_empty() || todo.id.len() > 64 || !seen.insert(todo.id.clone()) || todo.title.trim().is_empty()
            {
                return None;
            }
            todo.title = todo.title.trim().chars().take(280).collect();
            Some(todo)
        })
        .collect();
    let note = raw
        .and_then(|v| v.get("notes"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(4000)
        .collect();
    (todos, note)
}




#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn friend_suggestions_keep_the_saved_value_when_settings_are_reopened() {
        let mut settings = json!({
            "home": {"showFriendSuggestions": false},
            "mobile": {"home": {"pinnedDmChannelIds": ["42"]}}
        });
        assert!(!show_friend_suggestions(&settings));

        set_show_friend_suggestions(&mut settings, true);
        assert!(show_friend_suggestions(&settings));
        assert_eq!(settings["mobile"]["home"]["pinnedDmChannelIds"], json!(["42"]));

        set_show_friend_suggestions(&mut settings, false);
        assert!(!show_friend_suggestions(&settings));
        assert!(show_friend_suggestions(&Value::Null));
    }

    #[test]
    fn dashboard_handles_both_settings_shapes_and_invalid_todos() {
        let raw = json!({"notes":"Merhaba", "todos":[
            {"id":"a","title":"  İş  ","done":true,"due":"2026-11-05"},
            {"id":"a","title":"Duplicate"}, {"id":"b","title":" "}, null
        ]});
        for settings in [
            json!({"mobile":{"home":{"dashboard":raw}}}),
            json!({"home":{"dashboard":raw}}),
        ] {
            let (todos, note) = dashboard(&settings);
            assert_eq!(todos.len(), 1);
            assert_eq!(todos[0].title, "İş");
            assert!(todos[0].done);
            assert_eq!(todos[0].due.as_deref(), Some("2026-11-05"));
            assert_eq!(note, "Merhaba");
        }
    }

    #[test]
    fn malformed_dashboard_data_does_not_invent_content() {
        assert_eq!(dashboard(&Value::Null).1, "");
        assert!(dashboard(&json!({"home":{"dashboard":{"todos":null,"notes":42}}}))
            .0
            .is_empty());
        assert_eq!(
            dashboard(&json!({"mobile":{"home":{"dashboard":null}},"home":{"dashboard":{"notes":"saved"}}})).1,
            "saved"
        );
    }

    #[test]
    fn direct_message_names_use_the_other_participant() {
        let dm: crate::app_api::DMChannel =
            serde_json::from_value(json!({"id":"1","participant":{"username":"ilkay","display_name":"İlkay"}}))
                .unwrap();
        assert_eq!(crate::home::dm_title(&dm), "İlkay");
    }
}
