//! URL scheme checks for links and images taken from authored content (after ui-components'
//! `safe-url.ts`, `specs/MARKUP.md` there).

/// The schemes [`is_safe_url`] accepts by default.
pub const DEFAULT_URL_SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// Whether a URL from authored content is safe to open: relative (a path, `?query`, `#fragment`,
/// `//host`) or using one of `schemes`. Control characters and whitespace are ignored first, as a
/// browser ignores them, so `java\tscript:` reads as `javascript:`.
pub fn is_safe_url(url: &str, schemes: &[&str]) -> bool {
    let compact: String = url.chars().filter(|c| *c > ' ' && *c != '\u{7f}').collect();
    let mut chars = compact.char_indices();
    let starts_scheme = chars.next().is_some_and(|(_, c)| c.is_ascii_alphabetic());
    let scheme = starts_scheme
        .then(|| {
            chars
                .find(|(_, c)| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')))
                .filter(|(_, c)| *c == ':')
                .map(|(at, _)| &compact[..at])
        })
        .flatten();
    scheme.is_none_or(|scheme| {
        schemes
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(scheme))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_relative_and_listed_schemes() {
        assert!(is_safe_url("https://example.com", &DEFAULT_URL_SCHEMES));
        assert!(is_safe_url("/guide#start", &DEFAULT_URL_SCHEMES));
        assert!(is_safe_url("MAILTO:team@example.com", &DEFAULT_URL_SCHEMES));
        assert!(!is_safe_url("javascript:alert(1)", &DEFAULT_URL_SCHEMES));
        assert!(!is_safe_url("java\tscript:alert(1)", &DEFAULT_URL_SCHEMES));
        assert!(!is_safe_url("data:text/html,x", &DEFAULT_URL_SCHEMES));
    }
}
