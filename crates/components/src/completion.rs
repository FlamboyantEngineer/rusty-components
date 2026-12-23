//! What the comment composer and the message composer share about completing a trigger: the
//! keys the open list takes, the dismissal held at one text and caret, the suggestion list with
//! its active option, the text box's accessibility, and placing the caret.

use egui::accesskit::HasPopup;
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Context, Id, Rect, Ui};
use rusty_theme::Size;

use crate::picker::{PickerOption, Row, RowKey, list};
use crate::token_text::char_index;

/// The keys the open list took this frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ListKeys {
    /// Up (-1) or Down (1).
    pub step: isize,
    /// Enter or Tab: pick the active option.
    pub choose: bool,
    /// Escape: close the list at this text and caret.
    pub dismiss: bool,
}

/// Holds a dismissal while the text and the caret stay where it happened; `dismiss` starts one.
pub(crate) fn hold_dismissal(
    dismissed: &mut Option<(String, usize)>,
    dismiss: bool,
    text: &str,
    caret: Option<usize>,
) {
    if dismiss {
        *dismissed = caret.map(|at| (text.to_owned(), at));
    }
    if dismissed
        .as_ref()
        .is_some_and(|(shown, at)| Some(*at) != caret || shown != text)
    {
        *dismissed = None;
    }
}

/// What the list did this frame.
pub(crate) struct Shown {
    /// The option picked by a press, or by Enter or Tab.
    pub picked: Option<String>,
    /// The active option's row, for the text box's active descendant.
    pub active_row: Option<Id>,
}

/// Shows `options` under `anchor` as the text box's suggestions, named `label`, `message` in place of options
/// when there are none. `active` is the active option's key, kept while it is offered, else the
/// first; the arrow keys step it round. A press inside the list returns focus to `control_id`.
#[expect(clippy::too_many_arguments, reason = "the list's parts, all needed")]
pub(crate) fn suggestions(
    ui: &Ui,
    control_id: Id,
    list_id: Id,
    anchor: Rect,
    options: &[PickerOption],
    message: Option<&str>,
    label: &str,
    active: &mut Option<String>,
    keys: ListKeys,
) -> Shown {
    let mut current = active
        .take()
        .filter(|key| options.iter().any(|option| &option.id == key))
        .or_else(|| options.first().map(|option| option.id.clone()));
    if keys.step != 0 && !options.is_empty() {
        let now = current
            .as_ref()
            .and_then(|key| options.iter().position(|option| &option.id == key))
            .unwrap_or(0);
        let len = options.len().cast_signed();
        let next = (now.cast_signed() + keys.step).rem_euclid(len);
        current = options
            .get(next.cast_unsigned())
            .map(|option| option.id.clone());
    }
    let mut rows: Vec<Row<'_>> = options.iter().map(Row::Option).collect();
    if let Some(message) = message {
        rows.push(Row::Message(message.to_owned()));
    }
    let mut highlight = current.clone().map(RowKey::Option);
    let shown = list::List {
        id: list_id,
        anchor: crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), anchor),
        rows: &rows,
        size: Size::Md,
        selected: &[],
        multiple: false,
        label,
        query: None,
        header: None,
        checkboxes: false,
        blocked: &[],
        tree: None,
    }
    .show(ui.ctx(), &mut highlight, keys.step != 0);
    if let Some(RowKey::Option(key)) = highlight {
        current = Some(key);
    }
    let picked = match shown.activated {
        Some(RowKey::Option(key)) => Some(key),
        _ if keys.choose => current.clone(),
        _ => None,
    };
    if shown.pressed_inside {
        ui.memory_mut(|m| m.request_focus(control_id));
    }
    let active_row = current
        .clone()
        .map(|key| list::row_id(list_id, &RowKey::Option(key)));
    *active = current;
    Shown { picked, active_row }
}

/// Names the text box and, when it completes, says whether its list is open and which option is
/// active.
pub(crate) fn describe(
    ctx: &Context,
    control_id: Id,
    label: String,
    completes: bool,
    open: bool,
    active_row: Option<Id>,
    enabled: bool,
) {
    ctx.accesskit_node_builder(control_id, |node| {
        node.set_label(label);
        if completes {
            node.set_has_popup(HasPopup::Listbox);
            node.set_expanded(open);
            if let Some(row) = active_row.filter(|_| open) {
                node.set_active_descendant(row.accesskit_id());
            }
        }
        if !enabled {
            node.set_disabled();
        }
    });
}

/// Puts the caret of the text box `control_id` at byte `at` of `text`.
pub(crate) fn set_caret(ui: &Ui, control_id: Id, text: &str, at: usize) {
    let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(char_index(text, at)))));
    state.store(ui.ctx(), control_id);
}
