//! Fixed token masks: a pattern of slots, each taking one accepted character, and literal
//! separators between them (ui-components' `masked-text-field/text-mask.ts`). The raw value holds
//! the accepted characters only; the formatted text writes them into the pattern, with each
//! literal shown once a slot after it is filled.

use std::ops::Range;

use crate::ascii_digits::to_ascii_digit;
use crate::common::letters::is_letter;
use crate::common::part::str_part;

/// What one slot of a mask takes: a test of one character and an optional rewrite, such as to
/// upper case.
#[derive(Clone, Copy, Debug)]
pub struct MaskToken {
    test: fn(char) -> bool,
    transform: Option<fn(char) -> char>,
}

impl MaskToken {
    /// A slot taking the characters `test` accepts.
    pub fn new(test: fn(char) -> bool) -> Self {
        Self {
            test,
            transform: None,
        }
    }

    /// Rewrites each accepted character, such as to upper case.
    #[must_use]
    pub fn transform(mut self, transform: fn(char) -> char) -> Self {
        self.transform = Some(transform);
        self
    }

    fn takes(self, character: char) -> bool {
        (self.test)(character)
    }

    fn write(self, character: char) -> char {
        self.transform
            .map_or(character, |transform| transform(character))
    }
}

fn upper(character: char) -> char {
    let mut upper = character.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(single), None) => single,
        _ => character,
    }
}

/// The tokens a mask pattern reads by default: `9` a digit, `a` a letter, `A` a letter written in
/// upper case, and `*` a letter or a digit (`defaultMaskTokens`).
pub fn default_mask_tokens() -> Vec<(char, MaskToken)> {
    vec![
        ('9', MaskToken::new(|character| character.is_ascii_digit())),
        ('a', MaskToken::new(is_letter)),
        ('A', MaskToken::new(is_letter).transform(upper)),
        (
            '*',
            MaskToken::new(|character| is_letter(character) || character.is_ascii_digit()),
        ),
    ]
}

/// One place of a mask: a slot with its token, or a literal character.
#[derive(Clone, Copy, Debug)]
enum Part {
    Slot(MaskToken),
    Literal(char),
}

/// A parsed mask pattern.
#[derive(Clone, Debug)]
pub(crate) struct TextMask {
    parts: Vec<Part>,
    /// The number of slots: the length of a complete raw value.
    size: usize,
}

impl TextMask {
    /// Reads a mask pattern with the given tokens; every other character is a literal, and `\`
    /// makes the next one literal.
    pub fn parse(pattern: &str, tokens: &[(char, MaskToken)]) -> Self {
        let mut parts = Vec::new();
        let mut characters = pattern.chars().peekable();
        while let Some(character) = characters.next() {
            if character == '\\'
                && let Some(next) = characters.next()
            {
                parts.push(Part::Literal(next));
            } else if let Some((_, token)) = tokens.iter().find(|(key, _)| *key == character) {
                parts.push(Part::Slot(*token));
            } else {
                parts.push(Part::Literal(character));
            }
        }
        let size = parts
            .iter()
            .filter(|part| matches!(part, Part::Slot(_)))
            .count();
        Self { parts, size }
    }

    fn is_literal_at(&self, index: usize) -> bool {
        matches!(self.parts.get(index), Some(Part::Literal(_)))
    }

    fn taken_by_any_slot(&self, character: char) -> bool {
        self.parts
            .iter()
            .any(|part| matches!(part, Part::Slot(token) if token.takes(character)))
    }

    /// Reads a text through the mask: each character that is the literal at its place passes
    /// over it, each one the next slot accepts fills that slot, and any other is dropped. Counts
    /// the accepted characters, past the last slot those any slot would take.
    fn read(&self, text: &str) -> (String, usize) {
        let mut place = 0;
        let mut raw = String::new();
        let mut accepted = 0;
        for typed in text.chars() {
            let character = to_ascii_digit(typed);
            if let Some(Part::Literal(literal)) = self.parts.get(place)
                && (*literal == typed || *literal == character)
            {
                place += 1;
                continue;
            }
            let mut slot = place;
            while self.is_literal_at(slot) {
                slot += 1;
            }
            if let Some(Part::Slot(token)) = self.parts.get(slot) {
                if token.takes(character) {
                    raw.push(token.write(character));
                    accepted += 1;
                    place = slot + 1;
                }
            } else {
                if self.taken_by_any_slot(character) {
                    accepted += 1;
                }
                place = self.parts.len();
            }
        }
        (raw, accepted)
    }

