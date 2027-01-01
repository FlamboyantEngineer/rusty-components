//! The tree `parse_markdown` returns and `Markdown` renders (RC-MARKDOWN-1, after ui-components'
//! `parseMarkdown` and `markdown-nodes.ts`). CommonMark is read by `pulldown-cmark`; this module
//! turns its events into ui-components' node model, keeping raw HTML as text and dropping unsafe
//! links and images.

use std::ops::Range;

use pulldown_cmark::{
    Alignment, CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd,
};

use super::headings::{HeadingIds, markdown_plain_text};
use crate::common::part::str_part;
use crate::link_rules::LinkRules;
use crate::safe_url::{DEFAULT_URL_SCHEMES, is_safe_url};

/// Column alignment from a table's divider row (`:---`, `:---:`, `---:`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkdownAlign {
    /// `:---`.
    Start,
    /// `:---:`.
    Center,
    /// `---:`.
    End,
}

/// An inline node.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MarkdownInline {
    /// Plain text; a soft line break is a `\n` in it.
    Text(String),
    /// A code span.
    InlineCode(String),
    /// `*text*`.
    Emphasis(Vec<MarkdownInline>),
    /// `**text**`.
    Strong(Vec<MarkdownInline>),
    /// `~~text~~`.
    Strikethrough(Vec<MarkdownInline>),
    /// A link to a relative URL or one with an `http`, `https`, `mailto` or `tel` scheme.
    Link {
        /// The destination.
        href: String,
        /// The title, inline or from its reference definition.
        title: Option<String>,
        /// The link's content.
        children: Vec<MarkdownInline>,
    },
    /// An image from a relative URL or one with an `http` or `https` scheme.
    Image {
        /// The source.
        src: String,
        /// The plain text of its description.
        alt: String,
        /// The title.
        title: Option<String>,
    },
    /// A hard line break.
    LineBreak,
}

/// A list item.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MarkdownListItem {
    /// A task item's state (`- [x]`), or `None` for a plain item.
    pub checked: Option<bool>,
    /// The item's blocks.
    pub children: Vec<MarkdownBlock>,
}

/// A list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MarkdownList {
    /// Numbered rather than bulleted.
    pub ordered: bool,
    /// The first item's number in an ordered list.
    pub start: u64,
    /// No blank line separates the items or their blocks: paragraphs draw without spacing.
    pub tight: bool,
    /// The items.
    pub items: Vec<MarkdownListItem>,
}

/// A table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MarkdownTable {
    /// Each column's alignment, `None` when the divider row sets none.
    pub align: Vec<Option<MarkdownAlign>>,
    /// Heading cells, one per column.
    pub header: Vec<Vec<MarkdownInline>>,
    /// Body rows of cells, as many as there are columns.
    pub rows: Vec<Vec<Vec<MarkdownInline>>>,
}

/// A block node.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MarkdownBlock {
    /// `#` to `######`, or a setext heading.
    Heading {
        /// 1 to 6.
        level: u8,
        /// A slug of the heading's text, unique within the document (`install`, `install-2`).
        id: String,
        /// The heading's content.
        children: Vec<MarkdownInline>,
    },
    /// A paragraph.
    Paragraph(Vec<MarkdownInline>),
    /// Fenced or indented code.
    CodeBlock {
        /// The first word of a fence's info string, or `None`.
        language: Option<String>,
        /// The code, verbatim.
        text: String,
    },
    /// A block quote.
    Blockquote(Vec<MarkdownBlock>),
    /// A list.
    List(MarkdownList),
    /// A table.
    Table(MarkdownTable),
    /// A thematic break.
    ThematicBreak,
}

/// A parsed document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MarkdownDocument {
    /// The blocks in source order.
    pub children: Vec<MarkdownBlock>,
}

/// Block quotes and lists open at most this deep; deeper markers keep their content in the
/// enclosing container (RC-MARKDOWN-1.5).
const MAX_CONTAINER_DEPTH: usize = 32;
/// Emphasis, strong, strikethrough and links nest at most this deep; deeper ones keep their text.
const MAX_INLINE_DEPTH: usize = 32;
/// Short table rows are padded with at most as many empty cells as the source has bytes, or this
/// many for a shorter source (RC-MARKDOWN-1.13).
const MIN_PADDED_CELLS: usize = 10_000;
/// The schemes an image source may use besides relative ones.
const IMAGE_SCHEMES: [&str; 2] = ["http", "https"];

/// An open container while the events are read.
enum Open {
    Document(Vec<MarkdownBlock>),
    Quote(Vec<MarkdownBlock>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<MarkdownListItem>,
        loose: bool,
    },
    Item {
        checked: Option<bool>,
        blocks: Vec<MarkdownBlock>,
        /// The item holds a paragraph of its own (a loose item).
        paragraphs: bool,
    },
}

