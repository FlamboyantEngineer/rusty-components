//! Where a link of a document goes, for the reader to check before following it: the address in a
//! tooltip, as a browser's status bar shows it, and on the link's node (RC-MARKDOWN-2.18).

use egui::{Response, Ui};

use crate::common::access::accesskit_node;
use crate::tooltip::tooltip;

/// The most characters of an address a tooltip shows.
const MAX_ADDRESS: usize = 200;
/// How many of them start it, when its host ends sooner.
const ADDRESS_START: usize = 120;
/// The most characters of a link's title a tooltip shows.
const MAX_TITLE: usize = 300;

/// Shows a link's title, if any, and its address in a tooltip on hover and keyboard focus, and
/// gives its node the address. `text` is the link's own text: an address it shows whole is not
/// shown again.
pub(crate) fn show_link_address(
    ui: &Ui,
    response: Response,
    text: &str,
    title: Option<&str>,
    href: &str,
) {
    accesskit_node(ui.ctx(), response.id, &mut |node| node.set_url(href));
    let title = title.map(str::trim).filter(|title| !title.is_empty());
    if title.is_none() && text == href {
        return;
    }
    // Written out only for the link the reader is on.
    let hint = if response.hovered() || response.has_focus() {
        let mut hint = String::new();
        if let Some(title) = title {
            hint.extend(title.chars().filter(|c| !misleads(*c)).take(MAX_TITLE));
            hint.push('\n');
        }
        hint + &shown_address(href)
    } else {
        String::new()
    };
    let _ = tooltip(response, hint);
}

/// Whether a character draws nothing or turns the text around it: control characters, the marks
/// and overrides of text direction, and spaces without width.
fn misleads(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}'
                | '\u{61c}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
        )
}

/// An address as a tooltip shows it: characters that mislead and white space percent-encoded, and
/// a long one cut in the middle of its path, so its host always shows.
fn shown_address(href: &str) -> String {
    let mut address = String::with_capacity(href.len());
    for c in href.chars() {
        if misleads(c) || c.is_whitespace() {
            for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                crate::common::append(&mut address, format_args!("%{byte:02X}"));
            }
        } else {
            address.push(c);
        }
    }
    let count = address.chars().count();
    if count <= MAX_ADDRESS {
        return address;
    }
    let host_start = address.find("//").map_or(0, |at| at + 2);
    let host_end = address
        .get(host_start..)
        .unwrap_or_default()
        .find(['/', '\\', '?', '#'])
        .map_or(count, |at| {
            address
                .get(..host_start + at)
                .unwrap_or_default()
                .chars()
                .count()
        });
    let part = |from: usize, to: usize| address.chars().skip(from).take(to - from);
    // The end of a host says whose it is: a longer one keeps that.
    let from = host_end.saturating_sub(MAX_ADDRESS - 1);
    if from > 0 || host_end + 1 >= MAX_ADDRESS {
        return std::iter::once('…').chain(part(from, host_end)).collect();
    }
    let start = host_end.max(ADDRESS_START);
    let end = MAX_ADDRESS - 1 - start;
    part(0, start)
        .chain(std::iter::once('…'))
        .chain(part(count - end, count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-MARKDOWN-2.18: a long address keeps its host, and nothing in it hides.
    #[test]
    fn addresses_show_their_host_and_hide_nothing() {
        assert_eq!(shown_address("https://a.example/é"), "https://a.example/é");
        assert_eq!(
            shown_address("https://a.example/\u{202e}gpj x"),
            "https://a.example/%E2%80%AEgpj%20x"
        );
        let long = format!("https://a.example/{}/end", "é".repeat(500));
        let shown = shown_address(&long);
        assert_eq!(shown.chars().count(), MAX_ADDRESS);
        assert!(shown.starts_with("https://a.example/é") && shown.ends_with("é/end"));
        assert!(shown.contains('…'));
        // A name before the host does not push the host away.
        for path in ["", "/path"] {
            let long = format!("https://{}@b.example{path}", "a".repeat(500));
            let shown = shown_address(&long);
            assert_eq!(shown.chars().count(), MAX_ADDRESS);
            assert!(
                shown.starts_with('…') && shown.ends_with("a@b.example"),
                "{shown}"
            );
        }
    }
}
