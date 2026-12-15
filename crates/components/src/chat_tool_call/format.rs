//! What a tool call shows as text: its label from its name, its duration and its JSON
//! (`format-tool-call.ts`).

/// A word written in capitals, such as an acronym, keeps its case in a derived label.
fn is_capitalized(word: &str) -> bool {
    word.chars().count() > 1 && word == word.to_uppercase() && word != word.to_lowercase()
}

/// A readable label from a tool's name: `search_recipes` and `searchRecipes` read
/// `Search recipes`, `get_HTTP_status` reads `Get HTTP status` (RC-CHAT-TOOL-CALL-1.2). Words
/// split at underscores, hyphens, dots, slashes, colons, white space and case changes; words in
/// capitals keep their case. A name with no words is the label as given.
#[must_use]
pub fn format_tool_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (index, &ch) in chars.iter().enumerate() {
        if ch.is_whitespace() || matches!(ch, '_' | '.' | '-' | '/' | ':') {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        if let Some(&previous) = index.checked_sub(1).and_then(|at| chars.get(at)) {
            let next = chars.get(index + 1).copied();
            // a lower-case letter or digit before a capital; a capital before a capitalized word
            let lower_to_upper =
                (previous.is_lowercase() || previous.is_ascii_digit()) && ch.is_uppercase();
            let run_end = previous.is_uppercase()
                && ch.is_uppercase()
                && next.is_some_and(char::is_lowercase);
            if (lower_to_upper || run_end) && !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        }
        word.push(ch);
    }
    if !word.is_empty() {
        words.push(word);
    }
    let sentence = words
        .iter()
        .map(|word| {
            if is_capitalized(word) {
                word.clone()
            } else {
                word.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut letters = sentence.chars();
    match letters.next() {
        None => name.to_owned(),
        Some(first) => first.to_uppercase().chain(letters).collect(),
    }
}

/// A duration split for display: whole milliseconds under a second, seconds with one decimal
/// under a minute, else whole minutes and seconds. The unit follows the value as rounded, so
/// 59 950 ms reads as a minute.
enum Duration {
    Milliseconds(u64),
    Tenths(u64),
    Minutes(u64, u64),
}

fn split_duration(milliseconds: u64) -> Duration {
    if milliseconds < 1000 {
        return Duration::Milliseconds(milliseconds);
    }
    let tenths = (milliseconds + 50) / 100;
    if tenths < 600 {
        return Duration::Tenths(tenths);
    }
    let seconds = (milliseconds + 500) / 1000;
    Duration::Minutes(seconds / 60, seconds % 60)
}

/// Tenths of a second as a number: `1.2`, `2`.
fn tenths_text(tenths: u64) -> String {
    if tenths.is_multiple_of(10) {
        (tenths / 10).to_string()
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

/// `toolCallDuration` short: `350 ms`, `1.2 s`, `2 min 5 s`.
#[must_use]
pub fn duration_short(milliseconds: u64) -> String {
    match split_duration(milliseconds) {
        Duration::Milliseconds(ms) => format!("{ms} ms"),
        Duration::Tenths(tenths) => format!("{} s", tenths_text(tenths)),
        Duration::Minutes(minutes, 0) => format!("{minutes} min"),
        Duration::Minutes(minutes, seconds) => format!("{minutes} min {seconds} s"),
    }
}

/// `toolCallDuration` long: `350 milliseconds`, `1.2 seconds`, `2 minutes 5 seconds`.
#[must_use]
pub fn duration_long(milliseconds: u64) -> String {
    fn plural(count: u64, one: &str, other: &str) -> String {
        format!("{count} {}", if count == 1 { one } else { other })
    }
    match split_duration(milliseconds) {
        Duration::Milliseconds(ms) => plural(ms, "millisecond", "milliseconds"),
        Duration::Tenths(10) => "1 second".to_owned(),
        Duration::Tenths(tenths) => format!("{} seconds", tenths_text(tenths)),
        Duration::Minutes(minutes, seconds) => {
            let mut text = plural(minutes, "minute", "minutes");
            if seconds > 0 {
                text.push(' ');
                text.push_str(&plural(seconds, "second", "seconds"));
            }
            text
        }
    }
}

/// The text a call shows for its arguments or result (RC-CHAT-TOOL-CALL-2.1): JSON text of an
/// object or array re-indented by two spaces from its own tokens, so every number, string and
/// repeated key keeps its text; any other text, malformed JSON included, as given.
#[must_use]
pub fn format_tool_value(text: &str) -> String {
    let trimmed = text.trim();
    if !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        return text.to_owned();
    }
    reindent(trimmed).unwrap_or_else(|| text.to_owned())
}

/// A JSON token: punctuation, or a string, number or literal kept as written.
#[derive(Debug, PartialEq)]
enum Token<'s> {
    Open(char),
    Close(char),
    Colon,
    Comma,
    Scalar(&'s str),
}

/// The tokens of `source`, or `None` at the first character JSON does not allow.
fn tokens(source: &str) -> Option<Vec<Token<'_>>> {
    let bytes = source.as_bytes();
    let mut at = 0;
    let mut out = Vec::new();
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' => at += 1,
            b'{' | b'[' => {
                out.push(Token::Open(byte as char));
                at += 1;
            }
            b'}' | b']' => {
                out.push(Token::Close(byte as char));
                at += 1;
            }
            b':' => {
                out.push(Token::Colon);
                at += 1;
            }
            b',' => {
                out.push(Token::Comma);
                at += 1;
            }
            b'"' => {
                let start = at;
                at += 1;
                loop {
                    match *bytes.get(at)? {
                        b'"' => break,
                        b'\\' => {
                            let escape = *bytes.get(at + 1)?;
                            if escape == b'u' {
                                let hex = source.get(at + 2..at + 6)?;
                                if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                                    return None;
                                }
                                at += 6;
                            } else if b"\"\\/bfnrt".contains(&escape) {
                                at += 2;
                            } else {
                                return None;
                            }
                        }
                        0x00..=0x1f => return None,
                        _ => at += 1,
                    }
                }
                at += 1;
                out.push(Token::Scalar(&source[start..at]));
            }
            b'-' | b'0'..=b'9' => {
                let start = at;
                at += 1;
                while bytes
                    .get(at)
                    .is_some_and(|b| b.is_ascii_digit() || b"+-.eE".contains(b))
                {
                    at += 1;
                }
                let number = &source[start..at];
                if !valid_number(number) {
                    return None;
                }
                out.push(Token::Scalar(number));
            }
            _ => {
                let literal = ["true", "false", "null"]
                    .into_iter()
                    .find(|word| source[at..].starts_with(word))?;
                out.push(Token::Scalar(literal));
                at += literal.len();
            }
        }
    }
    Some(out)
}

