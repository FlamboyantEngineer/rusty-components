//! What the comment composer and the message composer share about completing a trigger: the
//! keys the open list takes, the dismissal held at one text and caret, the suggestion list with
//! its active option, the text box's accessibility, and placing the caret.

use egui::accesskit::HasPopup;
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Context, Event, EventFilter, Id, ImeEvent, Key, Modifiers, Rect, Ui};
use rusty_theme::Size;

use crate::picker::{PickerOption, Row, RowKey, list};
use crate::strings;
use crate::token_text::char_index;

/// The keys the open list took this frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ListKeys {
    /// Up (-1) or Down (1).
    pub step: isize,
    /// Enter or Tab: pick the active option.
    pub choose: bool,
    /// The choosing key is Enter, which breaks the line when no option is there to pick.
    pub enter: bool,
    /// Escape: close the list at this text and caret.
    pub dismiss: bool,
}

impl ListKeys {
    /// Takes a key the open list answers, `bare` without modifiers. Returns whether it did.
    pub(crate) fn take(&mut self, key: Key, bare: bool) -> bool {
        if bare && matches!(key, Key::Enter | Key::Tab) {
            self.choose = true;
            self.enter = key == Key::Enter;
        } else if bare && key == Key::ArrowDown {
            self.step = 1;
        } else if bare && key == Key::ArrowUp {
            self.step = -1;
        } else if key == Key::Escape {
            self.dismiss = true;
        } else {
            return false;
        }
        true
    }
}

/// The key a key event presses and whether it repeats one held down, unless an input method is
/// composing; follows the composition.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
pub(crate) fn composing_key(event: &Event, composing: &mut bool) -> Option<(Key, Modifiers, bool)> {
    match event {
        Event::Ime(ImeEvent::Preedit { text, .. }) => {
            *composing = !text.is_empty();
            None
        }
        Event::Ime(ImeEvent::Commit(_)) => {
            *composing = false;
            None
        }
        Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } if !*composing => Some((*key, *modifiers, *repeat)),
        _ => None,
    }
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

/// What the host answers for a query, of either composer.
pub(crate) enum Answer<T> {
    Loading,
    Ready(Vec<T>),
    Failed,
}

impl<T> Answer<T> {
    /// Nobody matches a query of several words: the search stops.
    pub(crate) fn ends(&self, query: &str) -> bool {
        matches!(self, Self::Ready(found) if found.is_empty()) && query.contains(' ')
    }

    /// What was found, and the message the list shows in place of options.
    pub(crate) fn rows(self) -> (Vec<T>, Option<&'static str>) {
        match self {
            Self::Ready(found) => {
                let message = found.is_empty().then_some(strings::NO_RESULTS);
                (found, message)
            }
            Self::Loading => (Vec::new(), Some(strings::LOADING)),
            Self::Failed => (Vec::new(), Some(strings::ACTION_FAILED)),
        }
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
        anchor,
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

/// Keeps Tab for the open list of the text box `control_id`: egui moves focus on Tab before the
/// next pass's keys are read. Called after the text box, which says itself what it keeps.
pub(crate) fn hold_tab(ui: &Ui, control_id: Id) {
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            control_id,
            EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: false,
            },
        );
    });
}

/// `pill` with a space after it, unless `rest`, the text it goes before, starts with one. The
/// caret goes after that space.
pub(crate) fn spaced(mut pill: String, rest: &str) -> String {
    if !rest.starts_with(' ') {
        pill.push(' ');
    }
    pill
}

/// Puts the caret of the text box `control_id` at byte `at` of `text`.
pub(crate) fn set_caret(ui: &Ui, control_id: Id, text: &str, at: usize) {
    set_selection(ui, control_id, text, at, at);
}

/// Selects bytes `from..to` of `text`, the text of the text box `control_id`.
pub(crate) fn set_selection(ui: &Ui, control_id: Id, text: &str, from: usize, to: usize) {
    let mut state = TextEditState::load(ui.ctx(), control_id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(char_index(text, from)),
        CCursor::new(char_index(text, to)),
    )));
    state.store(ui.ctx(), control_id);
}
