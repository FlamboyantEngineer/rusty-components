//! Commands on blocks: inserting a block at the caret, and moving, duplicating and deleting the
//! top-level blocks the selection touches (RC-RICH-TEXT-EDITOR-5.1, 5.5): ui-components'
//! `insert-commands.ts` (`insertNode`) and `block-commands.ts`.

use std::collections::HashMap;
use std::ops::Range;

use canvist::core::position::{ancestors_or_self, parent_of, text_range};
use canvist::core::{CommandResult, EditKind, EditorError, EditorState, EditorTransaction};
use canvist::model::{
    Attrs, BlockId, BlockTree, BlockTypeId, ContentKind, Document, Point, Selection, TreeContent,
};

use crate::rich_text::BlockDirection;

/// The top-level block holding `id`.
fn top_of(doc: &Document, id: BlockId) -> BlockId {
    ancestors_or_self(doc, id).last().unwrap_or(id)
}

/// The blocks at either end of `selection`.
fn ends(selection: Selection) -> (BlockId, BlockId) {
    match selection {
        Selection::Text { anchor, head } => (anchor.block, head.block),
        Selection::Blocks { anchor, head } => (anchor, head),
    }
}

/// The indices of the top-level blocks the selection touches.
pub(super) fn top_blocks(state: &EditorState) -> Option<Range<usize>> {
    let doc = state.doc();
    let (anchor, head) = ends(state.selection());
    let first = doc.index_in_parent(top_of(doc, anchor))?;
    let last = doc.index_in_parent(top_of(doc, head))?;
    Some(first.min(last)..first.max(last) + 1)
}

/// The type's default attributes with `given` over them.
fn with_defaults(doc: &Document, kind: BlockTypeId, given: &Attrs) -> Attrs {
    let mut attrs = doc.schema().block(kind).attrs.clone();
    for (key, value) in given.iter() {
        attrs.set(key, value.clone());
    }
    attrs
}

/// An empty block of `kind`, with a fresh id.
fn fresh_block(
    tr: &mut EditorTransaction<'_>,
    kind: BlockTypeId,
    attrs: Attrs,
) -> Result<BlockTree, EditorError> {
    let id = tr.allocate_id()?;
    let content = match tr.doc().schema().block(kind).content {
        ContentKind::Inline => TreeContent::Inline(canvist::model::InlineText::new()),
        ContentKind::Blocks(_) => TreeContent::Blocks(Vec::new()),
        ContentKind::Leaf => TreeContent::Leaf,
    };
    Ok(BlockTree {
        id,
        kind,
        attrs,
        content,
    })
}

/// `tree` with fresh ids throughout, recording each old id's new one in `ids`.
fn fresh_ids(
    tr: &mut EditorTransaction<'_>,
    tree: BlockTree,
    ids: &mut HashMap<BlockId, BlockId>,
) -> Result<BlockTree, EditorError> {
    let id = tr.allocate_id()?;
    ids.insert(tree.id, id);
    let content = match tree.content {
        TreeContent::Blocks(children) => TreeContent::Blocks(
            children
                .into_iter()
                .map(|child| fresh_ids(tr, child, ids))
                .collect::<Result<_, _>>()?,
        ),
        other @ (TreeContent::Inline(_) | TreeContent::Leaf) => other,
    };
    Ok(BlockTree {
        id,
        content,
        ..tree
    })
}

/// The caret at the start of `id`'s first text block, or `id` selected when it holds no text
/// (a divider).
pub(super) fn start_in(doc: &Document, id: BlockId) -> Selection {
    let mut block = id;
    loop {
        if doc.inline(block).is_some() {
            return Selection::caret(Point::new(block, 0));
        }
        match doc.children(Some(block)).first() {
            Some(&child) => block = child,
            None => return Selection::block(id),
        }
    }
}

/// The caret at the end of `id`'s last text block, or `id` selected when it holds no text.
fn end_in(doc: &Document, id: BlockId) -> Selection {
    let mut block = id;
    loop {
        if let Some(inline) = doc.inline(block) {
            return Selection::caret(Point::new(block, inline.len()));
        }
        match doc.children(Some(block)).last() {
            Some(&child) => block = child,
            None => return Selection::block(id),
        }
    }
}

