//! Project queued drops onto the current list. The server owns the fractional position strings.
use super::{Edit, Mode, Target};
use crate::{
    api::ApiError,
    home::HomeView,
    rail::Entry,
    rest::guilds::{
        self, CreateFolderRequest, GuildListItemResponse, GuildListItemResponseType, UpdateItemPositionResponse,
    },
};
use gpui::Context;
use serde_json::json;

impl Entry {
    fn id(&self) -> &str {
        self.guild.as_deref().or(self.folder.as_deref()).expect("rail entry")
    }
}

#[derive(Debug, PartialEq)]
struct Move {
    previous: Option<String>,
    next: Option<String>,
    // Only a guild sends folder_id, including explicit null when it leaves a folder.
    folder: Option<Option<String>>,
}

impl Edit {
    /// Resolve the neighbours anew when this drop reaches the front of the queue.
    /// Earlier writes may have failed or removed a now empty folder.
    fn project(&self, items: &mut Vec<Entry>) -> Option<Move> {
        let target = items.iter().find(|e| e.id() == self.target.id)?;
        if self.id == self.target.id || self.target.mode == Mode::Group {
            return None;
        }
        let into = self.target.mode == Mode::Into;
        let source = items.iter().position(|e| e.id() == self.id);
        if into && (target.folder.is_none() || source.is_some_and(|i| items[i].folder.is_some())) {
            return None;
        }
        let entry = if let Some(i) = source {
            items.remove(i)
        } else {
            let (parent, index) = items
                .iter_mut()
                .find_map(|e| e.children.iter().position(|id| id == &self.id).map(|i| (e, i)))?;
            Entry {
                guild: Some(parent.children.remove(index)),
                folder: None,
                position: String::new(),
                children: vec![],
            }
        };
        let over = items.iter().position(|e| e.id() == self.target.id)?;
        if into {
            let children = &mut items[over].children;
            let previous = children.last().cloned();
            children.push(self.id.clone());
            return Some(Move {
                previous,
                next: None,
                folder: Some(Some(self.target.id.clone())),
            });
        }
        let at = over + usize::from(self.target.mode == Mode::After);
        let neighbours = Move {
            previous: at.checked_sub(1).map(|i| items[i].id().to_owned()),
            next: items.get(at).map(|e| e.id().to_owned()),
            folder: entry.guild.is_some().then_some(None),
        };
        items.insert(at, entry);
        (source != Some(at)).then_some(neighbours)
    }
}

impl super::RailDrag {
    pub(in crate::rail) fn project(&self, items: &mut Vec<Entry>) {
        for edit in &self.pending {
            edit.project(items);
        }
    }
}

enum Saved {
    Created(GuildListItemResponse),
    Moved(UpdateItemPositionResponse),
}

fn folder_name(active: &str, over: &str) -> String {
    // JS slice(0, 10) counts UTF-16 units. Avoid splitting a surrogate pair.
    let short = |s: &str| {
        let mut units = 0;
        s.chars()
            .take_while(|c| {
                units += c.len_utf16();
                units <= 10
            })
            .collect::<String>()
    };
    format!("{} & {}", short(active), short(over))
}

impl HomeView {
    pub(super) fn queue_rail_edit(&mut self, edit: Edit, cx: &mut Context<Self>) {
        self.rail_drag.pending.push_back(edit);
        if self.rail_drag.pending.len() == 1 {
            self.save_next_rail_edit(cx);
        }
        cx.notify();
    }

    fn save_next_rail_edit(&mut self, cx: &mut Context<Self>) {
        while let Some(edit) = self.rail_drag.pending.front() {
            let mut items = self.rail_entries();
            let id = edit.id.clone();
            if edit.target.mode == Mode::Group {
                let name = |id: &str| {
                    items.iter().find(|e| e.guild.as_deref() == Some(id))?;
                    self.display_guilds()
                        .iter()
                        .find(|g| g.id == id)
                        .map(|g| g.name.as_str())
                };
                if let (Some(active), Some(over)) = (name(&id), name(&edit.target.id)) {
                    let request = CreateFolderRequest {
                        name: folder_name(active, over),
                        ..Default::default()
                    };
                    self.run_in_background(
                        move |api| guilds::create_guild_folder(&api, &request).map(Saved::Created),
                        Self::rail_saved,
                        cx,
                    );
                    return;
                }
            } else if let Some(m) = edit.project(&mut items) {
                self.run_in_background(
                    move |api| {
                        api.move_guild_list_item(
                            &id,
                            m.previous.as_deref(),
                            m.next.as_deref(),
                            m.folder.as_ref().map(|folder| folder.as_deref()),
                        )
                        .map(Saved::Moved)
                    },
                    Self::rail_saved,
                    cx,
                );
                return;
            }
            // No change, or one of the two items left the account during a previous request.
            self.rail_drag.pending.pop_front();
        }
    }

