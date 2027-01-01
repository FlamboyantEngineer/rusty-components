//! The preset rules' patterns, matched by hand: each reads forward from one offset and stops at
//! its first refusal, so no regular expression engine is needed and a token costs no more than
//! the text it covers (RC-CODE-BLOCK-1.4). Each one gives exactly the match ui-components' pattern
//! (quoted on its variant) gives in the `regex` crate's syntax with Unicode classes: `\w` and `\s`
//! are the Unicode word and white space characters, `\d` is an ASCII digit as in JavaScript,
//! `(?i)` also takes `ſ` for `s` and the Kelvin sign for `k`, and the first alternative that
//! matches wins. A whole word (`\W`, ui-components' `wholeWord`) is one with no letter, mark,
//! number, `_` or `$` on either side.

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::common::part::str_part;

/// A preset rule's pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum Scan {
    /// `"(?:\\[\s\S]?|[^"\\\n])*(?:"|(?m:$))` and the same in single quotes: a string that ends at
    /// its line's end when it is not closed, a backslash keeping the character after it.
    LineQuoted,
    /// `"[^"\n]*(?:"|(?m:$))` and the same in single quotes, without escapes.
    PlainQuoted,
    /// The mark, then the rest of the line: `//[^\n]*`, `#[^\n]*`, `--[^\n]*`.
    ToLineEnd(&'static str),
    /// `(?i)\W(?:0[xob][\da-f]+|\d+(?:\.\d+)?(?:e[+-]?\d+)?)\W`.
    Number,
    /// `(?i)\W(?:0[xb][\da-f_]+|\d[\d_]*(?:\.\d+)?(?:e[+-]?\d+)?)[dfl]?\W`.
    JavaNumber,
    /// `(?i)#[\da-f]{3,8}(?![\p{L}\p{M}\p{N}_])|(?<![\p{L}\p{M}\p{N}_])\d+(?:\.\d+)?(?:px|em|rem|vh|vw|s|ms|%)?`.
    CssNumber,
    /// `\W(?:a|b|…)\W` over the words of a `|`-separated list, with `fold` ignoring case.
    Words { list: &'static str, fold: bool },
    /// The first of the marks that the text starts with (`&&|\|\||[|&;<>]`, `~`).
    Marks(&'static [&'static str]),
    /// `[\w<extra>]+`: a run of word characters and the `extra` ones.
    Run(&'static str),
    /// `--?[\w-]+`.
    CustomProperty,
    /// `@\w+`.
    Annotation,
    /// `(?m)^[ \t]*#[ \t]*\w+`, `\w` ASCII only.
    Directive,
    /// `<[?!/]?[\w:.-]*|\??/?>`.
    XmlMark,
    /// `</?[A-Za-z][\w:-]*`.
    TagStart,
    /// `(?m)^(?:---|\.\.\.)`.
    DocumentMarker,
    /// `[^\s#:'"\[\]{},-][^\n#:]*`.
    YamlKey,
    /// `\$(?:\{[^}\n]*\}|\w+|[?#$!@*-])`.
    ShellVariable,
    /// `` `[^`\n]*` ``.
    InlineCode,
    /// `(?m)^#{1,6}\s[^\n]*`.
    Heading,
    /// `\*\*[^*\n]+\*\*|__[^_\n]+__`.
    Strong,
    /// `\[[^\[\]\n]+\]\([^)\n]+\)`.
    Link,
}

impl Scan {
    /// The end of the match that starts at `offset`, reading no further than `reach`.
    pub(super) fn end(self, source: &str, offset: usize, reach: usize) -> Option<usize> {
        let mut at = Cursor {
            text: str_part(source, ..reach),
            at: offset,
        };
        match self {
            Self::LineQuoted => line_quoted(at),
            Self::PlainQuoted => {
                let quote = at.take_if(|c| c == '"' || c == '\'')?;
                at.skip_while(|c| c != quote && c != '\n');
                at.take(quote);
                Some(at.at)
            }
            Self::ToLineEnd(mark) => {
                at.take_str(mark).then_some(())?;
                at.skip_while(|c| c != '\n');
                Some(at.at)
            }
            Self::Number => number(source, at),
            Self::JavaNumber => java_number(source, at),
            Self::CssNumber => css_number(source, at),
            Self::Words { list, fold } => {
                whole_before(source, offset).then_some(())?;
                at.skip_while(is_word_letter);
                let word = str_part(source, offset..at.at);
                whole_after(source, at.at).then_some(())?;
                let listed = list.split('|').any(|listed| {
                    if fold {
                        folds_to(word, listed)
                    } else {
                        word == listed
                    }
                });
                listed.then_some(at.at)
            }
            Self::Marks(marks) => {
                let rest = at.rest();
                marks
                    .iter()
                    .find(|mark| rest.starts_with(**mark))
                    .map(|mark| offset + mark.len())
            }
            Self::Run(extra) => at
                .skip_while(|c| is_regex_word(c) || extra.contains(c))
                .then_some(at.at),
            Self::CustomProperty => {
                at.take('-').then_some(())?;
                at.skip_while(|c| is_regex_word(c) || c == '-')
                    .then_some(at.at)
            }
            Self::Annotation => {
                at.take('@').then_some(())?;
                at.skip_while(is_regex_word).then_some(at.at)
            }
            Self::Directive => {
                at_line_start(source, offset).then_some(())?;
                at.skip_while(|c| c == ' ' || c == '\t');
                at.take('#').then_some(())?;
                at.skip_while(|c| c == ' ' || c == '\t');
                // `\w` without the Unicode flag: ASCII word characters only.
                at.skip_while(|c| c.is_ascii_alphanumeric() || c == '_')
                    .then_some(at.at)
            }
            Self::XmlMark => xml_mark(at),
            Self::TagStart => {
                at.take('<').then_some(())?;
                at.take('/');
                at.take_if(|c| c.is_ascii_alphabetic())?;
                at.skip_while(|c| is_regex_word(c) || c == ':' || c == '-');
                Some(at.at)
            }
            Self::DocumentMarker => (at_line_start(source, offset)
                && (at.take_str("---") || at.take_str("...")))
            .then_some(at.at),
            Self::YamlKey => {
                at.take_if(|c| !c.is_whitespace() && !"#:'\"[]{},-".contains(c))?;
                at.skip_while(|c| !"\n#:".contains(c));
                Some(at.at)
            }
            Self::ShellVariable => shell_variable(at),
            Self::InlineCode => {
                at.take('`').then_some(())?;
                at.skip_while(|c| c != '`' && c != '\n');
                at.take('`').then_some(at.at)
            }
            Self::Heading => {
                at_line_start(source, offset).then_some(())?;
                let marks = at.rest().chars().take_while(|c| *c == '#').count();
                (1..=6).contains(&marks).then_some(())?;
                at.take_str(&"#".repeat(marks));
                at.take_if(char::is_whitespace)?;
                at.skip_while(|c| c != '\n');
                Some(at.at)
            }
            Self::Strong => ["**", "__"].iter().find_map(|mark| {
                let mut at = at;
                let inside = mark.chars().next()?;
                (at.take_str(mark) && at.skip_while(|c| c != inside && c != '\n')).then_some(())?;
                at.take_str(mark).then_some(at.at)
            }),
            Self::Link => {
                at.take('[').then_some(())?;
                at.skip_while(|c| !"[]\n".contains(c)).then_some(())?;
                (at.take(']') && at.take('(')).then_some(())?;
                at.skip_while(|c| c != ')' && c != '\n').then_some(())?;
                at.take(')').then_some(at.at)
            }
        }
    }
}

/// A place in the text a pattern may read.
#[derive(Clone, Copy)]
struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl Cursor<'_> {
    fn rest(&self) -> &str {
        str_part(self.text, self.at..)
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Takes the next character when `accepts` it.
    fn take_if(&mut self, accepts: impl FnOnce(char) -> bool) -> Option<char> {
        let next = self.peek().filter(|c| accepts(*c))?;
        self.at += next.len_utf8();
        Some(next)
    }

    fn take(&mut self, character: char) -> bool {
        self.take_if(|c| c == character).is_some()
    }

    /// Takes the next character, whatever it is.
    fn take_any(&mut self) -> bool {
        self.take_if(|_| true).is_some()
    }

    fn take_str(&mut self, text: &str) -> bool {
        let found = self.rest().starts_with(text);
        if found {
            self.at += text.len();
        }
        found
    }

    /// Takes the first of the characters that folds to each of `letters`' (`(?i)`).
    fn take_folded(&mut self, letters: &str) -> bool {
        self.take_if(|c| letters.chars().any(|letter| folds(c, letter)))
            .is_some()
    }

    /// Takes the characters `accepts` as long as it does; whether it took one.
    fn skip_while(&mut self, accepts: impl Fn(char) -> bool) -> bool {
        let start = self.at;
        while self.take_if(&accepts).is_some() {}
        self.at > start
    }
}

/// A word character of the `regex` crate's Unicode `\w`: alphabetic, a mark, a decimal digit, a
/// connector punctuation or a joiner.
pub(super) fn is_regex_word(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || character == '_';
    }
    character.is_alphabetic()
        || matches!(
            get_general_category(character),
            GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
                | GeneralCategory::EnclosingMark
                | GeneralCategory::DecimalNumber
                | GeneralCategory::ConnectorPunctuation
        )
        || matches!(character, '\u{200C}' | '\u{200D}')
}