/// `insertNode` for a block type that holds no text (a divider): in place of the empty text
/// block at the caret, else after it, the caret going into the text block after the new block,
/// which is added when none follows.
pub(super) fn insert_block(
    state: &mut EditorState,
    kind: BlockTypeId,
    given: &Attrs,
) -> CommandResult {
    let doc = state.doc();
    let Some(range) = text_range(doc, state.selection()) else {
        return Ok(None);
    };
    let block = range.from.block;
    let Some(inline) = doc.inline(block) else {
        return Ok(None);
    };
    let parent = parent_of(doc, block);
    let schema = doc.schema();
    let parent_kind = parent
        .and_then(|id| doc.block(id))
        .map(canvist::model::Block::kind);
    if !schema.allows_child(parent_kind, kind) {
        return Ok(None);
    }
    let empty = inline.is_empty();
    let Some(index) = doc.index_in_parent(block) else {
        return Ok(None);
    };
    let attrs = with_defaults(doc, kind, given);
    let leaf = schema.block(kind).content == ContentKind::Leaf;
    // The text block the caret goes to: the next sibling when it holds text, else a new one of
    // the type Enter would make there.
    let slot = if empty { index } else { index + 1 };
    let after = doc.children(parent).get(slot + usize::from(empty)).copied();
    let follows = after.filter(|&next| doc.inline(next).is_some());
    let filler = match parent_kind {
        None => Some(schema.default_text_block()),
        Some(kind) => match &schema.block(kind).content {
            ContentKind::Blocks(allowed) => allowed
                .iter()
                .copied()
                .find(|&child| schema.block(child).content == ContentKind::Inline),
            ContentKind::Inline | ContentKind::Leaf => None,
        },
    };
    state.change(EditKind::Structure, |tr| {
        let node = fresh_block(tr, kind, attrs)?;
        let node_id = node.id;
        if empty {
            tr.remove_blocks(parent, index, 1)?;
        }
        tr.insert_blocks(parent, slot, vec![node])?;
        if !leaf {
            tr.set_selection(start_in(tr.doc(), node_id));
            return Ok(true);
        }
        let caret = match (follows, filler) {
            (Some(next), _) => Point::new(next, 0),
            (None, Some(filler)) => {
                let attrs = with_defaults(tr.doc(), filler, &Attrs::new());
                let text = fresh_block(tr, filler, attrs)?;
                let id = text.id;
                tr.insert_blocks(parent, slot + 1, vec![text])?;
                Point::new(id, 0)
            }
            (None, None) => {
                tr.set_selection(Selection::block(node_id));
                return Ok(true);
            }
        };
        tr.set_selection(Selection::caret(caret));
        Ok(true)
    })
}

/// Where an end of the selection stands: the child of each block on the way down to it, and its
/// offset in the text there.
fn path_to(doc: &Document, point: Point) -> Option<(Vec<usize>, Point)> {
    let mut path = ancestors_or_self(doc, point.block)
        .map(|id| doc.index_in_parent(id))
        .collect::<Option<Vec<usize>>>()?;
    path.reverse();
    Some((path, point))
}

/// The text block `path` leads to.
fn text_at(doc: &Document, path: &[usize]) -> Option<BlockId> {
    let mut at = None;
    for &index in path {
        at = Some(*doc.children(at).get(index)?);
    }
    at.filter(|&id| doc.inline(id).is_some())
}

/// `offset` in `old`, kept before or after the part of `new` that differs from it.
fn offset_after(old: &str, new: &str, offset: usize) -> usize {
    let prefix = (old.char_indices().zip(new.chars()))
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((at, _), _)| at);
    if offset <= prefix {
        return offset;
    }
    let tail = old.len().saturating_sub(offset);
    let suffix: usize = (old.chars().rev().zip(new.chars().rev()))
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    if tail <= suffix && new.len() - tail >= prefix {
        new.len() - tail
    } else {
        prefix
    }
}

/// Puts `trees` in place of the top-level blocks in `range`, as a document changed from outside
/// does. The selection stays in the other blocks, and in a text that stands where the one it was
/// in stood, before or after what changed there.
pub(super) fn replace_blocks(
    state: &mut EditorState,
    range: Range<usize>,
    trees: Vec<BlockTree>,
) -> CommandResult {
    if range.is_empty() && trees.is_empty() {
        return Ok(None);
    }
    let doc = state.doc();
    let keeps_places = range.len() == trees.len();
    let selection = state.selection();
    let ends = match selection {
        Selection::Text { anchor, head } if keeps_places => {
            let end = |point: Point| {
                let (path, point) = path_to(doc, point)?;
                let text = doc.inline(point.block)?.as_str().to_owned();
                Some((path, point, text))
            };
            end(anchor).zip(end(head))
        }
        Selection::Text { .. } | Selection::Blocks { .. } => None,
    };
    state.change(EditKind::Structure, |tr| {
        let count = range.len();
        let fresh = trees
            .into_iter()
            .map(|tree| fresh_ids(tr, tree, &mut HashMap::new()))
            .collect::<Result<Vec<_>, _>>()?;
        tr.insert_blocks(None, range.end, fresh)?;
        tr.remove_blocks(None, range.start, count)?;
        if let Some((anchor, head)) = ends {
            let doc = tr.doc();
            let place = |(path, point, old): &(Vec<usize>, Point, String)| {
                let block = text_at(doc, path)?;
                let new = doc.inline(block)?.as_str();
                let offset = offset_after(old, new, point.offset as usize);
                Some(Point::new(block, u32::try_from(offset).ok()?))
            };
            if let Some((anchor, head)) = place(&anchor).zip(place(&head)) {
                tr.set_selection(Selection::Text { anchor, head });
            }
        }
        Ok(true)
    })
}

