//! A select field over values of any type (RC-SELECT-FIELD-11): the caller gives each option with
//! its value, and never sees the ids the list works with.

use egui::{Color32, Response, Ui};

use super::{PickerEntry, PickerOption, PickerSection, may_open};
use crate::common::{memory, setters};
use crate::field_value::{FieldOptions, field_option_setters};
use crate::select_field::Known;
use crate::{Glyph, SelectField, Validation, strings};

/// An option of a [`ValueSelect`]: a value and how the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueOption<T> {
    value: T,
    option: PickerOption,
    section: Option<String>,
}

impl<T> ValueOption<T> {
    /// The option of `value`, labelled `label`.
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            option: PickerOption::new("", label),
            section: None,
        }
    }

    setters! {
        /// Secondary text under the label.
        #[must_use]
        description(description: impl Into<String>) => option.description =
            Some(description.into());
        /// A glyph before the label.
        #[must_use]
        icon(icon: Glyph) => option.icon = Some(icon);
        /// A color before the label.
        #[must_use]
        swatch(color: Color32) => option.swatch = Some(color);
        /// Whether the option cannot be picked.
        #[must_use]
        disabled(disabled: bool) => option.disabled = disabled;
        /// The heading the option stands under, together with the options before and after it that
        /// have the same one.
        #[must_use]
        section(section: impl Into<String>) = Some(section.into());
    }
}

/// A value and its label, as [`crate::Select`] takes them.
impl<T, L: Into<String>> From<(T, L)> for ValueOption<T> {
    fn from((value, label): (T, L)) -> Self {
        Self::new(value, label)
    }
}

/// What a value select edits.
enum Held<'a, T> {
    /// One value, always.
    One(&'a mut T),
    /// One value or none.
    Optional(&'a mut Option<T>),
    /// Several, in the order picked.
    Several(&'a mut Vec<T>),
}

impl<T: PartialEq + Clone> Held<'_, T> {
    fn values(&self) -> &[T] {
        match self {
            Self::One(value) => std::slice::from_ref(&**value),
            Self::Optional(value) => value.as_slice(),
            Self::Several(values) => values,
        }
    }

    /// Takes the `picked` values; one that has to have a value keeps it when there are none.
    fn set(&mut self, picked: Vec<T>) {
        match self {
            Self::One(value) => {
                if let Some(picked) = picked.into_iter().next() {
                    **value = picked;
                }
            }
            Self::Optional(value) => **value = picked.into_iter().next(),
            Self::Several(values) => **values = picked,
        }
    }
}

/// Where the options come from.
enum Source<'a, T> {
    Given(Vec<ValueOption<T>>),
    Built(Box<dyn FnOnce() -> Vec<ValueOption<T>> + 'a>),
}

/// The option a value has, asked while the list is not built.
type Named<'a, T> = Box<dyn Fn(&T) -> ValueOption<T> + 'a>;

/// What a value select reports.
#[derive(Debug)]
pub struct ValueSelectResponse {
    /// The trigger; `changed()` when the value changed.
    pub response: Response,
    /// Whether the value changed this pass.
    pub changed: bool,
    /// Whether the list opened (`Some(true)`) or closed this pass.
    pub open_changed: Option<bool>,
    /// Whether the list is open after this pass.
    pub open: bool,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// The trigger and the list of the last pass.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Memory {
    trigger: egui::Id,
    open: bool,
}

/// A [`SelectField`] over values of any type that can be compared and cloned, without string ids
/// (RC-SELECT-FIELD-11). A list of more than ten options, or one that is
/// [`filterable`](Self::filterable), starts with a search box. For a few options without a field
/// around them, [`crate::Select`] is enough.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{ValueOption, ValueSelect};
/// #[derive(Clone, Copy, PartialEq)]
/// enum Finish { Matte, Gloss }
/// let mut finish = Finish::Matte;
/// ValueSelect::single("Finish", &mut finish)
///     .options([(Finish::Matte, "Matte"), (Finish::Gloss, "Gloss")])
///     .show(ui);
///
/// // Thousands of options, built only while the list is open or a press can open it.
/// # let names: Vec<String> = Vec::new();
/// let mut chosen: Option<usize> = None;
/// let option = |at: &usize| ValueOption::new(*at, names.get(*at).map_or("", String::as_str));
/// ValueSelect::optional("Part", &mut chosen)
///     .options_with(option, || (0..names.len()).map(|at| option(&at)).collect())
///     .full_width(true)
///     .show(ui);
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct ValueSelect<'a, T> {
    options: FieldOptions,
    held: Held<'a, T>,
    source: Source<'a, T>,
    named: Option<Named<'a, T>>,
    placeholder: Option<String>,
    filterable: Option<bool>,
    clearable: bool,
    full_width: bool,
    empty_label: Option<String>,
    max_values: Option<usize>,
    dirty: bool,
    error: Option<String>,
}

