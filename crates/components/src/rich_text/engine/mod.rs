//! The canvist adapter. Every use of the canvist crates goes through this module and its
//! children, so an engine upgrade or swap touches nothing else: the editor model, commands,
//! keymaps, history and input rules are canvist's (`canvist::core`, `canvist::extensions`), and
//! its layout (`canvist::layout`) breaks lines, answers hit tests and caret motion and lists what
//! to paint, which [`measure`] measures and [`paint`] draws with egui (RC-RICH-TEXT-EDITOR-1.2).

mod blocks;
mod commands;
mod json;
mod measure;
mod paint;
mod slash;
mod style;

use crate::common::part::{slice_part, str_part};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use canvist::core::{
    Command, CommandResult, Editor, EditorTemplate, Env, KeyPress, LineNavigator, Modifiers,
    NavigationError, Platform, Update,
};
use canvist::extensions::{Heading, HeadingLevel, Link, StarterKit};
use canvist::layout::{Affinity, Caret, DisplayOptions, DocumentLayout, LayoutOptions};
pub(crate) use canvist::model::Selection;
use canvist::model::{Attrs, Document, Point};
use egui::epaint::text::FontsView;
use egui::{Pos2, Rect, pos2};
use serde_json::Value;

/// Names a block of the open document.
pub(crate) use canvist::model::BlockId;
pub(crate) use json::is_empty_document;
pub(crate) use paint::{PaintOptions, Slot};
pub(crate) use slash::SlashQuery;
pub(crate) use style::EditorLook;

use self::measure::EguiMeasurer;
use super::RichTextCommand;

/// One laid-out line of text, in document coordinates.
#[derive(Clone, Debug)]
pub(crate) struct TextLine {
    pub block: BlockId,
    /// The byte of the block's text it starts at.
    pub start: u32,
    pub text: String,
    pub rect: Rect,
    /// Where each character starts across the line, and the last one ends.
    pub edges: Vec<f32>,
    /// It is its block's last, and another block follows.
    pub ends_block: bool,
}

/// Why a document could not be opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextError(String);

impl std::fmt::Display for RichTextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RichTextError {}

impl RichTextError {
    fn new(error: &impl std::fmt::Display) -> Self {
        Self(error.to_string())
    }
}

/// The default schema's extensions (RC-RICH-TEXT-EDITOR-2.1): canvist's `StarterKit`, which
/// names its types as ui-components does, with headings 1 to 3, no autolinking (ui-components
/// links only what the user links) and no trailing paragraph (ui-components keeps none).
fn starter_kit() -> StarterKit {
    StarterKit {
        heading: Some(Heading {
            max_level: HeadingLevel::H3,
        }),
        link: Some(Link {
            autolink: false,
            link_on_paste: false,
        }),
        trailing_node: false,
        ..StarterKit::default()
    }
}

/// The compiled default editor for `platform`, built once.
fn template(platform: Platform) -> Result<Arc<EditorTemplate>, RichTextError> {
    use std::sync::Mutex;
    static TEMPLATES: Mutex<Vec<(Platform, Arc<EditorTemplate>)>> = Mutex::new(Vec::new());
    let mut templates = TEMPLATES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, template)) = templates.iter().find(|(kind, _)| *kind == platform) {
        return Ok(Arc::clone(template));
    }
    let template = Arc::new(
        Editor::builder()
            .extensions(starter_kit().extensions())
            .platform(platform)
            .compile()
            .map_err(|error| RichTextError::new(&error))?,
    );
    templates.push((platform, Arc::clone(&template)));
    Ok(template)
}

/// Whether `Mod` is Cmd (Apple platforms) or Ctrl.
pub(crate) fn platform(ctx: &egui::Context) -> Platform {
    match ctx.os() {
        egui::os::OperatingSystem::Mac | egui::os::OperatingSystem::IOS => Platform::Apple,
        egui::os::OperatingSystem::Unknown
        | egui::os::OperatingSystem::Android
        | egui::os::OperatingSystem::Nix
        | egui::os::OperatingSystem::Windows => Platform::Other,
    }
}

/// Reads `json` with the default schema without opening an editor: `Err` when the schema
/// cannot read it.
pub(crate) fn check(json: &Value) -> Result<(), RichTextError> {
    let template = template(Platform::Other)?;
    json::read(template.schema(), json).map(drop)
}

/// The default schema's empty document: one empty paragraph.
pub(crate) fn empty_json() -> Value {
    serde_json::json!({ "type": "doc", "content": [{ "type": "paragraph" }] })
}

/// What an input changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    /// The document changed.
    pub doc: bool,
    /// The selection moved.
    pub selection: bool,
}

impl Changed {
    fn of(update: Option<&Update>) -> Self {
        update.map_or_else(Self::default, |update| Self {
            doc: update.doc_changed(),
            selection: update.selection_changed() || update.doc_changed(),
        })
    }

