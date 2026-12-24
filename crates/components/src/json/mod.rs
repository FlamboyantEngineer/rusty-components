//! JSON text for the code field (ui-components `json-text.ts`): highlighting tokens, where text
//! stops parsing and formatting that changes only whitespace. Everything reads the text with
//! explicit stacks, so deep nesting costs no recursion.

pub(crate) mod complete;
mod decimal;
pub(crate) mod schema;
pub(crate) mod tree;
mod value;

/// The kind of a JSON token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Space,
    Key,
    String,
    Number,
    Literal,
    Punctuation,
    Invalid,
}

impl Kind {
    /// The code token type the editor colours it with; none for white space.
    pub(crate) fn token_type(self) -> Option<&'static str> {
        Some(match self {
            Self::Space => return None,
            Self::Key => "key",
            Self::String => "string",
            Self::Number => "number",
            Self::Literal => "literal",
            Self::Punctuation => "punctuation",
            Self::Invalid => "invalid",
        })
    }

    fn is_scalar(self) -> bool {
        matches!(
            self,
            Self::Key | Self::String | Self::Number | Self::Literal
        )
    }
}

/// A typed token (white space left out) and where it is, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
}

/// The end of the string starting at `start` (a double quote): past its closing quote, or at the
/// end of its line when it has none, since a JSON string holds no raw line break.
fn end_of_string(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut at = start + 1;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\n' | b'\r' => return at,
            b'"' => return at + 1,
            b'\\' if !matches!(bytes.get(at + 1), Some(b'\n' | b'\r') | None) => at += 2,
            _ => at += 1,
        }
    }
    // An escape before a multi-byte character ends on its first byte: step to its end.
    (bytes.len().min(at)..=bytes.len())
        .find(|&end| source.is_char_boundary(end))
        .unwrap_or(bytes.len())
}

/// The length of the JSON number at the start of `rest`
/// (`-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?`), or 0.
fn number_length(rest: &[u8]) -> usize {
    let digits = |from: usize| {
        rest.get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut at = usize::from(rest.first() == Some(&b'-'));
    match rest.get(at) {
        Some(b'0') => at += 1,
        Some(b'1'..=b'9') => at += digits(at),
        _ => return 0,
    }
    if rest.get(at) == Some(&b'.') && digits(at + 1) > 0 {
        at += 1 + digits(at + 1);
    }
    if matches!(rest.get(at), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(rest.get(at + 1), Some(b'+' | b'-')));
        let exponent = digits(at + 1 + sign);
        if exponent > 0 {
            at += 1 + sign + exponent;
        }
    }
    at
}

/// JSON's white space. Any other, such as the no-break space of text copied from a web page, no
/// JSON parser takes (RC-CODE-EDITOR-8.2).
const SPACE: [char; 4] = [' ', '\t', '\n', '\r'];

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The token at byte `at` (RC-CODE-EDITOR-8.2): white space, a key or string, a number, a
/// literal, or one character of punctuation or of something JSON does not allow.
pub(crate) fn read_token(source: &str, at: usize) -> (usize, Kind) {
    let rest = source.get(at..).unwrap_or_default();
    let c = rest.chars().next().unwrap_or(' ');
    if SPACE.contains(&c) {
        let len = rest.find(|c| !SPACE.contains(&c)).unwrap_or(rest.len());
        return (at + len, Kind::Space);
    }
    if c == '"' {
        let end = end_of_string(source, at);
        let key = source
            .get(end..)
            .unwrap_or_default()
            .trim_start_matches(SPACE)
            .starts_with(':');
        return (end, if key { Kind::Key } else { Kind::String });
    }
    let number = number_length(rest.as_bytes());
    if number > 0 {
        return (at + number, Kind::Number);
    }
    if let Some(word) = ["true", "false", "null"].into_iter().find(|word| {
        rest.starts_with(word)
            && !rest
                .as_bytes()
                .get(word.len())
                .copied()
                .is_some_and(is_word_byte)
    }) {
        return (at + word.len(), Kind::Literal);
    }
    let kind = if "{}[]:,".contains(c) {
        Kind::Punctuation
    } else {
        Kind::Invalid
    };
    (at + c.len_utf8(), kind)
}