/// Whether `text` is a JSON number: `-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?`.
fn valid_number(text: &str) -> bool {
    let rest = text.strip_prefix('-').unwrap_or(text);
    let int_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (int, mut rest) = rest.split_at(int_end);
    if int.is_empty() || (int.len() > 1 && int.starts_with('0')) {
        return false;
    }
    if let Some(fraction) = rest.strip_prefix('.') {
        let end = fraction
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(fraction.len());
        if end == 0 {
            return false;
        }
        rest = &fraction[end..];
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        return !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    }
    rest.is_empty()
}

/// `source` laid out with two-space indentation, as `JSON.stringify(value, null, 2)` would, or
/// `None` when it is not one JSON value.
fn reindent(source: &str) -> Option<String> {
    let tokens = tokens(source)?;
    let mut out = String::new();
    let mut at = 0;
    value(&tokens, &mut at, 0, &mut out)?;
    (at == tokens.len()).then_some(out)
}

fn newline(out: &mut String, depth: usize) {
    out.push('\n');
    out.push_str(&"  ".repeat(depth));
}

/// Writes the value at `tokens[*at]`, moving past it.
fn value(tokens: &[Token<'_>], at: &mut usize, depth: usize, out: &mut String) -> Option<()> {
    match tokens.get(*at)? {
        Token::Scalar(text) => {
            out.push_str(text);
            *at += 1;
            Some(())
        }
        Token::Open(open) => {
            let object = *open == '{';
            let close = if object { '}' } else { ']' };
            out.push(*open);
            *at += 1;
            if tokens.get(*at) == Some(&Token::Close(close)) {
                out.push(close);
                *at += 1;
                return Some(());
            }
            loop {
                newline(out, depth + 1);
                if object {
                    let Token::Scalar(key) = tokens.get(*at)? else {
                        return None;
                    };
                    if !key.starts_with('"') || tokens.get(*at + 1)? != &Token::Colon {
                        return None;
                    }
                    out.push_str(key);
                    out.push_str(": ");
                    *at += 2;
                }
                value(tokens, at, depth + 1, out)?;
                match tokens.get(*at)? {
                    Token::Comma => {
                        out.push(',');
                        *at += 1;
                    }
                    Token::Close(found) if *found == close => {
                        *at += 1;
                        newline(out, depth);
                        out.push(close);
                        return Some(());
                    }
                    _ => return None,
                }
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_from_names() {
        assert_eq!(format_tool_name("search_recipes"), "Search recipes");
        assert_eq!(format_tool_name("searchRecipes"), "Search recipes");
        assert_eq!(format_tool_name("get_HTTP_status"), "Get HTTP status");
        assert_eq!(format_tool_name("parseHTTPResponse"), "Parse HTTP response");
        assert_eq!(format_tool_name("fs.read-file"), "Fs read file");
        assert_eq!(format_tool_name("__"), "__");
    }

    #[test]
    fn durations_follow_the_rounded_value() {
        assert_eq!(duration_short(350), "350 ms");
        assert_eq!(duration_short(1_234), "1.2 s");
        assert_eq!(duration_short(2_000), "2 s");
        assert_eq!(duration_short(59_950), "1 min");
        assert_eq!(duration_short(125_000), "2 min 5 s");
        assert_eq!(duration_short(119_600), "2 min");
        assert_eq!(duration_long(1), "1 millisecond");
        assert_eq!(duration_long(1_000), "1 second");
        assert_eq!(duration_long(1_200), "1.2 seconds");
        assert_eq!(duration_long(61_000), "1 minute 1 second");
    }

    #[test]
    fn reindents_json_keeping_its_tokens() {
        assert_eq!(
            format_tool_value(r#"{"a":1.0,"b":[1e2,-0,{}],"a":"x"}"#),
            "{\n  \"a\": 1.0,\n  \"b\": [\n    1e2,\n    -0,\n    {}\n  ],\n  \"a\": \"x\"\n}"
        );
        assert_eq!(format_tool_value("[]"), "[]");
        assert_eq!(format_tool_value("{broken"), "{broken");
        assert_eq!(format_tool_value("plain words"), "plain words");
        assert_eq!(
            format_tool_value("[12345678901234567890]"),
            "[\n  12345678901234567890\n]"
        );
    }
}