    pub(crate) fn or(self, other: Self) -> Self {
        Self {
            doc: self.doc || other.doc,
            selection: self.selection || other.selection,
        }
    }
}

/// A key press as the view hands it over: the DOM `KeyboardEvent.key` name and the four
/// modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Keys {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// Whether the commands asked about could run.
#[derive(Default)]
struct CanCache {
    /// The state of a revision, copied at its first question to try each command on.
    tried: Option<(u64, canvist::core::EditorState)>,
    /// Each command asked about, alone or in place of the slash query, and the answer.
    answers: Vec<(bool, RichTextCommand, bool)>,
}

/// One open document: canvist's editor (document, selection, history) and its layout.
pub(crate) struct Engine {
    editor: Editor,
    layout: DocumentLayout,
    look: EditorLook,
    /// The time of the last input, which groups typing into undo steps.
    clock: Duration,
    /// What the last copy put on the clipboard, with its structure, so a paste of the same text
    /// keeps its blocks and marks (egui's clipboard carries text only).
    copied: Option<(String, canvist::core::Slice)>,
    /// Counts the edits (selection and stored marks included), so answers about the selection
    /// are worked out once per state.
    revision: u64,
    /// Whether each command asked about could run, for `revision`.
    can_cache: RefCell<CanCache>,
    /// The document's text, by its version.
    plain: RefCell<Option<(u64, Arc<str>)>>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

impl Engine {
    /// Opens `json` with the default schema, laid out `width` wide in `look`.
    pub(crate) fn open(
        json: &Value,
        platform: Platform,
        look: EditorLook,
        width: f32,
    ) -> Result<Self, RichTextError> {
        let template = template(platform)?;
        let doc = json::read(template.schema(), json)?;
        let editor = template
            .open(doc)
            .map_err(|error| RichTextError::new(&error))?;
        let layout = DocumentLayout::new(
            editor.state().doc(),
            look.theme(),
            LayoutOptions::new(width.max(1.0)),
        );
        Ok(Self {
            editor,
            layout,
            look,
            clock: Duration::ZERO,
            copied: None,
            revision: 0,
            can_cache: RefCell::default(),
            plain: RefCell::default(),
        })
    }

    /// The document as ProseMirror JSON (RC-RICH-TEXT-EDITOR-1.3).
    pub(crate) fn to_json(&self) -> Value {
        json::write(self.editor.state().doc())
    }

    /// The document's text, one line per text block, written once per version.
    pub(crate) fn plain_text(&self) -> Arc<str> {
        let version = self.version();
        let mut plain = self.plain.borrow_mut();
        if let Some((written, text)) = &*plain
            && *written == version
        {
            return text.clone();
        }
        let doc = self.editor.state().doc();
        let text: Arc<str> = canvist::extensions::clipboard::to_plain_text_document(doc).into();
        *plain = Some((version, text.clone()));
        text
    }

    /// Whether the document is one empty text block, which shows the placeholder
    /// (RC-RICH-TEXT-EDITOR-1.4).
    fn placeholder_block(&self) -> Option<BlockId> {
        let doc = self.editor.state().doc();
        let children = doc.children(None);
        let [only] = children else {
            return None;
        };
        let inline = doc.inline(*only)?;
        inline.is_empty().then_some(*only)
    }

    /// Changes the colors and type, laying the document out again.
    pub(crate) fn set_look(&mut self, look: EditorLook) {
        if look != self.look {
            self.look = look;
            self.layout
                .set_theme(self.editor.state().doc(), self.look.theme());
        }
    }

    /// Changes the width the document wraps at.
    pub(crate) fn set_width(&mut self, width: f32) {
        self.layout
            .set_width(self.editor.state().doc(), width.max(1.0));
    }

    /// The laid-out height, estimated for blocks not measured yet.
    pub(crate) fn height(&self) -> f32 {
        self.layout.height()
    }

    /// Lays out the blocks between `top` and `bottom`. Returns how far the content at `top`
    /// moved as estimates became measurements.
    pub(crate) fn ensure(&mut self, fonts: &mut FontsView<'_>, top: f32, bottom: f32) -> f32 {
        let mut measurer = EguiMeasurer::new(fonts, self.look.weights);
        self.layout
            .ensure(self.editor.state().doc(), &mut measurer, top, bottom)
            .map_or(0.0, |update| update.shift)
    }

