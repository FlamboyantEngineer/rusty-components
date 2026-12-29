//! Keyboard chords in the notation of the reader's platform (RC-SHORTCUT-1.2), as ui-components'
//! `shortcut-format.ts` writes them: `Ctrl` is the primary modifier, which a Mac draws as `⌘`.

use super::sort::OrderOnce as _;
use egui::{Context, KeyboardShortcut, Modifiers};

/// A modifier of a written chord, in the order they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Modifier {
    /// `Control`: the Control key on every platform.
    Control,
    Alt,
    Shift,
    /// `Cmd`, `Meta`.
    Meta,
    /// `Ctrl`: Command on a Mac, else Control.
    Primary,
}

impl Modifier {
    fn read(name: &str) -> Option<Self> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "mod" => Self::Primary,
            "control" => Self::Control,
            "alt" | "option" | "opt" => Self::Alt,
            "shift" => Self::Shift,
            "meta" | "cmd" | "command" | "win" | "super" => Self::Meta,
            _ => return None,
        })
    }

    /// The key it is on the platform.
    fn on(self, notation: Notation) -> Self {
        match self {
            Self::Primary if notation == Notation::Names => Self::Control,
            Self::Primary => Self::Meta,
            Self::Control | Self::Alt | Self::Shift | Self::Meta => self,
        }
    }

    fn cap(self, notation: Notation) -> &'static str {
        let [names, mac, symbol] = match self {
            Self::Control | Self::Primary => ["Ctrl", "Ctrl", "⌃"],
            Self::Alt => ["Alt", "Option", "⌥"],
            Self::Shift => ["Shift", "Shift", "⇧"],
            Self::Meta => ["Meta", "Cmd", "⌘"],
        };
        match notation {
            Notation::Names => names,
            Notation::MacNames => mac,
            Notation::MacSymbols => symbol,
        }
    }
}

/// How a platform writes chords.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Notation {
    /// `Ctrl+Shift+K`, on Windows and Linux.
    Names,
    /// `Shift+Cmd+K`, on a Mac whose fonts lack the symbols.
    MacNames,
    /// `⇧⌘K`.
    MacSymbols,
}

impl Notation {
    fn of(ctx: &Context) -> Self {
        if !ctx.os().is_mac() {
            return Self::Names;
        }
        // egui knows whether the fonts draw the symbols.
        let sample = KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::K);
        if ctx.format_shortcut(&sample).contains('⌘') {
            Self::MacSymbols
        } else {
            Self::MacNames
        }
    }

    fn joined(self, caps: &[String]) -> String {
        caps.join(if self == Self::MacSymbols { "" } else { "+" })
    }

    fn caps(self, mut modifiers: Vec<Modifier>, key: Option<String>) -> Vec<String> {
        for modifier in &mut modifiers {
            *modifier = modifier.on(self);
        }
        modifiers.order_by(Ord::cmp);
        modifiers.dedup();
        let modifiers = modifiers
            .into_iter()
            .map(|modifier| modifier.cap(self).to_owned());
        modifiers.chain(key).collect()
    }
}

/// The keycaps of a chord given key by key, such as `["Ctrl", "K"]`, and its text.
pub(crate) fn keycaps(ctx: &Context, keys: &[String]) -> (Vec<String>, String) {
    let notation = Notation::of(ctx);
    let mut modifiers = Vec::new();
    let mut others = Vec::new();
    for key in keys {
        match Modifier::read(key) {
            Some(modifier) => modifiers.push(modifier),
            None => others.push(key.clone()),
        }
    }
    let mut caps = notation.caps(modifiers, None);
    caps.append(&mut others);
    let text = notation.joined(&caps);
    (caps, text)
}

/// A written shortcut, such as `Ctrl+Shift+K` or the sequence `Ctrl+K Ctrl+C`, as the platform
/// writes it. Text without a modifier stays as it is.
pub(crate) fn chord_text(ctx: &Context, written: &str) -> String {
    platform_text(Notation::of(ctx), written)
}

fn platform_text(notation: Notation, written: &str) -> String {
    let compact = written.replace(" + ", "+");
    let mut changed = false;
    let chords: Vec<String> = compact
        .split(' ')
        .map(|chord| {
            let (modifiers, key) = read_chord(chord);
            if modifiers.is_empty() || key.is_empty() {
                return chord.to_owned();
            }
            changed = true;
            notation.joined(&notation.caps(modifiers, Some(crate::text::key_name(key))))
        })
        .collect();
    if changed {
        chords.join(" ")
    } else {
        written.to_owned()
    }
}

/// The modifiers that lead `chord`, each followed by `+` or `-`, and the key after them.
fn read_chord(chord: &str) -> (Vec<Modifier>, &str) {
    let mut modifiers = Vec::new();
    let mut rest = chord;
    while let Some((name, after)) = rest.split_once(['+', '-'])
        && let Some(modifier) = Modifier::read(name)
    {
        modifiers.push(modifier);
        rest = after;
    }
    (modifiers, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-SHORTCUT-1.2: one written chord in each platform's notation, as ui-components'
    // `formatShortcut` writes it.
    #[test]
    fn chords_read_in_the_notation_of_the_platform() {
        for (written, names, symbols, mac_names) in [
            ("Ctrl+K", "Ctrl+K", "⌘K", "Cmd+K"),
            ("ctrl-k", "Ctrl+K", "⌘K", "Cmd+K"),
            ("Shift+Ctrl+Z", "Ctrl+Shift+Z", "⇧⌘Z", "Shift+Cmd+Z"),
            ("Ctrl+Alt+1", "Ctrl+Alt+1", "⌥⌘1", "Option+Cmd+1"),
            ("Control+Enter", "Ctrl+Enter", "⌃Enter", "Ctrl+Enter"),
            ("Ctrl++", "Ctrl++", "⌘+", "Cmd++"),
            ("Ctrl+K Ctrl+C", "Ctrl+K Ctrl+C", "⌘K ⌘C", "Cmd+K Cmd+C"),
            ("F2", "F2", "F2", "F2"),
            ("12 files", "12 files", "12 files", "12 files"),
        ] {
            assert_eq!(platform_text(Notation::Names, written), names);
            assert_eq!(platform_text(Notation::MacSymbols, written), symbols);
            assert_eq!(platform_text(Notation::MacNames, written), mac_names);
        }
    }
}