    /// The raw value a text spells through the mask (`unmaskText`).
    pub fn unmask(&self, text: &str) -> String {
        self.read(text).0
    }

    fn count(&self, text: &str) -> usize {
        self.unmask(text).chars().count()
    }

    /// Whether replacing `removed` with `inserted` between `before` and `after` brings more
    /// accepted characters than the slots left free (`overfillsMask`).
    pub fn overfills(&self, edit: &MaskEdit<'_>) -> bool {
        let kept = self.count(&format!("{}{}", edit.before, edit.after));
        let brought = self
            .read(&format!("{}{}", edit.before, edit.inserted))
            .1
            .saturating_sub(self.count(edit.before));
        brought > 0 && kept + brought > self.size
    }

    /// Whether the edit would drop an accepted character it did not touch, moving later
    /// characters into slots that refuse them (`dropsKeptCharacters`).
    pub fn drops_kept(&self, edit: &MaskEdit<'_>) -> bool {
        let kept = self.count(edit.before);
        let following = self
            .count(&format!("{}{}{}", edit.before, edit.removed, edit.after))
            .saturating_sub(self.count(&format!("{}{}", edit.before, edit.removed)));
        let brought = self
            .read(&format!("{}{}", edit.before, edit.inserted))
            .1
            .saturating_sub(kept);
        let expected = self.size.min(kept + brought + following);
        self.count(&format!("{}{}{}", edit.before, edit.inserted, edit.after)) < expected
    }

    /// The raw value of a value a caller gives: raw when each character is one its slot
    /// accepts, in order, else read as formatted text (`readMaskValue`).
    pub fn read_value(&self, value: &str) -> String {
        let characters: Vec<char> = value.chars().collect();
        if characters.len() <= self.size {
            let slots = self.parts.iter().filter_map(|part| match part {
                Part::Slot(token) => Some(*token),
                Part::Literal(_) => None,
            });
            let raw: Option<String> = characters
                .iter()
                .zip(slots)
                .map(|(given, token)| {
                    let character = to_ascii_digit(*given);
                    token.takes(character).then(|| token.write(character))
                })
                .collect();
            if let Some(raw) = raw {
                return raw;
            }
        }
        self.unmask(value)
    }

    /// The formatted text of a raw value, each literal written once a slot after it holds a
    /// character (`maskText`).
    pub fn format(&self, raw: &str) -> String {
        let characters: Vec<char> = self.read_value(raw).chars().collect();
        let mut text = String::new();
        let mut pending = String::new();
        let mut filled = 0;
        for part in &self.parts {
            if filled == characters.len() {
                break;
            }
            match part {
                Part::Literal(literal) => pending.push(*literal),
                Part::Slot(_) => {
                    text.push_str(&pending);
                    pending.clear();
                    if let Some(&character) = characters.get(filled) {
                        text.push(character);
                    }
                    filled += 1;
                }
            }
        }
        text
    }

    /// The mask written with `_` in each slot, such as `(___) ___-____` (`maskPlaceholder`).
    pub fn placeholder(&self) -> String {
        self.parts
            .iter()
            .map(|part| match part {
                Part::Literal(literal) => *literal,
                Part::Slot(_) => '_',
            })
            .collect()
    }

    /// Whether a raw value fills every slot.
    pub fn is_complete(&self, raw: &str) -> bool {
        raw.chars().count() == self.size
    }

