//! Editing commands as plain data, and the format items the toolbars offer
//! (RC-RICH-TEXT-EDITOR-5.1, 6.1): ui-components' `RichTextCommand` and `format-items.ts`.

use serde_json::{Map, Value};

use crate::glyph::Glyph;

/// An editing command, as plain data, that the editor's controller runs, tests and reports on
/// (ui-components' `RichTextCommand`). Node and mark names are the schema's (`heading`,
/// `bulletList`, `bold`); attributes are JSON objects, as the document's are.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum RichTextCommand {
    /// Adds the mark to the selection, or removes it where the selection has it.
    ToggleMark {
        /// The mark's name, such as `bold`.
        mark: String,
    },
    /// Turns the selected text blocks into this type, such as a heading of level 2.
    SetBlock {
        /// The text block's name, such as `heading`.
        node: String,
        /// Its attributes, such as `{ "level": 2 }`.
        attrs: Map<String, Value>,
    },
    /// Wraps the selected blocks in a list or quote, or unwraps them from it; a list of another
    /// kind turns into this one.
    ToggleWrap {
        /// The container's name, such as `bulletList` or `blockquote`.
        node: String,
    },
    /// Inserts text in place of the selection.
    InsertText {
        /// The text.
        text: String,
    },
    /// Links the selection (or inserts the address, linked, at a caret), changes the link
    /// around the caret, or with `None` removes it. Unsafe addresses are refused.
    SetLink {
        /// The address, or `None` to unlink.
        href: Option<String>,
    },
    /// Inserts a node at the caret: a text block type by turning the block into it, another
    /// block (a divider) in place of an empty text block or after the current one, the caret
    /// going after it.
    Insert {
        /// The node's name, such as `horizontalRule` or `heading`.
        node: String,
        /// Its attributes.
        attrs: Map<String, Value>,
    },
    /// Undoes the last change.
    Undo,
    /// Redoes the last undone change.
    Redo,
    /// Swaps the top-level blocks the selection touches with the block before or after them,
    /// keeping the selection in them (RC-RICH-TEXT-EDITOR-5.5).
    MoveBlock {
        /// Which way.
        direction: BlockDirection,
    },
    /// Inserts a copy of the top-level blocks the selection touches after them, and moves the
    /// selection into the copy.
    DuplicateBlock,
    /// Removes the top-level blocks the selection touches, leaving an empty paragraph when they
    /// were the whole document.
    DeleteBlock,
}

/// Which way [`RichTextCommand::MoveBlock`] moves blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockDirection {
    /// Before the block above.
    Up,
    /// After the block below.
    Down,
}

impl RichTextCommand {
    /// Toggles mark `mark`.
    pub fn toggle_mark(mark: impl Into<String>) -> Self {
        Self::ToggleMark { mark: mark.into() }
    }

    /// Turns the selected text blocks into `node` with no attributes.
    pub fn set_block(node: impl Into<String>) -> Self {
        Self::SetBlock {
            node: node.into(),
            attrs: Map::new(),
        }
    }

    /// Turns the selected text blocks into a heading of `level`.
    pub fn heading(level: u8) -> Self {
        let mut attrs = Map::new();
        attrs.insert("level".to_owned(), Value::from(level));
        Self::SetBlock {
            node: "heading".to_owned(),
            attrs,
        }
    }

    /// Wraps the selection in `node`, or unwraps it.
    pub fn toggle_wrap(node: impl Into<String>) -> Self {
        Self::ToggleWrap { node: node.into() }
    }

    /// Links the selection to `href`.
    pub fn set_link(href: impl Into<String>) -> Self {
        Self::SetLink {
            href: Some(href.into()),
        }
    }

    /// Removes the link from the selection or around the caret.
    pub fn unset_link() -> Self {
        Self::SetLink { href: None }
    }

    /// Inserts `node` with no attributes, such as `horizontalRule`.
    pub fn insert(node: impl Into<String>) -> Self {
        Self::Insert {
            node: node.into(),
            attrs: Map::new(),
        }
    }

    /// Moves the selected top-level blocks `direction`.
    pub fn move_block(direction: BlockDirection) -> Self {
        Self::MoveBlock { direction }
    }

    /// Whether the command is a toggle, drawn as a pressed button while its effect holds.
    pub fn is_toggle(&self) -> bool {
        matches!(self, Self::ToggleMark { .. } | Self::ToggleWrap { .. })
    }
}

/// A command with its label, glyph and shortcut (ui-components' `FormatItem`).
#[derive(Clone, Debug, PartialEq)]
pub struct FormatItem {
    /// Identifies the item, such as `bold` or `heading-2`.
    pub id: &'static str,
    /// What the item's button or option says.
    pub label: String,
    /// Its glyph.
    pub glyph: Glyph,
    /// What it runs.
    pub command: RichTextCommand,
    /// The chord that runs it, as the tooltip writes it.
    pub shortcut: Option<&'static str>,
}

