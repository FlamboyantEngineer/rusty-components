//! `RichTextController`: the editor's state at the selection and the commands that change the
//! document, for chrome drawn inside the editor (RC-RICH-TEXT-EDITOR-5.2), as ui-components'
//! `useRichTextController` gives.

use crate::common::memory;

use egui::{Context, Id, Rect, Response};

use super::RichTextCommand;
use super::engine::BlockId;
use super::view::{Pending, Surface};

/// The enclosing [`RichTextEditor`](super::RichTextEditor)'s controller, which its
/// [`toolbar`](super::RichTextEditor::toolbar) and
/// [`chrome`](super::RichTextEditor::chrome) closures receive: what holds at the selection,
/// and [`Self::run`] to change the document.
pub struct RichTextController<'a> {
    surface: &'a mut Surface,
    editable: bool,
    content: Id,
    ctx: Context,
    focus_inside: bool,
}

impl std::fmt::Debug for RichTextController<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RichTextController")
            .field("editable", &self.editable)
            .finish_non_exhaustive()
    }
}

impl<'a> RichTextController<'a> {
    pub(super) fn new(surface: &'a mut Surface, editable: bool, content: Id, ctx: Context) -> Self {
        Self {
            surface,
            editable,
            content,
            ctx,
            focus_inside: false,
        }
    }

    /// The reader may change the document: it is neither read-only nor disabled.
    pub fn is_editable(&self) -> bool {
        self.editable && self.surface.engine().is_some()
    }

    /// The selection is a caret.
    pub fn is_selection_empty(&self) -> bool {
        self.surface
            .engine()
            .is_none_or(super::engine::Engine::is_selection_empty)
    }

    /// The address of the link at the selection, if any.
    pub fn link(&self) -> Option<String> {
        self.surface.engine().and_then(super::engine::Engine::link)
    }

    /// Whether the schema has the node or mark types `command` needs.
    pub fn supports(&self, command: &RichTextCommand) -> bool {
        self.surface
            .engine()
            .is_some_and(|engine| engine.supports(command))
    }

    /// Whether `command` would change the document at the selection now.
    pub fn can(&self, command: &RichTextCommand) -> bool {
        self.is_editable()
            && self
                .surface
                .engine()
                .is_some_and(|engine| engine.can(command))
    }

    /// Whether `command`'s effect holds at the selection, for a toggle's pressed state.
    pub fn is_active(&self, command: &RichTextCommand) -> bool {
        self.surface
            .engine()
            .is_some_and(|engine| engine.is_active(command))
    }

    /// Runs `command` at the selection and sends focus back to the document; returns whether it
    /// ran. A command run from the toolbar applies before the document draws this frame; one
    /// run after it, on the next.
    pub fn run(&mut self, command: RichTextCommand) -> bool {
        if !self.can(&command) {
            return false;
        }
        self.surface.queue(Pending::Command(command));
        self.focus();
        self.ctx.request_repaint();
        true
    }

    /// Moves focus into the document, keeping its selection.
    pub fn focus(&mut self) {
        self.ctx
            .memory_mut(|memory| memory.request_focus(self.content));
    }

    /// Runs the command a menu of chrome gave, if any. The closing menu hands focus back to its
    /// `button` in the next frame: this takes it to the document.
    pub(super) fn run_from_menu(
        &mut self,
        ui: &egui::Ui,
        button: &Response,
        chosen: Option<RichTextCommand>,
    ) {
        let refocus_id = button.id.with("refocus");
        if let Some(command) = chosen {
            if !self.run(command) {
                self.focus();
            }
            memory::store(ui.ctx(), refocus_id, true);
        } else if ui
            .data_mut(|data| data.remove_temp::<bool>(refocus_id))
            .is_some()
        {
            self.focus();
        }
    }

    /// Counts focus on `control` as focus inside the editor, so moving between the document and
    /// its chrome neither commits the value nor hides the selection.
    pub fn track_focus(&mut self, control: &Response) {
        self.focus_inside |= control.has_focus() || control.gained_focus();
    }

    /// Counts focus inside chrome the controller does not see, such as a floating toolbar.
    pub(super) fn note_focus(&mut self, focused: bool) {
        self.focus_inside |= focused;
    }

    /// Whether a control passed to [`Self::track_focus`] has focus.
    pub(super) fn focus_inside(&self) -> bool {
        self.focus_inside
    }

