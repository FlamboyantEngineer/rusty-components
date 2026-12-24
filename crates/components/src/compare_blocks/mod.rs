//! Aligns the blocks of two rich documents: a block-level redline (`specs/REDLINE-COMPARE.md`,
//! after ui-components' `compareBlocks`).

mod likeness;
mod pairing;

use std::collections::HashMap;

use crate::common::part::slice_part;
use crate::common::sort::OrderOnce as _;
use crate::diff::{DiffKind, DiffWork, WordDiffHunk, diff_sequences, diff_words};
use pairing::{MAX_PAIRING_WORK, pair_similar};

/// The kind of a document block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DocumentBlockType {
    #[default]
    /// A paragraph.
    Paragraph,
    /// A heading.
    Heading,
    /// A list item.
    ListItem,
    /// A quote.
    Quote,
    /// A code block.
    Code,
}

/// The kind of an inline mark on a run of a block's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DocumentMarkType {
    /// Bold text.
    Bold,
    /// Italic text.
    Italic,
    /// Underlined text.
    Underline,
    /// Struck-through text.
    Strike,
    /// Inline code.
    Code,
    /// A link to `href`.
    Link,
}

/// An inline mark over the text from `start` up to `end`: byte offsets into the block's text,
/// `end` excluded.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DocumentMark {
    /// The mark's kind.
    pub kind: DocumentMarkType,
    /// The first byte the mark covers.
    pub start: usize,
    /// The byte after the last one the mark covers.
    pub end: usize,
    /// The destination of a `Link` mark.
    pub href: Option<String>,
}

impl DocumentMark {
    /// A mark of `kind` over `start..end`.
    pub fn new(kind: DocumentMarkType, start: usize, end: usize) -> Self {
        Self {
            kind,
            start,
            end,
            href: None,
        }
    }

    /// A link to `href` over `start..end`.
    pub fn link(start: usize, end: usize, href: impl Into<String>) -> Self {
        Self {
            href: Some(href.into()),
            ..Self::new(DocumentMarkType::Link, start, end)
        }
    }
}

/// Identifies a block in both documents. Numeric and text ids are distinct.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BlockId {
    /// A numeric id.
    Number(i64),
    /// A text id.
    Text(String),
}

impl From<i64> for BlockId {
    fn from(id: i64) -> Self {
        Self::Number(id)
    }
}

impl From<&str> for BlockId {
    fn from(id: &str) -> Self {
        Self::Text(id.to_owned())
    }
}

impl From<String> for BlockId {
    fn from(id: String) -> Self {
        Self::Text(id)
    }
}

/// One block of a rich document: a paragraph, a heading, a list item, a quote or a code block.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DocumentBlock {
    /// Identifies the block in both documents; unique within each. Without it, text matches
    /// blocks.
    pub id: Option<BlockId>,
    /// The block's kind.
    pub kind: DocumentBlockType,
    /// A heading's level, or a list item's nesting depth, from 1.
    pub level: Option<u32>,
    /// The block's text.
    pub text: String,
    /// Inline marks over the text.
    pub marks: Vec<DocumentMark>,
}

impl DocumentBlock {
    /// A block of `kind` holding `text`.
    pub fn new(kind: DocumentBlockType, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            ..Self::default()
        }
    }

    /// A paragraph.
    pub fn paragraph(text: impl Into<String>) -> Self {
        Self::new(DocumentBlockType::Paragraph, text)
    }

    /// A heading of `level`, from 1.
    pub fn heading(level: u32, text: impl Into<String>) -> Self {
        Self::new(DocumentBlockType::Heading, text).level(level)
    }

    /// A list item at depth `level`, from 1.
    pub fn list_item(level: u32, text: impl Into<String>) -> Self {
        Self::new(DocumentBlockType::ListItem, text).level(level)
    }

    /// A quote.
    pub fn quote(text: impl Into<String>) -> Self {
        Self::new(DocumentBlockType::Quote, text)
    }

    /// A code block.
    pub fn code(text: impl Into<String>) -> Self {
        Self::new(DocumentBlockType::Code, text)
    }

    /// Sets the block's id.
    #[must_use]
    pub fn id(mut self, id: impl Into<BlockId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Sets the heading level or list depth.
    #[must_use]
    pub fn level(mut self, level: u32) -> Self {
        self.level = Some(level);
        self
    }

    /// Adds an inline mark.
    #[must_use]
    pub fn mark(mut self, mark: DocumentMark) -> Self {
        self.marks.push(mark);
        self
    }
}

/// How an aligned row differs between the old and the new document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockChange {
    /// Both documents hold the block as it was.
    Unchanged,
    /// Both hold the block, its text, kind or marks changed.
    Changed,
    /// Only the new document holds the block.
    Added,
    /// Only the old document holds the block.
    Removed,
    /// The block moved elsewhere.
    Moved,
}