/// An open inline container.
enum InlineFrame {
    Emphasis(Vec<MarkdownInline>),
    Strong(Vec<MarkdownInline>),
    Strikethrough(Vec<MarkdownInline>),
    Link {
        href: Option<String>,
        title: Option<String>,
        children: Vec<MarkdownInline>,
    },
    Image {
        src: String,
        title: Option<String>,
        alt: String,
    },
    /// A container past the depth limit: its content joins the parent.
    Flat,
    /// Single tildes that stay as written: the content joins the parent, then the closing one.
    Tildes,
}

/// What collects the current inline run: a paragraph, heading, table cell or a tight item.
#[derive(Default)]
struct Inlines {
    roots: Vec<MarkdownInline>,
    frames: Vec<InlineFrame>,
}

impl Inlines {
    fn target(&mut self) -> &mut Vec<MarkdownInline> {
        for frame in self.frames.iter_mut().rev() {
            match frame {
                InlineFrame::Emphasis(children)
                | InlineFrame::Strong(children)
                | InlineFrame::Strikethrough(children)
                | InlineFrame::Link { children, .. } => return children,
                InlineFrame::Image { .. } | InlineFrame::Flat | InlineFrame::Tildes => {}
            }
        }
        &mut self.roots
    }

    fn in_image(&mut self) -> Option<&mut String> {
        self.frames.iter_mut().rev().find_map(|frame| match frame {
            InlineFrame::Image { alt, .. } => Some(alt),
            InlineFrame::Emphasis(_)
            | InlineFrame::Strong(_)
            | InlineFrame::Strikethrough(_)
            | InlineFrame::Link { .. }
            | InlineFrame::Flat
            | InlineFrame::Tildes => None,
        })
    }

    fn push_text(&mut self, text: &str) {
        if let Some(alt) = self.in_image() {
            alt.push_str(text);
            return;
        }
        let target = self.target();
        if let Some(MarkdownInline::Text(last)) = target.last_mut() {
            last.push_str(text);
        } else {
            target.push(MarkdownInline::Text(text.to_owned()));
        }
    }

    fn push(&mut self, node: MarkdownInline) {
        if let Some(alt) = self.in_image() {
            match &node {
                MarkdownInline::InlineCode(text) => alt.push_str(text),
                MarkdownInline::LineBreak => alt.push(' '),
                MarkdownInline::Text(_)
                | MarkdownInline::Emphasis(_)
                | MarkdownInline::Strong(_)
                | MarkdownInline::Strikethrough(_)
                | MarkdownInline::Link { .. }
                | MarkdownInline::Image { .. } => {}
            }
            return;
        }
        self.target().push(node);
    }

    fn open(&mut self, frame: InlineFrame) {
        // Past the depth limit, or inside an image's description, a container keeps only its
        // text.
        let flat = self.frames.len() >= MAX_INLINE_DEPTH || self.in_image().is_some();
        let frame = if flat && !matches!(frame, InlineFrame::Tildes) {
            InlineFrame::Flat
        } else {
            frame
        };
        self.frames.push(frame);
    }

    fn close(&mut self) {
        let Some(frame) = self.frames.pop() else {
            return;
        };
        let node = match frame {
            InlineFrame::Flat => return,
            InlineFrame::Tildes => {
                self.push_text("~");
                return;
            }
            InlineFrame::Emphasis(children) => MarkdownInline::Emphasis(children),
            InlineFrame::Strong(children) => MarkdownInline::Strong(children),
            InlineFrame::Strikethrough(children) => MarkdownInline::Strikethrough(children),
            InlineFrame::Link {
                href: Some(href),
                title,
                children,
            } => MarkdownInline::Link {
                href,
                title,
                children,
            },
            // An unsafe link is replaced by its content.
            InlineFrame::Link {
                href: None,
                children,
                ..
            } => {
                for child in children {
                    match child {
                        MarkdownInline::Text(text) => self.push_text(&text),
                        other @ (MarkdownInline::InlineCode(_)
                        | MarkdownInline::Emphasis(_)
                        | MarkdownInline::Strong(_)
                        | MarkdownInline::Strikethrough(_)
                        | MarkdownInline::Link { .. }
                        | MarkdownInline::Image { .. }
                        | MarkdownInline::LineBreak) => self.push(other),
                    }
                }
                return;
            }
            InlineFrame::Image { src, title, alt } => {
                if is_safe_url(&src, &IMAGE_SCHEMES) {
                    MarkdownInline::Image { src, alt, title }
                } else {
                    // An unsafe image is replaced by its alt text.
                    self.push_text(&alt);
                    return;
                }
            }
        };
        self.push(node);
    }

