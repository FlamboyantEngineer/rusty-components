//! Step list editor: an ordered list of steps, each a numbered row of text fields, as
//! ui-components' `StepListEditor` (RC-STEP-LIST-EDITOR).

use std::collections::{BTreeMap, BTreeSet};

use egui::{
    Align, Align2, FocusDirection, Key, Layout, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::button::{Button, Variant};
use crate::common::access::widget_info;
use crate::common::{Tone, drag_dropped, galley};
use crate::drag_handle::DragHandle;
use crate::feedback::EmptyState;
use crate::field::{Density, LabelLayout};
use crate::glyph::Glyph;
use crate::menu::{DropdownMenu, MenuItem};
use crate::outline::{NumberOptions, format_outline_number};
use crate::overlay::announcer::{Announcer, Politeness};
use crate::text_field::TextField;

/// One column of the editor: a field in every step (`columns`).
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepColumn {
    /// The key of the column's text in each step.
    pub id: String,
    /// The column's heading and its fields' name.
    pub label: String,
    /// What an empty field shows.
    pub placeholder: Option<String>,
}

impl StepColumn {
    /// A column `id` labelled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            placeholder: None,
        }
    }

    /// What an empty field shows.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }
}

/// One step: its key and its text per column id; a missing column reads as empty
/// (`StepListEditorStep`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorStep {
    /// Unique within the list.
    pub id: String,
    /// The step's text by column id.
    pub values: BTreeMap<String, String>,
}

impl EditorStep {
    /// An empty step `id`.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            values: BTreeMap::new(),
        }
    }

    /// The step with `text` in `column`.
    #[must_use]
    pub fn value(mut self, column: impl Into<String>, text: impl Into<String>) -> Self {
        self.values.insert(column.into(), text.into());
        self
    }

    /// The step's text in `column`, empty when it has none.
    pub fn text(&self, column: &str) -> &str {
        self.values.get(column).map_or("", String::as_str)
    }
}

/// A move of one step beside another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepMove {
    /// The step moved.
    pub key: String,
    /// The step it lands beside.
    pub target: String,
    /// Whether it lands after the target (else before).
    pub after: bool,
}

/// Moves a step before or after another; a move onto itself or an unknown step changes nothing
/// (RC-STEP-LIST-EDITOR-2.2).
pub fn move_step(steps: &[EditorStep], change: &StepMove) -> Vec<EditorStep> {
    let Some(step) = steps.iter().find(|step| step.id == change.key) else {
        return steps.to_vec();
    };
    if change.key == change.target {
        return steps.to_vec();
    }
    let mut rest: Vec<EditorStep> = steps
        .iter()
        .filter(|step| step.id != change.key)
        .cloned()
        .collect();
    let Some(target) = rest.iter().position(|step| step.id == change.target) else {
        return steps.to_vec();
    };
    rest.insert(target + usize::from(change.after), step.clone());
    rest
}

/// The move of step `id` one place up (`down` false) or down, or `None` at either end.
pub fn resolve_step_move(steps: &[EditorStep], id: &str, down: bool) -> Option<StepMove> {
    let index = steps.iter().position(|step| step.id == id)?;
    let target = if down {
        steps.get(index + 1)
    } else {
        index.checked_sub(1).and_then(|before| steps.get(before))
    }?;
    Some(StepMove {
        key: id.to_owned(),
        target: target.id.clone(),
        after: down,
    })
}

/// The move a drop of step `key` on step `target` makes: it takes the target's place, landing
/// after it when dragged down and before it when dragged up (RC-STEP-LIST-EDITOR-2.4).
pub fn resolve_step_drop(steps: &[EditorStep], key: &str, target: &str) -> Option<StepMove> {
    let from = steps.iter().position(|step| step.id == key)?;
    let to = steps.iter().position(|step| step.id == target)?;
    (from != to).then(|| StepMove {
        key: key.to_owned(),
        target: target.to_owned(),
        after: from < to,
    })
}

/// Whether a step differs from its committed version in any column, or is new
/// (RC-STEP-LIST-EDITOR-3.1).
pub fn is_step_dirty(
    step: &EditorStep,
    committed: Option<&EditorStep>,
    columns: &[StepColumn],
) -> bool {
    committed.is_none_or(|committed| {
        columns
            .iter()
            .any(|column| step.text(&column.id) != committed.text(&column.id))
    })
}

