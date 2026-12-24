//! The rich text editor lab (`specs/RICH-TEXT-EDITOR.md`).

use egui::Ui;
use rusty_components::{
    BlockHandle, CodeBlock, FormatToolbar, InsertMenu, InsertMenuButton, RichTextDocument,
    RichTextEditor, SelectionToolbar,
};
use serde_json::json;

use crate::section::{caption, section};

/// The rich text editor lab's documents and last events.
#[derive(Debug)]
pub struct RichTextState {
    notes: RichTextDocument,
    review: RichTextDocument,
    empty: RichTextDocument,
    long: RichTextDocument,
    event: Option<String>,
    /// The notes last exported, as HTML and as text.
    exported: Option<(RichTextDocument, String, String)>,
}

impl Default for RichTextState {
    fn default() -> Self {
        Self {
            notes: document(sample()),
            review: document(sample()),
            empty: RichTextDocument::empty(),
            long: document(long_sample()),
            event: None,
            exported: None,
        }
    }
}

fn document(json: serde_json::Value) -> RichTextDocument {
    RichTextDocument::from_json(json).unwrap_or_default()
}

fn text(text: &str) -> serde_json::Value {
    json!({ "type": "text", "text": text })
}

fn marked(text: &str, marks: &[&str]) -> serde_json::Value {
    let marks: Vec<_> = marks.iter().map(|mark| json!({ "type": mark })).collect();
    json!({ "type": "text", "text": text, "marks": marks })
}

fn paragraph(content: &[serde_json::Value]) -> serde_json::Value {
    json!({ "type": "paragraph", "content": content })
}

fn item(kind: &str, content: &str, checked: Option<bool>) -> serde_json::Value {
    let mut node = json!({ "type": kind, "content": [paragraph(&[text(content)])] });
    if let Some(checked) = checked
        && let Some(fields) = node.as_object_mut()
    {
        fields.insert("attrs".to_owned(), json!({ "checked": checked }));
    }
    node
}

/// A short plan with every block and mark.
fn sample() -> serde_json::Value {
    json!({ "type": "doc", "content": [
        { "type": "heading", "attrs": { "level": 1 }, "content": [text("Spring garden plan")] },
        paragraph(&[
            text("Sow the "),
            marked("early peas", &["bold"]),
            text(" as soon as the soil can be worked, and keep the "),
            marked("seed packets", &["italic"]),
            text(" for next year. "),
            marked("Water deeply", &["underline"]),
            text(", not daily; "),
            marked("mulch by hand", &["strike"]),
            text(" spread the "),
            marked("compost", &["code"]),
            text(" first. See the "),
            json!({ "type": "text", "text": "planting guide", "marks": [{ "type": "link", "attrs": { "href": "https://example.org/guide", "title": null } }] }),
            text("."),
        ]),
        { "type": "heading", "attrs": { "level": 2 }, "content": [text("This week")] },
        { "type": "taskList", "content": [
            item("taskItem", "Turn the beds", Some(true)),
            item("taskItem", "Plant the onion sets", Some(false)),
            item("taskItem", "Net the brassicas", Some(false)),
        ]},
        { "type": "heading", "attrs": { "level": 3 }, "content": [text("Order of planting")] },
        { "type": "orderedList", "attrs": { "start": 1 }, "content": [
            item("listItem", "Peas and broad beans", None),
            item("listItem", "Lettuce and radish", None),
            item("listItem", "Beans after the last frost", None),
        ]},
        { "type": "bulletList", "content": [
            item("listItem", "Keep a row free for herbs", None),
            item("listItem", "Label every row", None),
        ]},
        { "type": "blockquote", "content": [paragraph(&[text("The best time to plant was last spring; the next best is today.")])] },
        { "type": "codeBlock", "content": [text("rows = beds * 4\nspacing = 30 cm")] },
        { "type": "horizontalRule" },
        paragraph(&[text("Notes end here."), json!({ "type": "hardBreak" }), text("A line after a hard break.")]),
    ]})
}

