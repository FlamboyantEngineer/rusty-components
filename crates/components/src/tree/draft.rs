//! The row of an item that is not there yet: its name is typed in place (RC-TREE-10).

use std::collections::BTreeSet;

use egui::{Id, Key, Modifiers, Rect, Role, Sense, Ui, accesskit, pos2, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::{NameField, Pass, Tree, TreeMemory, TreeState, model::Visit};
use crate::common::{access, focus_is_free, setters};
use crate::{Button, Glyph, Variant};

/// How many passes a new draft asks for its place in view and for the focus: scrolling, and rows
/// that grow with the draft's buttons, each take more passes.
const ASKS: u8 = 12;

/// A row for a new item, whose name the reader types (RC-TREE-10). The owner keeps it for as long
/// as it shows and gives it to [`Tree::draft`]; nothing is created until
/// [`TreeDraftAction::Create`] comes back.
///
/// ```no_run
/// # let ctx = egui::Context::default();
/// # egui::Area::new(egui::Id::unique("a")).show(&ctx, |ui| {
/// # let nodes = vec![rusty_components::TreeNode::new("notes", "Notes")];
/// # let mut state = rusty_components::TreeState::default();
/// # let create = |_: Option<&str>, _: &str| -> Result<(), String> { Ok(()) };
/// use rusty_components::{Glyph, Tree, TreeDraft, TreeDraftAction};
///
/// let mut draft = Some(TreeDraft::new("File name").parent("notes").icon(Glyph::Document));
/// let response = Tree::new("files", "Files")
///     .draft(draft.as_mut())
///     .show(ui, &nodes, &mut state, |_, _| {});
/// match (response.draft, &mut draft) {
///     (Some(TreeDraftAction::Create(name)), Some(open)) => {
///         match create(open.parent.as_deref(), &name) {
///             Ok(()) => draft = None,
///             Err(message) => open.error = Some(message),
///         }
///     }
///     (Some(TreeDraftAction::Cancel), _) => draft = None,
///     (Some(TreeDraftAction::Create(_)) | None, _) => {}
/// }
/// # });
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use = "give it to `tree.draft(Some(&mut draft))`"]
pub struct TreeDraft {
    /// The row the item goes under; the top of the tree without one.
    pub parent: Option<String>,
    /// What the reader typed so far.
    pub text: String,
    /// Why the name is refused, shown under the row. Typing clears it.
    pub error: Option<String>,
    label: String,
    placeholder: String,
    icon: Option<Glyph>,
    buttons: Option<(String, String)>,
}

impl TreeDraft {
    /// A new item at the top of the tree, whose name field is called `label`, such as "File name".
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    setters! {
        /// The row the item goes under, which opens for it with every row above it.
        parent(id: impl Into<String>) = Some(id.into());
        /// The name to start from, selected, so that typing replaces it; empty by default.
        text(text: impl Into<String>) = text.into();
        /// What the empty field shows, such as "notes.txt".
        placeholder(text: impl Into<String>) = text.into();
        /// The icon before the field, where rows have theirs.
        icon(icon: Glyph) = Some(icon);
    }

    /// Adds a check and a cross after the field, for a reader without a keyboard at hand, called
    /// `create` and `cancel`.
    pub fn buttons(mut self, create: impl Into<String>, cancel: impl Into<String>) -> Self {
        self.buttons = Some((create.into(), cancel.into()));
        self
    }
}

/// What the reader did with a [`TreeDraft`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeDraftAction {
    /// Create the item under this name, trimmed and never blank. The owner drops the draft, or
    /// keeps it with an [`TreeDraft::error`]: the field then takes the focus again.
    Create(String),
    /// Drop the draft: Escape, the cross, or its parent closed or left the tree.
    Cancel,
}

/// What the tree keeps of the draft it shows.
#[derive(Clone, Debug, Default)]
pub(super) struct DraftMemory {
    parent: Option<String>,
    /// The filter its parent was opened under.
    query: Option<String>,
    /// It was drawn in the last pass.
    shown: bool,
    /// The passes in which it still asks for the focus and its place in view.
    asks: u8,
    /// The reader answered; a draft that stays asks for the focus again.
    answered: bool,
    /// What in its row had the focus last.
    held: Option<Id>,
    /// The rows its error takes.
    error_rows: usize,
}

/// Where the draft's row goes among the lines.
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftPlace {
    /// Its parent's visit; the top of the tree without one.
    pub parent: Option<usize>,
    /// The rows its error takes under it.
    pub error_rows: usize,
}