    /// Paints the blocks between `top` and `bottom`, with the document's top-left corner at
    /// `origin`.
    pub(crate) fn paint(
        &self,
        shapes: &mut Vec<egui::Shape>,
        fonts: &mut FontsView<'_>,
        origin: Pos2,
        options: &PaintOptions,
    ) -> Vec<paint::Slot> {
        let mut display = DisplayOptions::viewport(options.top, options.bottom);
        let selection = self.editor.state().selection();
        if options.show_selection && !selection.is_caret() {
            display = display.selection(selection);
        }
        if options.show_caret
            && let Some(point) = selection.as_caret()
        {
            display = display.caret(Caret::with_affinity(
                point,
                self.editor.state().affinity().into(),
            ));
        }
        if let (Some(block), Some(text)) = (self.placeholder_block(), &options.placeholder) {
            display = display.placeholder(block, text);
        }
        let list = self.layout.display_list(&display);
        paint::paint(shapes, fonts, origin, &list, &self.look)
    }

    /// The caret's rectangle in document coordinates, or the head of a range.
    pub(crate) fn caret_rect(&self) -> Option<Rect> {
        let head = match self.editor.state().selection() {
            Selection::Text { head, .. } => head,
            Selection::Blocks { head, .. } => Point::new(head, 0),
        };
        let rect = self.layout.caret_rect(Caret::with_affinity(
            head,
            self.editor.state().affinity().into(),
        ))?;
        Some(paint::rect(rect))
    }

    /// Whether the caret or selection head is inside a list item, where Tab nests the item.
    pub(crate) fn in_list(&self) -> bool {
        commands::list_around(self.editor.state()).is_some()
    }

    fn env_now(&mut self, now: Duration) -> Duration {
        self.clock = self.clock.max(now);
        self.clock
    }