    /// The selection in the document.
    pub(super) fn selection(&self) -> Option<super::engine::Selection> {
        self.surface.engine().map(super::engine::Engine::selection)
    }

    /// The selected text's box on screen, as the document last drew it.
    pub(super) fn selection_rect(&self) -> Option<Rect> {
        self.surface.selection_rect()
    }

    /// The document has focus.
    pub(super) fn document_focused(&self) -> bool {
        self.ctx.memory(|memory| memory.has_focus(self.content))
    }

    /// Alt+F10 asked to move focus into the selection toolbar; taken once.
    pub(super) fn take_toolbar_focus(&mut self) -> bool {
        self.surface.take_toolbar_focus()
    }

    /// The content's id.
    pub(super) fn content(&self) -> Id {
        self.content
    }

    /// The slash query at the caret, while the document has focus and can change, with the
    /// slash's box on screen.
    pub(super) fn slash(&self) -> Option<(super::engine::SlashQuery, Rect)> {
        if !self.is_editable() || !self.document_focused() {
            return None;
        }
        let engine = self.surface.engine()?;
        let slash = engine.slash()?;
        let (origin, surface) = self.surface.placement()?;
        let rect = engine
            .point_rect(super::engine::point(slash.block, slash.from))?
            .translate(origin.to_vec2());
        surface.contains(rect.center()).then_some((slash, rect))
    }

    /// Whether `command` could run in place of the slash query.
    pub(super) fn can_slash(&self, command: &RichTextCommand) -> bool {
        self.is_editable()
            && self
                .surface
                .engine()
                .is_some_and(|engine| engine.can_slash(command))
    }

    /// Runs `command` in place of the slash query, keeping focus in the document.
    pub(super) fn run_slash(&mut self, command: RichTextCommand) {
        self.surface.queue(Pending::Slash(command));
        self.focus();
        self.ctx.request_repaint();
    }

    /// The open slash menu takes the list keys from the document.
    pub(super) fn take_menu_keys(&mut self) {
        self.surface.take_menu_keys();
    }

    /// Keeps a gutter of `width` before the document (`data-gutter`).
    pub(super) fn keep_gutter(&mut self, width: f32) {
        self.surface.keep_gutter(width);
    }

    /// The surface's box on screen, as last drawn.
    pub(super) fn surface_rect(&self) -> Option<Rect> {
        self.surface.placement().map(|(_, rect)| rect)
    }

    /// The top-level blocks the surface shows, with their boxes on screen (their full width
    /// spanning the gutter), in document order.
    pub(super) fn visible_blocks(&self) -> Vec<(BlockId, Rect)> {
        let (Some(engine), Some((origin, surface))) =
            (self.surface.engine(), self.surface.placement())
        else {
            return Vec::new();
        };
        let top = surface.top() - origin.y;
        let bottom = surface.bottom() - origin.y;
        engine
            .top_blocks_between(top, bottom)
            .into_iter()
            .map(|(id, rect)| (id, rect.translate(origin.to_vec2())))
            .collect()
    }

    /// The box on screen of top-level block `id`.
    pub(super) fn block_rect(&self, id: BlockId) -> Option<Rect> {
        let (origin, _) = self.surface.placement()?;
        let engine = self.surface.engine()?;
        engine
            .block_rect(id)
            .map(|rect| rect.translate(origin.to_vec2()))
    }

    /// The first top-level block the selection touches.
    pub(super) fn selected_block(&self) -> Option<BlockId> {
        self.surface.engine()?.selected_top_block()
    }

    /// The index of top-level block `id` and the number of top-level blocks.
    pub(super) fn top_index(&self, id: BlockId) -> Option<(usize, usize)> {
        self.surface.engine()?.top_index(id)
    }

    /// The document's version, which every edit changes.
    pub(super) fn version(&self) -> u64 {
        self.surface
            .engine()
            .map_or(0, super::engine::Engine::version)
    }

    /// Selects top-level block `id`, unless the selection already spans it among others.
    pub(super) fn select_block(&mut self, id: BlockId) {
        self.surface.queue(Pending::Select(id));
        self.ctx.request_repaint();
    }

    /// Drops dragged block `block` into gap `gap`, if the document is still at `version`.
    pub(super) fn drop_block(&mut self, block: BlockId, gap: usize, version: u64) {
        self.surface.queue(Pending::Drop {
            block,
            gap,
            version,
        });
        self.focus();
        self.ctx.request_repaint();
    }
}
