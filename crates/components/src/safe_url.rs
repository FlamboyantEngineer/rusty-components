//! URL scheme checks for links and images taken from authored content (after ui-components'
//! `safe-url.ts`, `specs/MARKUP.md` there).

use crate::common::part::str_part;

/// The schemes [`is_safe_url`] accepts by default.
pub const DEFAULT_URL_SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// Whether a URL from authored content is safe to open: relative (a path, `?query`, `#fragment`,
/// `//host`) or using one of `schemes`. Control characters and whitespace are ignored first, as a
/// browser ignores them, so `java\tscript:` reads as `javascript:`.
pub fn is_safe_url(url: &str, schemes: &[&str]) -> bool {
    let compact = compact(url);
    scheme(&compact).is_none_or(|scheme| lists(schemes, scheme))
}

/// The address as a browser reads it: without control characters and white space.
fn compact(url: &str) -> String {
    url.chars().filter(|c| *c > ' ' && *c != '\u{7f}').collect()
}

/// The scheme of a [`compact`] address, none for a relative one.
fn scheme(compact: &str) -> Option<&str> {
    let mut chars = compact.char_indices();
    chars.next().filter(|(_, c)| c.is_ascii_alphabetic())?;
    chars
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')))
        .filter(|(_, c)| *c == ':')
        .map(|(at, _)| str_part(compact, ..at))
}

/// Whether opening `url` runs it as script, in the page's own name in a web page.
pub(crate) fn runs_script(url: &str) -> bool {
    scheme(&compact(url)).is_some_and(|scheme| lists(&["javascript", "vbscript"], scheme))
}

/// Whether `url` uses one of the host's own `schemes`, which a widget reports and the platform
/// never opens (RC-LINK-3.1): never one that runs as script or carries or names content itself.
#[cfg(feature = "conversation")]
pub(crate) fn is_host_url<S: AsRef<str>>(url: &str, schemes: &[S]) -> bool {
    const REFUSED: [&str; 6] = ["javascript", "vbscript", "data", "file", "blob", "about"];
    if schemes.is_empty() || url.chars().any(char::is_control) {
        return false;
    }
    scheme(&compact(url)).is_some_and(|scheme| {
        !lists(&REFUSED, scheme)
            && (schemes.iter()).any(|own| own.as_ref().eq_ignore_ascii_case(scheme))
    })
}

fn lists(schemes: &[&str], scheme: &str) -> bool {
    schemes
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(scheme))
}

/// Whether a URL from authored content may be handed to the platform to open: one of `schemes`,
/// or in a web page an address relative to it. Elsewhere nothing resolves a relative address: the
/// platform would take it for a file, or for a network share that is told who asks.
pub(crate) fn is_openable_url(url: &str, schemes: &[&str]) -> bool {
    opens(url, schemes, cfg!(target_arch = "wasm32"))
}

/// Whether the platform can resolve `url`, one a host gave: an address with any scheme, the host's
/// own included, or in a web page a relative one too (RC-MESSAGE-REFERENCE-1.2).
#[cfg(feature = "conversation")]
pub(crate) fn resolves(url: &str) -> bool {
    cfg!(target_arch = "wasm32") || scheme(&compact(url)).is_some()
}

/// Whether Download can be offered for `url`: opening it saves a web address's file, but shows
/// the content of a `data:` or `blob:` one as a page, and one of egui's own means nothing outside
/// it; those only the host can save (RC-ATTACHMENT-1.8, RC-MEDIA-VIEWER-4.2). Outside a web page
/// the platform would take a relative one for a file of its own.
pub(crate) fn offers_download(url: &str, host_downloads: bool) -> bool {
    host_downloads || is_openable_url(url, &["http", "https"])
}

fn opens(url: &str, schemes: &[&str], in_page: bool) -> bool {
    if url.chars().any(char::is_control) || url.trim_start().starts_with('\\') {
        return false;
    }
    match scheme(&compact(url)) {
        Some(scheme) => lists(schemes, scheme),
        None => in_page,
    }
}