/// `moveBlock`: swaps the selected top-level blocks with the block before or after them; the
/// selection stays in them.
pub(super) fn move_block(state: &mut EditorState, direction: BlockDirection) -> CommandResult {
    let Some(range) = top_blocks(state) else {
        return Ok(None);
    };
    let count = state.doc().children(None).len();
    let to = match direction {
        BlockDirection::Up if range.start > 0 => range.start - 1,
        BlockDirection::Down if range.end < count => range.start + 1,
        BlockDirection::Up | BlockDirection::Down => return Ok(None),
    };
    let selection = state.selection();
    state.change(EditKind::Structure, |tr| {
        tr.move_blocks((None, range.start, range.len()), (None, to))?;
        tr.set_selection(selection);
        Ok(true)
    })
}

/// `duplicateBlock`: inserts a copy of the selected top-level blocks after them and moves the
/// selection into the copy.
pub(super) fn duplicate_block(state: &mut EditorState) -> CommandResult {
    let Some(range) = top_blocks(state) else {
        return Ok(None);
    };
    let doc = state.doc();
    let trees: Vec<BlockTree> = doc
        .children(None)
        .get(range.clone())
        .unwrap_or_default()
        .iter()
        .filter_map(|&id| doc.tree(id))
        .collect();
    let selection = state.selection();
    state.change(EditKind::Structure, |tr| {
        let mut ids = HashMap::new();
        let copies = trees
            .into_iter()
            .map(|tree| fresh_ids(tr, tree, &mut ids))
            .collect::<Result<Vec<_>, _>>()?;
        tr.insert_blocks(None, range.end, copies)?;
        let map = |id: BlockId| ids.get(&id).copied().unwrap_or(id);
        tr.set_selection(match selection {
            Selection::Text { anchor, head } => Selection::Text {
                anchor: Point::new(map(anchor.block), anchor.offset),
                head: Point::new(map(head.block), head.offset),
            },
            Selection::Blocks { anchor, head } => Selection::Blocks {
                anchor: map(anchor),
                head: map(head),
            },
        });
        Ok(true)
    })
}

/// `deleteBlock`: removes the selected top-level blocks; when they are the whole document, an
/// empty paragraph takes their place. The caret goes to the start of the block after them, or
/// the end of the one before.
pub(super) fn delete_block(state: &mut EditorState) -> CommandResult {
    let Some(range) = top_blocks(state) else {
        return Ok(None);
    };
    let count = state.doc().children(None).len();
    let whole = range.start == 0 && range.end == count;
    let paragraph = state.schema().default_text_block();
    state.change(EditKind::Structure, |tr| {
        tr.remove_blocks(None, range.start, range.len())?;
        if whole {
            let attrs = with_defaults(tr.doc(), paragraph, &Attrs::new());
            let filler = fresh_block(tr, paragraph, attrs)?;
            let id = filler.id;
            tr.insert_blocks(None, 0, vec![filler])?;
            tr.set_selection(Selection::caret(Point::new(id, 0)));
            return Ok(true);
        }
        let doc = tr.doc();
        let children = doc.children(None);
        let selection = match children.get(range.start) {
            Some(&next) => start_in(doc, next),
            None => match range.start.checked_sub(1).and_then(|at| children.get(at)) {
                Some(&last) => end_in(doc, last),
                None => return Ok(false),
            },
        };
        tr.set_selection(selection);
        Ok(true)
    })
}

/// Moves top-level block `id` into the gap before the top-level block at `gap` (or after the
/// last), never into a list or quote, and selects it. Refused when it would stay in place.
pub(super) fn drop_block(state: &mut EditorState, id: BlockId, gap: usize) -> CommandResult {
    let doc = state.doc();
    let Some(index) = doc.children(None).iter().position(|&child| child == id) else {
        return Ok(None);
    };
    if gap == index || gap == index + 1 || gap > doc.children(None).len() {
        return Ok(None);
    }
    let to = if gap > index { gap - 1 } else { gap };
    let selection = if doc.inline(id).is_some() || !doc.children(Some(id)).is_empty() {
        let (start, end) = (start_in(doc, id), end_in(doc, id));
        match (start, end) {
            (Selection::Text { anchor, .. }, Selection::Text { head, .. }) => {
                Selection::Text { anchor, head }
            }
            _ => Selection::block(id),
        }
    } else {
        Selection::block(id)
    };
    state.change(EditKind::Structure, |tr| {
        tr.move_blocks((None, index, 1), (None, to))?;
        tr.set_selection(selection);
        Ok(true)
    })
}