/// A digit of JavaScript's `\d`: ASCII only, in a Unicode pattern too.
pub(super) fn is_regex_digit(character: char) -> bool {
    character.is_ascii_digit()
}

/// A letter, a mark, a number of any kind or `_`: ui-components' `wordLetters`
/// (`\p{L}\p{M}\p{N}_`).
fn is_word_letter(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || character == '_';
    }
    matches!(
        get_general_category(character),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
            | GeneralCategory::DecimalNumber
            | GeneralCategory::LetterNumber
            | GeneralCategory::OtherNumber
    )
}

/// A character of a name, which a whole word has on neither side: a [word letter](is_word_letter)
/// or `$`.
fn is_name_character(character: char) -> bool {
    is_word_letter(character) || character == '$'
}

/// No name character just before `at`: where a whole word may start.
fn whole_before(source: &str, at: usize) -> bool {
    !str_part(source, ..at)
        .chars()
        .next_back()
        .is_some_and(is_name_character)
}

/// No name character just after `at`: where a whole word may end.
fn whole_after(source: &str, at: usize) -> bool {
    !str_part(source, at..)
        .chars()
        .next()
        .is_some_and(is_name_character)
}

/// Whether `character` matches the lowercase ASCII `letter` ignoring case, as Unicode's simple
/// case folding has it: `ſ` is an `s` and the Kelvin sign a `k`.
fn folds(character: char, letter: char) -> bool {
    character.to_ascii_lowercase() == letter
        || (letter == 's' && character == '\u{17F}')
        || (letter == 'k' && character == '\u{212A}')
}