/// A long document, for the bounded surface.
fn long_sample() -> serde_json::Value {
    let mut content = Vec::new();
    for chapter in 1..=12 {
        content.push(json!({ "type": "heading", "attrs": { "level": 2 }, "content": [text(&format!("Chapter {chapter}"))] }));
        for paragraph_number in 1..=4 {
            content.push(paragraph(&[text(&format!(
                "Paragraph {paragraph_number} of chapter {chapter}. The path runs along the river, past the mill and over the old stone bridge, then climbs through the beech wood to the ridge, where the view opens over the valley."
            ))]));
        }
    }
    json!({ "type": "doc", "content": content })
}

/// The rich text editor: every block and mark, read-only, disabled, empty and required, and a
/// long document in a bounded surface.
pub fn rich_text_editor(ui: &mut Ui, state: &mut RichTextState) {
    section(
        ui,
        "Editor",
        "Type, select with the pointer or Shift+arrows, and try the shortcuts: Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+Shift+S, Ctrl+E, Ctrl+Alt+1 to 3, Ctrl+Shift+7/8/9, Ctrl+Z. Markdown shortcuts work as you type: '# ', '- ', '1. ', '[ ] ', '> ', '```' and a space, '---', **bold** and *italic*. Tab nests a list item. The toolbar formats the selection; selected text shows a floating toolbar (Alt+F10 moves into it). Tick a task's box. Type / for the insert menu (arrows, Enter, Escape), or use the + button. Hover a block for its handle: drag the grip, or open its menu to turn it into another type, move, duplicate or delete it; Alt+Shift+Up/Down moves the block. Focus leaving the field commits.",
        |ui| {
            let edit = RichTextEditor::new("Notes", &mut state.notes)
                .description("Formatted text, saved when you leave the field.")
                .show_restore_button(true)
                .toolbar(|ui, editor| {
                    FormatToolbar::new().show_with(ui, editor, |ui, editor| {
                        InsertMenuButton::new().show(ui, editor);
                    });
                })
                .chrome(|ui, editor| {
                    SelectionToolbar::new().show(ui, editor);
                    InsertMenu::new().show(ui, editor);
                    BlockHandle::new().show(ui, editor);
                })
                .show(ui);
            if let Some(committed) = edit.committed {
                let blocks = committed
                    .json()
                    .get("content")
                    .and_then(serde_json::Value::as_array)
                    .map_or(0, Vec::len);
                state.event = Some(format!("Committed a document of {blocks} blocks"));
            }
            caption(
                ui,
                state
                    .event
                    .as_deref()
                    .unwrap_or("Edit, then leave the field."),
            );
        },
    );
    section(
        ui,
        "Export",
        "The Notes document as HTML and as plain text, as the export writes them (one line per text block).",
        |ui| {
            if state
                .exported
                .as_ref()
                .is_none_or(|(of, ..)| *of != state.notes)
            {
                let notes = state.notes.clone();
                state.exported = Some((notes, state.notes.to_html(), state.notes.to_text()));
            }
            let Some((_, html, text)) = &state.exported else {
                return;
            };
            CodeBlock::new(html)
                .id_salt("notes-html")
                .title("HTML")
                .language("html")
                .wrap(true)
                .small(true)
                .show(ui);
            ui.add_space(8.0);
            CodeBlock::new(text)
                .id_salt("notes-text")
                .title("Text")
                .wrap(true)
                .small(true)
                .show(ui);
        },
    );
    section(
        ui,
        "Read-only and disabled",
        "Read-only keeps the document focusable and selectable; disabled leaves it out of the tab sequence.",
        |ui| {
            let mut review = state.review.clone();
            RichTextEditor::new("Reviewed notes", &mut review)
                .read_only(true)
                .toolbar(|ui, editor| FormatToolbar::new().show(ui, editor))
                .max_height(160.0)
                .show(ui);
            ui.add_space(8.0);
            RichTextEditor::new("Archived notes", &mut review)
                .enabled(false)
                .max_height(120.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Empty and required",
        "The empty document shows its placeholder; a required field is invalid while empty.",
        |ui| {
            RichTextEditor::new("Summary", &mut state.empty)
                .placeholder("Write a short summary…")
                .required(true)
                .show(ui);
        },
    );
    section(
        ui,
        "Long document",
        "A bounded height scrolls the document inside the field; only the part in view is laid out and drawn.",
        |ui| {
            RichTextEditor::new("Walking guide", &mut state.long)
                .max_height(260.0)
                .show(ui);
        },
    );
}