/// Whether a list differs from its committed version: a step added, removed, moved or edited.
pub fn is_step_list_dirty(
    steps: &[EditorStep],
    committed: &[EditorStep],
    columns: &[StepColumn],
) -> bool {
    steps.len() != committed.len()
        || steps.iter().zip(committed).any(|(step, before)| {
            step.id != before.id || is_step_dirty(step, Some(before), columns)
        })
}

/// `stepMoved`: what a move by Alt+Arrow announces.
pub fn step_moved_text(position: usize, count: usize) -> String {
    format!("Step moved to position {position} of {count}")
}

/// What [`StepListEditor::show`] reports.
#[derive(Debug)]
pub struct StepListResponse {
    /// The whole editor.
    pub response: Response,
    /// The steps changed this frame: an edit, an insertion, a removal or a move (`onChange`).
    pub changed: bool,
    /// The steps differ from the committed ones (`data-dirty`).
    pub dirty: bool,
}

/// Where focus goes once the steps change (RC-STEP-LIST-EDITOR-2.1, RC-STEP-LIST-EDITOR-2.2).
#[derive(Clone, Debug, PartialEq, Eq)]
enum FocusTarget {
    /// A step's first field.
    Field(String),
    /// A step's menu button.
    Menu(String),
    /// The add button.
    Add,
}

#[derive(Clone, Debug, Default)]
struct EditorMemory {
    next_id: u64,
    /// The numbers of every `step-N` id the editor has shown: a new step takes none of them.
    seen: BTreeSet<u64>,
    /// What takes focus in the next pass, and in this one: a target the host did not keep is let
    /// go.
    focus: Option<FocusTarget>,
    focusing: Option<FocusTarget>,
    /// The step being dragged by its handle.
    drag: Option<String>,
    /// The step whose drag ended this frame, to drop where the pointer is.
    dropped: Option<String>,
}

/// What a step's controls asked for this frame.
enum StepAction {
    InsertAbove,
    InsertBelow,
    Duplicate,
    Move(bool),
    Delete,
    Drop(String),
}

/// `.ui-step-list-editor { gap: 6px }`, and the gaps of a step's grid and its fields.
const GAP: f32 = 6.0;
/// `.ui-step-list-editor__steps { gap: 4px }`.
const STEP_GAP: f32 = 4.0;
/// `.ui-step-list-editor__step { padding: 4px }`.
const STEP_PADDING: f32 = 4.0;
/// `grid-template-columns: 28px 28px minmax(0, 1fr) 32px`: the handle and number cells.
const CELL: f32 = 28.0;
/// The menu cell.
const MENU_CELL: f32 = 32.0;
/// `.ui-step-list-editor__number { padding-top: 6px }`.
const NUMBER_TOP: f32 = 6.0;

/// An ordered list of steps, each a numbered row with one growing text field per column, added,
/// inserted, duplicated, moved and deleted from their menus, reordered by their handles or with
/// Alt+Arrow keys, and marked dirty against the committed steps (RC-STEP-LIST-EDITOR-1 to
/// RC-STEP-LIST-EDITOR-4).
#[must_use = "show it with `editor.show(ui, &mut steps)`"]
pub struct StepListEditor<'a> {
    id_salt: egui::IdSalt,
    label: String,
    columns: &'a [StepColumn],
    committed: Option<&'a [EditorStep]>,
    read_only: bool,
    announcer: Option<Announcer>,
}

