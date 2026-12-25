//! People picker: a combobox field that searches people and groups through the caller, lists the
//! current user, known and recent people before a search, and draws each person with their
//! avatar (`specs/PEOPLE-PICKER.md`, after ui-components' `PeoplePicker`).

use std::{collections::HashSet, sync::Arc};

use egui::Ui;
use rusty_theme::Size;

use crate::common::memory;
use crate::{
    AvatarKind, Combobox, ComboboxField, ComboboxFieldResponse, ComboboxInputChangeReason,
    ComboboxValue, LabelLayout, PickerEntry, PickerOption, PickerSection, ValidationMode,
    common::setters, picker::PickerAvatar, strings,
};

/// A person or a group the picker lists (`PeoplePickerPerson`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct PickerPerson {
    /// What the value holds.
    pub id: String,
    /// The name the row, the chip and a single input show.
    pub name: String,
    /// The avatar's initials, from the name by default.
    pub initials: Option<String>,
    /// What picks the avatar's color slot, the name by default.
    pub color_key: Option<String>,
    /// A person or a group.
    pub kind: AvatarKind,
    /// A secondary line: an email, a role, a group's member count.
    pub description: Option<String>,
    /// The person cannot be picked.
    pub disabled: bool,
    /// Why a disabled person cannot be picked, shown in place of the description.
    pub disabled_reason: Option<String>,
}

impl PickerPerson {
    /// A person `id` called `name`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            initials: None,
            color_key: None,
            kind: AvatarKind::Person,
            description: None,
            disabled: false,
            disabled_reason: None,
        }
    }

    /// A group `id` called `name`, drawn with the group glyph.
    pub fn group(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: AvatarKind::Group,
            ..Self::new(id, name)
        }
    }

    setters! {
        /// The avatar's initials.
        initials(initials: impl Into<String>) = Some(initials.into());
        /// What picks the avatar's color slot.
        color_key(key: impl Into<String>) = Some(key.into());
        /// A secondary line.
        description(description: impl Into<String>) = Some(description.into());
    }

    /// Disables the person, with an optional reason shown in place of the description.
    pub fn disabled(mut self, disabled: bool, reason: Option<&str>) -> Self {
        self.disabled = disabled;
        self.disabled_reason = reason.map(str::to_owned);
        self
    }

    /// The person as an option: the name as label, the avatar and the row's description
    /// (RC-PEOPLE-PICKER-2).
    fn option(&self, current: bool) -> PickerOption {
        let mut option =
            PickerOption::new(self.id.clone(), self.name.clone()).disabled(self.disabled);
        let description = if self.disabled {
            self.disabled_reason
                .clone()
                .or_else(|| self.description.clone())
        } else {
            self.description.clone()
        };
        if let Some(description) = description {
            option = option.description(description);
        }
        option.avatar = Some(PickerAvatar {
            name: self.name.clone(),
            initials: self.initials.clone(),
            color_key: self.color_key.clone(),
            group: self.kind == AvatarKind::Group,
        });
        if current {
            option.suffix = Some(strings::CURRENT_PERSON.to_owned());
        }
        option
    }
}

/// What a people picker reports.
#[derive(Debug)]
pub struct PeoplePickerResponse {
    /// The combobox field's report.
    pub field: ComboboxFieldResponse,
    /// The text the reader searches for; empty before a search. Search for it when
    /// `query_changed` and pass the people found to [`PeoplePicker::results`].
    pub query: String,
    /// Whether the query changed this pass.
    pub query_changed: bool,
}

/// What a people picker keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    query: String,
    /// The people searches returned, those returned last at the end, so chips keep their names.
    learned: Arc<Vec<PickerPerson>>,
    search_key: Option<String>,
}

/// How many people a picker remembers from its searches (RC-PEOPLE-PICKER-3.1).
const LEARNED: usize = 1000;

impl Memory {
    /// Remembers the people a search `found` as the newest and forgets the oldest past
    /// [`LEARNED`], but nobody `chosen`.
    fn learn(&mut self, found: &[PickerPerson], chosen: &[String]) {
        // The same results as last pass change nothing.
        if self.learned.ends_with(found) {
            return;
        }
        let ids: HashSet<&str> = found.iter().map(|person| person.id.as_str()).collect();
        let learned = Arc::make_mut(&mut self.learned);
        learned.retain(|person| !ids.contains(person.id.as_str()));
        let mut spare = (learned.len() + found.len()).saturating_sub(LEARNED);
        learned.retain(|person| {
            let forgotten = spare > 0 && !chosen.contains(&person.id);
            spare -= usize::from(forgotten);
            !forgotten
        });
        learned.extend_from_slice(found);
    }