    /// The raw value and caret (in characters) after Backspace (`forward` false) or Delete at a
    /// collapsed caret next to literals: either removes the nearest slot character past them,
    /// never a literal (`deleteAcrossLiterals`). `None` when Backspace has a slot character to
    /// remove itself, or the key nothing at all.
    pub fn delete_across_literals(
        &self,
        text: &str,
        caret: usize,
        forward: bool,
    ) -> Option<(String, usize)> {
        let characters: Vec<char> = text.chars().collect();
        let mut index = if forward {
            caret
        } else {
            caret.checked_sub(1)?
        };
        if index >= characters.len() || (!forward && !self.is_literal_at(index)) {
            return None;
        }
        while index < characters.len() && self.is_literal_at(index) {
            if forward {
                index += 1;
            } else {
                index = index.checked_sub(1)?;
            }
        }
        if index >= characters.len() {
            return None;
        }
        let Some((raw, before)) = self.without(&characters, index) else {
            return Some((self.unmask(text), caret));
        };
        if forward {
            let length = self.format(&raw).chars().count();
            Some((raw, caret.min(length)))
        } else {
            let caret = self.format(&self.unmask(&before)).chars().count();
            Some((raw, caret))
        }
    }

    /// The raw value without the character at `index`, and the text before that; `None` where there
    /// is none, or where removing it would drop one the edit did not touch.
    fn without(&self, characters: &[char], index: usize) -> Option<(String, String)> {
        let removed = characters.get(index)?.to_string();
        let before: String = characters.get(..index)?.iter().collect();
        let after: String = characters.get(index + 1..)?.iter().collect();
        let edit = MaskEdit {
            before: &before,
            removed: &removed,
            inserted: "",
            after: &after,
        };
        let raw = || self.unmask(&format!("{before}{after}"));
        (!self.drops_kept(&edit)).then(raw).map(|raw| (raw, before))
    }

    /// The raw value and caret (in characters) after Backspace (`forward` false) or Delete removed
    /// the character at a collapsed caret, unless that would drop one it did not touch.
    pub fn delete_at(&self, text: &str, caret: usize, forward: bool) -> (String, usize) {
        let characters: Vec<char> = text.chars().collect();
        let index = if forward {
            Some(caret)
        } else {
            caret.checked_sub(1)
        };
        let Some((raw, before)) = index.and_then(|index| self.without(&characters, index)) else {
            return (self.unmask(text), caret);
        };
        let caret = self.caret_after(&raw, self.count(&before));
        (raw, caret)
    }

    /// Where the caret goes in the formatted text of `raw` to stay after `accepted` of its
    /// characters: just after that slot character, or at the start.
    pub fn caret_after(&self, raw: &str, accepted: usize) -> usize {
        if accepted == 0 {
            return 0;
        }
        let mut filled = 0;
        let mut place = 0;
        let length = self.format(raw).chars().count();
        for part in &self.parts {
            place += 1;
            if matches!(part, Part::Slot(_)) {
                filled += 1;
                if filled == accepted {
                    break;
                }
            }
        }
        place.min(length)
    }
}

/// Where `new` differs from `old` when the change ends at byte `caret` of `new`, where a text
/// box leaves its caret after an edit: their common end, at most what follows the caret, then
/// their common start in the room left. So in a run of equal characters the change is the one
/// before the caret, not the last of the run.
fn changed_range_before(old: &str, new: &str, caret: usize) -> (Range<usize>, usize) {
    let shorter = old.len().min(new.len());
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(new.len().saturating_sub(caret).min(shorter))
        .take_while(|(a, b)| a == b)
        .count();
    while !new.is_char_boundary(new.len() - suffix) || !old.is_char_boundary(old.len() - suffix) {
        suffix -= 1;
    }
    let mut prefix = old
        .bytes()
        .zip(new.bytes())
        .take(shorter - suffix)
        .take_while(|(a, b)| a == b)
        .count();
    while !new.is_char_boundary(prefix) || !old.is_char_boundary(prefix) {
        prefix -= 1;
    }
    (prefix..new.len() - suffix, old.len() - suffix)
}

/// Where `new` differs from `old`: the changed bytes of `new`, and where they end in `old`.
pub(crate) fn changed_range(old: &str, new: &str) -> (Range<usize>, usize) {
    let mut prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !new.is_char_boundary(prefix) || !old.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let room = old.len().min(new.len()) - prefix;
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !new.is_char_boundary(new.len() - suffix) || !old.is_char_boundary(old.len() - suffix) {
        suffix -= 1;
    }
    (prefix..new.len() - suffix, old.len() - suffix)
}