impl TreeMemory {
    /// Takes in the owner's draft before the rows are laid out: opens the way to a new one, also
    /// again under another filter, and hands the focus on from one that went. Gives where its row
    /// goes, and whether that opened a row.
    pub(super) fn follow_draft(
        &mut self,
        ui: &Ui,
        draft: Option<&TreeDraft>,
        visits: &[Visit<'_>],
        filter: Option<&str>,
        state: &mut TreeState,
    ) -> (Option<DraftPlace>, bool) {
        let Some(draft) = draft else {
            if let Some(last) = self.draft.take()
                && let Some(row) = last.parent.or_else(|| self.stop.clone())
                && let Some(held) = last.held.or(last.answered.then_some(Id::NULL))
                && self.pending_focus.is_none()
                && focus_is_free(ui, held)
            {
                self.stop = Some(row.clone());
                self.pending_focus = Some(row);
            }
            return (None, false);
        };
        let known = self
            .draft
            .take_if(|last| last.parent == draft.parent)
            .unwrap_or_else(|| {
                // A menu of a row that started it gives the focus back to the row.
                self.pending_focus = None;
                DraftMemory {
                    parent: draft.parent.clone(),
                    asks: ASKS,
                    ..DraftMemory::default()
                }
            });
        let known = self.draft.insert(known);
        if std::mem::take(&mut known.answered) {
            known.asks = ASKS;
        }
        let error_rows = if draft.error.is_some() {
            known.error_rows.max(1)
        } else {
            0
        };
        let mut place = DraftPlace {
            parent: None,
            error_rows,
        };
        let Some(id) = &draft.parent else {
            return (Some(place), false);
        };
        let Some(parent) = visits.iter().position(|visit| &visit.node.id == id) else {
            return (None, false);
        };
        place.parent = Some(parent);
        let mut opened = false;
        if known.query.as_deref() != Some(filter.unwrap_or_default()) {
            known.query = Some(filter.unwrap_or_default().to_owned());
            let expanded = if filter.is_some() {
                &mut self.filter_expanded
            } else {
                &mut state.expanded
            };
            for up in ancestry(visits, parent) {
                if let Some(visit) = visits.get(up) {
                    opened |= expanded.insert(visit.node.id.clone());
                }
            }
        }
        (Some(place), opened)
    }

    /// Whether the draft's row went out of the tree by itself since the last pass, now that it is
    /// `shown` or not: its parent closed or left.
    pub(super) fn draft_left(&mut self, shown: bool) -> bool {
        self.draft
            .as_mut()
            .is_some_and(|draft| std::mem::replace(&mut draft.shown, shown) && !shown)
    }
}

/// The visit at `at` and those it is under.
fn ancestry<'v>(visits: &'v [Visit<'_>], at: usize) -> impl Iterator<Item = usize> + 'v {
    std::iter::successors(Some(at), |at| {
        visits.get(*at).and_then(|visit| visit.parent)
    })
}

/// The rows a filter shows, with the way to the draft's parent.
pub(super) fn show_way(
    shown: &BTreeSet<usize>,
    visits: &[Visit<'_>],
    at: usize,
) -> BTreeSet<usize> {
    shown.iter().copied().chain(ancestry(visits, at)).collect()
}

impl Tree<'_> {
    /// The draft's row at `level` in `rect`, and its error in the `error_rows` rows under it.
    pub(super) fn draft_row(
        &self,
        ui: &mut Ui,
        pass: &mut Pass<'_, '_>,
        (level, error_rows): (usize, usize),
        rect: Rect,
        theme: &Theme,
    ) {
        let Some(draft) = pass.draft.take() else {
            return;
        };
        let tokens = theme.tokens;
        let id = pass.id.with("draft");
        let center = rect.center().y;
        // The places of a row's parts (RC-TREE-1.2), without what only a row there has.
        let mut x = rect.min.x + (level as f32 - 1.0) * self.indent_of(theme) + 20.0 + 4.0;
        if self.checkboxes && self.selects() {
            x += tokens.mark_size_sm + 4.0;
        }
        x += self.paint_state_marks(ui.painter(), pos2(x, center), theme, (false, false));
        if let Some(room) = pass.memory.leading.get(&level)
            && *room > 0.0
        {
            x += room + 4.0;
        }
        if let Some(icon) = draft.icon {
            let side = tokens.icon_size_lg;
            let at = Rect::from_min_size(pos2(x, center - side / 2.0), vec2(side, side));
            icon.paint(ui.painter(), at, theme.text());
            x += side + 4.0;
        }
        let right = rect.max.x - 6.0;
        let side = Size::Xs.control_height(tokens);
        let gap = 2.0; // .ui-tree__actions gap: 2px
        let room = if draft.buttons.is_some() {
            side * 2.0 + gap + 4.0
        } else {
            0.0
        };
        let field_rect =
            Rect::from_min_max(pos2(x, rect.min.y), pos2((right - room).max(x), rect.max.y));
        let field_id = id.with("field");
        let before = crate::common::typing::before_edit(ui, field_id, &draft.text);
        let mut field = Self::name_field(
            ui,
            &NameField {
                id: field_id,
                rect: field_rect,
                label: &draft.label,
                placeholder: &draft.placeholder,
                error: draft.error.as_deref(),
            },
            &mut draft.text,
        );
        before.settle(&mut field, &draft.text);
        if field.changed() {
            draft.error = None;
        }
        // The widget took the field's focus on Escape already, and has it no more.
        let typing = field.has_focus() || field.lost_focus();
        let within = typing
            || pass
                .memory
                .draft
                .as_ref()
                .is_some_and(|draft| draft.held.is_some());
        let key =
            |on: bool, key| on && ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let mut cancel = key(within, Key::Escape);
        let mut create = key(typing, Key::Enter);
        let named = !draft.text.trim().is_empty();
        if let Some((yes, no)) = &draft.buttons {
            let bounds = Rect::from_min_max(pos2(field_rect.max.x + 4.0, rect.min.y), rect.max);
            let mut child = ui.new_child(
                crate::common::keyed(ui, id.with("buttons"))
                    .max_rect(bounds)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing.x = gap;
            let button = |glyph, label: &str| {
                Button::icon(glyph, label)
                    .variant(Variant::Ghost)
                    .size(Size::Xs)
            };
            create |= child
                .add(button(Glyph::Check, yes).enabled(named))
                .clicked();
            cancel |= child.add(button(Glyph::XMark, no)).clicked();
            pass.tallest = Some(pass.tallest.map_or(side, |tallest| tallest.max(side)));
        }
        let error_rows = Self::draft_error(
            ui,
            draft,
            id.with("error"),
            (field_rect, right),
            error_rows,
            rect,
            theme,
        );
        if let Some(known) = pass.memory.draft.as_mut() {
            if let Some(rows) = error_rows
                && known.error_rows != rows
            {
                known.error_rows = rows;
                ui.ctx().request_repaint();
            }
            known.held = crate::focus::focused_in(ui, rect);
            if known.asks > 0 {
                // In sight and with the focus, it asks no more.
                let in_sight = ui.clip_rect().y_range().contains(center);
                if in_sight && field.has_focus() {
                    known.asks = 0;
                } else {
                    known.asks -= 1;
                    if in_sight || known.asks == 0 {
                        // Only here: what takes the focus out of sight is scrolled to as well.
                        ui.memory_mut(|memory| memory.request_focus(field_id));
                        super::select_all(ui.ctx(), field_id, &draft.text);
                    } else if known.asks % 2 == 1 {
                        // A scroll shows after the next pass: asked for in both, it goes twice as far.
                        let none = egui::style::ScrollAnimation::none();
                        ui.scroll_to_rect_animation(rect, None, none);
                    }
                    ui.ctx().request_repaint();
                }
            }
        }
        let action = if cancel {
            Some(TreeDraftAction::Cancel)
        } else if create && named {
            Some(TreeDraftAction::Create(draft.text.trim().to_owned()))
        } else {
            None
        };
        if action.is_some() {
            if let Some(known) = pass.memory.draft.as_mut() {
                known.answered = true;
            }
            pass.response.draft = action;
            ui.ctx().request_repaint();
        }
        pass.draft = Some(draft);
    }

    /// The draft's error under its field, in the danger color; gives the rows it needs.
    fn draft_error(
        ui: &Ui,
        draft: &TreeDraft,
        id: Id,
        (field, right): (Rect, f32),
        rows: usize,
        rect: Rect,
        theme: &Theme,
    ) -> Option<usize> {
        let message = draft.error.as_deref().filter(|_| rows > 0)?;
        let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let width = (right - field.min.x).max(1.0);
        let color = theme.tokens.danger.color();
        let text = ui.fonts_mut(|fonts| fonts.layout(message.to_owned(), font, color, width));
        let place = Rect::from_min_size(
            pos2(field.min.x, rect.max.y),
            vec2(width, rect.height() * rows as f32),
        );
        let note = ui.interact(place, id, Sense::hover());
        access::info_labeled(&note, Role::Alert, true, message);
        access::accesskit_node(ui.ctx(), note.id, &mut |node| {
            node.set_live(accesskit::Live::Assertive);
        });
        let needed = (text.size().y / rect.height()).ceil().max(1.0) as usize;
        ui.painter_at(place).galley(place.min, text, color);
        Some(needed)
    }
}