/// The address a PDF's link hands to the platform, without the white space at its ends: one of
/// `schemes`, never a relative one, which in a web page would lead into the page that shows the
/// document (RC-PDF-VIEWER-2.4). A web address without `//` is one too: a page served over the
/// same scheme reads `https:page` as its own `page`. As [`opens`] outside a page, but a space in the scheme makes no
/// link, and U+0080 to U+009F, which letters of a PDF string read as Latin-1 become, are allowed.
#[cfg(feature = "pdf")]
pub(crate) fn document_address<'a>(url: &'a str, schemes: &[&str]) -> Option<&'a str> {
    let url = url.trim();
    let listed = scheme(url).is_some_and(|scheme| {
        let rest = str_part(url, scheme.len() + 1..url.len());
        lists(schemes, scheme) && (!lists(&["http", "https"], scheme) || rest.starts_with("//"))
    });
    (listed && !url.chars().any(|c| c.is_ascii_control())).then_some(url)
}

/// Whether following a URL leads to another site, so it opens in a new tab: `http` or `https` in
/// any case, or `//host`.
#[cfg(any(test, feature = "conversation"))]
pub(crate) fn leaves_page(url: &str) -> bool {
    let compact = compact(url);
    match scheme(&compact) {
        Some(scheme) => lists(&["http", "https"], scheme),
        None => compact.starts_with("//"),
    }
}