    fn rail_saved(&mut self, result: Result<Saved, ApiError>, cx: &mut Context<Self>) {
        let Some(edit) = self.rail_drag.pending.pop_front() else {
            return;
        };
        match result {
            Ok(Saved::Created(folder)) if !folder.id.is_empty() => {
                self.stores.guild_folders.insert(
                    folder.id.clone(),
                    json!({
                        "id": folder.id, "name": folder.name, "color": folder.color, "position": folder.position
                    }),
                );
                // The second PATCH references the first guild. Commit them in that order.
                for id in [edit.id, edit.target.id] {
                    self.rail_drag.pending.push_front(Edit {
                        id,
                        target: Target {
                            id: folder.id.clone(),
                            mode: Mode::Into,
                        },
                    });
                }
            }
            Ok(Saved::Moved(response)) if !response.item.position.is_empty() => {
                let item = response.item;
                match item.r#type {
                    GuildListItemResponseType::Folder => {
                        if let Some(row) = self.stores.guild_folders.get_mut(&edit.id) {
                            row["position"] = json!(item.position);
                        }
                    }
                    GuildListItemResponseType::Guild => {
                        let id = item.guild_id.unwrap_or(edit.id);
                        if self.display_guilds().iter().any(|g| g.id == id) {
                            let row = self
                                .stores
                                .guild_positions
                                .entry(id.clone())
                                .or_insert_with(|| json!({"guild_id": id}));
                            row["position"] = json!(item.position);
                            row["folder_id"] = json!(item
                                .folder_id
                                .or_else(|| { (edit.target.mode == Mode::Into).then_some(edit.target.id) }));
                        }
                    }
                    GuildListItemResponseType::Other => {}
                }
                if let Some(folder) = response.deleted_folder_id {
                    self.stores.guild_folders.remove(&folder);
                    if self.expanded.contains(&folder) {
                        self.toggle_folder(&folder, cx);
                    }
                }
            }
            other => {
                // Only pending edits affect the projection. Removing this one restores the
                // last confirmed order without rolling back independent changes to the stores.
                let error = other
                    .err()
                    .map(|e| e.message)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| crate::i18n::tr("server.errorOccurred").to_owned());
                self.toast(crate::auth::ToastKind::Error, &error, "", cx);
            }
        }
        if self.bench.is_none() {
            self.schedule_startup_save(cx);
        }
        self.save_next_rail_edit(cx);
        self.refresh_rail(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<Entry> {
        ["a", "f", "b", "g"]
            .into_iter()
            .map(|id| {
                let folder = matches!(id, "f" | "g");
                Entry {
                    folder: folder.then(|| id.into()),
                    guild: (!folder).then(|| id.into()),
                    children: if id == "f" {
                        vec!["c".into(), "d".into()]
                    } else {
                        vec![]
                    },
                    position: id.into(),
                }
            })
            .collect()
    }

    fn edit(id: &str, mode: Mode, over: &str) -> Edit {
        Edit {
            id: id.into(),
            target: Target { id: over.into(), mode },
        }
    }

    #[test]
    fn removes_active_before_choosing_mixed_neighbours() {
        let mut entries = list();
        let m = edit("f", Mode::After, "b").project(&mut entries).unwrap();
        assert_eq!(
            m,
            Move {
                previous: Some("b".into()),
                next: Some("g".into()),
                folder: None
            }
        );
        assert_eq!(entries[2].children, ["c", "d"]);
        let m = edit("b", Mode::Before, "a").project(&mut entries).unwrap();
        assert_eq!(
            m,
            Move {
                previous: None,
                next: Some("a".into()),
                folder: Some(None)
            }
        );
        assert!(edit("b", Mode::Before, "a").project(&mut entries).is_none());
        assert!(edit("f", Mode::Into, "g").project(&mut entries).is_none());
        assert_eq!(entries.iter().map(Entry::id).collect::<Vec<_>>(), ["b", "a", "f", "g"]);
    }

    #[test]
    fn append_extract_transfer_and_rebase() {
        let mut items = list();
        let append = edit("a", Mode::Into, "f");
        assert_eq!(
            append.project(&mut items),
            Some(Move {
                previous: Some("d".into()),
                next: None,
                folder: Some(Some("f".into())),
            })
        );
        assert_eq!(items[0].children, ["c", "d", "a"]);
        let transfer = edit("c", Mode::Into, "g");
        assert_eq!(transfer.project(&mut items).unwrap().previous, None);
        assert_eq!(items[2].children, ["c"]);
        let extract = edit("d", Mode::After, "g");
        assert_eq!(
            extract.project(&mut items),
            Some(Move {
                previous: Some("g".into()),
                next: None,
                folder: Some(None),
            })
        );
        // Failed first request: the next drop is resolved against the original list.
        let mut confirmed = list();
        transfer.project(&mut confirmed).unwrap();
        assert_eq!(confirmed[0].id(), "a");
        assert_eq!(confirmed[1].children, ["d"]);
        assert_eq!(confirmed[3].children, ["c"]);
        assert!(edit("d", Mode::Before, "gone").project(&mut confirmed).is_none());
        assert_eq!(confirmed[1].children, ["d"]);
    }

    #[test]
    fn automatic_name_uses_dragged_server_first() {
        assert_eq!(folder_name("İstanbul'da", "⭐ Topluluk!"), "İstanbul'd & ⭐ Topluluk");
        assert_eq!(folder_name("🎮123456789", "B"), "🎮12345678 & B");
    }
}
