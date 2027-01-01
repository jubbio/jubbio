//! Same base-strength, locale-aware ordering as alphabeticalParticipants on web.
use super::VoiceParticipant;
use icu_collator::{
    options::{CollatorOptions, Strength},
    Collator, CollatorBorrowed,
};
use icu_locale_core::Locale;
use std::cell::RefCell;

thread_local! {
    // A single collator for the current UI language, shared across all voice channels.
    static ORDER: RefCell<Option<(&'static str, CollatorBorrowed<'static>)>> = const { RefCell::new(None) };
}

pub(super) fn alphabetical(people: &mut [VoiceParticipant], language: &'static str) {
    if people.len() < 2 {
        return;
    }
    ORDER.with_borrow_mut(|slot| {
        if slot.as_ref().is_none_or(|(current, _)| *current != language) {
            let mut options = CollatorOptions::default();
            options.strength = Some(Strength::Primary);
            let prefs = language.parse::<Locale>().map(Into::into).unwrap_or_default();
            *slot = Collator::try_new(prefs, options).ok().map(|c| (language, c));
        }
        people.sort_by(|a, b| {
            let left = a.name.trim();
            let right = b.name.trim();
            left.is_empty().cmp(&right.is_empty()).then_with(|| {
                if let Some((_, collator)) = slot.as_ref() {
                    collator.compare(left, right)
                } else {
                    left.to_lowercase().cmp(&right.to_lowercase())
                }
            }).then_with(|| a.user_id.parse::<u64>().ok().cmp(&b.user_id.parse::<u64>().ok()))
                .then_with(|| a.user_id.cmp(&b.user_id))
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(language: &'static str, names: &[(&str, &str)]) -> Vec<String> {
        let mut people: Vec<_> = names.iter().map(|(id, name)| VoiceParticipant {
            user_id: (*id).into(), name: (*name).into(), avatar_url: None,
            self_mute: false, self_deaf: false, streaming: false, video: false, speaking: false,
        }).collect();
        alphabetical(&mut people, language);
        people.into_iter().map(|p| p.user_id).collect()
    }

    #[test]
    fn voice_participants_follow_active_language_including_dotted_i() {
        let names = [("1", "İpek"), ("2", "Işıl"), ("3", "Çağla"), ("4", "Cem")];
        assert_eq!(ids("tr", &names), ["4", "3", "2", "1"]);
        assert_eq!(ids("en", &names), ["3", "4", "1", "2"]);
        assert_eq!(ids("tr", &names), ["4", "3", "2", "1"]);
    }

    #[test]
    fn voice_participant_names_break_ties_by_numeric_id_then_put_blanks_last() {
        let names = [("1", " "), ("10", "Éva"), ("9", " eva "), ("3", "Ada"), ("20", "EVA")];
        assert_eq!(ids("en", &names), ["3", "9", "10", "20", "1"]);
    }
}
