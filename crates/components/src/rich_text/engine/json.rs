//! The document as ProseMirror JSON, as ui-components' editor reads and writes it
//! (RC-RICH-TEXT-EDITOR-1.3): canvist reads and writes the same shape, but keeps its own block
//! ids in `attrs.id`, which the value leaves out.

use std::sync::Arc;

use canvist::model::{Document, Schema};
use serde_json::{Map, Value};

use super::RichTextError;

/// canvist's attribute for its block ids.
const ID: &str = "id";

/// Reads `json` with `schema`. Blocks get fresh canvist ids.
pub(super) fn read(schema: &Arc<Schema>, json: &Value) -> Result<Document, RichTextError> {
    Document::from_json(Arc::clone(schema), 1, json).map_err(|error| RichTextError::new(&error))
}

/// Writes `doc` as ui-components' editor writes its value: no block ids, no empty `attrs` and no
/// attribute ui-components' schema lacks (a code block's `language` while it has none).
pub(super) fn write(doc: &Document) -> Value {
    let mut json = doc.to_json();
    clean(&mut json);
    json
}

fn clean(node: &mut Value) {
    let Value::Object(object) = node else {
        return;
    };
    if let Some(Value::Object(attrs)) = object.get_mut("attrs") {
        attrs.remove(ID);
        if object.get("type").and_then(Value::as_str) == Some("codeBlock")
            && let Some(Value::Object(attrs)) = object.get_mut("attrs")
            && attrs.get("language").is_some_and(Value::is_null)
        {
            attrs.remove("language");
        }
    }
    if object
        .get("attrs")
        .is_some_and(|attrs| attrs.as_object().is_some_and(Map::is_empty))
    {
        object.remove("attrs");
    }
    if let Some(Value::Array(content)) = object.get_mut("content") {
        content.iter_mut().for_each(clean);
    }
}

/// Whether a document holds nothing but structure: whitespace-only text, line breaks and empty
/// paragraphs, lists, quotes or code blocks. Any other leaf, such as a divider, is content
/// (RC-RICH-TEXT-EDITOR-4.1).
pub(crate) fn is_empty_document(json: &Value) -> bool {
    fn structural(node: &Value) -> bool {
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
        match kind {
            "text" => node
                .get("text")
                .and_then(Value::as_str)
                .is_none_or(|text| text.trim().is_empty()),
            "hardBreak" => true,
            "doc" | "paragraph" | "heading" | "blockquote" | "codeBlock" | "bulletList"
            | "orderedList" | "listItem" | "taskList" | "taskItem" => node
                .get("content")
                .and_then(Value::as_array)
                .is_none_or(|content| content.iter().all(structural)),
            _ => false,
        }
    }
    structural(json)
}