    fn take(&mut self) -> Vec<MarkdownInline> {
        while !self.frames.is_empty() {
            self.close();
        }
        std::mem::take(&mut self.roots)
    }
}

/// An open table.
#[derive(Default)]
struct TableState {
    align: Vec<Option<MarkdownAlign>>,
    header: Vec<Vec<MarkdownInline>>,
    rows: Vec<Vec<Vec<MarkdownInline>>>,
    row: Vec<Vec<MarkdownInline>>,
    /// Where the table and its row being read end in the source.
    end: usize,
    row_range: Range<usize>,
    /// The text from the first row past the padding allowance on (RC-MARKDOWN-1.13).
    rest: Option<usize>,
}

/// Reads the events into the tree.
struct Builder<'s> {
    source: &'s str,
    /// The host's own schemes, whose links stay.
    rules: &'s LinkRules,
    /// Reads an address, a title or an image's text.
    literal: &'s dyn Fn(&str) -> String,
    /// How many more empty cells the parse may pad short table rows with.
    padding: usize,
    stack: Vec<Open>,
    /// For each container start, whether it was skipped past the depth limit.
    skipped: Vec<bool>,
    inlines: Inlines,
    /// The open leaf block taking inlines.
    leaf: Option<Leaf>,
    code: Option<(Option<String>, String)>,
    table: Option<TableState>,
    ids: HeadingIds,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaf {
    Paragraph,
    /// A tight list item's text, which pulldown-cmark gives without a paragraph.
    Implicit,
    Heading(u8),
    Cell,
    Html,
}

impl<'s> Builder<'s> {
    fn new(source: &'s str, rules: &'s LinkRules, literal: &'s dyn Fn(&str) -> String) -> Self {
        Self {
            source,
            rules,
            literal,
            padding: source.len().max(MIN_PADDED_CELLS),
            stack: vec![Open::Document(Vec::new())],
            skipped: Vec::new(),
            inlines: Inlines::default(),
            leaf: None,
            code: None,
            table: None,
            ids: HeadingIds::default(),
        }
    }

    fn blocks(&mut self) -> &mut Vec<MarkdownBlock> {
        match self.stack.last_mut() {
            Some(Open::Document(blocks) | Open::Quote(blocks) | Open::Item { blocks, .. }) => {
                blocks
            }
            _ => unreachable!("blocks go into a document, a quote or an item"),
        }
    }

    /// Ends a tight item's text as a paragraph before another block starts in the item.
    fn finish_implicit(&mut self) {
        if self.leaf == Some(Leaf::Implicit) {
            self.leaf = None;
            let children = self.inlines.take();
            self.blocks().push(MarkdownBlock::Paragraph(children));
        }
    }

    /// Opens a tight item's text when an inline arrives outside any leaf.
    fn ensure_leaf(&mut self) -> bool {
        if self.leaf.is_some() {
            return true;
        }
        if matches!(self.stack.last(), Some(Open::Item { .. })) {
            self.leaf = Some(Leaf::Implicit);
            return true;
        }
        false
    }

    fn add_block(&mut self, block: MarkdownBlock) {
        self.finish_implicit();
        self.blocks().push(block);
    }

    fn depth(&self) -> usize {
        self.stack
            .iter()
            .filter(|open| matches!(open, Open::Quote(_) | Open::List { .. }))
            .count()
    }

    fn open_container(&mut self, open: Open) {
        self.finish_implicit();
        if self.depth() >= MAX_CONTAINER_DEPTH {
            self.skipped.push(true);
            return;
        }
        self.stack.push(open);
        self.skipped.push(false);
    }