impl<'a> StepListEditor<'a> {
    /// An editor of `columns`, its state kept under `id_salt`, named "Steps".
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, columns: &'a [StepColumn]) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: "Steps".to_owned(),
            columns,
            committed: None,
            read_only: false,
            announcer: None,
        }
    }

    /// The editor's name in place of "Steps".
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The steps as last saved: steps and fields that differ are marked dirty
    /// (RC-STEP-LIST-EDITOR-3.1).
    pub fn committed(mut self, committed: &'a [EditorStep]) -> Self {
        self.committed = Some(committed);
        self
    }

    /// Draws the steps without handles, menus or the add button, with read-only fields
    /// (RC-STEP-LIST-EDITOR-3.2).
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// The announcer that reads moves by Alt+Arrow; unset, the editor keeps one of its own.
    pub fn announcer(mut self, announcer: Announcer) -> Self {
        self.announcer = Some(announcer);
        self
    }

    /// Shows the editor of `steps`.
    pub fn show(self, ui: &mut Ui, steps: &mut Vec<EditorStep>) -> StepListResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: EditorMemory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        memory.focusing = memory.focus.take();
        let announcer = self
            .announcer
            .unwrap_or_else(|| Announcer::new(id.with("moves")));
        note_ids(steps, &mut memory);
        note_ids(self.committed.unwrap_or_default(), &mut memory);
        let mut changed = false;
        let mut action: Option<(String, StepAction)> = None;
        let mut alt_moved = false;
        let inner = ui.scope_builder(
            UiBuilder::new().layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing.y = GAP;
                if steps.is_empty() {
                    let _ = EmptyState::new("")
                        .description("No steps yet.")
                        .size(Size::Sm)
                        .show(ui, |_| {});
                } else {
                    self.header(ui);
                    let mut rows: Vec<(String, Rect)> = Vec::new();
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = STEP_GAP;
                        let count = steps.len();
                        for index in 0..count {
                            let Some(step_id) = steps.get(index).map(|step| step.id.clone()) else {
                                continue;
                            };
                            let out = self.step(ui, id, steps, index, &mut memory);
                            changed |= out.edited;
                            rows.push((step_id.clone(), out.rect));
                            if let Some(asked) = out.action {
                                alt_moved |= out.by_keys;
                                action = Some((step_id, asked));
                            }
                        }
                    });
                    Self::drag_feedback(ui, steps, &rows, &mut memory, &mut action);
                }
                if !self.read_only {
                    let add = ui.add(
                        Button::new("Add step")
                            .start_glyph(Glyph::Plus)
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                    if memory.focusing == Some(FocusTarget::Add) {
                        add.request_focus();
                    }
                    if add.clicked() {
                        let step = EditorStep::new(new_step_id(steps, &mut memory));
                        memory.focus = Some(FocusTarget::Field(step.id.clone()));
                        steps.push(step);
                        changed = true;
                    }
                }
            },
        );
        if let Some((step_id, asked)) = action {
            changed |= apply_action(steps, &step_id, asked, &mut memory);
            if alt_moved && let Some(position) = steps.iter().position(|step| step.id == step_id) {
                announcer.announce(
                    ui.ctx(),
                    step_moved_text(position + 1, steps.len()),
                    Politeness::Polite,
                );
            }
        }
        if self.announcer.is_none() {
            announcer.show(ui);
        }
        let label = self.label.clone();
        widget_info(&inner.response, &|| {
            WidgetInfo::labeled(Role::Group, true, &label)
        });
        let dirty = self
            .committed
            .is_some_and(|committed| is_step_list_dirty(steps, committed, self.columns));
        // A step removed under its drag never reports that the drag stopped.
        if !ui.input(|input| input.pointer.any_down()) {
            memory.drag = None;
        }
        if memory.focus.is_some() {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|data| data.insert_temp(id, memory));
        StepListResponse {
            response: inner.response,
            changed,
            dirty,
        }
    }

    /// The column labels over the steps, hidden from assistive technology
    /// (RC-STEP-LIST-EDITOR-1.1).
    fn header(&self, ui: &mut Ui) {
        let theme = Theme::of(ui);
        let font = theme.font(theme.tokens.font_size_sm, Weight::Strong);
        let (start, end) = self.field_insets();
        let width = ui.available_width();
        let fields = (width - start - end).max(0.0);
        let column_width = column_width(fields, self.columns.len());
        let height = ui.text_style_height(&egui::TextStyle::Body);
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        for (index, column) in self.columns.iter().enumerate() {
            let text = galley(ui, column.label.as_str(), font.clone());
            let x = rect.min.x + start + index as f32 * (column_width + GAP);
            ui.painter()
                .galley(pos2(x, rect.min.y), text, theme.muted());
        }
    }

    /// The room before and after a step's fields: border, padding, the handle and number cells
    /// and their gaps before; the menu cell, its gap, padding and border after.
    fn field_insets(&self) -> (f32, f32) {
        if self.read_only {
            (1.0 + STEP_PADDING + CELL + GAP, STEP_PADDING + 1.0)
        } else {
            (
                1.0 + STEP_PADDING + 2.0 * (CELL + GAP),
                GAP + MENU_CELL + STEP_PADDING + 1.0,
            )
        }
    }

    /// One step: handle, number, fields and menu (RC-STEP-LIST-EDITOR-1.1, RC-STEP-LIST-EDITOR-2).
    fn step(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        steps: &mut [EditorStep],
        index: usize,
        memory: &mut EditorMemory,
    ) -> StepOutcome {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let count = steps.len();
        let number = format_outline_number(&[index], &NumberOptions::default());
        let Some(current) = steps.get(index) else {
            return StepOutcome {
                rect: Rect::NOTHING,
                edited: false,
                action: None,
                by_keys: false,
            };
        };
        let committed_step = self
            .committed
            .and_then(|committed| committed.iter().find(|step| step.id == current.id));
        let dirty =
            self.committed.is_some() && is_step_dirty(current, committed_step, self.columns);
        let step_id = current.id.clone();
        let dragging = memory.drag.as_deref() == Some(step_id.as_str());
        let mut out = StepOutcome {
            rect: Rect::NOTHING,
            edited: false,
            action: None,
            by_keys: false,
        };
        let shown = ui.push_id(&step_id, |ui| {
            if dragging {
                ui.multiply_opacity(tokens.dragging_opacity);
            }
            let border = if dirty {
                tokens.dirty.color()
            } else {
                egui::Color32::TRANSPARENT
            };
            egui::Frame::new()
                .inner_margin(STEP_PADDING)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(rusty_theme::radius(tokens.radius))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        let mut keyed = Vec::new();
                        if !self.read_only {
                            let handle = cell(ui, CELL, |ui| {
                                ui.add(
                                    DragHandle::new(format!("Move step {number}")).tab_stop(true),
                                )
                            });
                            if handle.drag_started() {
                                memory.drag = Some(step_id.clone());
                            }
                            if handle.drag_stopped() {
                                let drag = memory.drag.take();
                                memory.dropped = drag.filter(|_| drag_dropped(&handle));
                            }
                            keyed.push(handle);
                        }
                        Self::number(ui, &number);
                        let edited = steps.get_mut(index).is_some_and(|step| {
                            self.fields(ui, id, step, committed_step, &number, memory)
                        });
                        out.edited = edited;
                        if !self.read_only {
                            let (menu, asked) = Self::menu(ui, &number, index, count);
                            if memory.focusing == Some(FocusTarget::Menu(step_id.clone())) {
                                menu.request_focus();
                            }
                            if let Some(asked) = asked {
                                if matches!(asked, StepAction::Move(_)) {
                                    memory.focus = Some(FocusTarget::Menu(step_id.clone()));
                                }
                                out.action = Some(asked);
                            }
                            keyed.push(menu);
                        }
                        // Alt+Arrow on the handle or the menu button moves the step
                        // (RC-STEP-LIST-EDITOR-2.3); a text field keeps the chord.
                        if !self.read_only && keyed.iter().any(Response::has_focus) {
                            let moved = ui.input(|input| {
                                let only_alt = input.modifiers.alt
                                    && !input.modifiers.shift
                                    && !input.modifiers.command
                                    && !input.modifiers.ctrl;
                                if !only_alt {
                                    None
                                } else if input.key_pressed(Key::ArrowUp) {
                                    Some(false)
                                } else if input.key_pressed(Key::ArrowDown) {
                                    Some(true)
                                } else {
                                    None
                                }
                            });
                            if let Some(down) = moved {
                                ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
                                out.action = Some(StepAction::Move(down));
                                out.by_keys = true;
                            }
                        }
                    });
                })
        });
        out.rect = shown.inner.response.rect;
        out
    }

    /// A step's number, muted and end-aligned, hidden from assistive technology.
    fn number(ui: &mut Ui, number: &str) {
        let theme = Theme::of(ui);
        let font = theme.control_font(Size::Md, Weight::Regular);
        let text = galley(ui, number, font);
        let (rect, _) =
            ui.allocate_exact_size(vec2(CELL, text.size().y + NUMBER_TOP), Sense::hover());
        let at = Align2::RIGHT_TOP
            .anchor_size(pos2(rect.max.x, rect.min.y + NUMBER_TOP), text.size())
            .min;
        ui.painter().galley(at, text, theme.muted());
    }

    /// A step's fields, one per column, in a group named "Step N"; returns whether one changed.
    fn fields(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        step: &mut EditorStep,
        committed: Option<&EditorStep>,
        number: &str,
        memory: &EditorMemory,
    ) -> bool {
        let menu = if self.read_only { 0.0 } else { GAP + MENU_CELL };
        let width = (ui.available_width() - menu).max(0.0);
        let column_width = column_width(width, self.columns.len());
        let mut edited = false;
        let focus_first = memory.focusing == Some(FocusTarget::Field(step.id.clone()));
        let group =
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (index, column) in self.columns.iter().enumerate() {
                    let mut text = step.text(&column.id).to_owned();
                    let mut field = TextField::new(column.label.as_str(), &mut text)
                        .multiline(true)
                        .rows(1, Some(6))
                        .label_layout(LabelLayout::ControlOnly)
                        .density(Density::Compact)
                        .width(column_width)
                        .read_only(self.read_only)
                        .id_salt(id.with((&step.id, &column.id)));
                    if let Some(placeholder) = &column.placeholder {
                        field = field.placeholder(placeholder.as_str());
                    }
                    if let Some(committed) = committed {
                        field = field.committed(committed.text(&column.id));
                    }
                    let response = field.show(ui);
                    if index == 0 && focus_first {
                        response.response.request_focus();
                    }
                    if response.changed {
                        step.values.insert(column.id.clone(), text);
                        edited = true;
                    }
                }
            });
        let named = ui.interact(
            group.response.rect,
            id.with(("fields", &step.id)),
            Sense::hover(),
        );
        let label = format!("Step {number}");
        widget_info(&named, &|| WidgetInfo::labeled(Role::Group, true, &label));
        edited
    }

    /// A step's menu: insert above and below, duplicate, move up and down, delete
    /// (RC-STEP-LIST-EDITOR-2.1, RC-STEP-LIST-EDITOR-2.2).
    fn menu(
        ui: &mut Ui,
        number: &str,
        index: usize,
        count: usize,
    ) -> (Response, Option<StepAction>) {
        let trigger = Button::icon(
            Glyph::EllipsisHorizontal,
            format!("Actions for step {number}"),
        )
        .variant(Variant::Ghost)
        .size(Size::Sm);
        let (response, asked) = cell(ui, MENU_CELL, |ui| {
            DropdownMenu::from_button(trigger)
                .size(Size::Sm)
                .show(ui, |menu| {
                    let mut asked = None;
                    if menu.item("Insert step above").clicked() {
                        asked = Some(StepAction::InsertAbove);
                    }
                    if menu.item("Insert step below").clicked() {
                        asked = Some(StepAction::InsertBelow);
                    }
                    if menu.item("Duplicate").clicked() {
                        asked = Some(StepAction::Duplicate);
                    }
                    menu.separator();
                    if menu
                        .add(MenuItem::new("Move up").enabled(index > 0))
                        .clicked()
                    {
                        asked = Some(StepAction::Move(false));
                    }
                    if menu
                        .add(MenuItem::new("Move down").enabled(index + 1 < count))
                        .clicked()
                    {
                        asked = Some(StepAction::Move(true));
                    }
                    menu.separator();
                    if menu
                        .add(MenuItem::new("Delete").tone(Tone::Danger))
                        .clicked()
                    {
                        asked = Some(StepAction::Delete);
                    }
                    asked
                })
        });
        (response, asked.flatten())
    }

    /// While a step is dragged, marks the step under the pointer and, on release, drops onto it
    /// (RC-STEP-LIST-EDITOR-2.4).
    fn drag_feedback(
        ui: &Ui,
        steps: &[EditorStep],
        rows: &[(String, Rect)],
        memory: &mut EditorMemory,
        action: &mut Option<(String, StepAction)>,
    ) {
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let target = pointer.and_then(|pointer| {
            rows.iter()
                .find(|(_, rect)| rect.y_range().contains(pointer.y))
                .map(|(key, rect)| (key.clone(), *rect))
        });
        if let Some(dropped) = memory.dropped.take() {
            if let Some((target, _)) = target {
                *action = Some((dropped, StepAction::Drop(target)));
            }
            return;
        }
        let Some(drag) = &memory.drag else {
            return;
        };
        // The step under the pointer shows where the dragged one lands: a top or bottom rule in
        // the accent.
        if let Some((target, rect)) = target
            && let Some(change) = resolve_step_drop(steps, drag, &target)
        {
            let theme = Theme::of(ui);
            let y = if change.after {
                rect.max.y - 0.5
            } else {
                rect.min.y + 0.5
            };
            ui.painter()
                .hline(rect.x_range(), y, Stroke::new(1.0, theme.accent()));
        }
        ui.ctx().request_repaint();
    }
}

