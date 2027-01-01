//! Runs the library's commands ([`RichTextCommand`]) on canvist's state, and reports what they
//! would do there: ui-components' `engine-commands.ts` and `insert-commands.ts`.

use std::ops::Range;

use canvist::core::commands::{self, ListType};
use canvist::core::position::ancestors_or_self;
use canvist::core::{CommandResult, EditorState, Update, query};
use canvist::model::{
    Attrs, BlockId, ContentKind, Mark, MarkTypeId, Point, Selection, Value as AttrValue,
};
use serde_json::{Map, Value};

use super::blocks;
use crate::rich_text::RichTextCommand;

/// The lists canvist's `StarterKit` has, with their items, so a list of one kind turns into
/// another instead of nesting.
const LISTS: [(&str, &str); 3] = [
    ("bulletList", "listItem"),
    ("orderedList", "listItem"),
    ("taskList", "taskItem"),
];

fn list_type(state: &EditorState, list: &str, item: &str) -> Option<ListType> {
    let schema = state.schema();
    Some(ListType {
        list: schema.block_type(list)?,
        item: schema.block_type(item)?,
    })
}

fn known_lists(state: &EditorState) -> Vec<ListType> {
    LISTS
        .iter()
        .filter_map(|(list, item)| list_type(state, list, item))
        .collect()
}

/// A JSON value as a canvist attribute value.
fn attr_value(value: &Value) -> AttrValue {
    match value {
        Value::Null => AttrValue::Null,
        Value::Bool(flag) => AttrValue::Bool(*flag),
        Value::Number(number) => number.as_i64().map_or_else(
            || AttrValue::Float(number.as_f64().unwrap_or_default()),
            AttrValue::Int,
        ),
        Value::String(text) => AttrValue::from(text.as_str()),
        Value::Array(items) => AttrValue::from(items.iter().map(attr_value).collect::<Vec<_>>()),
        Value::Object(map) => AttrValue::from(attrs(map)),
    }
}

/// A JSON object as canvist attributes.
pub(super) fn attrs(map: &Map<String, Value>) -> Attrs {
    map.iter().fold(Attrs::new(), |attrs, (key, value)| {
        attrs.with(key, attr_value(value))
    })
}

/// Runs `first`, then `next` on what it left, as one change.
fn then(first: CommandResult, next: impl FnOnce() -> CommandResult) -> CommandResult {
    match first? {
        Some(update) => fold(update, next()),
        None => Ok(None),
    }
}

/// Folds `next` into an update when it applies.
fn fold(update: Update, next: CommandResult) -> CommandResult {
    Ok(Some(match next? {
        Some(next) => update.then(next),
        None => update,
    }))
}

/// Runs `command` on `state` (not undo and redo, which the history runs).
pub(super) fn apply(state: &mut EditorState, command: &RichTextCommand) -> CommandResult {
    match command {
        RichTextCommand::ToggleMark { mark } => match state.schema().mark_type(mark) {
            Some(kind) => commands::toggle_mark(state, &Mark::new(kind)),
            None => Ok(None),
        },
        RichTextCommand::SetBlock { node, attrs: given } => match state.schema().block_type(node) {
            Some(kind) => commands::set_block_type(state, kind, &attrs(given)),
            None => Ok(None),
        },
        RichTextCommand::ToggleWrap { node } => toggle_wrap(state, node),
        RichTextCommand::InsertText { text } => commands::insert_text(state, text),
        RichTextCommand::SetLink { href } => set_link(state, href.as_deref()),
        RichTextCommand::Insert { node, attrs: given } => match state.schema().block_type(node) {
            Some(kind) if state.schema().block(kind).content == ContentKind::Inline => {
                commands::set_block_type(state, kind, &attrs(given))
            }
            Some(kind) => blocks::insert_block(state, kind, &attrs(given)),
            None => Ok(None),
        },
        RichTextCommand::MoveBlock { direction } => blocks::move_block(state, *direction),
        RichTextCommand::DuplicateBlock => blocks::duplicate_block(state),
        RichTextCommand::DeleteBlock => blocks::delete_block(state),
        RichTextCommand::Undo | RichTextCommand::Redo => Ok(None),
    }
}

fn toggle_wrap(state: &mut EditorState, node: &str) -> CommandResult {
    if let Some((list, item)) = LISTS.iter().find(|(list, _)| *list == node) {
        let Some(target) = list_type(state, list, item) else {
            return Ok(None);
        };
        let known = known_lists(state);
        return commands::toggle_list(state, target, &known);
    }
    match state.schema().block_type(node) {
        Some(kind) => commands::toggle_wrap(state, kind, Attrs::new()),
        None => Ok(None),
    }
}

/// The block holding the selection head.
fn head_block(state: &EditorState) -> BlockId {
    match state.selection() {
        Selection::Text { head, .. } => head.block,
        Selection::Blocks { head, .. } => head,
    }
}

/// The name of the nearest list around the selection head, if any.
pub(super) fn list_around(state: &EditorState) -> Option<&'static str> {
    let doc = state.doc();
    ancestors_or_self(doc, head_block(state)).find_map(|block| {
        let name = &*doc.schema().block(doc.block(block)?.kind()).name;
        let (list, _) = LISTS.iter().find(|(list, _)| *list == name)?;
        Some(*list)
    })
}

