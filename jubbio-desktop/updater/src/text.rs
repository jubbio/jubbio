//! The few lines the window shows, in the language the app was using (`--lang`). Turkish and English cover the updater; any
//! other language shows English, like the app's own fallback.
use crate::apply::Phase;

pub struct Text {
    pub title: &'static str,
    pub waiting: &'static str,
    pub verifying: &'static str,
    pub replacing: &'static str,
    pub starting: &'static str,
    pub done: &'static str,
    pub failed: &'static str,
    pub restoring: &'static str,
}

pub fn for_language(code: &str) -> &'static Text {
    if code.to_ascii_lowercase().starts_with("tr") {
        &TR
    } else {
        &EN
    }
}

static TR: Text = Text {
    title: "Jubbio güncelleniyor",
    waiting: "Uygulama kapanıyor…",
    verifying: "Güncelleme doğrulanıyor…",
    replacing: "Yeni sürüm yükleniyor…",
    starting: "Jubbio başlatılıyor…",
    done: "Hazır",
    failed: "Güncelleme tamamlanamadı",
    restoring: "Önceki sürüm yeniden başlatılıyor…",
};

static EN: Text = Text {
    title: "Updating Jubbio",
    waiting: "Closing the app…",
    verifying: "Checking the update…",
    replacing: "Installing the new version…",
    starting: "Starting Jubbio…",
    done: "Ready",
    failed: "The update could not be completed",
    restoring: "Starting the previous version again…",
};

impl Text {
    pub fn line(&self, phase: &Phase) -> &'static str {
        match phase {
            Phase::Waiting => self.waiting,
            Phase::Verifying => self.verifying,
            Phase::Replacing => self.replacing,
            Phase::Starting => self.starting,
            Phase::Done => self.done,
            Phase::Failed(_) => self.restoring,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_locales_get_turkish_and_the_rest_english() {
        assert_eq!(for_language("tr").title, "Jubbio güncelleniyor");
        assert_eq!(for_language("tr-TR").title, "Jubbio güncelleniyor");
        assert_eq!(for_language("de").title, "Updating Jubbio");
        assert_eq!(for_language("").title, "Updating Jubbio");
    }
}