    /// Runs `change` with a line navigator over this layout, measuring with `fonts`, and keeps
    /// the layout in step with its update.
    fn edit(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        change: impl FnOnce(&mut Editor, &mut Env<'_>) -> CommandResult,
    ) -> Changed {
        let now = self.env_now(now);
        let mut measurer = EguiMeasurer::new(fonts, self.look.weights);
        let Self { editor, layout, .. } = self;
        let mut navigator = Lines {
            layout,
            measurer: &mut measurer,
        };
        let mut env = Env::new(now, &mut navigator);
        let result = change(editor, &mut env);
        self.revision += 1;
        let update = result.ok().flatten();
        if let Some(update) = &update
            && update.doc_changed()
        {
            layout.apply(editor.state().doc(), &update.commit);
        }
        Changed::of(update.as_ref())
    }

    /// Handles a key press: a binding of the keymap (shortcuts, motion, Enter, Backspace, list
    /// keys, undo). `None` when nothing is bound or nothing applied.
    pub(crate) fn key(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        key: &str,
        keys: Keys,
    ) -> Option<Changed> {
        let modifiers = Modifiers {
            shift: keys.shift,
            ctrl: keys.ctrl,
            alt: keys.alt,
            meta: keys.meta,
        };
        let mut handled = false;
        let changed = self.edit(fonts, now, |editor, env| {
            let update = editor.handle_key(KeyPress::new(key, modifiers), env)?;
            handled = update.is_some();
            Ok(update)
        });
        handled.then_some(changed)
    }

    /// Types `text` one character at a time, as a keyboard would, so input rules apply.
    pub(crate) fn type_text(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        text: &str,
    ) -> Changed {
        let mut changed = Changed::default();
        let mut buffer = [0; 4];
        for character in text.chars() {
            let character: &str = character.encode_utf8(&mut buffer);
            changed =
                changed.or(self.edit(fonts, now, |editor, env| editor.insert_text(character, env)));
        }
        changed
    }

    /// Shows `text` as the input method's composition at the selection.
    pub(crate) fn compose(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        text: &str,
    ) -> Changed {
        // A composition stands inside one block: a line break in it shows as a space.
        let text = &text.replace(['\r', '\n'], " ");
        self.edit(fonts, now, |editor, env| editor.set_composition(text, env))
    }

    /// Ends the composition with `text`, one paragraph for each of its lines. A line break alone
    /// is the input method's Enter, which arrives as a key too: it only ends the composition
    /// (RC-RICH-TEXT-EDITOR-3.7).
    pub(crate) fn commit_composition(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        text: &str,
    ) -> Changed {
        if matches!(text, "\n" | "\r" | "\r\n") {
            return self.end_composition(fonts, now);
        }
        if !text.contains(['\r', '\n']) {
            return self.edit(fonts, now, |editor, env| {
                editor.commit_composition(text, env)
            });
        }
        let ended = if self.composing() {
            self.edit(fonts, now, |editor, env| editor.commit_composition("", env))
        } else {
            Changed::default()
        };
        ended.or(self.edit(fonts, now, |editor, env| editor.paste_text(text, env)))
    }

    /// Drops the composition.
    pub(crate) fn cancel_composition(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
    ) -> Changed {
        if self.editor.state().composition().is_none() {
            return Changed::default();
        }
        self.edit(fonts, now, Editor::cancel_composition)
    }

    /// Ends the composition, keeping the text it shows, as a browser does when focus leaves or
    /// the caret moves (RC-RICH-TEXT-EDITOR-3.6).
    pub(crate) fn end_composition(&mut self, fonts: &mut FontsView<'_>, now: Duration) -> Changed {
        if !self.composing() {
            return Changed::default();
        }
        let bound: Command = canvist::core::command(|state| {
            state.change(canvist::core::EditKind::Composition, |tr| {
                tr.set_composition(None);
                Ok(true)
            })
        });
        self.edit(fonts, now, |editor, env| editor.run(&bound, env))
    }

    /// Deletes `before` characters before the composition (or else the selection) and `after`
    /// characters after it, as an input method asks (RC-RICH-TEXT-EDITOR-3.5). At a caret, a
    /// deletion past the end of its block joins the next one, as Backspace and Delete do.
    pub(crate) fn delete_surrounding(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        before: usize,
        after: usize,
    ) -> Changed {
        self.delete_beside(fonts, now, after, true)
            .or(self.delete_beside(fonts, now, before, false))
    }

    /// Deletes `count` characters on one side of the composition or selection.
    fn delete_beside(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        mut count: usize,
        after: bool,
    ) -> Changed {
        let mut changed = Changed::default();
        while count > 0 {
            let state = self.editor.state();
            let (from, to) = match (state.composition(), state.selection()) {
                (Some(composed), _) => (composed.start_point(), composed.end_point()),
                (None, selection) => {
                    match canvist::core::position::text_range(state.doc(), selection) {
                        Some(range) => (range.from, range.to),
                        None => return changed,
                    }
                }
            };
            let point = if after { to } else { from };
            let at = point.offset as usize;
            let Some(inline) = state.doc().inline(point.block) else {
                return changed;
            };
            let text = inline.as_str();
            let beside = if after {
                text.get(at..)
            } else {
                text.get(..at)
            };
            let taken: (usize, usize) = {
                let chars = beside.unwrap_or_default().chars();
                let sizes: Vec<usize> = if after {
                    chars.take(count).map(char::len_utf8).collect()
                } else {
                    chars.rev().take(count).map(char::len_utf8).collect()
                };
                (sizes.len(), sizes.iter().sum())
            };
            let step = if taken.0 > 0 {
                let range = if after {
                    at..at + taken.1
                } else {
                    at - taken.1..at
                };
                let range = u32::try_from(range.start).unwrap_or(point.offset)
                    ..u32::try_from(range.end).unwrap_or(point.offset);
                let block = point.block;
                let bound: Command = canvist::core::command(move |state| {
                    state.change(canvist::core::EditKind::Deleting, |tr| {
                        tr.delete_text(block, range.clone())?;
                        Ok(true)
                    })
                });
                count -= taken.0;
                self.edit(fonts, now, |editor, env| editor.run(&bound, env))
            } else if from == to && !self.composing() {
                count -= 1;
                let key = if after { "Delete" } else { "Backspace" };
                self.key(fonts, now, key, Keys::default())
                    .unwrap_or_default()
            } else {
                return changed;
            };
            if step == Changed::default() {
                return changed;
            }
            changed = changed.or(step);
        }
        changed
    }

    /// Whether an input method composition is running.
    pub(crate) fn composing(&self) -> bool {
        self.editor.state().composition().is_some()
    }

    /// Runs a library command (a toolbar's or a menu's).
    pub(crate) fn run(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        command: &RichTextCommand,
    ) -> Changed {
        match command {
            RichTextCommand::Undo => self.edit(fonts, now, Editor::undo),
            RichTextCommand::Redo => self.edit(fonts, now, Editor::redo),
            command @ (RichTextCommand::ToggleMark { .. }
            | RichTextCommand::SetBlock { .. }
            | RichTextCommand::ToggleWrap { .. }
            | RichTextCommand::InsertText { .. }
            | RichTextCommand::SetLink { .. }
            | RichTextCommand::Insert { .. }
            | RichTextCommand::MoveBlock { .. }
            | RichTextCommand::DuplicateBlock
            | RichTextCommand::DeleteBlock) => {
                let command = command.clone();
                let bound: Command =
                    canvist::core::command(move |state| commands::apply(state, &command));
                self.edit(fonts, now, |editor, env| editor.run(&bound, env))
            }
        }
    }

    /// Whether `command` would change the document or the selection now.
    pub(crate) fn can(&self, command: &RichTextCommand) -> bool {
        match command {
            RichTextCommand::Undo => return self.editor.can_undo(),
            RichTextCommand::Redo => return self.editor.can_redo(),
            RichTextCommand::ToggleMark { .. }
            | RichTextCommand::SetBlock { .. }
            | RichTextCommand::ToggleWrap { .. }
            | RichTextCommand::InsertText { .. }
            | RichTextCommand::SetLink { .. }
            | RichTextCommand::Insert { .. }
            | RichTextCommand::MoveBlock { .. }
            | RichTextCommand::DuplicateBlock
            | RichTextCommand::DeleteBlock => {}
        }
        self.cached(false, command, |state| {
            state
                .dry_run(|state| commands::apply(state, command))
                .unwrap_or(false)
        })
    }

    /// Whether `command` could run in place of the slash query (RC-RICH-TEXT-EDITOR-8.1).
    pub(crate) fn can_slash(&self, command: &RichTextCommand) -> bool {
        self.cached(true, command, |state| slash::can_run(state, command))
    }

    /// Asks `check`, which leaves the state as it was, once per revision about a copy of it.
    fn cached(
        &self,
        slash: bool,
        command: &RichTextCommand,
        check: impl FnOnce(&mut canvist::core::EditorState) -> bool,
    ) -> bool {
        let mut cache = self.can_cache.borrow_mut();
        let CanCache { tried, answers } = &mut *cache;
        let (_, state) = match tried {
            Some(kept) if kept.0 == self.revision => kept,
            _ => {
                answers.clear();
                tried.insert((self.revision, self.editor.state().clone()))
            }
        };
        if let Some((_, _, can)) = answers
            .iter()
            .find(|(kind, asked, _)| *kind == slash && asked == command)
        {
            return *can;
        }
        let can = check(state);
        answers.push((slash, command.clone(), can));
        can
    }

    /// The selection.
    pub(crate) fn selection(&self) -> Selection {
        self.editor.state().selection()
    }

    /// The document's version, which every edit changes.
    pub(crate) fn version(&self) -> u64 {
        self.editor.state().doc().version()
    }

    /// The slash query at the caret, if any.
    pub(crate) fn slash(&self) -> Option<SlashQuery> {
        slash::find(self.editor.state())
    }

    /// Removes the slash query and runs `command` in its place, as one edit.
    pub(crate) fn run_slash(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        command: &RichTextCommand,
    ) -> Changed {
        let command = command.clone();
        let bound: Command = canvist::core::command(move |state| slash::run(state, &command));
        self.edit(fonts, now, |editor, env| editor.run(&bound, env))
    }

    /// The caret's rectangle at `point`, in document coordinates.
    pub(crate) fn point_rect(&self, point: Point) -> Option<Rect> {
        self.layout.caret_rect(Caret::new(point)).map(paint::rect)
    }

    /// The lines of text between `top` and `bottom` (document coordinates), in document order.
    pub(crate) fn text_lines(&self, top: f32, bottom: f32) -> Vec<TextLine> {
        let doc = self.editor.state().doc();
        let last = self.layout.blocks_between(top, f32::INFINITY);
        let last = last.last().copied();
        let mut found = Vec::new();
        for block in self.layout.blocks_between(top, bottom) {
            let (Some(inline), Some(lines)) = (doc.inline(block), self.layout.line_ranges(block))
            else {
                continue;
            };
            let count = lines.len();
            for (index, line) in lines.into_iter().enumerate() {
                let caret = Caret::new(Point::new(block, line.start));
                let Some(caret) = self.layout.caret_rect(caret).map(paint::rect) else {
                    continue;
                };
                if caret.bottom() < top || caret.top() > bottom {
                    continue;
                }
                let part = line.start as usize..line.end as usize;
                let text = str_part(inline.as_str(), part).to_owned();
                // The last edge belongs to this line, not to the start of the next.
                let starts = text
                    .char_indices()
                    .map(|(at, _)| (line.start + at as u32, Affinity::Downstream));
                let mut edges = Vec::new();
                let offsets = starts.chain([(line.end, Affinity::Upstream)]);
                self.layout.caret_xs_in_block(block, offsets, &mut edges);
                found.push(TextLine {
                    block,
                    start: line.start,
                    text,
                    rect: super::access::line_rect(&edges, caret),
                    edges,
                    ends_block: index + 1 == count && Some(block) != last,
                });
            }
        }
        found
    }

    /// Where `block` comes among the document's rows.
    pub(crate) fn block_order(&self, block: BlockId) -> Option<usize> {
        self.layout.block_order(block)
    }

    /// The top-level blocks with rows between `top` and `bottom` (document coordinates), with
    /// their boxes, in document order.
    pub(crate) fn top_blocks_between(&self, top: f32, bottom: f32) -> Vec<(BlockId, Rect)> {
        let doc = self.editor.state().doc();
        let mut found: Vec<(BlockId, Rect)> = Vec::new();
        for block in self.layout.blocks_between(top, bottom) {
            let top_level = canvist::core::position::ancestors_or_self(doc, block)
                .last()
                .unwrap_or(block);
            if found.last().is_some_and(|(last, _)| *last == top_level) {
                continue;
            }
            if let Some(rect) = self.layout.block_rect(top_level) {
                found.push((top_level, paint::rect(rect)));
            }
        }
        found
    }

    /// The box of block `id`, in document coordinates.
    pub(crate) fn block_rect(&self, id: BlockId) -> Option<Rect> {
        self.layout.block_rect(id).map(paint::rect)
    }

    /// The first top-level block the selection touches.
    pub(crate) fn selected_top_block(&self) -> Option<BlockId> {
        let state = self.editor.state();
        let range = blocks::top_blocks(state)?;
        state.doc().children(None).get(range.start).copied()
    }

    /// The index of top-level block `id`, and how many top-level blocks there are.
    pub(crate) fn top_index(&self, id: BlockId) -> Option<(usize, usize)> {
        let doc = self.editor.state().doc();
        let index = doc.children(None).iter().position(|&child| child == id)?;
        Some((index, doc.children(None).len()))
    }

    /// Selects top-level block `id` (the block menu acts on it), unless the selection already
    /// touches it among several blocks.
    pub(crate) fn select_block(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        id: BlockId,
    ) -> Changed {
        let state = self.editor.state();
        let doc = state.doc();
        if let Some(range) = blocks::top_blocks(state)
            && let Some(index) = doc.children(None).iter().position(|&child| child == id)
            && range.contains(&index)
        {
            return Changed::default();
        }
        let selection = blocks::start_in(doc, id);
        self.edit(fonts, now, |editor, env| editor.select(selection, env))
    }

    /// Moves top-level block `id` into the gap before the block at `gap` (or after the last), as
    /// one edit, and selects it (RC-RICH-TEXT-EDITOR-9.2). `false` when that leaves it in place.
    pub(crate) fn drop_block(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        id: BlockId,
        gap: usize,
    ) -> Changed {
        let bound: Command =
            canvist::core::command(move |state| blocks::drop_block(state, id, gap));
        self.edit(fonts, now, |editor, env| editor.run(&bound, env))
    }

    /// Whether `command`'s effect holds at the selection.
    pub(crate) fn is_active(&self, command: &RichTextCommand) -> bool {
        commands::is_active(self.editor.state(), command)
    }

    /// Whether the schema has what `command` needs.
    pub(crate) fn supports(&self, command: &RichTextCommand) -> bool {
        commands::supports(self.editor.state(), command)
    }

    /// The address of the link at the selection.
    pub(crate) fn link(&self) -> Option<String> {
        commands::link_at(self.editor.state())
    }

    /// Whether the selection is a caret.
    pub(crate) fn is_selection_empty(&self) -> bool {
        self.editor.state().selection().is_caret()
    }

    /// The selected text's bounds in document coordinates, for a range of text.
    pub(crate) fn selection_rect(&self) -> Option<Rect> {
        let selection = self.editor.state().selection();
        if selection.is_caret() || !matches!(selection, Selection::Text { .. }) {
            return None;
        }
        self.layout.selection_bounds(&selection).map(paint::rect)
    }

    /// Ticks or clears the task `block` (RC-RICH-TEXT-EDITOR-2.3).
    pub(crate) fn set_checked(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        block: BlockId,
        checked: bool,
    ) -> Changed {
        let bound: Command = canvist::core::command(move |state| {
            canvist::core::commands::set_block_attrs(
                state,
                block,
                &Attrs::new().with("checked", checked),
            )
        });
        self.edit(fonts, now, |editor, env| editor.run(&bound, env))
    }

    /// The text of block `block` and the blocks inside it, such as a task's.
    pub(crate) fn block_text(&self, block: BlockId) -> String {
        fn collect(doc: &Document, block: BlockId, text: &mut String) {
            if let Some(inline) = doc.inline(block) {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(inline.as_str());
            }
            if let Some(found) = doc.block(block) {
                for child in found.children() {
                    collect(doc, *child, text);
                }
            }
        }
        let mut text = String::new();
        collect(self.editor.state().doc(), block, &mut text);
        text
    }

    /// The caret nearest document point `at`.
    fn hit(&self, at: Pos2) -> Option<Caret> {
        self.layout.hit_test(at.x, at.y)
    }

    /// Puts the caret at document point `at`, or with `extend` moves the selection's head there.
    pub(crate) fn click(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        at: Pos2,
        extend: bool,
    ) -> Changed {
        let Some(caret) = self.hit(at) else {
            return Changed::default();
        };
        let anchor = match (extend, self.editor.state().selection()) {
            (true, Selection::Text { anchor, .. }) => anchor,
            _ => caret.point,
        };
        let affinity = caret.affinity.into();
        self.edit(fonts, now, |editor, env| {
            editor.select_with_affinity(Selection::text(anchor, caret.point), affinity, env)
        })
    }

    /// Selects from `anchor` (document coordinates) to `at`, as a drag does.
    pub(crate) fn drag(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        anchor: Pos2,
        at: Pos2,
    ) -> Changed {
        let (Some(start), Some(end)) = (self.hit(anchor), self.hit(at)) else {
            return Changed::default();
        };
        let affinity = end.affinity.into();
        self.edit(fonts, now, |editor, env| {
            editor.select_with_affinity(Selection::text(start.point, end.point), affinity, env)
        })
    }

    /// Selects the word at document point `at` (a double click), or with `whole_block` its whole
    /// text block (a triple click).
    pub(crate) fn select_at(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        at: Pos2,
        whole_block: bool,
    ) -> Changed {
        let Some(caret) = self.hit(at) else {
            return Changed::default();
        };
        let point = caret.point;
        let Some(text) = self
            .editor
            .state()
            .doc()
            .inline(point.block)
            .map(|inline| inline.as_str().to_owned())
        else {
            return Changed::default();
        };
        let (start, end) = if whole_block {
            (0, text.len())
        } else {
            word_around(&text, point.offset as usize)
        };
        let anchor = Point::new(point.block, u32::try_from(start).unwrap_or(point.offset));
        let head = Point::new(point.block, u32::try_from(end).unwrap_or(point.offset));
        self.edit(fonts, now, |editor, env| {
            editor.select(Selection::text(anchor, head), env)
        })
    }

    /// The selection as text for the clipboard, remembering its structure for a paste back.
    pub(crate) fn copy(&mut self) -> Option<String> {
        let slice = self.editor.copy().ok()?;
        let text = canvist::extensions::clipboard::to_plain_text(self.editor.schema(), &slice);
        if text.is_empty() {
            return None;
        }
        self.copied = Some((text.clone(), slice));
        Some(text)
    }

    /// Copies the selection and deletes it.
    pub(crate) fn cut(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
    ) -> (Option<String>, Changed) {
        let Some(text) = self.copy() else {
            return (None, Changed::default());
        };
        let changed = self.edit(fonts, now, |editor, env| {
            editor.cut(env).map(|(_, update)| update)
        });
        (Some(text), changed)
    }

    /// Pastes `text`: with the blocks and marks it was copied with when it is what this editor
    /// last copied, else as plain text, one paragraph per line (verbatim in code).
    pub(crate) fn paste(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        text: &str,
    ) -> Changed {
        let slice = self
            .copied
            .as_ref()
            .filter(|(copied, _)| copied == text)
            .map(|(_, slice)| slice.clone());
        self.edit(fonts, now, |editor, env| match slice {
            Some(slice) => editor.paste(slice, env),
            None => editor.paste_text(text, env),
        })
    }

    /// Replaces the document with `json` as one undo step of its own, so undo brings the earlier
    /// document back, and changes only the top-level blocks that differ, so the selection stays
    /// where it was in the others (RC-RICH-TEXT-EDITOR-4.2). Where the replacement cannot be one
    /// edit, the document is opened afresh.
    pub(crate) fn replace_document(
        &mut self,
        fonts: &mut FontsView<'_>,
        now: Duration,
        json: &Value,
    ) -> Result<(), RichTextError> {
        let doc = json::read(self.editor.schema(), json)?;
        let next = json::write(&doc);
        let (range, len) = changed_blocks(&self.to_json(), &next);
        let trees: Vec<_> = slice_part(doc.children(None), range.start..range.start + len)
            .iter()
            .filter_map(|&id| doc.tree(id))
            .collect();
        let command = canvist::core::command(move |state| {
            blocks::replace_blocks(state, range.clone(), trees.clone())
        });
        self.edit(fonts, now, |editor, env| editor.run(&command, env));
        if self.to_json() != next {
            let template = template(self.editor.platform())?;
            self.editor = template
                .open(doc)
                .map_err(|error| RichTextError::new(&error))?;
            self.layout = DocumentLayout::new(
                self.editor.state().doc(),
                self.look.theme(),
                *self.layout.options(),
            );
            self.revision += 1;
        }
        Ok(())
    }
}

/// The top-level blocks of `before` that `after` replaces, and how many stand in their place: what
/// is left between the blocks both documents start and end with.
fn changed_blocks(before: &Value, after: &Value) -> (std::ops::Range<usize>, usize) {
    let blocks = |doc: &Value| {
        let content = doc.get("content").and_then(Value::as_array);
        content.cloned().unwrap_or_default()
    };
    let (before, after) = (blocks(before), blocks(after));
    let same = |(old, new): &(&Value, &Value)| old == new;
    let start = before.iter().zip(&after).take_while(same).count();
    let rest = before.len().min(after.len()) - start;
    let end = (before.iter().rev().zip(after.iter().rev()))
        .take(rest)
        .take_while(same)
        .count();
    (start..before.len() - end, after.len() - end - start)
}

/// canvist's line navigation over this layout, for the document the editor passes in.
struct Lines<'a> {
    layout: &'a mut DocumentLayout,
    measurer: &'a mut dyn canvist::layout::TextMeasurer,
}

impl LineNavigator for Lines<'_> {
    fn vertical(
        &mut self,
        doc: &Document,
        from: canvist::core::Caret,
        direction: canvist::core::VerticalDirection,
        goal_x: Option<f32>,
    ) -> Result<Option<canvist::core::VerticalMotion>, NavigationError> {
        let mut navigator = self.layout.navigator(doc, &mut *self.measurer);
        navigator
            .vertical(from.into(), direction.into(), goal_x)
            .map(|motion| motion.map(Into::into))
            .map_err(|error| NavigationError::new(&error))
    }

