//! Matching brackets (RC-CODE-EDITOR-6.5): the bracket at the caret and its partner, brackets in
//! strings, keys and comments left out (`code-ranges.ts`).

use std::ops::Range;

use crate::CodeToken;

/// The bracket at the caret and its partner, as byte ranges; `None` for the partner of a bracket
/// that has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BracketPair {
    pub at: Range<usize>,
    pub partner: Option<Range<usize>>,
}

fn opens(c: u8) -> Option<u8> {
    match c {
        b'(' => Some(b')'),
        b'[' => Some(b']'),
        b'{' => Some(b'}'),
        _ => None,
    }
}

fn closes(c: u8) -> Option<u8> {
    match c {
        b')' => Some(b'('),
        b']' => Some(b'['),
        b'}' => Some(b'{'),
        _ => None,
    }
}

/// Whether byte `at` lies in a token typed `string`, `key` or `comment`.
fn masked(tokens: &[CodeToken], at: usize) -> bool {
    let index = tokens.partition_point(|token| token.range.end <= at);
    tokens.get(index).is_some_and(|token| {
        token.range.start <= at
            && matches!(token.kind.as_deref(), Some("string" | "key" | "comment"))
    })
}

fn is_bracket(c: u8) -> bool {
    opens(c).is_some() || closes(c).is_some()
}

/// The bracket right before the caret, or else right after it, and its partner: nested brackets
/// match by type in order, a mismatched one in between leaves it unmatched.
pub(crate) fn bracket_pair(
    source: &str,
    tokens: &[CodeToken],
    caret: usize,
) -> Option<BracketPair> {
    let bytes = source.as_bytes();
    let at = [caret.checked_sub(1), Some(caret)]
        .into_iter()
        .flatten()
        .find(|&at| bytes.get(at).copied().is_some_and(is_bracket) && !masked(tokens, at))?;
    let c = *bytes.get(at)?;
    let partner = if let Some(close) = opens(c) {
        let mut stack = vec![close];
        bytes
            .iter()
            .enumerate()
            .skip(at + 1)
            .find(|&(i, &byte)| step(byte, tokens, i, &mut stack, opens, closes))
    } else {
        let open = closes(c).unwrap_or(b'(');
        let mut stack = vec![open];
        bytes
            .iter()
            .enumerate()
            .take(at)
            .rev()
            .find(|&(i, &byte)| step(byte, tokens, i, &mut stack, closes, opens))
    }
    .map(|(i, _)| i);
    Some(BracketPair {
        at: at..at + 1,
        partner: partner.map(|i| i..i + 1),
    })
}

/// One byte of the scan: a nested opener pushes, the expected closer pops (true once the stack is
/// empty); a mismatched closer empties the stack, which ends the scan with no partner.
fn step(
    c: u8,
    tokens: &[CodeToken],
    i: usize,
    stack: &mut Vec<u8>,
    nested: fn(u8) -> Option<u8>,
    ends: fn(u8) -> Option<u8>,
) -> bool {
    if stack.is_empty() || !is_bracket(c) || masked(tokens, i) {
        return false;
    }
    if let Some(pair) = nested(c) {
        stack.push(pair);
        return false;
    }
    if ends(c).is_some() {
        if stack.last() == Some(&c) {
            stack.pop();
            return stack.is_empty();
        }
        // A mismatched pair in between: no partner.
        stack.clear();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CODE-EDITOR-6.5: the bracket before the caret, else after it, and its partner of its type
    // in order; a mismatched one between leaves it unmatched.
    #[test]
    fn finds_partners_by_type_in_order() {
        let pair = bracket_pair("f(a[1])", &[], 2).unwrap();
        assert_eq!(
            pair,
            BracketPair {
                at: 1..2,
                partner: Some(6..7)
            }
        );
        let pair = bracket_pair("f(a[1])", &[], 7).unwrap();
        assert_eq!(pair.partner, Some(1..2));
        assert_eq!(bracket_pair("(]", &[], 1).unwrap().partner, None);
        assert_eq!(bracket_pair("([)]", &[], 1).unwrap().partner, None);
        assert!(bracket_pair("abc", &[], 1).is_none());
    }

    // RC-CODE-EDITOR-6.5: brackets in strings do not count.
    #[test]
    fn skips_brackets_in_strings() {
        let tokens = [
            CodeToken {
                range: 0..1,
                kind: None,
            },
            CodeToken {
                range: 1..4,
                kind: Some("string".into()),
            },
            CodeToken {
                range: 4..5,
                kind: None,
            },
        ];
        assert_eq!(
            bracket_pair("(\")\")", &tokens, 1).unwrap().partner,
            Some(4..5)
        );
    }
}
