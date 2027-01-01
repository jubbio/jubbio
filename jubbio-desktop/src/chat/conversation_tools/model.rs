//! Pure wire types and authorization checks. No photo is persisted in these structures.
use serde::Deserialize;

/// Compare the local roster by handle or display name without changing the
/// original spelling inserted in the UI. Turkish İ expands on lowercasing.
pub fn group_search_key(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !matches!(c, '\u{0300}'..='\u{036f}'))
        .map(|c| match c {
            'â' | 'á' | 'à' | 'ä' | 'ã' | 'å' => 'a',
            'ç' | 'č' => 'c',
            'ê' | 'é' | 'è' | 'ë' => 'e',
            'ğ' => 'g',
            'î' | 'í' | 'ì' | 'ï' => 'i',
            'ñ' => 'n',
            'ö' | 'ô' | 'ó' | 'ò' | 'õ' => 'o',
            'ş' | 'š' => 's',
            'ü' | 'û' | 'ú' | 'ù' => 'u',
            'ž' => 'z',
            ch => ch,
        })
        .collect()
}

pub const PRIVATE_PHOTO: i64 = 1 << 24;
pub fn id(v: &str) -> Option<i64> {
    if v.is_empty() || !v.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    v.parse::<i64>().ok().filter(|n| *n > 0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub session: u64,
    pub me: i64,
    pub channel: String,
    pub peer: Option<i64>,
}
impl Scope {
    pub fn eligible(&self, denied: bool) -> bool {
        !denied
            && self.me > 0
            && id(&self.channel).is_some()
            && self.peer.is_none_or(|other| other > 0 && other != self.me)
    }
    pub fn may_view(&self, channel: &str, author: &str, message: &str, flags: i64) -> bool {
        self.channel == channel
            && self.peer.is_some()
            && self.peer == id(author)
            && id(message).is_some()
            && flags & PRIVATE_PHOTO != 0
    }
}
#[derive(Debug, Deserialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemeId {
    #[default]
    Default,
    Ocean,
    Forest,
    Sunset,
}
impl ThemeId {
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Ocean => "ocean",
            Self::Forest => "forest",
            Self::Sunset => "sunset",
        }
    }
    /// A 480x300 copy of the landscape. The drawing itself is rasterized at 2880x1800, far too slow for a sample.
    pub fn small(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Ocean => Some("wallpapers/ocean-small.png"),
            Self::Forest => Some("wallpapers/forest-small.png"),
            Self::Sunset => Some("wallpapers/sunset-small.png"),
        }
    }
    pub fn scene(self, standard: bool) -> Option<(&'static str, u32)> {
        if standard {
            return None;
        }
        match self {
            Self::Default => None,
            Self::Ocean => Some(("wallpapers/ocean.svg", 0x051430)),
            Self::Forest => Some(("wallpapers/forest.svg", 0x041c1c)),
            Self::Sunset => Some(("wallpapers/sunset.svg", 0x210f24)),
        }
    }
}
/// CSS background-size: cover, positioned at 74% 50% of the available slack.
pub(super) fn cover_scene(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let scale = (width / 1440.).max(height / 900.);
    let (w, h) = (1440. * scale, 900. * scale);
    ((width - w) * 0.74, (height - h) * 0.5, w, h)
}

#[derive(Clone, Deserialize)]
pub struct Settings {
    pub enabled: bool,
    pub mutual: bool,
    pub read_through: Option<String>,
    pub theme: ThemeId,
}
impl Settings {
    pub fn receipt(&self, scope: &Scope, channel: &str, author: &str, message: &str) -> Option<&'static str> {
        if !self.enabled
            || !self.mutual
            || scope.peer.is_none()
            || channel != scope.channel
            || id(author) != Some(scope.me)
        {
            return None;
        }
        let current = id(message)?;
        Some(
            if self
                .read_through
                .as_deref()
                .and_then(id)
                .is_some_and(|last| current <= last)
            {
                "conversation.read"
            } else {
                "conversation.delivered"
            },
        )
    }
}

// Exclude known bots from the ordinary member picker.
#[derive(Clone, Deserialize)]
pub struct Bot {
    pub id: i64,
}
#[derive(Clone, Deserialize)]
pub struct Rights {
    pub owner_id: i64,
    pub bots: Vec<Bot>,
}
impl Rights {
    fn owner(&self, me: i64) -> bool {
        me > 0 && self.owner_id == me
    }
}
#[derive(Default)]
pub struct Access {
    pub request: Option<u64>,
    pub rights: Option<Rights>,
    pub failed: bool,
}
impl Access {
    pub fn owner(&self, me: i64) -> bool {
        self.rights.as_ref().is_some_and(|r| r.owner(me))
    }
    pub fn removable(&self, me: i64, target: i64) -> bool {
        self.owner(me) && target > 0 && target != me
    }
    pub fn receive(&mut self, request: u64, rights: Option<Rights>) -> bool {
        if self.request != Some(request) {
            return false;
        }
        self.request = None;
        self.failed = rights.is_none();
        self.rights = rights;
        true
    }
}

