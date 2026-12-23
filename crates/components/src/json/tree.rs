//! JSON text read as a tree with byte ranges, and where a caret is in text that may not parse yet
//! (ui-components `json-tree.ts`). Both read with explicit stacks, and a tree drops without
//! recursion, so deep nesting costs no call stack.

use std::collections::{HashMap, hash_map::Entry};

use super::{Kind, Placed, decimal::Decimal, decimal::read_decimal, find_error, placed_tokens};

/// A scalar's value.
#[derive(Debug)]
pub(crate) enum Scalar {
    String(String),
    Number(Decimal),
    Bool(bool),
    Null,
}

/// What a node holds.
#[derive(Debug)]
pub(crate) enum Content {
    Object(Vec<Property>),
    Array(Vec<Node>),
    Scalar(Scalar),
}

/// A JSON value and the bytes of its text.
#[derive(Debug)]
pub(crate) struct Node {
    pub start: usize,
    pub end: usize,
    pub content: Content,
}

/// An object member: its decoded key, the key's bytes and its value.
#[derive(Debug)]
pub(crate) struct Property {
    pub key: String,
    pub start: usize,
    pub end: usize,
    pub value: Node,
}

fn take_children(content: &mut Content, stack: &mut Vec<Node>) {
    match content {
        Content::Array(items) => stack.append(items),
        Content::Object(properties) => {
            stack.extend(properties.drain(..).map(|property| property.value));
        }
        Content::Scalar(_) => {}
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        let mut stack = Vec::new();
        take_children(&mut self.content, &mut stack);
        while let Some(mut node) = stack.pop() {
            take_children(&mut node.content, &mut stack);
        }
    }
}

impl Node {
    /// An object's members with a repeated key taking its last value (as `JSON.parse` does), in
    /// the order the keys first appear; none for other values.
    pub(crate) fn members(&self) -> Vec<&Property> {
        let Content::Object(properties) = &self.content else {
            return Vec::new();
        };
        let mut members: Vec<&Property> = Vec::with_capacity(properties.len());
        let mut places: HashMap<&str, usize> = HashMap::with_capacity(properties.len());
        for property in properties {
            match places.entry(&property.key) {
                Entry::Occupied(place) => {
                    if let Some(member) = members.get_mut(*place.get()) {
                        *member = property;
                    }
                }
                Entry::Vacant(place) => {
                    place.insert(members.len());
                    members.push(property);
                }
            }
        }
        members
    }
}

fn hex4(chars: &mut std::str::Chars<'_>) -> Option<u32> {
    let mut unit = 0;
    for _ in 0..4 {
        unit = unit * 16 + chars.next()?.to_digit(16)?;
    }
    Some(unit)
}

/// A JSON string token's value; `None` when it is not a whole, valid string. A lone surrogate
/// escape reads as U+FFFD.
pub(crate) fn decode_string(text: &str) -> Option<String> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut decoded = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            if c < ' ' || c == '"' {
                return None;
            }
            decoded.push(c);
            continue;
        }
        let escaped = match chars.next()? {
            quoted @ ('"' | '\\' | '/') => quoted,
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => {
                let unit = hex4(&mut chars)?;
                let mut after = chars.clone();
                let low = (after.next() == Some('\\') && after.next() == Some('u'))
                    .then(|| hex4(&mut after))
                    .flatten()
                    .filter(|low| (0xDC00..0xE000).contains(low));
                match low {
                    Some(low) if (0xD800..0xDC00).contains(&unit) => {
                        chars = after;
                        char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))?
                    }
                    _ => char::from_u32(unit).unwrap_or('\u{FFFD}'),
                }
            }
            _ => return None,
        };
        decoded.push(escaped);
    }
    Some(decoded)
}

/// A key's text without its quotes, also while it is still being typed.
pub(crate) fn unquote(text: &str) -> String {
    decode_string(text).unwrap_or_else(|| {
        let inner = text.strip_prefix('"').unwrap_or(text);
        inner.strip_suffix('"').unwrap_or(inner).to_owned()
    })
}

fn read_scalar(text: &str, kind: Kind) -> Option<Scalar> {
    Some(match kind {
        Kind::String | Kind::Key => Scalar::String(decode_string(text)?),
        Kind::Number => Scalar::Number(read_decimal(text)),
        Kind::Literal => match text {
            "true" => Scalar::Bool(true),
            "false" => Scalar::Bool(false),
            _ => Scalar::Null,
        },
        Kind::Space | Kind::Punctuation | Kind::Invalid => return None,
    })
}

