//! Pin input: a short code of a fixed length, one cell per character (`specs/PIN-INPUT.md`, after
//! ui-components' `PinInput`).

use std::fmt;

use egui::{
    CornerRadius, Event, IMEPurpose, Id, Key, Pos2, Rect, Response, Role, Sense, Shape, Ui, Vec2,
    WidgetInfo, accesskit, pos2, vec2,
};
use rusty_theme::{Flavor, Theme, Weight};

use crate::{
    Issue, Validation, Validity,
    ascii_digits::to_ascii_digits,
    field::{FieldContext, FieldReport, FrameState, frame_shapes},
    field_value::{
        FieldOptions, TextCheck, field_option_setters, restore_button, validation_shown,
        validation_was_shown,
    },
    strings,
};

/// The characters a pin input's cells take (`type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PinInputType {
    /// The digits 0 to 9: the default.
    #[default]
    Numeric,
    /// Latin letters and digits.
    Alphanumeric,
    /// Latin letters.
    Alphabetic,
}

impl PinInputType {
    fn takes(self, character: char) -> bool {
        match self {
            Self::Numeric => character.is_ascii_digit(),
            Self::Alphanumeric => character.is_ascii_alphanumeric(),
            Self::Alphabetic => character.is_ascii_alphabetic(),
        }
    }
}

/// The cells a code may have (`pinLengths`).
const MIN_LENGTH: usize = 1;
const MAX_LENGTH: usize = 64;

/// The characters of `text` a cell of this type takes, in order; a decimal digit of any script
/// reads as its ASCII digit (RC-PIN-INPUT-1.3).
fn filter_characters(text: &str, kind: PinInputType) -> Vec<char> {
    to_ascii_digits(text)
        .chars()
        .filter(|character| kind.takes(*character))
        .collect()
}

/// Whether `value` is a full code: exactly `length` characters, each one its cells take.
fn is_complete(value: &str, length: usize, kind: PinInputType) -> bool {
    value.chars().count() == length && value.chars().all(|character| kind.takes(character))
}

/// The cell that takes the next character: the first empty one, or the last once all are filled.
fn active_cell(value: &str, length: usize) -> usize {
    value.chars().count().min(length - 1)
}

/// The code's own issue: a character its cells do not take, then more or fewer characters than
/// its length; an empty code is the field's to require (RC-PIN-INPUT-2.6).
fn check_code(value: &str, length: usize, kind: PinInputType) -> Option<Issue> {
    let count = value.chars().count();
    if count == 0 {
        None
    } else if !value.chars().all(|character| kind.takes(character)) {
        Some(Issue::error(strings::PATTERN_MISMATCH).with_validity(Validity::PatternMismatch))
    } else if count > length {
        Some(Issue::error(strings::too_long(length)).with_validity(Validity::TooLong))
    } else if count < length {
        Some(Issue::error(strings::too_short(length)).with_validity(Validity::TooShort))
    } else {
        None
    }
}

/// What a pin input keeps between frames.
#[derive(Clone, Default)]
struct Memory {
    /// The committed value while the caller does not give one.
    committed: Option<String>,
    /// Focus was in the cells or on the restore button last frame.
    focus_within: bool,
    /// The whole code is selected (Ctrl or Cmd with A).
    whole: bool,
}

/// A field for a short code, such as a PIN or a one-time code, as ui-components' `PinInput`
/// (RC-PIN-INPUT-1): one cell per character in a group named by the label. Typing advances,
/// Backspace erases and moves back, the arrow keys move, and a paste fills the cells from the
/// focused one. It commits a finished code and when focus leaves it.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut code = String::new();
/// use rusty_components::PinInput;
/// let edit = PinInput::new("Verification code", &mut code, 6).separators(&[3]).show(ui);
/// if let Some(code) = edit.completed {
///     // Check `code`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct PinInput<'a> {
    options: FieldOptions,
    value: &'a mut String,
    committed: Option<&'a str>,
    length: usize,
    kind: PinInputType,
    concealed: bool,
    placeholder: Option<String>,
    separators: Vec<usize>,
    validate: Option<TextCheck<'a>>,
}