/// An edit of a masked text: the text before and after the range it replaces, what it removed and
/// what it inserted.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MaskEdit<'e> {
    pub before: &'e str,
    pub removed: &'e str,
    pub inserted: &'e str,
    pub after: &'e str,
}

impl<'e> MaskEdit<'e> {
    /// The edit that turned `old` into `new`: their common start and end around what changed.
    pub fn between(old: &'e str, new: &'e str) -> Self {
        Self::of(old, new, changed_range(old, new))
    }

    /// The edit that turned `old` into `new` and left the caret at byte `caret` of `new`, where
    /// what it inserted ends; [`Self::between`] without a caret (a selection, say).
    pub fn around(old: &'e str, new: &'e str, caret: Option<usize>) -> Self {
        match caret {
            Some(caret) => Self::of(old, new, changed_range_before(old, new, caret)),
            None => Self::between(old, new),
        }
    }

    /// The edit that changed `changed` of `new`, which ends at `old_end` of `old`.
    fn of(old: &'e str, new: &'e str, (changed, old_end): (Range<usize>, usize)) -> Self {
        Self {
            before: str_part(old, ..changed.start),
            removed: str_part(old, changed.start..old_end),
            inserted: str_part(new, changed),
            after: str_part(old, old_end..),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-COMMENT-COMPOSER-2.2, RC-MESSAGE-COMPOSER-4.3: the caret places an edit in a run of
    // equal characters.
    #[test]
    fn the_caret_places_an_edit_in_a_run() {
        let edit = MaskEdit::around("@@x", "@x", Some(0));
        assert_eq!((edit.before, edit.removed, edit.after), ("", "@", "@x"));
        let edit = MaskEdit::around("@@x", "@x", Some(1));
        assert_eq!((edit.before, edit.removed, edit.after), ("@", "@", "x"));
        let edit = MaskEdit::around("Report ", "RReport ", Some(1));
        assert_eq!(
            (edit.before, edit.inserted, edit.after),
            ("", "R", "Report ")
        );
        let edit = MaskEdit::around("aa", "aaa", Some(3));
        assert_eq!((edit.before, edit.inserted, edit.after), ("aa", "a", ""));
        let edit = MaskEdit::around("\u{e9}\u{e9}", "\u{e9}", Some(0));
        assert_eq!((edit.before, edit.removed), ("", "\u{e9}"));
        let edit = MaskEdit::around("ab", "ab", Some(9));
        assert_eq!((edit.removed, edit.inserted), ("", ""));
    }

    fn phone() -> TextMask {
        TextMask::parse("(999) 999-9999", &default_mask_tokens())
    }

    #[test]
    fn formats_and_reads_back() {
        let mask = phone();
        assert_eq!(mask.format("55512"), "(555) 12");
        assert_eq!(mask.unmask("(555) 12"), "55512");
        assert_eq!(mask.read_value("(555) 123-4567"), "5551234567");
        assert_eq!(mask.placeholder(), "(___) ___-____");
        let plate = TextMask::parse("AAA-9999", &default_mask_tokens());
        assert_eq!(plate.unmask("abc1234"), "ABC1234");
    }

    #[test]
    fn deletes_across_literals() {
        let mask = phone();
        // Backspace after "(555) " removes the last 5.
        assert_eq!(
            mask.delete_across_literals("(555) 1", 6, false),
            Some(("551".to_owned(), 3))
        );
        assert_eq!(mask.delete_across_literals("(555) 1", 7, false), None);
    }

    #[test]
    fn finds_the_edit_between_texts() {
        let edit = MaskEdit::between("(555) 12", "(555) 192");
        assert_eq!(
            (edit.before, edit.removed, edit.inserted, edit.after),
            ("(555) 1", "", "9", "2")
        );
        let mask = phone();
        assert!(mask.overfills(&MaskEdit::between("(555) 123-4567", "(555) 123-45678")));
    }
}