/// A container being read and the key its next value goes under.
struct Open {
    node: Node,
    key: Option<(String, usize, usize)>,
}

fn attach(node: Node, stack: &mut [Open], root: &mut Option<Node>) {
    let Some(open) = stack.last_mut() else {
        *root = Some(node);
        return;
    };
    match &mut open.node.content {
        Content::Array(items) => items.push(node),
        Content::Object(properties) => {
            if let Some((key, start, end)) = open.key.take() {
                properties.push(Property {
                    key,
                    start,
                    end,
                    value: node,
                });
            }
        }
        Content::Scalar(_) => {}
    }
}

/// The tree of JSON text; `None` when it is blank or does not parse.
pub(crate) fn parse_tree(source: &str) -> Option<Node> {
    if source.trim().is_empty() || find_error(source).is_some() {
        return None;
    }
    let mut stack: Vec<Open> = Vec::new();
    let mut root = None;
    for token in placed_tokens(source) {
        let text = source.get(token.start..token.end).unwrap_or_default();
        match text {
            ":" | "," => continue,
            "}" | "]" => {
                let mut open = stack.pop()?;
                open.node.end = token.end;
                attach(open.node, &mut stack, &mut root);
                continue;
            }
            _ => {}
        }
        if let Some(top) = stack.last_mut()
            && matches!(top.node.content, Content::Object(_))
            && top.key.is_none()
        {
            top.key = Some((decode_string(text)?, token.start, token.end));
            continue;
        }
        let content = match text {
            "{" => Content::Object(Vec::new()),
            "[" => Content::Array(Vec::new()),
            _ => Content::Scalar(read_scalar(text, token.kind)?),
        };
        let node = Node {
            start: token.start,
            end: token.end,
            content,
        };
        if matches!(node.content, Content::Scalar(_)) {
            attach(node, &mut stack, &mut root);
        } else {
            stack.push(Open { node, key: None });
        }
    }
    root
}

/// A step from a value to one inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Key(String),
    Index(usize),
}

/// Where a caret is in JSON text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CaretContext {
    /// The value the caret's key or value belongs to, from the root.
    pub path: Vec<Step>,
    /// At a key of an object, else at a value.
    pub at_key: bool,
    /// The key, string, number or literal the caret is in or right after.
    pub token: Option<Placed>,
    /// At a key, the keys of the object the caret is in.
    pub keys: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expects {
    Key,
    Colon,
    Value,
    Comma,
}

struct Frame {
    object: bool,
    start: usize,
    step: Option<Step>,
    expects: Expects,
}

fn is_scalar(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Key | Kind::String | Kind::Number | Kind::Literal
    )
}

/// Moves a container past a token inside it: a key, a colon, a comma or a value.
fn step(frame: &mut Frame, text: &str, kind: Kind) {
    if frame.expects == Expects::Key && matches!(kind, Kind::Key | Kind::String) {
        frame.step = Some(Step::Key(unquote(text)));
        frame.expects = Expects::Colon;
    } else if text == ":" {
        frame.expects = Expects::Value;
    } else if text == "," {
        if frame.object {
            frame.expects = Expects::Key;
        } else {
            frame.expects = Expects::Value;
            if let Some(Step::Index(index)) = &mut frame.step {
                *index += 1;
            }
        }
    } else if is_scalar(kind) || text == "}" || text == "]" {
        frame.expects = Expects::Comma;
    }
}

/// Moves the reader past one token; answers whether a whole root value has been read.
fn advance(stack: &mut Vec<Frame>, source: &str, token: Placed) -> bool {
    let text = source.get(token.start..token.end).unwrap_or_default();
    if text == "{" || text == "[" {
        let object = text == "{";
        stack.push(Frame {
            object,
            start: token.start,
            step: (!object).then_some(Step::Index(0)),
            expects: if object { Expects::Key } else { Expects::Value },
        });
        return false;
    }
    let closes = text == "}" || text == "]";
    if closes {
        stack.pop();
    }
    let Some(frame) = stack.last_mut() else {
        return closes || is_scalar(token.kind);
    };
    step(frame, text, token.kind);
    false
}