impl<'a> PinInput<'a> {
    /// A field named `label` editing a code of `length` characters (1 to 64), one cell each.
    pub fn new(label: impl Into<String>, value: &'a mut String, length: usize) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            length: length.clamp(MIN_LENGTH, MAX_LENGTH),
            kind: PinInputType::Numeric,
            concealed: false,
            placeholder: None,
            separators: Vec::new(),
            validate: None,
        }
    }

    field_option_setters!();

    /// The committed value, which the caller controls: the field is dirty while the value
    /// differs from it, and restore puts it back. Without it, the first value is the committed
    /// one and each commit becomes the next.
    pub fn committed(mut self, committed: &'a str) -> Self {
        self.committed = Some(committed);
        self
    }

    /// The characters a cell takes; digits by default.
    pub fn kind(mut self, kind: PinInputType) -> Self {
        self.kind = kind;
        self
    }

    /// Hides the characters, as a password input does (RC-PIN-INPUT-1.4).
    pub fn concealed(mut self, concealed: bool) -> Self {
        self.concealed = concealed;
        self
    }

    /// The hint in each empty cell.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Cell counts after which a decorative dash sits between the cells, such as `[3]` for a code
    /// read as two groups of three (RC-PIN-INPUT-1.9).
    pub fn separators(mut self, separators: &[usize]) -> Self {
        self.separators = separators.to_vec();
        self
    }

    /// The caller's check of the code, after the field's own.
    pub fn validate(mut self, validate: impl Fn(&str) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> PinInputResponse {
        let (field, salt) = self.options.field();
        let enabled = self.options.enabled && ui.is_enabled();
        ui.add_enabled_ui(enabled, |ui| {
            field
                .show(ui, salt, |ui, context| self.control(ui, context, enabled))
                .inner
        })
        .inner
    }

    fn control(
        self,
        ui: &mut Ui,
        context: &FieldContext,
        enabled: bool,
    ) -> (PinInputResponse, FieldReport) {
        let memory_id = context.id.with("pin");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_else(|| Memory {
            committed: Some(self.value.clone()),
            ..Memory::default()
        });
        let committed = self.committed.map_or_else(
            || memory.committed.clone().unwrap_or_default(),
            str::to_owned,
        );
        let locked = self.options.read_only || !enabled;
        let group_id = context.control_id;
        let shape = CodeShape {
            length: self.length,
            kind: self.kind,
        };
        let mut edit = Edit {
            value: self.value,
            shape,
            editable: !locked,
            changed: false,
            focus: None,
            completed: None,
            commit: false,
        };

        // Focus asked for by assistive technology lands on the cell, never past the active one.
        let active = active_cell(edit.value, shape.length);
        for index in 0..shape.length {
            let id = cell_id(group_id, index);
            if ui.input(|input| input.has_accesskit_action_request(id, accesskit::Action::Focus)) {
                ui.memory_mut(|memory| memory.request_focus(cell_id(group_id, index.min(active))));
            }
        }
        let focused =
            (0..shape.length).find(|index| ui.memory(|m| m.has_focus(cell_id(group_id, *index))));

        // The focused cell's keys, typing and clipboard (RC-PIN-INPUT-2).
        if let Some(index) = focused {
            crate::fit::hold_arrows_of(ui, cell_id(group_id, index));
            let events = crate::fit::typed_events(ui);
            for event in &events {
                cell_event(ui, event, index, &mut edit, &mut memory.whole);
            }
        }

        let value_now = edit.value.clone();
        let dirty_before = !locked && *edit.value != committed;
        let validation_was_shown =
            validation_was_shown(ui, context.id, self.options.validation_mode);
        let issues = |value: &str| {
            let mut issues: Vec<Issue> = check_code(value, shape.length, shape.kind)
                .into_iter()
                .collect();
            if let Some(validate) = &self.validate {
                issues.extend(validate(value));
            }
            issues
        };
        let decide = |value: &str, shown: bool| {
            if shown {
                Validation::decide(
                    self.options.required,
                    value.is_empty(),
                    issues(value),
                    false,
                )
            } else {
                Validation::hidden()
            }
        };
        let status_before = decide(&value_now, validation_was_shown).status;

        let look = CellLook {
            size: self.options.size,
            concealed: self.concealed,
            placeholder: self.placeholder.as_deref(),
            separators: &self.separators,
            frame: FrameState {
                focused: false,
                dirty: dirty_before,
                status: status_before,
                read_only: self.options.read_only,
                disabled: !enabled,
            },
            whole: memory.whole,
            enabled,
        };
        let (group, restore, cell_focus) = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (group, cell_focus) = draw_cells(ui, group_id, &value_now, shape, &look);
                let restore =
                    (self.options.show_restore_button && dirty_before && enabled).then(|| {
                        restore_button(ui, context.id, &self.options.label, self.options.size)
                    });
                (group, restore, cell_focus)
            })
            .inner;
        if let Some(press) = cell_focus {
            memory.whole = false;
            edit.focus = Some(press);
        }

        let mut restored = false;
        if let Some(restore) = &restore
            && restore.clicked()
            && !locked
        {
            edit.value.clone_from(&committed);
            edit.changed = true;
            restored = true;
            edit.focus = Some(active_cell(edit.value, shape.length));
        }
        if let Some(index) = edit.focus {
            let target = index.min(active_cell(edit.value, shape.length));
            ui.memory_mut(|memory| memory.request_focus(cell_id(group_id, target)));
        }

        // Focus leaving the cells and the restore button commits; moving between them does not.
        let focus_within = (0..shape.length)
            .any(|index| ui.memory(|m| m.has_focus(cell_id(group_id, index))))
            || restore.as_ref().is_some_and(Response::has_focus);
        let left = memory.focus_within && !focus_within;
        if left {
            memory.whole = false;
            edit.commit = true;
        }
        let committed_value = if edit.commit && !locked && *edit.value != committed {
            if self.committed.is_none() {
                memory.committed = Some(edit.value.clone());
            }
            Some(edit.value.clone())
        } else {
            None
        };
        let committed_now = match (&committed_value, self.committed) {
            (Some(value), None) => value.clone(),
            _ => committed,
        };
        let shown = validation_shown(
            ui,
            context.id,
            self.options.validation_mode,
            edit.changed,
            focus_within,
        );
        let (validation, actual) = crate::form::split(shown, decide(edit.value, true));
        memory.focus_within = focus_within;
        ui.data_mut(|data| data.insert_temp(memory_id, memory));

        let mut response = group;
        if edit.changed {
            response.mark_changed();
            ui.ctx().request_repaint();
        }
        let report = FieldReport {
            validation: validation.clone(),
            note: None,
            control_id: Some(group_id),
            read_only: self.options.read_only,
            actual,
            // The group takes no focus; its active cell does.
            focus_id: Some(cell_id(group_id, active_cell(edit.value, shape.length))),
        };
        (
            PinInputResponse {
                response,
                changed: edit.changed,
                committed: committed_value,
                completed: edit.completed,
                restored,
                dirty: !locked && *edit.value != committed_now,
                validation,
                concealed: self.concealed,
            },
            report,
        )
    }
}