/// Which position of a moved block a row stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockMove {
    /// Its old position.
    From,
    /// Its new position.
    To,
}

/// How many blocks were added, removed, changed and moved; a moved block counts once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockChangeCounts {
    /// Blocks added.
    pub added: usize,
    /// Blocks removed.
    pub removed: usize,
    /// Blocks changed in place.
    pub changed: usize,
    /// Blocks moved, each counted once.
    pub moved: usize,
}

impl BlockChangeCounts {
    /// All the differences together.
    pub fn total(&self) -> usize {
        self.added + self.removed + self.changed + self.moved
    }
}

/// One aligned row: a block of the old document, of the new one, or of both.
#[derive(Clone, Debug, PartialEq)]
pub struct ComparedBlockRow {
    /// Opaque identity, unique among the rows.
    pub key: String,
    /// How the row differs.
    pub change: BlockChange,
    /// The block in the old document, when the row shows it or compares against it.
    pub old_block: Option<DocumentBlock>,
    /// The block in the new document, when the row shows it.
    pub new_block: Option<DocumentBlock>,
    /// The old block's index in the old document.
    pub old_index: Option<usize>,
    /// The new block's index in the new document.
    pub new_index: Option<usize>,
    /// The word diff of the old and new text, when the row holds both blocks and their texts
    /// differ.
    pub words: Option<Vec<WordDiffHunk>>,
    /// The row holds both blocks and their type or level differs.
    pub is_type_changed: bool,
    /// The row holds both blocks, their texts are equal and their marks differ.
    pub is_format_changed: bool,
    /// For a moved block: `From` at its old position, `To` at its new one.
    pub moved: Option<BlockMove>,
    /// For a moved block, the key of its row at the other position.
    pub counterpart_key: Option<String>,
}

impl ComparedBlockRow {
    fn new(key: String, change: BlockChange) -> Self {
        Self {
            key,
            change,
            old_block: None,
            new_block: None,
            old_index: None,
            new_index: None,
            words: None,
            is_type_changed: false,
            is_format_changed: false,
            moved: None,
            counterpart_key: None,
        }
    }

    /// A row the reader can step to and decide on: every difference but a moved block's old
    /// position.
    pub fn is_change(&self) -> bool {
        self.change != BlockChange::Unchanged && self.moved != Some(BlockMove::From)
    }

    /// The block that names the row: the new one, else the old one.
    ///
    /// # Panics
    ///
    /// Never for a row `compare_blocks` made, which holds at least one block.
    #[expect(
        clippy::expect_used,
        reason = "compare_blocks makes no row without a block"
    )]
    pub fn block(&self) -> &DocumentBlock {
        self.new_block
            .as_ref()
            .or(self.old_block.as_ref())
            .expect("a row holds a block")
    }
}

/// The aligned rows of two documents and their counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockComparison {
    /// The aligned rows in reading order.
    pub rows: Vec<ComparedBlockRow>,
    /// How many blocks differ, by kind.
    pub counts: BlockChangeCounts,
}

/// The deletes and inserts between two runs of shared blocks, by index.
#[derive(Clone, Debug, Default)]
struct ChangeRun {
    deleted: Vec<usize>,
    inserted: Vec<usize>,
}

enum Segment {
    Equal(Vec<(usize, usize)>),
    Run(ChangeRun),
}

struct Alignment<'b> {
    old_blocks: &'b [DocumentBlock],
    new_blocks: &'b [DocumentBlock],
    /// Old index to new index of each moved block, and the reverse.
    moved_to: HashMap<usize, usize>,
    moved_from: HashMap<usize, usize>,
    /// The token comparisons the similarity diffs of the comparison may still make together.
    pairing_work: DiffWork,
    counts: BlockChangeCounts,
}

fn identity(block: &DocumentBlock) -> String {
    match &block.id {
        None => format!("text:{}", block.text),
        Some(BlockId::Number(id)) => format!("id:n:{id}"),
        Some(BlockId::Text(id)) => format!("id:s:{id}"),
    }
}

fn row_key(block: &DocumentBlock, side: &str, index: usize) -> String {
    if block.id.is_none() {
        format!("{side}:{index}")
    } else {
        identity(block)
    }
}

