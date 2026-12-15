//! `RichTextController`: the editor's state at the selection and the commands that change the
//! document, for chrome drawn inside the editor (RC-RICH-TEXT-EDITOR-5.2), as ui-components'
//! `useRichTextController` gives.

use egui::{Context, Id, Rect, Response};

use super::RichTextCommand;
use super::view::Surface;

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
        self.surface.queue(command);
        self.focus();
        self.ctx.request_repaint();
        true
    }

    /// Moves focus into the document, keeping its selection.
    pub fn focus(&mut self) {
        self.ctx
            .memory_mut(|memory| memory.request_focus(self.content));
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
}