fn cell_id(group: Id, index: usize) -> Id {
    group.with(("cell", index))
}

/// A code's length and the characters its cells take.
#[derive(Clone, Copy)]
struct CodeShape {
    length: usize,
    kind: PinInputType,
}

/// The edits the cells make this frame.
struct Edit<'v> {
    value: &'v mut String,
    shape: CodeShape,
    editable: bool,
    changed: bool,
    /// The cell to focus once the edit is drawn.
    focus: Option<usize>,
    completed: Option<String>,
    commit: bool,
}

impl Edit<'_> {
    /// Sets the value and moves focus. A change to a full code commits it, and completes it when
    /// the edit filled the last empty cell or brought a whole code at once (RC-PIN-INPUT-2.5).
    fn write(&mut self, next: String, focus: usize, whole: bool) {
        self.focus = Some(focus);
        if next == *self.value {
            return;
        }
        let was_complete = is_complete(self.value, self.shape.length, self.shape.kind);
        *self.value = next;
        self.changed = true;
        if is_complete(self.value, self.shape.length, self.shape.kind) {
            self.commit = true;
            if whole || !was_complete {
                self.completed = Some(self.value.clone());
            }
        }
    }

    /// Writes the characters of `text` the cells take over `base` from cell `index` on, keeping
    /// the characters after them and cutting the result to the length (RC-PIN-INPUT-2.1, 2.4).
    fn fill(&mut self, index: usize, text: &str, base: &str, replacement: bool) {
        let characters = filter_characters(text, self.shape.kind);
        if characters.is_empty() || !self.editable {
            return;
        }
        let count = characters.len();
        let mut next: Vec<char> = base.chars().take(index).collect();
        next.extend(&characters);
        next.extend(base.chars().skip(index + count));
        next.truncate(self.shape.length);
        let focus = (index + count).min(self.shape.length - 1);
        // A single typed character overwrites one cell, even in a one-cell field; a paste can
        // complete a whole code even when it takes one character.
        let whole = count >= self.shape.length && (replacement || count > 1);
        self.write(next.into_iter().collect(), focus, whole);
    }

    fn without(&self, index: usize) -> String {
        self.value
            .chars()
            .enumerate()
            .filter_map(|(at, character)| (at != index).then_some(character))
            .collect()
    }

    /// Backspace: the cell's character, or the one before an empty cell, goes and focus moves
    /// back (RC-PIN-INPUT-2.2).
    fn erase(&mut self, index: usize) {
        if !self.editable {
            return;
        }
        let count = self.value.chars().count();
        let target = if index < count {
            Some(index)
        } else {
            index.checked_sub(1)
        };
        if let Some(target) = target {
            let next = self.without(target);
            self.write(next, index.saturating_sub(1), false);
        }
    }

    /// Delete: the cell's character goes, the later ones close up, focus stays (RC-PIN-INPUT-2.8).
    fn remove(&mut self, index: usize) {
        if self.editable && index < self.value.chars().count() {
            let next = self.without(index);
            self.write(next, index, false);
        }
    }

    fn clear(&mut self) {
        if self.editable {
            self.write(String::new(), 0, false);
        }
    }

    /// Enter on a full code commits it and completes it.
    fn complete(&mut self) {
        if is_complete(self.value, self.shape.length, self.shape.kind) {
            self.commit = true;
            self.completed = Some(self.value.clone());
        }
    }
}