/// The equal pairs and the change runs of two block lists, in reading order.
fn segment_blocks(old_blocks: &[DocumentBlock], new_blocks: &[DocumentBlock]) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut old_index = 0;
    let mut new_index = 0;
    let old: Vec<String> = old_blocks.iter().map(identity).collect();
    let new: Vec<String> = new_blocks.iter().map(identity).collect();
    for hunk in diff_sequences(&old, &new) {
        let count = hunk.items.len();
        match hunk.kind {
            DiffKind::Equal => {
                segments.push(Segment::Equal(
                    (0..count)
                        .map(|offset| (old_index + offset, new_index + offset))
                        .collect(),
                ));
                old_index += count;
                new_index += count;
            }
            DiffKind::Delete => {
                segments.push(Segment::Run(ChangeRun {
                    deleted: (old_index..old_index + count).collect(),
                    inserted: Vec::new(),
                }));
                old_index += count;
            }
            DiffKind::Insert => {
                let inserted = (new_index..new_index + count).collect();
                if let Some(Segment::Run(run)) = segments.last_mut() {
                    run.inserted = inserted;
                } else {
                    segments.push(Segment::Run(ChangeRun {
                        deleted: Vec::new(),
                        inserted,
                    }));
                }
                new_index += count;
            }
        }
    }
    segments
}

/// Blocks deleted in one place and inserted in another with the same identity moved. Blank
/// blocks without ids never count as moved, and neither does a block deleted and inserted in the
/// same run of changes.
#[expect(
    clippy::iter_over_hash_type,
    reason = "each list is reversed on its own; the order of the lists is not observable"
)]
fn find_moves(alignment: &mut Alignment<'_>, runs: &[&ChangeRun]) {
    // Each identity's inserted blocks and their run, last first, so `pop` takes the first.
    let mut waiting: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    for (run_index, run) in runs.iter().enumerate() {
        for &index in &run.inserted {
            let Some(block) = alignment.new_blocks.get(index) else {
                continue;
            };
            if block.id.is_none() && block.text.trim().is_empty() {
                continue;
            }
            waiting
                .entry(identity(block))
                .or_default()
                .push((index, run_index));
        }
    }
    for entries in waiting.values_mut() {
        entries.reverse();
    }
    for (run_index, run) in runs.iter().enumerate() {
        for &index in &run.deleted {
            let Some(entries) = alignment
                .old_blocks
                .get(index)
                .and_then(|block| waiting.get_mut(&identity(block)))
            else {
                continue;
            };
            let Some(&(target, target_run)) = entries.last() else {
                continue;
            };
            if target_run == run_index {
                continue;
            }
            entries.pop();
            alignment.moved_to.insert(index, target);
            alignment.moved_from.insert(target, index);
        }
    }
}

fn have_same_marks(old_block: &DocumentBlock, new_block: &DocumentBlock) -> bool {
    let normalize = |block: &DocumentBlock| {
        let mut marks: Vec<_> = block
            .marks
            .iter()
            .filter(|mark| mark.end > mark.start)
            .map(|mark| (mark.kind, mark.start, mark.end, mark.href.clone()))
            .collect();
        marks.order_by(Ord::cmp);
        marks
    };
    normalize(old_block) == normalize(new_block)
}

/// Fills in how a row holding both versions of a block differs: its word diff, type and format
/// changes. Answers whether it differs at all.
fn compare_versions(
    row: &mut ComparedBlockRow,
    old_block: &DocumentBlock,
    new_block: &DocumentBlock,
) -> bool {
    let is_text_changed = old_block.text != new_block.text;
    row.words = is_text_changed.then(|| diff_words(&old_block.text, &new_block.text));
    row.is_type_changed = old_block.kind != new_block.kind || old_block.level != new_block.level;
    row.is_format_changed = !is_text_changed && !have_same_marks(old_block, new_block);
    is_text_changed || row.is_type_changed || row.is_format_changed
}

/// A row holding both versions of a block at the same place: unchanged or changed.
fn pair_row(
    alignment: &mut Alignment<'_>,
    (old_index, new_index): (usize, usize),
) -> Option<ComparedBlockRow> {
    let old_block = alignment.old_blocks.get(old_index)?;
    let new_block = alignment.new_blocks.get(new_index)?;
    let key = if old_block.id.is_none() {
        format!("pair:{old_index}:{new_index}")
    } else {
        identity(old_block)
    };
    let mut row = ComparedBlockRow::new(key, BlockChange::Unchanged);
    if compare_versions(&mut row, old_block, new_block) {
        alignment.counts.changed += 1;
        row.change = BlockChange::Changed;
    }
    row.old_block = Some(old_block.clone());
    row.new_block = Some(new_block.clone());
    row.old_index = Some(old_index);
    row.new_index = Some(new_index);
    Some(row)
}