    fn close_container(&mut self) {
        self.finish_implicit();
        if self.skipped.pop().unwrap_or(true) {
            return;
        }
        match self.stack.pop() {
            Some(Open::Quote(blocks)) => self.add_block(MarkdownBlock::Blockquote(blocks)),
            Some(Open::List {
                ordered,
                start,
                items,
                loose,
            }) => self.add_block(MarkdownBlock::List(MarkdownList {
                ordered,
                start,
                tight: !loose,
                items,
            })),
            Some(Open::Item {
                checked,
                blocks,
                paragraphs,
            }) => {
                if let Some(Open::List { items, loose, .. }) = self.stack.last_mut() {
                    *loose |= paragraphs;
                    items.push(MarkdownListItem {
                        checked,
                        children: blocks,
                    });
                }
            }
            other => self.stack.extend(other),
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::Paragraph => {
                self.finish_implicit();
                self.leaf = Some(Leaf::Paragraph);
            }
            Tag::HtmlBlock => {
                self.finish_implicit();
                self.leaf = Some(Leaf::Html);
            }
            Tag::Heading { level, .. } => {
                self.finish_implicit();
                self.leaf = Some(Leaf::Heading(heading_level(level)));
            }
            Tag::CodeBlock(kind) => {
                self.finish_implicit();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().map(str::to_owned)
                    }
                    CodeBlockKind::Indented => None,
                };
                self.code = Some((language, String::new()));
            }
            Tag::BlockQuote(_) => self.open_container(Open::Quote(Vec::new())),
            Tag::List(start) => self.open_container(Open::List {
                ordered: start.is_some(),
                start: start.unwrap_or(1),
                items: Vec::new(),
                loose: false,
            }),
            Tag::Item => {
                if matches!(self.stack.last(), Some(Open::List { .. })) {
                    self.stack.push(Open::Item {
                        checked: None,
                        blocks: Vec::new(),
                        paragraphs: false,
                    });
                    self.skipped.push(false);
                } else {
                    // An item of a list past the depth limit joins the enclosing container.
                    self.skipped.push(true);
                }
            }
            Tag::Table(alignments) => {
                self.finish_implicit();
                self.table = Some(TableState {
                    align: alignments.iter().map(|align| to_align(*align)).collect(),
                    end: range.end,
                    ..TableState::default()
                });
            }
            Tag::TableRow => {
                if let Some(table) = &mut self.table {
                    table.row_range = range;
                }
            }
            Tag::TableCell => {
                self.leaf = Some(Leaf::Cell);
                // A padded cell is empty at its row's end, past the row's own cells.
                if let Some(table) = &mut self.table
                    && table.rest.is_none()
                    && range.is_empty()
                    && range.end == table.row_range.end
                {
                    match self.padding.checked_sub(1) {
                        Some(left) => self.padding = left,
                        None => table.rest = Some(table.row_range.start),
                    }
                }
            }
            Tag::Emphasis => self.inline_frame(InlineFrame::Emphasis(Vec::new())),
            Tag::Strong => self.inline_frame(InlineFrame::Strong(Vec::new())),
            Tag::Strikethrough if self.names_overbar(&range) => {
                self.inline_frame(InlineFrame::Tildes);
                self.inlines.push_text("~");
            }
            Tag::Strikethrough => self.inline_frame(InlineFrame::Strikethrough(Vec::new())),
            Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            } => {
                let href = if matches!(link_type, LinkType::Email) {
                    format!("mailto:{dest_url}")
                } else {
                    dest_url.to_string()
                };
                let href = (self.literal)(&href);
                let kept = is_safe_url(&href, &DEFAULT_URL_SCHEMES) || self.rules.hosts(&href);
                let href = kept.then_some(href);
                self.inline_frame(InlineFrame::Link {
                    href,
                    title: (!title.is_empty()).then(|| (self.literal)(&title)),
                    children: Vec::new(),
                });
            }
            Tag::Image {
                dest_url, title, ..
            } => self.inline_frame(InlineFrame::Image {
                src: (self.literal)(&dest_url),
                title: (!title.is_empty()).then(|| (self.literal)(&title)),
                alt: String::new(),
            }),
            Tag::FootnoteDefinition(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::TableHead
            | Tag::Superscript
            | Tag::Subscript
            | Tag::MetadataBlock(_) => {}
        }
    }

    /// Whether the strikethrough at `range` is written with single tildes of which one stands right
    /// before a `{`: that is a name with a bar over it, as in `~{RESET}/~{READY}`, and strikes
    /// nothing (RC-MARKDOWN-1.14).
    fn names_overbar(&self, range: &Range<usize>) -> bool {
        let written = str_part(self.source, range.clone());
        !written.starts_with("~~")
            && (written.starts_with("~{") || str_part(self.source, range.end..).starts_with('{'))
    }

    fn inline_frame(&mut self, frame: InlineFrame) {
        if self.ensure_leaf() {
            self.inlines.open(frame);
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                let children = self.inlines.take();
                self.leaf = None;
                if let Some(Open::Item { paragraphs, .. }) = self.stack.last_mut() {
                    *paragraphs = true;
                }
                self.add_block(MarkdownBlock::Paragraph(children));
            }
            TagEnd::HtmlBlock => {
                let mut children = self.inlines.take();
                self.leaf = None;
                if let Some(MarkdownInline::Text(text)) = children.last_mut() {
                    let trimmed = text.trim_end_matches(['\n', '\r']).len();
                    text.truncate(trimmed);
                }
                self.add_block(MarkdownBlock::Paragraph(children));
            }
            TagEnd::Heading(_) => {
                let level = match self.leaf.take() {
                    Some(Leaf::Heading(level)) => level,
                    _ => 1,
                };
                let children = self.inlines.take();
                let id = self.ids.allocate(&markdown_plain_text(&children));
                self.add_block(MarkdownBlock::Heading {
                    level,
                    id,
                    children,
                });
            }
            TagEnd::CodeBlock => {
                if let Some((language, text)) = self.code.take() {
                    self.add_block(MarkdownBlock::CodeBlock { language, text });
                }
            }
            TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item => self.close_container(),
            TagEnd::TableCell => {
                let cell = self.inlines.take();
                self.leaf = None;
                if let Some(table) = &mut self.table {
                    table.row.push(cell);
                }
            }
            TagEnd::TableHead => {
                if let Some(table) = &mut self.table {
                    table.header = std::mem::take(&mut table.row);
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = &mut self.table {
                    let row = std::mem::take(&mut table.row);
                    if table.rest.is_none() {
                        table.rows.push(row);
                    }
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.add_block(MarkdownBlock::Table(MarkdownTable {
                        align: table.align,
                        header: table.header,
                        rows: table.rows,
                    }));
                    // The rows past the allowance stay text.
                    if let Some(rest) = table.rest
                        && let Some(text) = self.source.get(rest..table.end)
                    {
                        let text = MarkdownInline::Text(text.trim_end().to_owned());
                        self.add_block(MarkdownBlock::Paragraph(vec![text]));
                    }
                }
            }
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image => self.inlines.close(),
            TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::MetadataBlock(_) => {}
        }
    }

    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => {
                if let Some((_, code)) = &mut self.code {
                    code.push_str(&text);
                } else if self.ensure_leaf() {
                    if self.inlines.in_image().is_some() {
                        self.inlines.push_text(&(self.literal)(&text));
                    } else {
                        self.inlines.push_text(&text);
                    }
                }
            }
            Event::Code(code) => self.inline_node(MarkdownInline::InlineCode(code.to_string())),
            // Raw HTML stays text (RC-MARKDOWN-1.12).
            Event::Html(html) | Event::InlineHtml(html) => {
                if self.ensure_leaf() {
                    self.inlines.push_text(&html);
                }
            }
            Event::SoftBreak => {
                if self.ensure_leaf() {
                    self.inlines.push_text("\n");
                }
            }
            Event::HardBreak => self.inline_node(MarkdownInline::LineBreak),
            Event::Rule => self.add_block(MarkdownBlock::ThematicBreak),
            Event::TaskListMarker(checked) => {
                if let Some(Open::Item { checked: state, .. }) = self.stack.last_mut() {
                    *state = Some(checked);
                }
            }
            Event::InlineMath(_) | Event::DisplayMath(_) | Event::FootnoteReference(_) => {}
        }
    }

    fn inline_node(&mut self, node: MarkdownInline) {
        if self.ensure_leaf() {
            self.inlines.push(node);
        }
    }

    fn finish(mut self) -> MarkdownDocument {
        self.finish_implicit();
        while self.stack.len() > 1 {
            self.skipped.push(false);
            self.close_container();
        }
        match self.stack.pop() {
            Some(Open::Document(children)) => MarkdownDocument { children },
            _ => MarkdownDocument::default(),
        }
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn to_align(align: Alignment) -> Option<MarkdownAlign> {
    match align {
        Alignment::None => None,
        Alignment::Left => Some(MarkdownAlign::Start),
        Alignment::Center => Some(MarkdownAlign::Center),
        Alignment::Right => Some(MarkdownAlign::End),
    }
}

/// Reads Markdown into a document tree (RC-MARKDOWN-1): CommonMark's blocks and inlines and
/// three extensions, tables, task lists and strikethrough. Raw HTML stays text; links whose
/// destination is not relative or `http`, `https`, `mailto` or `tel` are replaced by their
/// content, and images whose source is not relative or `http` or `https` by their alt text.
pub fn parse_markdown(source: &str) -> MarkdownDocument {
    parse_markdown_with(source, &LinkRules::default(), &str::to_owned)
}

/// [`parse_markdown`] by the `rules` of its links, reading each address, title and image text through `literal` first.
pub(super) fn parse_markdown_with(
    source: &str,
    rules: &LinkRules,
    literal: &dyn Fn(&str) -> String,
) -> MarkdownDocument {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let mut builder = Builder::new(source, rules, literal);
    for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
        builder.event(event, range);
    }
    builder.finish()
}