pub fn leave_url(channel: &str, block: bool) -> String {
    format!(
        "/api/v1/dm/{channel}/group/leave{}",
        if block { "?block_readd=true" } else { "" }
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn local_mentions_preserve_dotted_i_and_combining_marks() {
        assert!(group_search_key("İpek").contains(&group_search_key("ipe")));
        assert_eq!(group_search_key("Mavi"), "mavi");
        assert_eq!(group_search_key("Çağla"), group_search_key("C\u{327}ag\u{306}la"));
    }

    fn scope() -> Scope {
        Scope {
            session: 9,
            me: 10,
            peer: Some(11),
            channel: "123".into(),
        }
    }
    #[test]
    fn only_mutual_own_server_confirmed_messages() {
        let mut prefs: Settings = serde_json::from_value(
            json!({"enabled":true,"mutual":true,"read_through":"9007199254740993","theme":"ocean"}),
        )
        .unwrap();
        let s = scope();
        assert_eq!(
            prefs.receipt(&s, "123", "10", "9007199254740993"),
            Some("conversation.read")
        );
        assert_eq!(
            prefs.receipt(&s, "123", "10", "9007199254740994"),
            Some("conversation.delivered")
        );
        for (c, a, m) in [("123", "10", "pending-8"), ("123", "11", "2"), ("124", "10", "2")] {
            assert_eq!(prefs.receipt(&s, c, a, m), None)
        }
        prefs.enabled = false;
        assert_eq!(prefs.receipt(&s, "123", "10", "8"), None);
        prefs.enabled = true;
        prefs.mutual = false;
        assert_eq!(prefs.receipt(&s, "123", "10", "8"), None);
    }
    #[test]
    fn refuse_self_group_foreign_or_blocked() {
        let s = scope();
        assert!(s.eligible(false));
        assert!(!s.eligible(true));
        assert!(s.may_view("123", "11", "88", PRIVATE_PHOTO));
        assert!(!s.may_view("123", "10", "88", PRIVATE_PHOTO));
        assert!(!s.may_view("321", "11", "88", PRIVATE_PHOTO));
        assert!(!s.may_view("123", "11", "88", 0));
        assert!(!Scope {
            peer: None,
            ..s.clone()
        }
        .may_view("123", "11", "88", PRIVATE_PHOTO));
        assert!(!Scope { peer: Some(10), ..s }.eligible(false));
    }
    #[test]
    fn local_default_never_modifies_shared_theme() {
        for theme in [ThemeId::Ocean, ThemeId::Forest, ThemeId::Sunset] {
            assert!(theme.scene(true).is_none());
            assert_eq!(
                theme.scene(false).unwrap().0,
                format!("wallpapers/{}.svg", theme.name())
            );
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(theme.small().unwrap());
            assert_eq!(image::image_dimensions(path).unwrap(), (480, 300));
            assert_eq!(serde_json::from_value::<ThemeId>(json!(theme.name())).unwrap(), theme);
        }
        assert!(ThemeId::Default.scene(false).is_none() && ThemeId::Default.small().is_none());
    }
    #[test]
    fn scene_covers_without_distortion_and_keeps_the_focal_point() {
        for (width, height) in [(264., 740.), (1440., 900.), (1850., 720.), (162., 64.)] {
            let (x, y, w, h) = cover_scene(width, height);
            assert!(x <= 0.001 && y <= 0.001 && x + w >= width - 0.001 && y + h >= height - 0.001);
            assert!((w / h - 1.6).abs() < 0.001);
            assert!((x + 0.74 * w - 0.74 * width).abs() < 0.001);
            assert!((y + 0.5 * h - 0.5 * height).abs() < 0.001);
        }
    }
    fn rights() -> Rights {
        Rights {
            owner_id: 10,
            bots: vec![Bot { id: 16 }, Bot { id: 17 }],
        }
    }
    #[test]
    fn group_edits_follow_the_current_owner_only() {
        let mut access = Access {
            request: Some(1),
            ..Default::default()
        };
        assert!(access.receive(1, Some(rights())));
        assert!(access.removable(10, 11));
        assert!(!access.removable(10, 10));
        assert!(!access.removable(10, 0));
        assert!(!access.removable(11, 12));
        access.request = Some(2);
        let transferred = serde_json::from_value(json!({"owner_id":11,"bots":[]})).unwrap();
        assert!(access.receive(2, Some(transferred)));
        assert!(!access.receive(1, Some(rights())));
        assert!(!access.removable(10, 12));
        assert!(access.removable(11, 12));
    }
    #[test]
    fn failed_group_refresh_revokes_editor_access() {
        let mut access = Access {
            request: Some(4),
            rights: Some(rights()),
            ..Default::default()
        };
        assert!(access.receive(4, None));
        assert!(access.failed && !access.owner(10));
    }
    #[test]
    fn leaving_does_not_implicitly_block_readding() {
        assert_eq!(leave_url("123", false), "/api/v1/dm/123/group/leave");
        assert_eq!(leave_url("123", true), "/api/v1/dm/123/group/leave?block_readd=true");
    }
}