/// Whether `text` is `word` (lowercase ASCII) ignoring case.
fn folds_to(text: &str, word: &str) -> bool {
    text.chars().count() == word.chars().count()
        && text
            .chars()
            .zip(word.chars())
            .all(|(c, letter)| folds(c, letter))
}

/// `(?m)^`: the start of the text or of a line.
fn at_line_start(source: &str, at: usize) -> bool {
    at == 0 || str_part(source, ..at).ends_with('\n')
}

fn line_quoted(mut at: Cursor<'_>) -> Option<usize> {
    let quote = at.take_if(|c| c == '"' || c == '\'')?;
    loop {
        match at.peek() {
            Some('\\') => {
                at.take_any();
                at.take_any();
            }
            Some(c) if c == quote => {
                at.take_any();
                return Some(at.at);
            }
            // The end of the line, or of what the rule may read, which is a line's end too.
            Some('\n') | None => return Some(at.at),
            Some(_) => {
                at.take_any();
            }
        }
    }
}

/// An optional part of a number: where it ends, when it is there.
type Part = for<'a> fn(Cursor<'a>) -> Option<Cursor<'a>>;

/// `e[+-]?\d+` ignoring case.
fn exponent(mut at: Cursor<'_>) -> Option<Cursor<'_>> {
    at.take_folded("e").then_some(())?;
    at.take_if(|c| c == '+' || c == '-');
    at.skip_while(is_regex_digit).then_some(at)
}

/// `\.\d+`.
fn fraction(mut at: Cursor<'_>) -> Option<Cursor<'_>> {
    at.take('.').then_some(())?;
    at.skip_while(is_regex_digit).then_some(at)
}

/// The places a number may end after its digits, in the order the pattern tries them: an
/// optional part is first taken, then left out, and each of `parts` is tried after the ones before
/// it. A shorter run of digits is never tried: a digit would then follow, and no part nor `\b`
/// accepts one.
fn ends_after(at: Cursor<'_>, parts: &[Part]) -> Vec<usize> {
    let Some((first, others)) = parts.split_first() else {
        return vec![at.at];
    };
    let mut ends = first(at).map_or_else(Vec::new, |taken| ends_after(taken, others));
    ends.extend(ends_after(at, others));
    ends
}

/// `[dfl]` ignoring case, Java's number suffix.
fn java_suffix(mut at: Cursor<'_>) -> Option<Cursor<'_>> {
    at.take_folded("dfl").then_some(at)
}

/// `0` and one of `prefixes`, then a run of `digits`: the end of the run.
fn prefixed_digits(
    mut at: Cursor<'_>,
    prefixes: &str,
    digits: impl Fn(char) -> bool,
) -> Option<usize> {
    (at.take('0') && at.take_folded(prefixes) && at.skip_while(digits)).then_some(at.at)
}

fn is_hex_digit(character: char) -> bool {
    is_regex_digit(character) || ('a'..='f').contains(&character.to_ascii_lowercase())
}

fn number(source: &str, at: Cursor<'_>) -> Option<usize> {
    whole_before(source, at.at).then_some(())?;
    if let Some(end) = prefixed_digits(at, "xob", is_hex_digit)
        && whole_after(source, end)
    {
        return Some(end);
    }
    let mut digits = at;
    digits.skip_while(is_regex_digit).then_some(())?;
    ends_after(digits, &[fraction, exponent])
        .into_iter()
        .find(|end| whole_after(source, *end))
}

fn java_number(source: &str, at: Cursor<'_>) -> Option<usize> {
    whole_before(source, at.at).then_some(())?;
    let boundary_after = |end: usize| {
        ends_after(Cursor { at: end, ..at }, &[java_suffix])
            .into_iter()
            .find(|end| whole_after(source, *end))
    };
    if let Some(found) =
        prefixed_digits(at, "xb", |c| is_hex_digit(c) || c == '_').and_then(boundary_after)
    {
        return Some(found);
    }
    let mut digits = at;
    digits.take_if(is_regex_digit)?;
    digits.skip_while(|c| is_regex_digit(c) || c == '_');
    ends_after(digits, &[fraction, exponent, java_suffix])
        .into_iter()
        .find(|end| whole_after(source, *end))
}

fn css_number(source: &str, at: Cursor<'_>) -> Option<usize> {
    let mut hex = at;
    if hex.take('#') {
        let digits = hex.rest().chars().take_while(|c| is_hex_digit(*c)).count();
        let end = hex.at
            + hex
                .rest()
                .chars()
                .take(digits)
                .map(char::len_utf8)
                .sum::<usize>();
        let letter_after = str_part(source, end..)
            .chars()
            .next()
            .is_some_and(is_word_letter);
        if (3..=8).contains(&digits) && !letter_after {
            return Some(end);
        }
    }
    let letter_before = str_part(source, ..at.at)
        .chars()
        .next_back()
        .is_some_and(is_word_letter);
    (!letter_before).then_some(())?;
    let mut number = at;
    number.skip_while(is_regex_digit).then_some(())?;
    if let Some(fraction) = fraction(number) {
        number = fraction;
    }
    for unit in ["px", "em", "rem", "vh", "vw", "s", "ms", "%"] {
        let mut after = number;
        if unit.chars().all(|letter| {
            after
                .take_if(|c| {
                    if letter == '%' {
                        c == '%'
                    } else {
                        folds(c, letter)
                    }
                })
                .is_some()
        }) {
            return Some(after.at);
        }
    }
    Some(number.at)
}

fn xml_mark(at: Cursor<'_>) -> Option<usize> {
    let mut open = at;
    if open.take('<') {
        open.take_if(|c| "?!/".contains(c));
        open.skip_while(|c| is_regex_word(c) || ":.-".contains(c));
        return Some(open.at);
    }
    let mut close = at;
    close.take('?');
    close.take('/');
    close.take('>').then_some(close.at)
}

fn shell_variable(mut at: Cursor<'_>) -> Option<usize> {
    at.take('$').then_some(())?;
    let mut braced = at;
    if braced.take('{') {
        braced.skip_while(|c| c != '}' && c != '\n');
        if braced.take('}') {
            return Some(braced.at);
        }
    }
    let mut word = at;
    if word.skip_while(is_regex_word) {
        return Some(word.at);
    }
    at.take_if(|c| "?#$!@*-".contains(c)).map(|_| at.at)
}