/// One input event on the focused cell `index`. Ctrl or Cmd with A selects the whole code; on
/// that selection Backspace or Delete empties it, typing or a paste replaces it from the first
/// cell, and copy and cut take the whole code (RC-PIN-INPUT-2.9).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's keys: only the named ones act here, and egui adds more"
)]
fn cell_event(ui: &Ui, event: &Event, index: usize, edit: &mut Edit<'_>, whole: &mut bool) {
    let active = active_cell(edit.value, edit.shape.length);
    match event {
        Event::Key {
            key: Key::A,
            pressed: true,
            modifiers,
            ..
        } if modifiers.command && !modifiers.alt => {
            *whole = !edit.value.is_empty();
        }
        Event::Copy if *whole => ui.ctx().copy_text(edit.value.clone()),
        Event::Cut if *whole => {
            ui.ctx().copy_text(edit.value.clone());
            *whole = false;
            edit.clear();
        }
        Event::Paste(text) => {
            if std::mem::take(whole) {
                edit.fill(0, text, "", true);
            } else {
                let base = edit.value.clone();
                edit.fill(index, text, &base, true);
            }
        }
        Event::Text(text) => {
            if std::mem::take(whole) && edit.editable {
                edit.fill(0, text, "", false);
            } else if edit.value.chars().nth(index).is_some_and(|held| {
                let mut typed = text.chars();
                typed.next() == Some(held) && typed.next().is_none()
            }) {
                // Typing the character a cell holds moves on without a change.
                edit.focus = Some((index + 1).min(edit.shape.length - 1));
            } else {
                let base = edit.value.clone();
                edit.fill(index, text, &base, false);
            }
        }
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } if !modifiers.command && !modifiers.alt => {
            let was_whole = std::mem::take(whole);
            match key {
                Key::Backspace | Key::Delete if was_whole => edit.clear(),
                Key::Backspace => edit.erase(index),
                Key::Delete => edit.remove(index),
                Key::ArrowLeft => edit.focus = Some(index.saturating_sub(1)),
                Key::ArrowRight => edit.focus = Some((index + 1).min(active)),
                Key::Home => edit.focus = Some(0),
                Key::End => edit.focus = Some(active),
                Key::Enter => {
                    edit.complete();
                    crate::form::request_submit(ui);
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// How the cells look.
struct CellLook<'l> {
    size: rusty_theme::Size,
    concealed: bool,
    placeholder: Option<&'l str>,
    separators: &'l [usize],
    frame: FrameState,
    whole: bool,
    enabled: bool,
}

/// Where the cells stand. Reference: `width: calc(control-height + 4px); height:
/// calc(control-height + 8px)`, a 6 pixel gap and a 10 pixel dash; shadcn: square cells sharing
/// borders, a 9 pixel dash with 11.5 pixels of margin on each side.
struct Spacing {
    cell: Vec2,
    gap: f32,
    /// The room a dash between groups takes.
    dash: f32,
}

impl Spacing {
    fn of(shadcn: bool, control: f32) -> Self {
        if shadcn {
            Self {
                cell: vec2(control, control),
                gap: 0.0,
                dash: 32.0,
            }
        } else {
            Self {
                cell: vec2(control + 4.0, control + 8.0),
                gap: 6.0,
                dash: 10.0 + 6.0,
            }
        }
    }
}

/// A shadcn cell joined to the cells of its group: rounded by `radius` only at the group's ends,
/// and sharing its start border with the cell before (`border-inline-start-width: 0`).
fn joined_cell(rect: Rect, radius: u8, start: bool, end: bool) -> (Rect, CornerRadius) {
    let at_start = if start { radius } else { 0 };
    let at_end = if end { radius } else { 0 };
    let corner = CornerRadius {
        nw: at_start,
        sw: at_start,
        ne: at_end,
        se: at_end,
    };
    let frame = if start {
        rect
    } else {
        rect.with_min_x(rect.min.x - 1.0)
    };
    (frame, corner)
}

/// Paints the dash between two groups of cells, centred on `center`.
fn paint_dash(ui: &Ui, theme: &Theme, center: Pos2) {
    let (size, color) = if theme.flavor == Flavor::Shadcn {
        (vec2(9.0, 1.5), theme.text())
    } else {
        (vec2(10.0, 2.0), theme.muted())
    };
    let rect = Rect::from_center_size(center, size);
    ui.painter().rect_filled(rect, CornerRadius::same(1), color);
}

/// Draws the group and its cells; returns the group's response and the cell a press focused.
fn draw_cells(
    ui: &mut Ui,
    group_id: Id,
    value: &str,
    shape: CodeShape,
    look: &CellLook<'_>,
) -> (Response, Option<usize>) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let size = look.size;
    let control = size.control_height(tokens);
    let shadcn = theme.flavor == Flavor::Shadcn;
    let Spacing { cell, gap, dash } = Spacing::of(shadcn, control);
    let separated = |index: usize| index > 0 && look.separators.contains(&index);
    let dashes = (0..shape.length).filter(|index| separated(*index)).count();
    let width = shape.length as f32 * cell.x
        + shape.length.saturating_sub(1) as f32 * gap
        + dashes as f32 * dash;
    let (rect, _) = ui.allocate_exact_size(vec2(width, cell.y), Sense::hover());
    let group = ui.interact(rect, group_id, Sense::hover());
    ui.ctx()
        .accesskit_node_builder(group_id, |node| node.set_role(accesskit::Role::Group));

    let chars: Vec<char> = value.chars().collect();
    let active = active_cell(value, shape.length);
    let focused =
        (0..shape.length).find(|index| ui.memory(|m| m.has_focus(cell_id(group_id, *index))));
    let tabbable = focused.unwrap_or(active).min(active);
    let corner = rusty_theme::radius(tokens.radius);
    let font_size = if shadcn {
        tokens.font_size_md
    } else {
        // `font-size: 1.25em`.
        size.font_size(tokens) * 1.25
    };
    let font = theme.font(font_size, Weight::Regular);
    let mut pressed = None;
    let mut x = rect.min.x;
    let mut cells = Vec::with_capacity(shape.length);
    for index in 0..shape.length {
        if separated(index) {
            paint_dash(
                ui,
                &theme,
                pos2(x + dash / 2.0 - gap / 2.0, rect.center().y),
            );
            x += dash;
        }
        let cell_rect = Rect::from_min_size(pos2(x, rect.min.y), cell);
        x += cell.x + gap;
        let id = cell_id(group_id, index);
        let sense = match (look.enabled, index == tabbable) {
            (false, _) => Sense::hover(),
            (true, true) => Sense::click(),
            // Pressable, but not a Tab stop of its own: one cell is in the tab order.
            (true, false) => Sense::CLICK,
        };
        let response = ui.interact(cell_rect, id, sense);
        let name = strings::character_position(index + 1, shape.length);
        let role = if look.concealed {
            Role::PasswordInput
        } else {
            Role::TextInput
        };
        crate::common::reveal_focus(&response);
        response.widget_info(|| WidgetInfo::labeled(role, look.enabled, &name));
        let held = chars.get(index).copied();
        ui.ctx().accesskit_node_builder(id, |node| {
            if let Some(held) = held
                && !look.concealed
            {
                node.set_value(held.to_string());
            }
            if look.frame.read_only {
                node.set_read_only();
            }
        });
        if response.clicked() {
            pressed = Some(index);
        }
        if response.has_focus() && look.enabled && !look.frame.read_only {
            let purpose = if look.concealed {
                IMEPurpose::Password
            } else {
                IMEPurpose::Normal
            };
            crate::fit::ask_for_keyboard(ui, cell_rect, purpose);
        }
        let start = index == 0 || separated(index);
        let end = index + 1 == shape.length || separated(index + 1);
        cells.push((
            cell_rect,
            start,
            end,
            held,
            response.has_focus() || focused == Some(index),
        ));
    }

    // The rings outside the cells go under every cell, so they outline the group rather than
    // cross the cells beside them; a focused cell is drawn last, over its neighbours.
    // Shadcn joins each group of cells into one box, so its ring goes around the group.
    let mut groups: Vec<Rect> = Vec::new();
    if shadcn {
        for (cell_rect, start, ..) in &cells {
            match groups.last_mut() {
                Some(group) if !start => *group = group.union(*cell_rect),
                _ => groups.push(*cell_rect),
            }
        }
    }
    cells.sort_by_key(|cell| cell.4);
    let mut rings = Vec::new();
    let mut bodies = Vec::new();
    for (cell_rect, start, end, held, has_focus) in cells {
        let (frame_rect, cell_corner) = if shadcn {
            joined_cell(cell_rect, corner.nw, start, end)
        } else {
            (cell_rect, corner)
        };
        let mut frame = look.frame;
        frame.focused = has_focus;
        let mut shapes = frame_shapes(frame_rect, cell_corner, &theme, frame);
        let plain = FrameState {
            focused: false,
            status: crate::ValidationStatus::Valid,
            ..frame
        };
        let body_count = frame_shapes(frame_rect, cell_corner, &theme, plain).len();
        let body = shapes.split_off(shapes.len().saturating_sub(body_count));
        if look.whole && held.is_some() {
            bodies.push(Shape::rect_filled(
                frame_rect.shrink(1.0),
                cell_corner,
                theme.selected(),
            ));
        }
        let color = if look.enabled {
            theme.text()
        } else {
            theme.muted()
        };
        let (text, text_color) = match held {
            Some(_) if look.concealed => (Some("•".to_owned()), color),
            Some(held) => (Some(held.to_string()), color),
            None => (look.placeholder.map(str::to_owned), theme.muted()),
        };
        let galley = text.map(|text| ui.painter().layout_no_wrap(text, font.clone(), text_color));
        let glyph = galley.map(|galley| {
            let at = cell_rect.center() - galley.size() / 2.0;
            Shape::galley(at, galley, text_color)
        });
        if has_focus {
            ui.painter().extend(rings.drain(..));
            ui.painter().extend(bodies.drain(..));
            ui.painter().extend(shapes);
            ui.painter().extend(body);
        } else {
            if !shadcn {
                rings.extend(shapes);
            }
            bodies.extend(body);
        }

        bodies.extend(glyph);
    }
    for group in groups {
        let frame = FrameState {
            focused: false,
            ..look.frame
        };
        let mut shapes = frame_shapes(group, corner, &theme, frame);
        let plain = FrameState {
            status: crate::ValidationStatus::Valid,
            ..frame
        };
        let body_count = frame_shapes(group, corner, &theme, plain).len();
        shapes.truncate(shapes.len().saturating_sub(body_count));
        rings.extend(shapes);
    }
    ui.painter().extend(rings);
    ui.painter().extend(bodies);
    (group, pressed.map(|index| index.min(active)))
}

/// What [`PinInput::show`] reports.
pub struct PinInputResponse {
    /// The cell group's response.
    pub response: Response,
    /// The code changed this frame: typed, erased, pasted or restored.
    pub changed: bool,
    /// The code the field committed this frame: a finished code, Enter on a full code, or focus
    /// leaving a changed one (`onCommit`).
    pub committed: Option<String>,
    /// The code this frame finished: an edit filled the last empty cell or brought a whole code
    /// at once, or Enter on a full code (`onComplete`).
    pub completed: Option<String>,
    /// The restore button put the committed value back this frame.
    pub restored: bool,
    /// The value differs from the committed value.
    pub dirty: bool,
    /// The validation the field shows.
    pub validation: Validation,
    concealed: bool,
}

impl fmt::Debug for PinInputResponse {
    /// Never prints a concealed code.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hide = |code: &Option<String>| match (code, self.concealed) {
            (Some(_), true) => Some("<concealed>".to_owned()),
            (code, _) => code.clone(),
        };
        f.debug_struct("PinInputResponse")
            .field("changed", &self.changed)
            .field("committed", &hide(&self.committed))
            .field("completed", &hide(&self.completed))
            .field("restored", &self.restored)
            .field("dirty", &self.dirty)
            .field("validation", &self.validation)
            .finish_non_exhaustive()
    }
}
