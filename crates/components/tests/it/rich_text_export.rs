//! The rich text editor's HTML and plain text export.

use rusty_components::RichTextDocument;
use serde_json::{Value, json};

fn doc(content: Value) -> RichTextDocument {
    let mut root = json!({ "type": "doc" });
    root["content"] = content;
    RichTextDocument::from_json(root).expect("the schema reads it")
}

fn text(text: &str) -> Value {
    json!({ "type": "text", "text": text })
}

fn marked(text: &str, marks: &[&str]) -> Value {
    let marks: Vec<Value> = marks.iter().map(|mark| json!({ "type": mark })).collect();
    json!({ "type": "text", "text": text, "marks": marks })
}

fn sample() -> RichTextDocument {
    doc(json!([
        { "type": "heading", "attrs": { "level": 2 }, "content": [text("Plan")] },
        { "type": "paragraph", "content": [
            text("Sow "),
            marked("early", &["bold"]),
            marked(" peas", &["bold", "italic"]),
            text(" then "),
            { "type": "text", "text": "read", "marks": [
                { "type": "link", "attrs": { "href": "https://example.org/guide", "title": null } },
            ]},
            { "type": "hardBreak" },
            marked("x = 1", &["code"]),
        ]},
        { "type": "orderedList", "attrs": { "start": 3 }, "content": [
            { "type": "listItem", "content": [{ "type": "paragraph", "content": [text("Beans")] }] },
        ]},
        { "type": "taskList", "content": [
            { "type": "taskItem", "attrs": { "checked": true }, "content": [
                { "type": "paragraph", "content": [text("Dig")] },
            ]},
        ]},
        { "type": "blockquote", "content": [{ "type": "paragraph", "content": [text("Quiet")] }] },
        { "type": "horizontalRule" },
        { "type": "codeBlock", "content": [text("a < b")] },
        { "type": "paragraph" },
    ]))
}

// RC-RICH-TEXT-EDITOR-10.1: each node and mark renders its element; runs of shared marks stay in
// one element, an ordered list names a start other than 1, a task item writes its checkbox.
#[test]
fn the_document_exports_as_html() {
    assert_eq!(
        sample().to_html(),
        concat!(
            "<h2>Plan</h2>",
            "<p>Sow <strong>early<em> peas</em></strong> then ",
            "<a href=\"https://example.org/guide\">read</a><br><code>x = 1</code></p>",
            "<ol start=\"3\"><li><p>Beans</p></li></ol>",
            "<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"true\">",
            "<label><input type=\"checkbox\" disabled=\"\" checked=\"\"></label>",
            "<div><p>Dig</p></div></li></ul>",
            "<blockquote><p>Quiet</p></blockquote>",
            "<hr>",
            "<pre><code>a &lt; b</code></pre>",
            "<p></p>",
        )
    );
}

// RC-RICH-TEXT-EDITOR-10.2: one line per text block (empty ones too), a line break for each hard
// break, nothing for a divider.
#[test]
fn the_document_exports_as_text() {
    assert_eq!(
        sample().to_text(),
        "Plan\nSow early peas then read\nx = 1\nBeans\nDig\nQuiet\na < b\n"
    );
}