/// The keys directly inside the object whose `{` is at byte `start`.
fn collect_keys(source: &str, tokens: impl Iterator<Item = Placed>, start: usize) -> Vec<String> {
    let mut keys = Vec::new();
    let mut depth = 0_i32;
    for token in tokens.filter(|token| token.start > start) {
        let text = source.get(token.start..token.end).unwrap_or_default();
        if text == "{" || text == "[" {
            depth += 1;
        } else if text == "}" || text == "]" {
            depth -= 1;
        } else if depth == 0 && token.kind == Kind::Key {
            keys.push(unquote(text));
        }
        if depth < 0 {
            break;
        }
    }
    keys
}

/// Where the caret at byte `offset` is: the path of the value its key or value belongs to,
/// whether it is at a key, the token it is in and, at a key, the keys of its object. Text that
/// does not parse yet is read as far as it goes; `None` after a complete root value.
pub(crate) fn find_context(source: &str, offset: usize) -> Option<CaretContext> {
    let mut reader = placed_tokens(source);
    let mut tokens = Vec::new();
    for token in reader.by_ref() {
        tokens.push(token);
        if token.start >= offset {
            break;
        }
    }
    let token = tokens
        .iter()
        .rev()
        .find(|token| token.start < offset)
        .filter(|token| is_scalar(token.kind) && offset <= token.end)
        .copied();
    let mut stack: Vec<Frame> = Vec::new();
    let mut done = false;
    for &entry in &tokens {
        if entry.start >= offset || Some(entry) == token {
            break;
        }
        done = advance(&mut stack, source, entry);
    }
    let Some(frame) = stack.last() else {
        return (!done).then_some(CaretContext {
            path: Vec::new(),
            at_key: false,
            token,
            keys: Vec::new(),
        });
    };
    let at_key = frame.object && frame.expects == Expects::Key;
    let mut path: Vec<Step> = stack
        .iter()
        .map(|frame| frame.step.clone().unwrap_or(Step::Key(String::new())))
        .collect();
    let keys = if at_key {
        path.pop();
        let start = frame.start;
        collect_keys(source, tokens.into_iter().chain(reader), start)
    } else {
        Vec::new()
    };
    Some(CaretContext {
        path,
        at_key,
        token,
        keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> Step {
        Step::Key(name.to_owned())
    }

    // RC-CODE-EDITOR-13.1
    #[test]
    fn trees_keep_ranges_and_last_keys() {
        let source = r#"{"a": [1, "xé"], "a": true, "b": null}"#;
        let tree = parse_tree(source);
        let members = tree.as_ref().map(Node::members).unwrap_or_default();
        let keys: Vec<(&str, usize)> = members
            .iter()
            .map(|member| (member.key.as_str(), member.value.start))
            .collect();
        assert_eq!(keys, [("a", 23), ("b", 34)]);
        assert!(parse_tree("[1,").is_none());
        assert!(parse_tree("  ").is_none());
        assert_eq!(decode_string(r#""😀\n""#).as_deref(), Some("\u{1F600}\n"));
        assert_eq!(decode_string(r#""\q""#), None);
        let deep = format!("{}{}", "[".repeat(200_000), "]".repeat(200_000));
        assert!(parse_tree(&deep).is_some());
    }

    // RC-CODE-EDITOR-13.2, 13.3
    #[test]
    fn the_caret_finds_its_key_or_value() {
        let source = "{\"a\": {\"b\": [1, ], \"c\": 2}, \"d\"";
        let at = |needle: &str| source.find(needle).unwrap_or(0);
        let in_items = find_context(source, at(", ]") + 2);
        assert_eq!(
            in_items.map(|context| (context.path, context.at_key)),
            Some((vec![key("a"), key("b"), Step::Index(1)], false))
        );
        let inner_key = find_context(source, at("\"c\""));
        assert_eq!(
            inner_key.map(|context| (context.path, context.at_key, context.keys)),
            Some((vec![key("a")], true, vec!["b".to_owned(), "c".to_owned()]))
        );
        let typing = find_context(source, source.len());
        assert_eq!(
            typing.map(|context| (context.path, context.at_key, context.token.map(|t| t.start))),
            Some((Vec::new(), true, Some(source.len() - 3)))
        );
        assert_eq!(find_context("[1] ", 4), None);
        assert_eq!(
            find_context("", 0).map(|context| context.at_key),
            Some(false)
        );
    }
}