impl<'a, T: PartialEq + Clone> ValueSelect<'a, T> {
    field_option_setters!(no_restore);

    fn new(label: impl Into<String>, held: Held<'a, T>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            held,
            source: Source::Given(Vec::new()),
            named: None,
            placeholder: None,
            filterable: None,
            clearable: false,
            full_width: false,
            empty_label: None,
            max_values: None,
            dirty: false,
            error: None,
        }
    }

    /// A field named `label` choosing `value`, which always is one: a `value` that no option has
    /// shows the placeholder.
    pub fn single(label: impl Into<String>, value: &'a mut T) -> Self {
        Self::new(label, Held::One(value))
    }

    /// A field named `label` choosing `value` or none.
    pub fn optional(label: impl Into<String>, value: &'a mut Option<T>) -> Self {
        Self::new(label, Held::Optional(value))
    }

    /// A field named `label` choosing several `values`, shown as chips.
    pub fn multiple(label: impl Into<String>, values: &'a mut Vec<T>) -> Self {
        Self::new(label, Held::Several(values))
    }

    setters! {
        /// The options: values with their labels, or [`ValueOption`]s.
        options(options: impl IntoIterator<Item = impl Into<ValueOption<T>>>) => source =
            Source::Given(options.into_iter().map(Into::into).collect());
        /// What the trigger shows without a choice; "Select an option" by default.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// Leads the list with a search box; on by default past 10 options.
        filterable(filterable: bool) = Some(filterable);
        /// Ends the frame of an optional or multiple choice with a clear button.
        clearable(clearable: bool) = clearable;
        /// Makes the trigger as wide as the field instead of its longest option. Wanted with
        /// [`Self::options_with`], where only the chosen option is known to measure.
        full_width(full_width: bool) = full_width;
        /// Lists a first option of this label that stands for no value, in an optional choice.
        empty_label(label: impl Into<String>) = Some(label.into());
        /// Caps a multiple choice's values.
        max_values(max: usize) = Some(max);
        /// Marks the field as differing from what is saved.
        dirty(dirty: bool) = dirty;
        /// An error from outside, such as a form's.
        error(message: Option<&str>) = message.map(str::to_owned);
    }

    /// The options of a long list: `build` makes them only while the list is open or a press or
    /// key on the field can open it, and `named` gives the option of a chosen value meanwhile
    /// (RC-SELECT-FIELD-11.3).
    pub fn options_with(
        mut self,
        named: impl Fn(&T) -> ValueOption<T> + 'a,
        build: impl FnOnce() -> Vec<ValueOption<T>> + 'a,
    ) -> Self {
        self.source = Source::Built(Box::new(build));
        self.named = Some(Box::new(named));
        self
    }

    /// Draws the field.
    pub fn show(mut self, ui: &mut Ui) -> ValueSelectResponse {
        let salt = self
            .options
            .id_salt
            .unwrap_or_else(|| memory::own_salt(ui, &self.options.label));
        self.options.id_salt = Some(salt);
        let memory_id = ui.make_persistent_id(salt).with("value-select");
        let last: Option<Memory> = memory::load(ui.ctx(), memory_id);
        let lazy = matches!(self.source, Source::Built(_));
        let items = match self.source {
            Source::Given(items) => Some(items),
            Source::Built(build) => last
                .is_some_and(|last| last.open || may_open(ui.ctx(), last.trigger))
                .then(build),
        };
        let listed = items.as_deref().unwrap_or_default();
        let known = self.held.values().iter().enumerate();
        let mut ids = Vec::new();
        let mut entries = Vec::new();
        for (at, value) in known {
            let listed = listed.iter().position(|item| item.value == *value);
            let id = listed.map_or_else(|| id_of(CHOSEN, at), |at| id_of(LISTED, at));
            if let Some(named) = &self.named {
                let option = PickerOption {
                    id: id.clone(),
                    ..named(value).option
                };
                entries.push(option.into());
            } else if listed.is_none() {
                if !matches!(self.held, Held::Several(_)) {
                    // No option has the value: the placeholder shows.
                    continue;
                }
                // A chip that no option names says so, and stays removable.
                entries.push(PickerOption::new(id.clone(), strings::UNLISTED_VALUE).into());
            }
            ids.push(id);
        }
        let mut one = ids.first().cloned();
        let has_none = !matches!(self.held, Held::One(_));
        let mut field = if matches!(self.held, Held::Several(_)) {
            SelectField::multiple(String::new(), &mut ids)
        } else {
            SelectField::single(String::new(), &mut one)
        }
        .with_options(self.options)
        .options(entries_of(listed))
        .known(Known {
            entries,
            sets_width: lazy,
        })
        .clearable(self.clearable && has_none)
        .full_width(self.full_width)
        .dirty(self.dirty)
        .error(self.error.as_deref());
        if let Some(placeholder) = self.placeholder {
            field = field.placeholder(placeholder);
        }
        if let Some(filterable) = self.filterable {
            field = field.filterable(filterable);
        }
        if let Some(label) = self.empty_label.filter(|_| has_none) {
            field = field.empty_label(label);
        }
        if let Some(max) = self.max_values {
            field = field.max_values(max);
        }
        let shown = field.show(ui);

        if shown.changed {
            let held = self.held.values();
            let value_of = |id: &String| {
                let (kind, at) = read_id(id)?;
                if kind == LISTED {
                    listed.get(at).map(|item| item.value.clone())
                } else {
                    held.get(at).cloned()
                }
            };
            let picked = shown.value.iter().filter_map(value_of).collect();
            self.held.set(picked);
        }
        super::ask_for_options(ui.ctx(), shown.open && items.is_none());
        let now = Memory {
            trigger: shown.response.id,
            open: shown.open,
        };
        memory::store_if_changed(ui.ctx(), memory_id, now);
        ValueSelectResponse {
            response: shown.response,
            changed: shown.changed,
            open_changed: shown.open_changed,
            open: shown.open,
            validation: shown.validation,
        }
    }
}

/// Marks the id of an option in the list.
const LISTED: char = '\u{1}';
/// Marks the id of a chosen value that no option of the list has.
const CHOSEN: char = '\u{2}';

fn id_of(kind: char, at: usize) -> String {
    format!("{kind}{at}")
}

fn read_id(id: &str) -> Option<(char, usize)> {
    let kind = id.chars().next()?;
    let at = id.strip_prefix(kind)?.parse().ok()?;
    Some((kind, at))
}

/// The entries of the list, neighbours of one section together.
fn entries_of<T>(items: &[ValueOption<T>]) -> Vec<PickerEntry> {
    let mut entries: Vec<PickerEntry> = Vec::with_capacity(items.len());
    for (at, item) in items.iter().enumerate() {
        let option = PickerOption {
            id: id_of(LISTED, at),
            ..item.option.clone()
        };
        match (&item.section, entries.last_mut()) {
            (Some(label), Some(PickerEntry::Section(section)))
                if section.label.as_ref() == Some(label) =>
            {
                section.options.push(option);
            }
            (Some(label), _) => {
                let section = PickerSection::new(id_of(LISTED, at), [option]);
                entries.push(section.label(label).into());
            }
            (None, _) => entries.push(option.into()),
        }
    }
    entries
}