/// What one step's frame reported.
struct StepOutcome {
    rect: Rect,
    edited: bool,
    action: Option<StepAction>,
    by_keys: bool,
}

/// The width of each of `count` fields sharing `width`, `GAP` apart.
fn column_width(width: f32, count: usize) -> f32 {
    let count = count.max(1) as f32;
    ((width - GAP * (count - 1.0)) / count).max(0.0)
}

/// Draws `content` centred at the top of a cell `width` wide.
fn cell<R>(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        vec2(width, CELL),
        Layout::top_down(Align::Center).with_main_align(Align::Center),
        |ui| {
            ui.set_min_size(vec2(width, CELL));
            content(ui)
        },
    )
    .inner
}

/// Notes the ids of `steps`, so no later step takes the id of one that went
/// (RC-STEP-LIST-EDITOR-1.3).
fn note_ids(steps: &[EditorStep], memory: &mut EditorMemory) {
    let numbers = steps
        .iter()
        .filter_map(|step| step.id.strip_prefix("step-")?.parse::<u64>().ok());
    for number in numbers {
        memory.seen.insert(number);
    }
}

/// A step id unique in the list, in the committed steps and in this editor's past: `step-N`.
fn new_step_id(steps: &[EditorStep], memory: &mut EditorMemory) -> String {
    note_ids(steps, memory);
    loop {
        memory.next_id += 1;
        if memory.seen.insert(memory.next_id) {
            return format!("step-{}", memory.next_id);
        }
    }
}