    /// The person `id` as a search last returned them.
    fn learned(&self, id: &str) -> Option<&PickerPerson> {
        self.learned.iter().rfind(|person| person.id == id)
    }
}

/// One person or several, chosen by searching (RC-PEOPLE-PICKER-1).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut owner: Option<String> = None;
/// use rusty_components::{PeoplePicker, PickerPerson};
/// let me = PickerPerson::new("u1", "Ada Park");
/// let picker = PeoplePicker::single("Owner", &mut owner).current_user(me).show(ui);
/// if picker.query_changed {
///     // Search for `picker.query`, and pass the results next pass.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct PeoplePicker<'a> {
    label: String,
    value: ComboboxValue<'a>,
    id_salt: Option<egui::IdSalt>,
    results: Vec<PickerPerson>,
    loading: bool,
    search_key: Option<String>,
    current_user: Option<PickerPerson>,
    recent: Vec<PickerPerson>,
    known: Vec<PickerPerson>,
    placeholder: Option<String>,
    description: Option<String>,
    layout: LabelLayout,
    density: crate::Density,
    required: bool,
    size: Size,
    width: Option<f32>,
    enabled: bool,
    read_only: bool,
    error: Option<String>,
    validation_mode: Option<ValidationMode>,
}

impl<'a> PeoplePicker<'a> {
    fn new(label: impl Into<String>, value: ComboboxValue<'a>) -> Self {
        Self {
            label: label.into(),
            value,
            id_salt: None,
            results: Vec::new(),
            loading: false,
            search_key: None,
            current_user: None,
            recent: Vec::new(),
            known: Vec::new(),
            placeholder: None,
            description: None,
            layout: LabelLayout::default(),
            density: crate::Density::default(),
            required: false,
            size: Size::Md,
            width: None,
            enabled: true,
            read_only: false,
            error: None,
            validation_mode: None,
        }
    }

    /// A picker named `label` choosing one person's id into `value`.
    pub fn single(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self::new(label, ComboboxValue::Single(value))
    }

    /// A picker named `label` choosing several people's ids into `values`, shown as chips.
    pub fn multiple(label: impl Into<String>, values: &'a mut Vec<String>) -> Self {
        Self::new(label, ComboboxValue::Multiple(values))
    }

