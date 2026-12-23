//! The slash query and its edits (RC-RICH-TEXT-EDITOR-8.1, 8.2): ui-components'
//! `use-slash-menu.ts` (finding the query) and `slash-commands.ts` (one edit that removes it
//! and runs the chosen command).

use canvist::core::{CommandResult, EditKind, EditorState};
use canvist::model::{BlockId, Point, Selection};

use super::commands;
use crate::rich_text::RichTextCommand;

/// A `/` typed at the start of a text block or after white space, and the query typed after it
/// up to the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SlashQuery {
    pub block: BlockId,
    /// The slash's byte offset.
    pub from: u32,
    /// The caret's byte offset.
    pub to: u32,
    /// What follows the slash.
    pub query: String,
}

/// The slash query at the caret: none in a code block or inline code, or once white space
/// follows the slash.
pub(super) fn find(state: &EditorState) -> Option<SlashQuery> {
    if state.composition().is_some() {
        return None;
    }
    let caret = state.selection().as_caret()?;
    let doc = state.doc();
    let schema = doc.schema();
    let block = doc.block(caret.block)?;
    if &*schema.block(block.kind()).name == "codeBlock" {
        return None;
    }
    let inline = doc.inline(caret.block)?;
    let before = inline.as_str().get(..caret.offset as usize)?;
    let slash = before.rfind('/')?;
    let query = before.get(slash + 1..).unwrap_or_default();
    if query.chars().any(char::is_whitespace) {
        return None;
    }
    if before
        .get(..slash)
        .unwrap_or_default()
        .chars()
        .next_back()
        .is_some_and(|previous| !previous.is_whitespace())
    {
        return None;
    }
    let from = u32::try_from(slash).ok()?;
    let code = schema.mark_type("code");
    let in_code = inline.runs().any(|run| {
        run.range.start <= from
            && from < run.range.end
            && code.is_some_and(|code| run.marks.get(code).is_some())
    });
    if in_code {
        return None;
    }
    Some(SlashQuery {
        block: caret.block,
        from,
        to: caret.offset,
        query: query.to_owned(),
    })
}

/// Removes the slash and its query, leaving the caret where the slash stood.
fn remove(state: &mut EditorState, slash: &SlashQuery) -> CommandResult {
    let block = slash.block;
    let range = slash.from..slash.to;
    state.change(EditKind::Structure, |tr| {
        tr.delete_text(block, range)?;
        tr.set_selection(Selection::caret(Point::new(block, slash.from)));
        Ok(true)
    })
}

/// A block type already in effect is still a choice, such as Text in a paragraph: choosing it
/// only removes the query.
fn is_current(state: &EditorState, command: &RichTextCommand) -> bool {
    matches!(command, RichTextCommand::SetBlock { .. }) && commands::is_active(state, command)
}

/// Whether `command` could run at the caret once the query is removed.
pub(super) fn can_run(state: &EditorState, command: &RichTextCommand) -> bool {
    if matches!(command, RichTextCommand::Undo | RichTextCommand::Redo) {
        return false;
    }
    let Some(slash) = find(state) else {
        return false;
    };
    let mut preview = state.clone();
    if !matches!(remove(&mut preview, &slash), Ok(Some(_))) {
        return false;
    }
    is_current(&preview, command)
        || commands::apply(&mut preview, command).is_ok_and(|update| update.is_some())
}

/// Removes the query and runs `command` as one edit with an undo step of its own; a refused
/// command leaves the query in place.
pub(super) fn run(state: &mut EditorState, command: &RichTextCommand) -> CommandResult {
    if !can_run(state, command) {
        return Ok(None);
    }
    let Some(slash) = find(state) else {
        return Ok(None);
    };
    let Some(removed) = remove(state, &slash)? else {
        return Ok(None);
    };
    if is_current(state, command) {
        return Ok(Some(removed));
    }
    Ok(Some(match commands::apply(state, command)? {
        Some(ran) => removed.then(ran),
        None => removed,
    }))
}