/// Whether a command's effect already holds at the selection, for a toggle's pressed state and
/// the block type a select shows.
pub(super) fn is_active(state: &EditorState, command: &RichTextCommand) -> bool {
    match command {
        RichTextCommand::ToggleMark { mark } => query::mark_active(state, mark),
        RichTextCommand::SetBlock { node, attrs: given } => state
            .schema()
            .block_type(node)
            .is_some_and(|kind| commands::is_block_active(state, kind, &attrs(given))),
        RichTextCommand::ToggleWrap { node } => {
            if LISTS.iter().any(|(list, _)| list == node) {
                list_around(state) == Some(node.as_str())
            } else {
                query::around(state, node).is_some()
            }
        }
        RichTextCommand::InsertText { .. }
        | RichTextCommand::SetLink { .. }
        | RichTextCommand::Insert { .. }
        | RichTextCommand::Undo
        | RichTextCommand::Redo
        | RichTextCommand::MoveBlock { .. }
        | RichTextCommand::DuplicateBlock
        | RichTextCommand::DeleteBlock => false,
    }
}

/// Whether the schema has the types a command needs.
pub(super) fn supports(state: &EditorState, command: &RichTextCommand) -> bool {
    let schema = state.schema();
    match command {
        RichTextCommand::ToggleMark { mark } => schema.mark_type(mark).is_some(),
        RichTextCommand::SetLink { .. } => schema.mark_type("link").is_some(),
        RichTextCommand::SetBlock { node, .. }
        | RichTextCommand::ToggleWrap { node }
        | RichTextCommand::Insert { node, .. } => schema.block_type(node).is_some(),
        RichTextCommand::InsertText { .. }
        | RichTextCommand::Undo
        | RichTextCommand::Redo
        | RichTextCommand::MoveBlock { .. }
        | RichTextCommand::DuplicateBlock
        | RichTextCommand::DeleteBlock => true,
    }
}

/// The address of the link at the selection, if every selected character (or the caret) has
/// the same one.
pub(super) fn link_at(state: &EditorState) -> Option<String> {
    let caret = state.selection().as_caret();
    if let Some(caret) = caret
        && let Some(kind) = state.schema().mark_type("link")
        && let Some((_, href)) = link_run(state, caret, kind)
    {
        return Some(href);
    }
    query::shared_mark_attr(state, "link", "href").and_then(|href| href.as_str().map(str::to_owned))
}

/// The extent and address of the link around `caret` within its text block: the run of
/// adjacent runs carrying an equal link, so a link whose middle is bold is changed whole. A
/// caret at either edge of the link counts as inside it.
fn link_run(state: &EditorState, caret: Point, kind: MarkTypeId) -> Option<(Range<u32>, String)> {
    let inline = state.doc().inline(caret.block)?;
    let mut links: Vec<(Range<u32>, String)> = Vec::new();
    for run in inline.runs() {
        let Some(href) = run
            .marks
            .get(kind)
            .and_then(|mark| mark.attrs.get("href"))
            .and_then(AttrValue::as_str)
        else {
            continue;
        };
        match links.last_mut() {
            Some((range, current)) if range.end == run.range.start && current == href => {
                range.end = run.range.end;
            }
            _ => links.push((run.range.clone(), href.to_owned())),
        }
    }
    links
        .into_iter()
        .find(|(range, _)| range.start <= caret.offset && caret.offset <= range.end)
}

/// `setLink`: links the selection to `href`; at a caret, changes the link around it or inserts
/// the address as linked text. `None` removes the link from the selection or around the caret.
/// Unsafe addresses (`javascript:`) are refused.
fn set_link(state: &mut EditorState, href: Option<&str>) -> CommandResult {
    let Some(kind) = state.schema().mark_type("link") else {
        return Ok(None);
    };
    if let Some(href) = href
        && (href.trim().is_empty()
            || !crate::safe_url::is_safe_url(href, &crate::safe_url::DEFAULT_URL_SCHEMES))
    {
        return Ok(None);
    }
    let mark = |href: &str| Mark::with_attrs(kind, Attrs::new().with("href", href));
    let Some(caret) = state.selection().as_caret() else {
        return match href {
            Some(href) => commands::set_mark(state, &mark(href)),
            None => commands::unset_mark(state, kind),
        };
    };
    if let Some((range, current)) = link_run(state, caret, kind) {
        // Select the link, change it, and put the caret back; all or nothing, so a change that
        // does not apply leaves the caret where it was. Applying the address the link already
        // has applies, as ui-components' `setLink` dispatches it, and changes nothing.
        let whole = Selection::Text {
            anchor: Point::new(caret.block, range.start),
            head: Point::new(caret.block, range.end),
        };
        let unchanged = href == Some(current.as_str());
        return state.atomic(|state| {
            let selected = commands::set_selection(state, whole);
            let changed = then(selected, || match href {
                Some(_) if unchanged => Ok(None),
                Some(href) => commands::set_mark(state, &mark(href)),
                None => commands::unset_mark(state, kind),
            })?;
            match changed {
                Some(update) if unchanged || update.doc_changed() => fold(
                    update,
                    commands::set_selection(state, Selection::caret(caret)),
                ),
                Some(_) | None => Ok(None),
            }
        });
    }
    let Some(href) = href else {
        return Ok(None);
    };
    // A caret outside any link: insert the address, linked.
    let stored = commands::set_mark(state, &mark(href));
    then(stored, || commands::insert_text(state, href))
}