    /// Names the kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::IdSalt::new(id_salt));
        self
    }

    /// The people and groups found for the current query (RC-PEOPLE-PICKER-3.1).
    pub fn results(mut self, people: impl IntoIterator<Item = PickerPerson>) -> Self {
        self.results = people.into_iter().collect();
        self
    }

    setters! {
        /// A search is running: the list shows its status.
        loading(loading: bool) = loading;
        /// Names what the results come from: a new key forgets the people learned from searches.
        search_key(key: impl Into<String>) = Some(key.into());
        /// The person using the app, listed first before a search and marked "(you)".
        current_user(person: PickerPerson) = Some(person);
    }

    /// People chosen recently, listed under "Recent" before a search.
    pub fn recent(mut self, people: impl IntoIterator<Item = PickerPerson>) -> Self {
        self.recent = people.into_iter().collect();
        self
    }

    /// People listed before a search without a heading, such as those a saved value holds.
    pub fn known_people(mut self, people: impl IntoIterator<Item = PickerPerson>) -> Self {
        self.known = people.into_iter().collect();
        self
    }

    setters! {
        /// The input's hint while empty.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// Help text under the control.
        description(description: impl Into<String>) = Some(description.into());
        /// How much room the field keeps for its message (`Compact` for dense rows).
        density(density: crate::Density) = density;
        /// Where the label sits.
        label_layout(layout: LabelLayout) => layout = layout;
        /// Requires a person.
        required(required: bool) = required;
        /// The control size: `sm`, `md` (the default) or `lg`.
        size(size: Size) = size;
        /// The field's width; 280 px by default (`.ui-people-picker { width: 280px }`).
        width(width: f32) = crate::layout::bound(width);
        /// Disables the field.
        enabled(enabled: bool) = enabled;
        /// Shows the value but changes nothing.
        read_only(read_only: bool) = read_only;
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Sets when validation shows.
    pub fn validation_mode(mut self, mode: ValidationMode) -> Self {
        self.validation_mode = Some(mode);
        self
    }

    /// The people the caller gives, by id: the current user wins over a known person, who wins
    /// over a recent one.
    fn given(&self) -> Vec<&PickerPerson> {
        let mut given: Vec<&PickerPerson> = Vec::new();
        for person in self
            .current_user
            .iter()
            .chain(&self.known)
            .chain(&self.recent)
        {
            if !given.iter().any(|seen| seen.id == person.id) {
                given.push(person);
            }
        }
        given
    }

    /// The entries listed before a search, each person once: the current user, the known people,
    /// then the recent ones under a heading (RC-PEOPLE-PICKER-3.2, RC-PEOPLE-PICKER-3.3).
    fn idle_entries(&self) -> Vec<PickerEntry> {
        let current = self.current_user.as_ref().map(|person| person.id.as_str());
        let mut entries: Vec<PickerEntry> = Vec::new();
        if let Some(person) = &self.current_user {
            entries.push(person.option(true).into());
        }
        let mut seen: Vec<String> = current.map(str::to_owned).into_iter().collect();
        for person in &self.known {
            if !seen.contains(&person.id) {
                seen.push(person.id.clone());
                entries.push(person.option(false).into());
            }
        }
        let mut recent = Vec::new();
        for person in &self.recent {
            if !seen.contains(&person.id) {
                seen.push(person.id.clone());
                recent.push(person.option(false));
            }
        }
        if !recent.is_empty() {
            entries.push(
                PickerSection::new("recent", recent)
                    .label(strings::RECENT_PEOPLE)
                    .into(),
            );
        }
        entries
    }

    /// Draws the picker.
    pub fn show(mut self, ui: &mut Ui) -> PeoplePickerResponse {
        let salt = self
            .id_salt
            .unwrap_or_else(|| memory::own_salt(ui, &self.label));
        let memory_id = ui.make_persistent_id(salt).with("people");
        let mut memory: Memory = memory::load(ui.ctx(), memory_id).unwrap_or_default();
        if memory.search_key != self.search_key {
            memory.learned = Arc::default();
            memory.search_key.clone_from(&self.search_key);
        }
        // Every person a search returns stays known, so their chip and name keep showing.
        let chosen = self.value.ids();
        memory.learn(&self.results, &chosen);
        // One copy of each person, a search's as the newest (RC-PEOPLE-PICKER-3.6).
        let given = self.current_user.iter_mut();
        for person in given.chain(&mut self.known).chain(&mut self.recent) {
            if let Some(newest) = memory.learned(&person.id) {
                person.clone_from(newest);
            }
        }
        let current = self.current_user.as_ref().map(|person| person.id.clone());
        let entries: Vec<PickerEntry> = if memory.query.trim().is_empty() {
            self.idle_entries()
        } else {
            self.results
                .iter()
                .map(|person| person.option(current.as_deref() == Some(&person.id)).into())
                .collect()
        };
        let mut known: Vec<PickerOption> = self
            .given()
            .into_iter()
            .map(|person| person.option(current.as_deref() == Some(&person.id)))
            .collect();
        for person in chosen.iter().filter_map(|id| memory.learned(id)) {
            if !known.iter().any(|option| option.id == person.id) {
                known.push(person.option(current.as_deref() == Some(&person.id)));
            }
        }
        let searching = !memory.query.trim().is_empty();
        let mut value = self.value;
        let reborrowed = match &mut value {
            ComboboxValue::Single(chosen) => ComboboxValue::Single(chosen),
            ComboboxValue::Multiple(chosen) => ComboboxValue::Multiple(chosen),
        };
        let mut combobox = Combobox::new(salt, reborrowed)
            .items(entries)
            .known_options(known)
            .loading(self.loading && searching)
            .enabled(self.enabled)
            .read_only(self.read_only);
        if let Some(placeholder) = self.placeholder {
            combobox = combobox.placeholder(placeholder);
        }
        let mut field = ComboboxField::new(self.label, combobox)
            .label_layout(self.layout)
            .density(self.density)
            .required(self.required)
            .size(self.size)
            .width(self.width.unwrap_or(280.0))
            .error(self.error.as_deref());
        if let Some(description) = self.description {
            field = field.description(description);
        }
        if let Some(mode) = self.validation_mode {
            field = field.validation_mode(mode);
        }
        let response = field.show(ui);
        let before = memory.query.clone();
        match response.combobox.input_changed {
            Some(ComboboxInputChangeReason::Input) => {
                memory.query.clone_from(&response.combobox.input);
            }
            Some(ComboboxInputChangeReason::Clear | ComboboxInputChangeReason::Sync) => {
                memory.query.clear();
            }
            None => {}
        }
        let query_changed = memory.query != before;
        let query = memory.query.clone();
        memory::store(ui.ctx(), memory_id, memory);
        if query_changed {
            ui.ctx().request_repaint();
        }
        PeoplePickerResponse {
            field: response,
            query,
            query_changed,
        }
    }
}