/// The typed tokens of JSON text, white space left out.
pub(crate) fn placed_tokens(source: &str) -> impl Iterator<Item = Placed> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        while at < source.len() {
            let start = at;
            let (end, kind) = read_token(source, at);
            at = end;
            if kind != Kind::Space {
                return Some(Placed { kind, start, end });
            }
        }
        None
    })
}

/// Where a JSON text stops parsing, counted from 1, the column in characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Location {
    pub line: usize,
    pub column: usize,
}

impl Location {
    /// The start of a text.
    pub(crate) const START: Self = Self { line: 1, column: 1 };

    /// Where `text`, which starts here, ends.
    pub(crate) fn after(self, text: &str) -> Self {
        match text.rfind('\n') {
            Some(at) => Self {
                line: self.line + text.matches('\n').count(),
                column: text.get(at + 1..).unwrap_or_default().chars().count() + 1,
            },
            None => Self {
                line: self.line,
                column: self.column + text.chars().count(),
            },
        }
    }
}

/// The line and column of byte `offset`.
fn location_at(source: &str, offset: usize) -> Location {
    Location::START.after(source.get(..offset).unwrap_or_default())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Container {
    Root,
    Array,
    Object,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expects {
    First,
    Key,
    Colon,
    Value,
    Comma,
    Done,
}

struct Frame {
    container: Container,
    expects: Expects,
}

/// Whether `token` may come next, moving the stack along.
fn follows_grammar(stack: &mut Vec<Frame>, source: &str, token: Placed) -> bool {
    let text = source.get(token.start..token.end).unwrap_or_default();
    let Some(frame) = stack.last_mut() else {
        return false;
    };
    let close = if frame.container == Container::Array {
        "]"
    } else {
        "}"
    };
    if frame.expects == Expects::First {
        if text == close {
            stack.pop();
            return true;
        }
        frame.expects = if frame.container == Container::Array {
            Expects::Value
        } else {
            Expects::Key
        };
    }
    match frame.expects {
        Expects::Value => {
            frame.expects = if frame.container == Container::Root {
                Expects::Done
            } else {
                Expects::Comma
            };
            if text == "{" || text == "[" {
                let container = if text == "{" {
                    Container::Object
                } else {
                    Container::Array
                };
                stack.push(Frame {
                    container,
                    expects: Expects::First,
                });
                return true;
            }
            token.kind.is_scalar()
        }
        Expects::Key => {
            frame.expects = Expects::Colon;
            matches!(token.kind, Kind::Key | Kind::String)
        }
        Expects::Colon => {
            frame.expects = Expects::Value;
            text == ":"
        }
        Expects::Comma => {
            if text == close {
                stack.pop();
                return true;
            }
            frame.expects = if frame.container == Container::Array {
                Expects::Value
            } else {
                Expects::Key
            };
            text == ","
        }
        Expects::First | Expects::Done => false,
    }
}

/// Where the string token at `start..end` stops being a JSON string: a raw control character, a
/// bad escape or a missing closing quote.
fn string_error(source: &str, start: usize, end: usize) -> Option<usize> {
    let text = source.get(start..end).unwrap_or_default();
    if text.len() < 2 || !text.ends_with('"') {
        return Some(end);
    }
    let mut chars = text
        .get(1..text.len() - 1)
        .unwrap_or_default()
        .char_indices();
    while let Some((at, c)) = chars.next() {
        let offset = start + 1 + at;
        if c < ' ' {
            return Some(offset);
        }
        if c == '\\' {
            match chars.next() {
                Some((_, '"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't')) => {}
                Some((_, 'u')) => {
                    for _ in 0..4 {
                        match chars.next() {
                            Some((_, hex)) if hex.is_ascii_hexdigit() => {}
                            Some((bad, _)) => return Some(start + 1 + bad),
                            None => return Some(end - 1),
                        }
                    }
                }
                Some((bad, _)) => return Some(start + 1 + bad),
                None => return Some(end - 1),
            }
        }
    }
    None
}

/// JSON text whose tokens were read once, for everything a field asks of them.
pub(crate) struct Read<'s> {
    source: &'s str,
    tokens: Vec<Placed>,
    /// Where the text stops parsing (RC-CODE-EDITOR-9.1, 9.2): the first token that breaks JSON's
    /// grammar, else the first place inside a string JSON refuses; `None` when it parses. Blank
    /// text parses as no value.
    pub error: Option<Location>,
    /// It holds a whole value: not blank, and it parses.
    has_value: bool,
}

impl<'s> Read<'s> {
    pub(crate) fn new(source: &'s str) -> Self {
        let tokens: Vec<Placed> = placed_tokens(source).collect();
        let is_blank = source.trim().is_empty();
        let error = if is_blank {
            None
        } else {
            error_in(source, &tokens)
        };
        Self {
            source,
            tokens,
            error,
            has_value: !is_blank && error.is_none(),
        }
    }

    /// The text as a tree; `None` when it is blank or does not parse.
    pub(crate) fn tree(&self) -> Option<tree::Node> {
        (self
            .has_value
            .then(|| tree::build(self.source, &self.tokens)))
        .flatten()
    }

    /// Whether formatting would change valid, non-blank text, stopping at the first gap that
    /// differs (RC-CODE-EDITOR-10.1).
    pub(crate) fn can_format(&self, indent: usize) -> bool {
        if !self.has_value {
            return false;
        }
        let (mut end, mut is_same) = (0, true);
        self.lay_out(indent, |token, gap| {
            is_same = self.source.get(end..token.start).unwrap_or_default() == gap;
            end = token.end;
            is_same
        });
        !is_same || end != self.source.len()
    }

    /// Hands `each` the tokens, each with the gap formatting puts before it, while it answers
    /// `true`: a line break and `indent` spaces a level where a container opens or closes (an
    /// empty one stays on one line) and after a comma, a space after a colon, nothing elsewhere.
    fn lay_out(&self, indent: usize, mut each: impl FnMut(Placed, &str) -> bool) {
        let width = indent.min(10);
        let mut depth: usize = 0;
        let mut previous = "";
        let mut gap = String::new();
        for &token in &self.tokens {
            let text = self.source.get(token.start..token.end).unwrap_or_default();
            let opens = previous == "{" || previous == "[";
            let closes = text == "}" || text == "]";
            if opens && !closes {
                depth += 1;
            }
            if closes && !opens {
                depth = depth.saturating_sub(1);
            }
            let line_break = opens != closes || previous == ",";
            gap.clear();
            if width > 0 && line_break {
                gap.push('\n');
                let spaces = width * depth.min(MAX_INDENTED_DEPTH);
                gap.extend(std::iter::repeat_n(' ', spaces));
            } else if width > 0 && previous == ":" {
                gap.push(' ');
            }
            if !each(token, &gap) {
                return;
            }
            previous = text;
        }
    }
}

/// [`Read::error`] of text that is not blank.
fn error_in(source: &str, tokens: &[Placed]) -> Option<Location> {
    let mut stack = vec![Frame {
        container: Container::Root,
        expects: Expects::Value,
    }];
    let mut first_bad_string = None;
    for &token in tokens {
        if !follows_grammar(&mut stack, source, token) {
            return Some(location_at(source, token.start));
        }
        if first_bad_string.is_none() && matches!(token.kind, Kind::Key | Kind::String) {
            first_bad_string = string_error(source, token.start, token.end);
        }
    }
    let done = matches!(stack.as_slice(), [only] if only.expects == Expects::Done);
    if !done {
        return Some(location_at(source, source.len()));
    }
    first_bad_string.map(|offset| location_at(source, offset))
}

/// The deepest level formatting indents to: text nested deeper keeps this indentation, or its
/// size would grow with the square of its depth.
const MAX_INDENTED_DEPTH: usize = 100;

/// Valid text laid out with `indent` spaces a level, only its white space changed, so every
/// number, string and repeated key keeps the text it was written with; `None` for blank text or
/// text that does not parse.
pub(crate) fn format(source: &str, indent: usize) -> Option<String> {
    let read = Read::new(source);
    if !read.has_value {
        return None;
    }
    let mut result = String::with_capacity(source.len());
    read.lay_out(indent, |token, gap| {
        result.push_str(gap);
        result.push_str(source.get(token.start..token.end).unwrap_or_default());
        true
    });
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<(&str, Kind)> {
        placed_tokens(source)
            .map(|token| {
                (
                    source.get(token.start..token.end).unwrap_or_default(),
                    token.kind,
                )
            })
            .collect()
    }

    fn error(source: &str) -> Option<(usize, usize)> {
        Read::new(source).error.map(|at| (at.line, at.column))
    }

    fn can_format(source: &str, indent: usize) -> bool {
        Read::new(source).can_format(indent)
    }

    // RC-CODE-EDITOR-8.2
    #[test]
    fn tokens_follow_json() {
        assert_eq!(
            kinds(r#"{"a": [1.5e3, true, null, "s"], x}"#),
            [
                ("{", Kind::Punctuation),
                (r#""a""#, Kind::Key),
                (":", Kind::Punctuation),
                ("[", Kind::Punctuation),
                ("1.5e3", Kind::Number),
                (",", Kind::Punctuation),
                ("true", Kind::Literal),
                (",", Kind::Punctuation),
                ("null", Kind::Literal),
                (",", Kind::Punctuation),
                (r#""s""#, Kind::String),
                ("]", Kind::Punctuation),
                (",", Kind::Punctuation),
                ("x", Kind::Invalid),
                ("}", Kind::Punctuation),
            ]
        );
        assert_eq!(
            kinds("\"open\n1"),
            [("\"open", Kind::String), ("1", Kind::Number)]
        );
        assert_eq!(kinds("01"), [("0", Kind::Number), ("1", Kind::Number)]);
        assert_eq!(
            kinds("\"a\"\u{a0}: 1"),
            [
                ("\"a\"", Kind::String),
                ("\u{a0}", Kind::Invalid),
                (":", Kind::Punctuation),
                ("1", Kind::Number),
            ]
        );
    }

    // RC-CODE-EDITOR-9.1, 9.2
    #[test]
    fn errors_point_at_the_first_bad_token() {
        assert_eq!(error("  "), None);
        assert_eq!(error(r#"{"a": [1, 2]}"#), None);
        assert_eq!(error("{\n  \"a\": 1,\n}"), Some((3, 1)));
        assert_eq!(error("{\"a\" 1}"), Some((1, 6)));
        assert_eq!(error("[1, 2"), Some((1, 6)));
        assert_eq!(error("1 2"), Some((1, 3)));
        assert_eq!(error(r#"["a\qb"]"#), Some((1, 5)));
        assert_eq!(error("[\"a\tb\"]"), Some((1, 4)));
        assert_eq!(error(&"[".repeat(100_000)), Some((1, 100_001)));
        assert_eq!(error("[\"é\", x]"), Some((1, 7)));
        for space in ["\u{a0}", "\u{2028}", "\u{3000}", "\u{85}", "\u{b}", "\u{c}"] {
            assert_eq!(
                error(&format!("{{\"a\":{space}1}}")),
                Some((1, 6)),
                "{space:?}"
            );
        }
    }

    // RC-CODE-EDITOR-10.1
    #[test]
    fn formatting_changes_only_white_space() {
        let source = r#"{"big":12345678901234567890,"z":-0,"a":{},"l":[1,{"k":[]}],"a":1}"#;
        assert_eq!(
            format(source, 2).as_deref(),
            Some(
                "{\n  \"big\": 12345678901234567890,\n  \"z\": -0,\n  \"a\": {},\n  \"l\": [\n    1,\n    {\n      \"k\": []\n    }\n  ],\n  \"a\": 1\n}"
            )
        );
        assert!(can_format(source, 2));
        let formatted = format(source, 2).unwrap_or_default();
        assert!(!can_format(&formatted, 2));
        assert_eq!(format("[1, 2]", 0).as_deref(), Some("[1,2]"));
        assert_eq!(format("[1,", 2), None);
        assert!(!can_format("", 2));
        // Deep nesting stays about as large as it was written.
        let deep = format!("{}{}", "[".repeat(3000), "]".repeat(3000));
        let formatted = format(&deep, 2).unwrap_or_default();
        assert!(formatted.len() < 210 * deep.len());
        assert!(!can_format(&formatted, 2));
    }
}