    fn line_edge(
        &mut self,
        doc: &Document,
        at: canvist::core::Caret,
        edge: canvist::core::LineEdge,
    ) -> Result<canvist::core::Caret, NavigationError> {
        let mut navigator = self.layout.navigator(doc, &mut *self.measurer);
        navigator
            .line_edge(at.into(), edge.into())
            .map(Into::into)
            .map_err(|error| NavigationError::new(&error))
    }
}

/// The byte range of the word around `offset` in `text`: a run of word characters, else the
/// single character there.
fn word_around(text: &str, offset: usize) -> (usize, usize) {
    use unicode_segmentation::UnicodeSegmentation;
    let mut start = 0;
    for (index, word) in text.split_word_bound_indices() {
        let end = index + word.len();
        if offset < end || end == text.len() {
            start = index;
            return (start, end);
        }
    }
    (start, text.len())
}

/// Turns an egui key press into its DOM `KeyboardEvent.key` name, which canvist's keymaps use.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's keys: only the named ones act here, and egui adds more"
)]
pub(crate) fn key_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    Some(match key {
        Key::Enter => "Enter",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        Key::Tab => "Tab",
        Key::Escape => "Escape",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Space => " ",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Minus => "-",
        Key::Period => ".",
        Key::Comma => ",",
        Key::Slash => "/",
        Key::Backslash => "\\",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Backtick => "`",
        Key::Equals => "=",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::A => "a",
        Key::B => "b",
        Key::C => "c",
        Key::D => "d",
        Key::E => "e",
        Key::F => "f",
        Key::G => "g",
        Key::H => "h",
        Key::I => "i",
        Key::J => "j",
        Key::K => "k",
        Key::L => "l",
        Key::M => "m",
        Key::N => "n",
        Key::O => "o",
        Key::P => "p",
        Key::Q => "q",
        Key::R => "r",
        Key::S => "s",
        Key::T => "t",
        Key::U => "u",
        Key::V => "v",
        Key::W => "w",
        Key::X => "x",
        Key::Y => "y",
        Key::Z => "z",
        _ => return None,
    })
}

