//! Editable permission masks, baselines and picker state.
use super::*;

/// One target (role or member) with channel permission overrides (React `SelectedTarget` row).
#[derive(Clone)]
pub struct PermTarget {
    pub avatar_url: Option<String>,
    pub permission_id: String,
    pub target_id: String,
    pub target_name: String,
    pub is_role: bool,
    /// Baseline masks from the API.
    pub base_allow: u64,
    pub base_deny: u64,
    /// Edited masks.
    pub allow: u64,
    pub deny: u64,
}

impl PermTarget {
    pub(crate) fn dirty(&self) -> bool {
        self.allow != self.base_allow || self.deny != self.base_deny
    }
    pub(crate) fn set(&mut self, bit: u64, state: PermState) {
        state.write(&mut self.allow, &mut self.deny, bit);
    }
}

/// A role or member row in the "Give access" picker (React `availableRoles` / members).
#[derive(Clone)]
pub struct PickerItem {
    pub id: String,
    pub name: String,
    pub selected: bool,
    /// Already has an override (shown disabled).
    pub disabled: bool,
}

/// Permissions tab state.
#[derive(Default)]
pub struct PermissionForm {
    pub target_layout: Rc<std::cell::Cell<[f32; 3]>>,
    pub loaded: bool,
    pub load_error: Option<String>,
    pub is_private: bool,
    pub base_is_private: bool,
    pub targets: Vec<PermTarget>,
    /// Which target's matrix is expanded (permission_id).
    pub active_target: Option<String>,
    pub saving: bool,
    /// "Give access" picker modal.
    pub picker_open: bool,
    pub picker_background: Option<jubbio_ui::Frozen>,
    pub picker_request: u64,
    pub picker_roles: Option<Vec<PickerItem>>,
    pub picker_members: Option<Vec<PickerItem>>,
    pub assigning: bool,
    pub syncing: bool,
    pub removing: Option<String>,
    pub role_search: Option<Entity<TextInput>>,
    pub member_search: Option<Entity<TextInput>>,
    pub picker_scroll: gpui::ScrollHandle,
    pub members_cursor: Option<String>,
    pub members_loading: bool,
    pub search_request: u64,
    pub load_request: u64,
    pub search_results: Option<std::collections::HashSet<String>>,
    pub role_list: gpui::UniformListScrollHandle,
    pub member_list: gpui::UniformListScrollHandle,
}