/// A block only the old document holds here: removed, or the old position of a moved block.
fn old_row(alignment: &mut Alignment<'_>, old_index: usize) -> Option<ComparedBlockRow> {
    let old_block = alignment.old_blocks.get(old_index)?;
    let moved = alignment
        .moved_to
        .get(&old_index)
        .and_then(|&target| Some((target, alignment.new_blocks.get(target)?)));
    let mut row = if let Some((target, new_block)) = moved {
        let mut row = ComparedBlockRow::new(
            format!("moved-from:{}", row_key(old_block, "old", old_index)),
            BlockChange::Moved,
        );
        row.moved = Some(BlockMove::From);
        row.counterpart_key = Some(row_key(new_block, "new", target));
        row
    } else {
        alignment.counts.removed += 1;
        ComparedBlockRow::new(row_key(old_block, "old", old_index), BlockChange::Removed)
    };
    row.old_block = Some(old_block.clone());
    row.old_index = Some(old_index);
    Some(row)
}

/// A block only the new document holds here: added, or the new position of a moved block.
fn new_row(alignment: &mut Alignment<'_>, new_index: usize) -> Option<ComparedBlockRow> {
    let new_block = alignment.new_blocks.get(new_index)?;
    let key = row_key(new_block, "new", new_index);
    let moved = alignment
        .moved_from
        .get(&new_index)
        .and_then(|&source| Some((source, alignment.old_blocks.get(source)?)));
    let mut row = if let Some((source, old_block)) = moved {
        alignment.counts.moved += 1;
        let mut row = ComparedBlockRow::new(key, BlockChange::Moved);
        compare_versions(&mut row, old_block, new_block);
        row.old_block = Some(old_block.clone());
        row.old_index = Some(source);
        row.moved = Some(BlockMove::To);
        row.counterpart_key = Some(format!("moved-from:{}", row_key(old_block, "old", source)));
        row
    } else {
        alignment.counts.added += 1;
        ComparedBlockRow::new(key, BlockChange::Added)
    };
    row.new_block = Some(new_block.clone());
    row.new_index = Some(new_index);
    Some(row)
}

/// The rows of a change run: before each similar pair, the deleted and then the inserted blocks
/// that come ahead of it, then the pair; after the last pair, the rest of each.
fn run_rows(alignment: &mut Alignment<'_>, run: &ChangeRun, rows: &mut Vec<ComparedBlockRow>) {
    let mut deleted = 0;
    let mut inserted = 0;
    let pairs = pair_similar(alignment, run);
    let ends = pairs
        .iter()
        .map(|&(old_offset, new_offset)| (old_offset, new_offset, true))
        .chain([(run.deleted.len(), run.inserted.len(), false)]);
    for (old_end, new_end, paired) in ends {
        for &index in slice_part(&run.deleted, deleted..old_end) {
            rows.extend(old_row(alignment, index));
        }
        for &index in slice_part(&run.inserted, inserted..new_end) {
            rows.extend(new_row(alignment, index));
        }
        deleted = old_end;
        inserted = new_end;
        if paired {
            if let (Some(&old_index), Some(&new_index)) =
                (run.deleted.get(old_end), run.inserted.get(new_end))
            {
                rows.extend(pair_row(alignment, (old_index, new_index)));
            }
            deleted += 1;
            inserted += 1;
        }
    }
}

/// Aligns the blocks of two documents (RC-REDLINE-COMPARE-1). Blocks match by `id`, or by equal
/// text when they have none, on the longest common run of matches; a matched block whose text,
/// type, level or marks differ is `Changed`. Between two matches, a block that matches one
/// elsewhere is `Moved` and has two rows, its old position and its new one (with the word
/// diff); other blocks without ids that read alike pair as `Changed`, and the rest are
/// `Removed` or `Added`.
pub fn compare_blocks(
    old_blocks: &[DocumentBlock],
    new_blocks: &[DocumentBlock],
) -> BlockComparison {
    let mut alignment = Alignment {
        old_blocks,
        new_blocks,
        moved_to: HashMap::new(),
        moved_from: HashMap::new(),
        pairing_work: DiffWork {
            remaining: MAX_PAIRING_WORK,
        },
        counts: BlockChangeCounts::default(),
    };
    let segments = segment_blocks(old_blocks, new_blocks);
    let runs: Vec<&ChangeRun> = segments
        .iter()
        .filter_map(|segment| match segment {
            Segment::Run(run) => Some(run),
            Segment::Equal(_) => None,
        })
        .collect();
    find_moves(&mut alignment, &runs);
    let mut rows = Vec::new();
    for segment in &segments {
        match segment {
            Segment::Equal(pairs) => {
                for &pair in pairs {
                    rows.extend(pair_row(&mut alignment, pair));
                }
            }
            Segment::Run(run) => run_rows(&mut alignment, run, &mut rows),
        }
    }
    BlockComparison {
        rows,
        counts: alignment.counts,
    }
}