/// The point at byte `offset` of text block `block`.
pub(crate) fn point(block: BlockId, offset: u32) -> Point {
    Point::new(block, offset)
}

/// The document point under screen point `at`, for a widget whose document starts at `origin`.
pub(crate) fn to_document(at: Pos2, origin: Pos2) -> Pos2 {
    pos2(at.x - origin.x, at.y - origin.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_theme::Theme;
    use serde_json::json;

    // RC-RICH-TEXT-EDITOR-1.1, 5.2: the text for assistive technology is written once per version
    // of the document, and asking what a command could do changes nothing.
    #[test]
    fn questions_write_nothing_again() {
        let ctx = egui::Context::default();
        let look = EditorLook::new(&Theme::of_ctx(&ctx), egui::Color32::LIGHT_BLUE, false);
        let doc = json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "One" }] },
            { "type": "paragraph", "content": [{ "type": "text", "text": "Two" }] },
        ] });
        let mut engine = Engine::open(&doc, Platform::Other, look, 300.0).unwrap();
        let text = engine.plain_text();
        assert!(Arc::ptr_eq(&text, &engine.plain_text()));
        let insert = RichTextCommand::InsertText {
            text: "Zero ".to_owned(),
        };
        let bold = RichTextCommand::ToggleMark {
            mark: "bold".to_owned(),
        };
        for command in [&insert, &RichTextCommand::DeleteBlock, &bold, &insert] {
            assert!(engine.can(command), "{command:?}");
        }
        assert!(!engine.can_slash(&insert));
        assert_eq!(engine.to_json(), doc);
        assert!(Arc::ptr_eq(&text, &engine.plain_text()));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.fonts_mut(|fonts| engine.run(fonts, Duration::ZERO, &insert));
        });
        output.textures_delta.clear();
        assert_eq!(engine.plain_text().lines().next(), Some("Zero One"));
    }
}