/// Applies a step's action; returns whether the steps changed.
fn apply_action(
    steps: &mut Vec<EditorStep>,
    step_id: &str,
    asked: StepAction,
    memory: &mut EditorMemory,
) -> bool {
    let Some(index) = steps.iter().position(|step| step.id == step_id) else {
        return false;
    };
    match asked {
        StepAction::InsertAbove | StepAction::InsertBelow | StepAction::Duplicate => {
            let mut step = match asked {
                StepAction::Duplicate => steps.get(index).cloned().unwrap_or_default(),
                StepAction::InsertAbove
                | StepAction::InsertBelow
                | StepAction::Move(_)
                | StepAction::Delete
                | StepAction::Drop(_) => EditorStep::default(),
            };
            step.id = new_step_id(steps, memory);
            memory.focus = Some(FocusTarget::Field(step.id.clone()));
            let at = if matches!(asked, StepAction::InsertAbove) {
                index
            } else {
                index + 1
            };
            steps.insert(at, step);
            true
        }
        StepAction::Move(down) => match resolve_step_move(steps, step_id, down) {
            Some(change) => {
                *steps = move_step(steps, &change);
                true
            }
            None => false,
        },
        StepAction::Delete => {
            steps.remove(index);
            memory.focus = Some(
                steps
                    .get(index)
                    .or_else(|| index.checked_sub(1).and_then(|before| steps.get(before)))
                    .map_or(FocusTarget::Add, |step| FocusTarget::Field(step.id.clone())),
            );
            true
        }
        StepAction::Drop(target) => match resolve_step_drop(steps, step_id, &target) {
            Some(change) => {
                *steps = move_step(steps, &change);
                true
            }
            None => false,
        },
    }
}
