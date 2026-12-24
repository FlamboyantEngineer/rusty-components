//! HTML and plain text from a document (RC-RICH-TEXT-EDITOR-10), as ui-components'
//! `serializeRichTextHtml` and `serializeRichTextText` write them with the default schema. They
//! read the document's JSON, which the schema already accepted, so they need no engine.

use crate::common::part::slice_part;
use crate::common::sort::OrderOnce as _;
use serde_json::Value;

/// The marks in the order they nest, outermost first (the default schema's order): a link wraps
/// bold text, which wraps italic text.
const MARK_ORDER: [&str; 6] = ["link", "bold", "italic", "underline", "strike", "code"];

fn escape_text(text: &str, out: &mut String) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
}

fn escape_attribute(value: &str, out: &mut String) {
    for character in value.chars() {
        match character {
            '"' => out.push_str("&quot;"),
            other => escape_text(other.encode_utf8(&mut [0; 4]), out),
        }
    }
}

/// An open tag with its attributes; those without a value are left out.
fn open(out: &mut String, name: &str, attributes: &[(&str, Option<String>)]) {
    out.push('<');
    out.push_str(name);
    for (key, value) in attributes {
        if let Some(value) = value {
            crate::common::append(out, format_args!(" {key}=\""));
            escape_attribute(value, out);
            out.push('"');
        }
    }
    out.push('>');
}

fn close(out: &mut String, name: &str) {
    crate::common::append(out, format_args!("</{name}>"));
}

fn children(node: &Value) -> &[Value] {
    node["content"].as_array().map_or(&[], Vec::as_slice)
}

fn kind(node: &Value) -> &str {
    node["type"].as_str().unwrap_or_default()
}

/// The attribute `name` of a node or mark, null when it has none.
fn attr<'v>(node: &'v Value, name: &str) -> &'v Value {
    static NULL: Value = Value::Null;
    node.get("attrs")
        .and_then(|attrs| attrs.get(name))
        .unwrap_or(&NULL)
}

/// An attribute as text, as JavaScript's `String()` writes it.
fn attr_text(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other @ (Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_)) => {
            Some(other.to_string())
        }
    }
}

/// A node's marks, outermost first.
fn marks(node: &Value) -> Vec<&Value> {
    let mut marks: Vec<&Value> = node["marks"]
        .as_array()
        .map_or_else(Vec::new, |marks| marks.iter().collect());
    marks.order_by_key(|mark| {
        MARK_ORDER
            .iter()
            .position(|name| *name == kind(mark))
            .unwrap_or(MARK_ORDER.len())
    });
    marks
}

/// Two marks are the same when their types and attributes are.
fn same_mark(a: &Value, b: &Value) -> bool {
    let attrs = |mark: &Value| match &mark["attrs"] {
        Value::Object(map) => map
            .iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect::<std::collections::BTreeMap<_, _>>(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Array(_) => {
            std::collections::BTreeMap::new()
        }
    };
    kind(a) == kind(b) && attrs(a) == attrs(b)
}

/// The tag a mark renders, with its attributes: the link keeps a safe `href` and its `title`
/// only, and opens in the same tab.
fn mark_tag(mark: &Value) -> (&'static str, Vec<(&'static str, Option<String>)>) {
    match kind(mark) {
        "link" => {
            let href = attr_text(attr(mark, "href")).filter(|href| {
                crate::safe_url::is_safe_url(href, &crate::safe_url::DEFAULT_URL_SCHEMES)
            });
            let title = attr_text(attr(mark, "title"));
            ("a", vec![("href", href), ("title", title)])
        }
        "bold" => ("strong", Vec::new()),
        "italic" => ("em", Vec::new()),
        "underline" => ("u", Vec::new()),
        "strike" => ("s", Vec::new()),
        "code" => ("code", Vec::new()),
        _ => ("span", Vec::new()),
    }
}

