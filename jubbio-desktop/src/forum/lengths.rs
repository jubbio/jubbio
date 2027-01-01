//! The hint, submit gate and edit payload all count the title after trimming,
//! including when a pasted title exceeds the forum's own configurable limit.
#[derive(Debug, Clone, Copy)]
pub(super) struct Title {
    pub min: usize,
    pub max: usize,
    pub length: usize,
}

impl Title {
    pub(super) fn new(text: &str, limits: Option<(i64, i64)>) -> Self {
        let (min, max) = limits.unwrap_or((5, 100));
        Self {
            min: min.max(0) as usize,
            max: max.max(0) as usize,
            length: text.trim().chars().count(),
        }
    }

    pub(super) fn valid(self) -> bool {
        (self.min..=self.max).contains(&self.length)
    }

    pub(super) fn progress(self) -> f32 {
        self.length.min(self.max) as f32 / self.max.max(1) as f32
    }
}

/// Full count for the tooltip. Keep exact integers, even beyond JS's safe range.
pub(super) fn full_count(value: i64, lang: &str) -> String {
    let digits = value.max(0).to_string();
    if digits.len() <= 3 || (digits.len() == 4 && matches!(lang, "pl" | "es")) {
        return digits;
    }
    let separator = match lang {
        "tr" | "az" | "es" | "de" | "nl" | "el" | "pt" => '.',
        "fr" => '\u{202f}',
        "uz" | "ru" | "uk" | "pl" => '\u{a0}',
        _ => ',',
    };
    let mut output = String::with_capacity(digits.len() * 2);
    for (i, ch) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i) % 3 == 0 {
            output.push(separator);
        }
        output.push(ch);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_uses_trimmed_code_points_for_hint_and_validation() {
        let state = |text: &str| Title::new(text, Some((2, 3)));
        assert_eq!(state("  ").length, 0);
        assert_eq!(state(" x ").length, 1);
        assert!(!state(" x ").valid());
        assert!(state("🌿Ğ").valid());
        assert_eq!(state("🌿Ğ").length, 2);
        assert_eq!(state("xyz ").length, 3);
        assert!(state("xyz ").valid());
        assert!(!state("  🌿Ğaz ").valid());
        assert_eq!(state("  🌿Ğaz ").progress(), 1.);
    }

    #[test]
    fn title_keeps_over_limit_text_and_channel_specific_limits() {
        let text = "ğ".repeat(101);
        assert!(!Title::new(&text, None).valid());
        assert!(Title::new(&text, Some((5, 120))).valid());
        assert_eq!(Title::new("abcdefghi", Some((3, 10))).progress(), 0.9);
        assert_eq!(Title::new("", Some((0, 0))).progress(), 0.);
    }

    #[test]
    fn full_views_match_locale_and_never_round_or_underflow() {
        assert_eq!(full_count(-1, "tr"), "0");
        assert_eq!(full_count(0, "en"), "0");
        assert_eq!(full_count(8_000_000_000, "tr"), "8.000.000.000");
        assert_eq!(full_count(1_234, "es"), "1234");
        assert_eq!(full_count(12_345, "fr"), "12\u{202f}345");
        assert_eq!(full_count(12_345, "pl"), "12\u{a0}345");
        assert_eq!(full_count(i64::MAX, "en"), "9,223,372,036,854,775,807");
    }
}
