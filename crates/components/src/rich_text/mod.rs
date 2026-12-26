//! Rich text editor (`specs/RICH-TEXT-EDITOR.md`, after ui-components' `RichTextEditor`): a field
//! for formatted text whose value is the document as ProseMirror JSON, edited on the canvist
//! engine and drawn with egui.

mod access;
mod block_handle;
mod command;
mod controller;
mod editor;
mod engine;
mod export;
mod format_toolbar;
mod insert_menu;
mod view;

use std::sync::Arc;

use serde_json::Value;

pub use block_handle::BlockHandle;
pub use command::{
    BlockDirection, FormatItem, RichTextCommand, block_items, history_items, mark_items, wrap_items,
};
pub use controller::RichTextController;
pub use editor::{RichTextEditor, RichTextEditorResponse};
pub use engine::RichTextError;
pub use format_toolbar::{FormatToolbar, SelectionToolbar};
pub use insert_menu::{
    InsertMenu, InsertMenuButton, InsertMenuItem, insert_items, match_insert_items,
};

/// A rich text document: ProseMirror JSON (`{ "type": "doc", "content": [...] }` with nodes of
/// `type`, `attrs`, `content`, `text` and `marks`), as ui-components' `RichTextDocument` is
/// (RC-RICH-TEXT-EDITOR-1.3). It is shared, so cloning it is cheap, and two documents compare
/// equal at once when they are the same value.
#[derive(Clone, Debug)]
pub struct RichTextDocument(Arc<Value>);

impl RichTextDocument {
    /// The empty document: one empty paragraph, the field's empty value.
    pub fn empty() -> Self {
        Self(Arc::new(engine::empty_json()))
    }

    /// Reads `json`, checking it against the editor's schema (RC-RICH-TEXT-EDITOR-2.1).
    ///
    /// # Errors
    ///
    /// When the schema cannot read it: a root that is not a `doc`, a type the schema lacks, or
    /// content in a place the schema refuses.
    pub fn from_json(json: Value) -> Result<Self, RichTextError> {
        engine::check(&json)?;
        Ok(Self(Arc::new(json)))
    }

    /// The document as JSON.
    pub fn json(&self) -> &Value {
        &self.0
    }

    /// Whether the document holds nothing but structure: whitespace-only text, line breaks and
    /// empty paragraphs, lists, quotes or code blocks (RC-RICH-TEXT-EDITOR-4.1).
    pub fn is_empty(&self) -> bool {
        engine::is_empty_document(&self.0)
    }

    /// The document as HTML, as each node and mark renders itself (RC-RICH-TEXT-EDITOR-10.1):
    /// runs of shared marks in one element, text and attribute values escaped, links keeping a
    /// safe `href` and their `title` only. ui-components' `serializeRichTextHtml`.
    pub fn to_html(&self) -> String {
        export::html(&self.0)
    }

    /// The document's text: one line per text block and a line break for each hard break
    /// (RC-RICH-TEXT-EDITOR-10.2). ui-components' `serializeRichTextText`.
    pub fn to_text(&self) -> String {
        export::text(&self.0)
    }

    /// Whether `self` and `other` are the same value, without comparing their content.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    fn from_engine(json: Value) -> Self {
        Self(Arc::new(json))
    }
}

impl Default for RichTextDocument {
    fn default() -> Self {
        Self::empty()
    }
}

impl PartialEq for RichTextDocument {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other) || self.0 == other.0
    }
}