impl FormatItem {
    fn new(
        id: &'static str,
        label: impl Into<String>,
        glyph: Glyph,
        command: RichTextCommand,
        shortcut: &'static str,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            glyph,
            command,
            shortcut: Some(shortcut),
        }
    }

    /// [`tooltip`](Self::tooltip) with the shortcut as the platform writes it (RC-SHORTCUT-1.2).
    pub(crate) fn platform_tooltip(&self, ctx: &egui::Context) -> String {
        self.shortcut.map_or_else(
            || self.label.clone(),
            |keys| {
                let keys = crate::common::chord::chord_text(ctx, keys);
                format!("{} ({keys})", self.label)
            },
        )
    }

    /// The tooltip: the label and the shortcut.
    pub fn tooltip(&self) -> String {
        self.shortcut.map_or_else(
            || self.label.clone(),
            |keys| format!("{} ({keys})", self.label),
        )
    }
}

/// The marks: bold, italic, underline, strikethrough and inline code.
pub fn mark_items() -> Vec<FormatItem> {
    [
        ("bold", "Bold", Glyph::Bold, "Ctrl+B"),
        ("italic", "Italic", Glyph::Italic, "Ctrl+I"),
        ("underline", "Underline", Glyph::Underline, "Ctrl+U"),
        (
            "strike",
            "Strikethrough",
            Glyph::Strikethrough,
            "Ctrl+Shift+S",
        ),
        // ui-components' `CodeGlyph` draws `codeBracketPath`.
        ("code", "Code", Glyph::CodeBracket, "Ctrl+E"),
    ]
    .into_iter()
    .map(|(mark, label, glyph, keys)| {
        FormatItem::new(mark, label, glyph, RichTextCommand::toggle_mark(mark), keys)
    })
    .collect()
}

/// The text block types: paragraph, headings 1 to 3 and code block.
pub fn block_items() -> Vec<FormatItem> {
    vec![
        // `ParagraphGlyph` draws `bars3BottomLeftPath`.
        FormatItem::new(
            "paragraph",
            "Text",
            Glyph::Bars3BottomLeft,
            RichTextCommand::set_block("paragraph"),
            "Ctrl+Alt+0",
        ),
        FormatItem::new(
            "heading-1",
            "Heading 1",
            Glyph::H1,
            RichTextCommand::heading(1),
            "Ctrl+Alt+1",
        ),
        FormatItem::new(
            "heading-2",
            "Heading 2",
            Glyph::H2,
            RichTextCommand::heading(2),
            "Ctrl+Alt+2",
        ),
        FormatItem::new(
            "heading-3",
            "Heading 3",
            Glyph::H3,
            RichTextCommand::heading(3),
            "Ctrl+Alt+3",
        ),
        // `CodeBlockGlyph` draws `codeBracketSquarePath`.
        FormatItem::new(
            "code-block",
            "Code block",
            Glyph::CodeBracketSquare,
            RichTextCommand::set_block("codeBlock"),
            "Ctrl+Alt+C",
        ),
    ]
}

/// The lists and the quote that wrap blocks.
pub fn wrap_items() -> Vec<FormatItem> {
    [
        (
            "bullet-list",
            "bulletList",
            "Bulleted list",
            Glyph::ListBullet,
            "Ctrl+Shift+8",
        ),
        (
            "numbered-list",
            "orderedList",
            "Numbered list",
            Glyph::NumberedList,
            "Ctrl+Shift+7",
        ),
        // `ListTaskGlyph` draws `clipboardDocumentCheckPath`.
        (
            "task-list",
            "taskList",
            "Task list",
            Glyph::ClipboardDocumentCheck,
            "Ctrl+Shift+9",
        ),
        // `QuoteGlyph` draws `chatBubbleBottomCenterTextPath`.
        (
            "quote",
            "blockquote",
            "Quote",
            Glyph::ChatBubbleBottomCenterText,
            "Ctrl+Shift+B",
        ),
    ]
    .into_iter()
    .map(|(id, node, label, glyph, keys)| {
        FormatItem::new(id, label, glyph, RichTextCommand::toggle_wrap(node), keys)
    })
    .collect()
}

/// Undo and redo.
pub fn history_items() -> Vec<FormatItem> {
    vec![
        // `UndoGlyph` and `RedoGlyph` draw the u-turn arrows.
        FormatItem::new(
            "undo",
            "Undo",
            Glyph::ArrowUturnLeft,
            RichTextCommand::Undo,
            "Ctrl+Z",
        ),
        FormatItem::new(
            "redo",
            "Redo",
            Glyph::ArrowUturnRight,
            RichTextCommand::Redo,
            "Ctrl+Shift+Z",
        ),
    ]
}