/// The host an external address names, as ui-components' `readExternalHost` (`URL.hostname`):
/// for `http:` or `https:` in any case, or `//host`, also written with backslashes, the host in
/// lower case without the user, the password and the port; none for any other address. An
/// `https:` address without `//` names no host of its own (a page reads it as its own path).
#[cfg(feature = "conversation")]
pub(crate) fn external_host(url: &str) -> Option<String> {
    let compact = compact(url).replace('\\', "/");
    let rest = match scheme(&compact) {
        Some(scheme) if lists(&["http", "https"], scheme) => {
            let rest = str_part(&compact, scheme.len() + 1..compact.len());
            if scheme.eq_ignore_ascii_case("https") && !rest.starts_with("//") {
                return None;
            }
            rest
        }
        Some(_) => return None,
        None => compact.strip_prefix("//")?,
    };
    let authority = rest.trim_start_matches('/').split(['/', '?', '#']).next()?;
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = match host.strip_prefix('[') {
        Some(inner) => format!("[{}]", inner.split(']').next()?),
        None => host.split(':').next()?.to_owned(),
    };
    (!host.is_empty() && host != "[]").then(|| host.to_lowercase())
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

    // RC-MARKDOWN-2.3: the platform gets addresses with a scheme only; a page resolves relative
    // ones too.
    #[test]
    fn opens_relative_addresses_in_a_page_only() {
        let opens = |url, in_page| opens(url, &DEFAULT_URL_SCHEMES, in_page);
        for url in [
            "https://example.com",
            "HTTPS://example.com",
            "mailto:team@example.com",
        ] {
            assert!(opens(url, false) && opens(url, true), "{url}");
        }
        for url in [
            "/etc/hosts",
            "../a.txt",
            "setup.html",
            "//host/x",
            "?a",
            "#b",
        ] {
            assert!(!opens(url, false) && opens(url, true), "{url}");
        }
        for url in [
            r"\\host\share\x.html",
            r" \\host\x",
            "https://a.example/\u{0}",
            "javascript:alert(1)",
            r"C:\x.html",
        ] {
            assert!(!opens(url, false) && !opens(url, true), "{url}");
        }
    }

    // RC-CHAT-SOURCES-1.3: a site is the URL's host as a browser reads it: any scheme case, no
    // port or user, lower case, `//host` too.
    #[cfg(feature = "conversation")]
    #[test]
    fn external_hosts_read_as_a_browser() {
        for (url, host) in [
            (
                "https://www.example.com:8443/guide",
                Some("www.example.com"),
            ),
            ("HTTPS://Example.com/guide", Some("example.com")),
            ("http://user:pw@Example.org?q=1", Some("example.org")),
            ("//cdn.example.net/x", Some("cdn.example.net")),
            ("https:\\\\example.com\\x", Some("example.com")),
            ("http://[::1]:80/", Some("[::1]")),
            ("https:page", None),
            ("mailto:a@example.com", None),
            ("/guide", None),
            ("https://", None),
        ] {
            assert_eq!(external_host(url).as_deref(), host, "{url}");
        }
    }

    // RC-LINK-3.1: a host lists its own schemes, but none that runs or carries content.
    #[cfg(feature = "conversation")]
    #[test]
    fn a_host_lists_its_own_schemes() {
        let schemes = ["item", "javascript", "vbscript", "data", "file"];
        for url in ["item:12", "ITEM:12", "item://shelf/12?a=1"] {
            assert!(is_host_url(url, &schemes), "{url}");
        }
        for url in [
            "javascript:alert(1)",
            "java\tscript:alert(1)",
            " vbscript:x",
            "data:text/html,x",
            "file:///etc/hosts",
            "item:1\n2",
            "items:12",
            "https://example.com",
            "#item",
        ] {
            assert!(!is_host_url(url, &schemes), "{url:?}");
        }
        assert!(!is_host_url::<&str>("item:12", &[]));
    }

    // RC-PDF-VIEWER-2.4: an offered scheme in any spelling makes a link, a relative address never
    // does, and an address the platform gets is the one that was checked.
    #[cfg(feature = "pdf")]
    #[test]
    fn a_documents_address_needs_an_offered_scheme() {
        let address = |url| document_address(url, &["http", "https", "mailto"]);
        let long = format!("https://example.com/{}", "a".repeat(100_000));
        for url in [
            "https://example.com/a b",
            "HTTPS://EXAMPLE.COM/",
            "mailto:someone@example.com",
            "mailto:",
            "https://example.com/\u{202e}fdp.exe",
            "https://example.com/\u{200b}",
            // "É" of a UTF-8 address, read as Latin-1.
            "https://example.com/\u{c3}\u{89}t\u{e9}",
            &long,
        ] {
            assert_eq!(address(url), Some(url));
        }
        for url in [
            " https://example.com",
            "https://example.com \r\n",
            "\thttps://example.com",
            "\u{a0}https://example.com\u{a0}",
        ] {
            assert_eq!(address(url), Some("https://example.com"), "{url:?}");
        }
        for url in [
            "",
            " ",
            "page.html",
            "/page",
            "//example.com",
            "?q",
            "#part",
            "www.example.com",
            r"\\host\share",
            r"C:\x.html",
            "ht tp://example.com",
            "https ://example.com",
            "://example.com",
            "https:",
            "http:page",
            "HTTPS:page",
            "https:/one-slash",
            r"https:\\example.com",
            "tel:+15550100",
            "ftp://example.com",
            "file:///etc/hosts",
            "data:text/html,x",
            "javascript:alert(1)",
            "java\tscript:alert(1)",
            "https://example.com/a\tb",
            "https://example.com/a\nb",
            "ht\ntps://example.com",
            "https://example.com/\0",
            "https://example.com/\u{7f}",
            "\u{feff}https://example.com",
            "\u{202e}https://example.com",
        ] {
            assert_eq!(address(url), None, "{url:?}");
        }
    }

    // RC-MARKDOWN-2.3: every spelling of another site leaves the page.
    #[test]
    fn other_sites_leave_the_page() {
        for url in [
            "https://a.example",
            "HTTPS://a.example",
            "https:a.example",
            " http://a.example",
            "//a.example",
        ] {
            assert!(leaves_page(url), "{url}");
        }
        for url in ["/guide", "guide.html", "#start", "mailto:a@b.example"] {
            assert!(!leaves_page(url), "{url}");
        }
    }
}