/// A text block's inline content, with runs of shared marks kept in one element.
fn inline(node: &Value, out: &mut String) {
    let mut active: Vec<(&Value, &'static str)> = Vec::new();
    for child in children(node) {
        let own = marks(child);
        let keep = active
            .iter()
            .zip(&own)
            .take_while(|((mark, _), next)| same_mark(mark, next))
            .count();
        for (_, tag) in active.drain(keep..).rev() {
            close(out, tag);
        }
        for mark in slice_part(&own, keep..) {
            let (tag, attributes) = mark_tag(mark);
            open(out, tag, &attributes);
            active.push((mark, tag));
        }
        match kind(child) {
            "text" => escape_text(child["text"].as_str().unwrap_or_default(), out),
            "hardBreak" => out.push_str("<br>"),
            _ => {}
        }
    }
    for (_, tag) in active.into_iter().rev() {
        close(out, tag);
    }
}

fn wrap(node: &Value, out: &mut String, tag: &str, attributes: &[(&str, Option<String>)]) {
    open(out, tag, attributes);
    blocks(node, out);
    close(out, tag);
}

fn blocks(node: &Value, out: &mut String) {
    for child in children(node) {
        block(child, out);
    }
}

fn block(node: &Value, out: &mut String) {
    match kind(node) {
        "paragraph" => {
            out.push_str("<p>");
            inline(node, out);
            out.push_str("</p>");
        }
        "heading" => {
            let level = attr(node, "level").as_u64().unwrap_or(1).clamp(1, 3);
            crate::common::append(out, format_args!("<h{level}>"));
            inline(node, out);
            crate::common::append(out, format_args!("</h{level}>"));
        }
        "codeBlock" => {
            out.push_str("<pre><code>");
            inline(node, out);
            out.push_str("</code></pre>");
        }
        "horizontalRule" => out.push_str("<hr>"),
        "blockquote" => wrap(node, out, "blockquote", &[]),
        "bulletList" => wrap(node, out, "ul", &[]),
        "orderedList" => {
            let start = attr(node, "start")
                .as_i64()
                .filter(|start| *start != 1)
                .map(|start| start.to_string());
            wrap(node, out, "ol", &[("start", start)]);
        }
        "listItem" => wrap(node, out, "li", &[]),
        "taskList" => wrap(
            node,
            out,
            "ul",
            &[("data-type", Some("taskList".to_owned()))],
        ),
        "taskItem" => {
            let checked = attr(node, "checked").as_bool() == Some(true);
            open(
                out,
                "li",
                &[
                    ("data-type", Some("taskItem".to_owned())),
                    ("data-checked", Some(checked.to_string())),
                ],
            );
            out.push_str("<label>");
            open(
                out,
                "input",
                &[
                    ("type", Some("checkbox".to_owned())),
                    ("disabled", Some(String::new())),
                    ("checked", checked.then(String::new)),
                ],
            );
            out.push_str("</label>");
            wrap(node, out, "div", &[]);
            out.push_str("</li>");
        }
        _ => blocks(node, out),
    }
}

/// The document as HTML (RC-RICH-TEXT-EDITOR-10.1).
pub(super) fn html(doc: &Value) -> String {
    let mut out = String::new();
    blocks(doc, &mut out);
    out
}

/// The document's text: one line per text block, and a line break for each hard break
/// (RC-RICH-TEXT-EDITOR-10.2).
pub(super) fn text(doc: &Value) -> String {
    fn collect(node: &Value, lines: &mut Vec<String>) {
        let textual = matches!(kind(node), "paragraph" | "heading" | "codeBlock");
        if textual {
            let mut line = String::new();
            for child in children(node) {
                match kind(child) {
                    "text" => line.push_str(child["text"].as_str().unwrap_or_default()),
                    "hardBreak" => line.push('\n'),
                    _ => {}
                }
            }
            lines.push(line);
            return;
        }
        for child in children(node) {
            collect(child, lines);
        }
    }
    let mut lines = Vec::new();
    collect(doc, &mut lines);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // RC-RICH-TEXT-EDITOR-10.1: escaping, and a link stays whole whatever its address holds.
    #[test]
    fn text_and_attributes_are_escaped() {
        let doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [
            { "type": "text", "text": "a < b & \"c\"" },
            { "type": "text", "text": "go", "marks": [
                { "type": "link", "attrs": { "href": "https://example.com/?a=1&b=\"2\"", "title": "<x>" } },
            ]},
            { "type": "text", "text": "bad", "marks": [
                { "type": "link", "attrs": { "href": "javascript:alert(1)" } },
            ]},
        ]}]});
        assert_eq!(
            html(&doc),
            "<p>a &lt; b &amp; \"c\"<a href=\"https://example.com/?a=1&amp;b=&quot;2&quot;\" \
             title=\"&lt;x&gt;\">go</a><a>bad</a></p>"
        );
    }
}
