//! Room-independent policies shared by the picker, badges and the profile join action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum App {
    Seyir,
    Tuval,
    Social,
}

impl App {
    pub const ALL: [Self; 3] = [Self::Seyir, Self::Tuval, Self::Social];

    pub fn id(self) -> &'static str {
        match self {
            Self::Seyir => "seyir",
            Self::Tuval => "tuval",
            Self::Social => "social-room",
        }
    }

    pub fn read(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|app| app.id() == id)
    }
}

/// Presence is valid only for this specific LiveKit connection. A user who
/// rejoins has a new SID even when LiveKit retains their old metadata.
pub fn peer_app(sid: &str, recorded: Option<&str>, id: Option<&str>) -> Option<App> {
    if !sid.is_empty() && recorded == Some(sid) {
        App::read(id?)
    } else {
        None
    }
}

pub fn effective_app(watch: bool, board_ready: bool, social: bool) -> Option<App> {
    if watch {
        Some(App::Seyir)
    } else if board_ready {
        Some(App::Tuval)
    } else {
        social.then_some(App::Social)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Favorites,
    Recent,
    Category(App),
}

#[derive(Default)]
pub struct Preferences {
    pub grid: bool,
    pub favorites: Vec<App>,
    pub recent: Vec<App>,
}

impl Preferences {
    pub fn star(&mut self, app: App) {
        if self.favorites.contains(&app) {
            self.favorites.retain(|id| *id != app);
        } else {
            self.favorites.insert(0, app);
        }
    }

    pub fn launch(&mut self, app: App) {
        self.recent.retain(|id| *id != app);
        self.recent.insert(0, app);
        self.recent.truncate(20);
    }

    pub fn matches(&self, eligible: &[App], filter: Filter, query: &str, text: impl Fn(App) -> String) -> Vec<App> {
        let candidates = match filter {
            Filter::Favorites => self.favorites.as_slice(),
            Filter::Recent => self.recent.as_slice(),
            _ => eligible,
        };
        let query = fold(query);
        candidates
            .iter()
            .copied()
            .filter(|app| {
                if !eligible.contains(app) || matches!(filter, Filter::Category(id) if *app != id) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let haystack = fold(&text(*app));
                query.split_whitespace().all(|word| haystack.contains(word))
            })
            .collect()
    }
}

fn fold(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                '\u{0300}'..='\u{036f}' => return None,
                'ı' | 'î' | 'í' | 'ï' | 'ì' => 'i',
                'â' | 'á' | 'ä' | 'ã' | 'à' | 'å' => 'a',
                'ç' | 'ć' | 'č' => 'c',
                'é' | 'ê' | 'ë' | 'è' | 'ę' => 'e',
                'ğ' => 'g',
                'ñ' | 'ń' => 'n',
                'ö' | 'ô' | 'ó' | 'õ' | 'ò' => 'o',
                'ş' | 'š' | 'ś' => 's',
                'ü' | 'û' | 'ú' | 'ù' => 'u',
                'ż' | 'ź' | 'ž' => 'z',
                _ => c,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{App::*, *};

    #[test]
    fn old_metadata_cannot_claim_a_new_connection_or_an_unrecognized_app() {
        for app in App::ALL {
            assert_eq!(peer_app("PA1", Some("PA1"), Some(app.id())), Some(app));
            assert_eq!(peer_app("PA2", Some("PA1"), Some(app.id())), None);
            assert_eq!(peer_app("", Some(""), Some(app.id())), None);
            assert_eq!(peer_app("PA1", None, Some(app.id())), None);
        }
        assert_eq!(peer_app("PA1", Some("PA1"), Some("radio")), None);
    }

    #[test]
    fn closing_top_surfaces_restores_the_room() {
        assert_eq!(effective_app(true, false, true), Some(Seyir));
        assert_eq!(effective_app(false, true, true), Some(Tuval));
        assert_eq!(effective_app(false, false, true), Some(Social));
        assert_eq!(effective_app(false, false, false), None);
    }

    #[test]
    fn favorites_and_recents_never_grant_access() {
        let mut prefs = Preferences::default();
        prefs.star(Seyir);
        prefs.star(Tuval);
        prefs.star(Social);
        prefs.star(Social);
        for app in [Tuval, Seyir, Social, Tuval] {
            prefs.launch(app);
        }
        assert_eq!(prefs.recent, [Tuval, Social, Seyir]);
        assert_eq!(prefs.favorites, [Tuval, Seyir]);
        assert_eq!(prefs.matches(&[Social], Filter::Favorites, "", |_| unreachable!()), []);
        assert_eq!(
            prefs.matches(&[Social], Filter::Recent, "", |_| unreachable!()),
            [Social]
        );
        assert_eq!(
            prefs.matches(&App::ALL, Filter::Category(Seyir), "", |_| unreachable!()),
            [Seyir]
        );
    }

    #[test]
    fn search_requires_all_terms_and_folds_turkish() {
        let prefs = Preferences::default();
        let text = |app| match app {
            Seyir => "Seyir YouTube videolarını Resmî Jubbio".into(),
            Tuval => "Tuval Birlikte çiz".into(),
            Social => "Sosyal oda".into(),
        };
        assert_eq!(
            prefs.matches(&App::ALL, Filter::All, "  RESMİ  VİDEOLARINI  ", text),
            [Seyir]
        );
        assert_eq!(prefs.matches(&App::ALL, Filter::All, "ci\u{307}z", text), [Tuval]);
        assert_eq!(prefs.matches(&App::ALL, Filter::All, "tuval oda", text), []);
        assert_eq!(prefs.matches(&App::ALL, Filter::All, "  ", text), App::ALL);
    }
}
