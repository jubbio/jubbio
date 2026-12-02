//! Client-side validation, copied from the web app:
//! `src/utils/validators.ts` (validateUsername, validatePassword, SYSTEM_USERNAMES)
//! and the e-mail regex used by the login/register pages.

/// `SYSTEM_USERNAMES` in src/utils/validators.ts
const SYSTEM_USERNAMES: &[&str] = &[
    "admin", "administrator", "root", "system", "superuser", "owner", "master",
    "moderator", "mod", "staff", "support", "help", "assistant",
    "bot", "service", "api", "webhook", "notification", "alert",
    "server", "client", "user", "guest", "anonymous", "unknown",
    "info", "contact", "feedback", "report", "abuse", "security", "privacy",
    "legal", "terms", "policy", "about", "news", "update", "announcement",
    "dev", "developer", "test", "testing", "qa", "quality", "demo", "sample",
    "example", "template", "backup", "archive", "log", "logs", "data", "database",
    "twitter", "facebook", "instagram", "discord", "telegram", "slack", "github",
    "gitlab", "bitbucket", "linkedin", "youtube", "twitch", "steam",
    "google", "microsoft", "apple", "amazon", "netflix", "spotify", "paypal",
    "stripe", "aws", "azure", "heroku", "vercel", "netlify",
    "null", "undefined", "true", "false", "yes", "no", "on", "off", "enable",
    "disable", "active", "inactive", "public", "private", "internal", "external",
];

/// `/^[^\s@]+@[^\s@]+\.[^\s@]+$/`
pub fn is_valid_email(s: &str) -> bool {
    if s.is_empty() || s.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else { return false };
    if local.is_empty() || domain.contains('@') {
        return false;
    }
    match domain.rfind('.') {
        Some(dot) => dot > 0 && dot + 1 < domain.len(),
        None => false,
    }
}

/// `validateUsername` (returns the user-facing message, None when valid).
pub fn validate_username(raw: &str) -> Option<String> {
    let u = raw.trim();
    let format_ok = {
        let mut chars = u.chars();
        match chars.next() {
            Some(c) if c.is_ascii_lowercase() => chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            _ => false,
        }
    };
    if !format_ok {
        return Some(crate::i18n::tr("auth.usernameInfo").into());
    }
    let len = u.chars().count();
    if !(3..=30).contains(&len) {
        return Some(crate::i18n::tr("auth.usernameInfo").into());
    }
    if u.parse::<f64>().is_ok() {
        return Some(crate::i18n::tr("auth.usernameInvalid").into());
    }
    if SYSTEM_USERNAMES.contains(&u.to_lowercase().as_str()) {
        return Some(crate::i18n::tr("profile.usernameAlreadyTaken").into());
    }
    None
}

/// `validatePassword` (returns the first failing rule, None when valid).
pub fn validate_password(p: &str) -> Option<String> {
    if p.is_empty() {
        return Some(crate::i18n::tr("auth.passwordRequired").into());
    }
    if p.chars().count() < 8 {
        return Some(crate::i18n::tr("auth.passwordStrength.minLength").into());
    }
    let has_letter = p.chars().any(|c| c.is_ascii_alphabetic());
    let has_number = p.chars().any(|c| c.is_ascii_digit());
    let has_special = p.chars().any(|c| !c.is_ascii_alphanumeric());
    if !(has_letter && has_number && has_special) {
        return Some(crate::i18n::tr("auth.resetPasswordFormErrorDesc").into());
    }
    None
}

/// Password requirement checklist (PasswordStrengthInput): length, letter, number, special.
pub fn password_checks(p: &str) -> [bool; 4] {
    [
        p.chars().count() >= 8,
        p.chars().any(|c| c.is_ascii_alphabetic()),
        p.chars().any(|c| c.is_ascii_digit()),
        p.chars().any(|c| !c.is_ascii_alphanumeric()),
    ]
}

/// `validateGeneralName` of src/utils/validators.ts with minLength 1 and maxLength 50 (channel and
/// category names). `field` is the label the web passes ("Oda adı", "Kategori adı").
pub fn validate_general_name(name: &str, field: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Some(crate::i18n::format("validation.nameRequired", &[("field", field)]));
    }
    if trimmed.encode_utf16().count() > 50 {
        return Some(crate::i18n::format("validation.nameTooLong", &[("field", field)]));
    }
    if !is_valid_general_name(trimmed) {
        return Some(crate::i18n::format("validation.nameNoHtml", &[("field", field)]));
    }
    None
}

/// `isValidGeneralName`: shortcodes are dropped first, then tags, `javascript:` and `data:` are
/// refused. Dropping emoji (as the web does) cannot change any of those checks.
fn is_valid_general_name(text: &str) -> bool {
    let mut clean = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ':' {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || matches!(chars[j], '_' | '+' | '-')) {
                j += 1;
            }
            if j > i + 1 && j < chars.len() && chars[j] == ':' {
                i = j + 1;
                continue;
            }
        }
        clean.push(chars[i]);
        i += 1;
    }
    if clean.is_empty() {
        return true;
    }
    let lower = clean.to_lowercase();
    if lower.contains("javascript:") || lower.contains("data:") {
        return false;
    }
    // `<[^>]*>` and `</?[a-zA-Z]`
    let mut rest = clean.as_str();
    while let Some(at) = rest.find('<') {
        let after = &rest[at + 1..];
        if after.contains('>') {
            return false;
        }
        let next = after.strip_prefix('/').unwrap_or(after);
        if next.chars().next().is_some_and(|ch| ch.is_ascii_alphabetic()) {
            return false;
        }
        rest = after;
    }
    true
}

#[cfg(test)]
mod general_name_tests {
    use super::validate_general_name;

    #[test]
    fn accepts_plain_names_shortcodes_and_emoji() {
        assert_eq!(validate_general_name("genel-sohbet", "Oda adı"), None);
        assert_eq!(validate_general_name("  Türkçe ışık  ", "Oda adı"), None);
        assert_eq!(validate_general_name(":thumbsup: tamam", "Oda adı"), None);
        assert_eq!(validate_general_name("🎮 oyun", "Oda adı"), None);
        assert_eq!(validate_general_name("a < b", "Oda adı"), None);
    }

    #[test]
    fn rejects_empty_long_and_markup() {
        let required = crate::i18n::format("validation.nameRequired", &[("field", "Oda adı")]);
        let too_long = crate::i18n::format("validation.nameTooLong", &[("field", "Kategori adı")]);
        assert_eq!(validate_general_name("   ", "Oda adı").as_deref(), Some(required.as_str()));
        assert_eq!(validate_general_name(&"a".repeat(51), "Kategori adı").as_deref(), Some(too_long.as_str()));
        for bad in ["<b>x</b>", "<img src=x", "</div", "javascript:alert(1)", "DATA:text/html", "x<y>z"] {
            assert!(validate_general_name(bad, "Oda adı").is_some(), "{bad} must be rejected");
        }
        // A shortcode is removed before the check, so ":data:" leaves nothing to reject.
        assert_eq!(validate_general_name(":data:", "Oda adı"), None);
    }
}
