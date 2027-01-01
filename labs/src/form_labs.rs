//! The form and command labs: find bar, search pane, form, problem list, form layout, property
//! panel, four-side property strip, wizard, questionnaire, filter bar and condition builder.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui::{Ui, text::LayoutJob};
use rusty_components::{
    Answers, Arrangement, BooleanField, Button, Checkbox, Command, CommandEntry, CommandPalette,
    ConditionBuilder, ConditionCombinator, ConditionGroup, ConditionMatcher, ConditionNode,
    ConditionRule, DateRange, Decimal, DescriptionList, DescriptionRow, Disclosure, FilterBar,
    FilterCondition, FilterField, FilterFieldType, FilterMatcher, FilterOperator, FilterOption,
    FilterRecordValue, FilterValue, FindBar, FindBarResponse, FindOption, FloatingToolbar, Form,
    FormLayout, FormLayoutDesigner, FormLayoutMode, FormLayoutNode, FormLayoutPaletteEntry,
    FormLayoutType, FormLayoutTypes, FourSideLink, FourSidePropertyStrip, FourSideValueAlign,
    FourSides, Glyph, Input, Issue, NumberBounds, PickerOption, Problem, ProblemList, PropertyCard,
    PropertyDetails, PropertyGroup, PropertyIconGroup, PropertyIconGroupVariant,
    PropertyInheritance, PropertyPanel, PropertyRow, PropertySection, PropertyStrip,
    PropertyStripCell, Question, QuestionChoice, Questionnaire, ReplaceMode, SearchField,
    SearchPane, SearchPaneResponse, SearchResult, SearchStatus, SelectField, Severity, Size,
    Switch, TextField, TextFieldType, Theme, ToggleButton, Tone, ValidationMode, Variant, Wizard,
    WizardCheck, WizardStep, theme::Weight,
};

use crate::picker_labs::lab_now;
use crate::section::{Later, at_width, caption, log, section};

/// The sample document: titled sections of plain paragraphs.
const DOCUMENT: [(&str, &str); 4] = [
    (
        "Overview",
        "The garden plan covers the north bed, the south bed and the path between them. Each bed \
         gets a soil test in spring, and the plan lists what to plant once the test is back.",
    ),
    (
        "North bed",
        "The north bed is shaded after noon, so it takes ferns, hostas and a row of lettuce. Water \
         the bed twice a week in dry spells; the soil holds water well.",
    ),
    (
        "South bed",
        "The south bed gets full sun. Tomatoes go at the back of the bed, herbs at the front, and \
         a low border of marigolds keeps the edge tidy.",
    ),
    (
        "Archive",
        "An older plan put the herbs in the north bed. The archive keeps that plan for reference; \
         it cannot be changed here.",
    ),
];

/// The matching options both labs offer.
fn find_options() -> Vec<FindOption> {
    vec![
        FindOption::new("case", "Match case"),
        FindOption::new("word", "Whole word"),
    ]
}

/// Where `query` occurs in `text`, by the options turned on. The samples are ASCII, so folding
/// case keeps byte offsets.
fn find_all(text: &str, query: &str, options: &BTreeSet<String>) -> Vec<Range<usize>> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let case = options.contains("case");
    let word = options.contains("word");
    let (haystack, needle) = if case {
        (text.to_owned(), query.to_owned())
    } else {
        (text.to_ascii_lowercase(), query.to_ascii_lowercase())
    };
    let is_word = |at: Option<char>| at.is_some_and(char::is_alphanumeric);
    haystack
        .match_indices(&needle)
        .map(|(at, found)| at..at + found.len())
        .filter(|range| {
            !word
                || (!is_word(
                    text.get(..range.start)
                        .unwrap_or_default()
                        .chars()
                        .next_back(),
                ) && !is_word(text.get(range.end..).unwrap_or_default().chars().next()))
        })
        .collect()
}

/// What the form samples keep between frames.
#[derive(Debug)]
pub struct FormState {
    passage: String,
    query: String,
    replacement: String,
    selected: BTreeSet<String>,
    current: usize,
    open: bool,
    states: [String; 4],
    sections: Vec<(String, String)>,
    pane_query: String,
    pane_replacement: String,
    pane_selected: BTreeSet<String>,
    pane_current: Option<String>,
    pane_open: bool,
    long_query: String,
    long_current: Option<String>,
    state_queries: [String; 4],
    state_current: [Option<String>; 4],
    name: String,
    email: String,
    plan: Option<String>,
    terms: Option<bool>,
    account: String,
    live: [String; 2],
    contact: [String; 3],
    saving: Later<()>,
    layout: Vec<FormLayoutNode<bool>>,
    layout_selected: Option<String>,
    layout_values: BTreeMap<String, String>,
    layout_next: Arc<AtomicUsize>,
    locked_layout: Vec<FormLayoutNode<bool>>,
    locked_selected: Option<String>,
    property: PropertyLabState,
    steps: StepLabState,
    filters: FilterLabState,
    toolbar: ToolbarLabState,
    palette: PaletteLabState,
}

impl Default for FormState {
    fn default() -> Self {
        Self {
            passage: DOCUMENT[0].1.to_owned() + " " + DOCUMENT[1].1,
            query: "bed".to_owned(),
            replacement: "border".to_owned(),
            selected: BTreeSet::new(),
            current: 0,
            open: true,
            states: ["fern", "gravel", "", "bed"].map(str::to_owned),
            sections: DOCUMENT
                .iter()
                .map(|(title, text)| ((*title).to_owned(), (*text).to_owned()))
                .collect(),
            pane_query: "plan".to_owned(),
            pane_replacement: "layout".to_owned(),
            pane_selected: BTreeSet::new(),
            pane_current: None,
            pane_open: true,
            long_query: "the".to_owned(),
            long_current: None,
            state_queries: ["", "soil", "soil", "soil"].map(str::to_owned),
            state_current: [None, None, None, None],
            name: String::new(),
            email: "sam@".to_owned(),
            plan: None,
            terms: Some(false),
            account: "ACC-0042".to_owned(),
            live: ["", "ab"].map(str::to_owned),
            contact: <[String; 3]>::default(),
            saving: Later::default(),
            layout: sample_layout(),
            layout_selected: None,
            layout_values: BTreeMap::new(),
            layout_next: Arc::new(AtomicUsize::new(1)),
            locked_layout: locked_layout(),
            locked_selected: Some("street".to_owned()),
            property: PropertyLabState::default(),
            steps: StepLabState::default(),
            filters: FilterLabState::default(),
            toolbar: ToolbarLabState::default(),
            palette: PaletteLabState::default(),
        }
    }
}

fn log_bar(ui: &Ui, name: &str, bar: &FindBarResponse) {
    if bar.next {
        log(ui, format!("{name}: next match"));
    }
    if bar.previous {
        log(ui, format!("{name}: previous match"));
    }
    if bar.options_changed {
        log(ui, format!("{name}: options changed"));
    }
    if let Some(replacement) = &bar.replace {
        log(ui, format!("{name}: replace with “{replacement}”"));
    }
    if let Some(replacement) = &bar.replace_all {
        log(ui, format!("{name}: replace all with “{replacement}”"));
    }
    if bar.close {
        log(ui, format!("{name}: close"));
    }
}

fn log_pane(ui: &Ui, name: &str, pane: &SearchPaneResponse) {
    if let Some(key) = &pane.current_changed {
        log(ui, format!("{name}: reveal {key}"));
    }
    if let Some((replacement, key)) = &pane.replace {
        log(ui, format!("{name}: replace {key} with “{replacement}”"));
    }
    if let Some(replacement) = &pane.replace_all {
        log(ui, format!("{name}: replace all with “{replacement}”"));
    }
    if pane.close {
        log(ui, format!("{name}: close"));
    }
}

/// Draws `text` with its matches on the highlight, the current one stronger.
fn passage(ui: &mut Ui, text: &str, matches: &[Range<usize>], current: Option<usize>) {
    let theme = Theme::of(ui);
    let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
    let mut job = LayoutJob::default();
    let mut at = 0;
    let plain = egui::TextFormat::simple(font, theme.text());
    for (index, range) in matches.iter().enumerate() {
        job.append(
            text.get(at..range.start).unwrap_or_default(),
            0.0,
            plain.clone(),
        );
        let background = if Some(index) == current {
            theme.tokens.highlight_current.color()
        } else {
            theme.tokens.highlight.color()
        };
        job.append(
            text.get(range.clone()).unwrap_or_default(),
            0.0,
            egui::TextFormat {
                background,
                ..plain.clone()
            },
        );
        at = range.end;
    }
    job.append(text.get(at..).unwrap_or_default(), 0.0, plain);
    job.wrap.max_width = ui.available_width();
    ui.label(job);
}

/// The find bar lab.
pub fn find_bar(ui: &mut Ui, state: &mut FormState) {
    let options = find_options();
    section(
        ui,
        "Find in a passage",
        "Enter and Shift+Enter step through the matches, Enter in the replacement replaces the \
         current one, and Escape anywhere in the bar closes it.",
        |ui| {
            if !state.open {
                if ui.button("Show the find bar").clicked() {
                    state.open = true;
                }
                return;
            }
            let matches = find_all(&state.passage, &state.query, &state.selected);
            if state.current >= matches.len() {
                state.current = 0;
            }
            let current = (!matches.is_empty()).then_some(state.current);
            let searched = !state.query.trim().is_empty();
            let bar = FindBar::new(&mut state.query)
                .matches(searched.then_some(matches.len()), current)
                .options(&options, &mut state.selected)
                .replacement(&mut state.replacement)
                .closable(true)
                .id_salt("passage")
                .show(ui);
            if bar.next && !matches.is_empty() {
                state.current = (state.current + 1) % matches.len();
            }
            if bar.previous && !matches.is_empty() {
                state.current = (state.current + matches.len() - 1) % matches.len();
            }
            if let (Some(replacement), Some(range)) =
                (&bar.replace, current.and_then(|index| matches.get(index)))
            {
                state.passage.replace_range(range.clone(), replacement);
            }
            if let Some(replacement) = &bar.replace_all {
                for range in matches.iter().rev() {
                    state.passage.replace_range(range.clone(), replacement);
                }
            }
            if bar.close {
                state.open = false;
            }
            if bar.query_changed {
                state.current = 0;
            }
            log_bar(ui, "Passage", &bar);
            ui.add_space(8.0);
            let matches = find_all(&state.passage, &state.query, &state.selected);
            passage(ui, &state.passage, &matches, Some(state.current));
        },
    );
    section(
        ui,
        "States",
        "Searching, no results, no query, and arrows left out while nothing matches.",
        |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            caption(ui, "Searching");
            let [pending, missing, empty, hidden] = &mut state.states;
            let _ = FindBar::new(pending)
                .matches(None, None)
                .pending(true)
                .id_salt("pending")
                .show(ui);
            caption(ui, "No results");
            let _ = FindBar::new(missing)
                .matches(Some(0), None)
                .id_salt("missing")
                .show(ui);
            caption(ui, "No query, with a placeholder");
            let _ = FindBar::new(empty)
                .placeholder("Find in page")
                .id_salt("empty")
                .show(ui);
            caption(ui, "Twelve matches, none current");
            let _ = FindBar::new(hidden)
                .matches(Some(12), None)
                .id_salt("hidden")
                .show(ui);
        },
    );
}

/// The results of `query` over the sections; the archive cannot be replaced.
fn search(
    sections: &[(String, String)],
    query: &str,
    options: &BTreeSet<String>,
) -> Vec<SearchResult> {
    sections
        .iter()
        .enumerate()
        .flat_map(|(section, (title, text))| {
            find_all(text, query, options)
                .into_iter()
                .enumerate()
                .map(move |(index, range)| {
                    SearchResult::new(format!("{section}-{}", range.start), text.clone(), range)
                        .label(title.clone())
                        .description(format!("Match {}", index + 1))
                        .replaceable(title != "Archive")
                })
        })
        .collect()
}

/// Replaces the result keyed `key` (`section-offset`) in the sections.
fn replace_one(
    sections: &mut [(String, String)],
    results: &[SearchResult],
    key: &str,
    replacement: &str,
    query_len: usize,
) {
    if results.iter().all(|result| result.id() != key) {
        return;
    }
    let Some((section, offset)) = key.split_once('-') else {
        return;
    };
    let (Ok(section), Ok(offset)) = (section.parse::<usize>(), offset.parse::<usize>()) else {
        return;
    };
    if let Some((_, text)) = sections.get_mut(section) {
        text.replace_range(offset..offset + query_len, replacement);
    }
}

/// The search pane lab.
pub fn search_pane(ui: &mut Ui, state: &mut FormState) {
    let options = find_options();
    section(
        ui,
        "Search a document",
        "Results list every match as a snippet; choose one or step with the arrows. The toggle \
         shows Replace and Replace all; the archive's matches cannot be replaced.",
        |ui| {
            if !state.pane_open {
                if ui.button("Show the search pane").clicked() {
                    state.pane_open = true;
                }
                return;
            }
            let results = search(&state.sections, &state.pane_query, &state.pane_selected);
            let query_len = state.pane_query.len();
            let pane = SearchPane::new(&mut state.pane_query, &results, &mut state.pane_current)
                .options(&options, &mut state.pane_selected)
                .replace(ReplaceMode::Hidable, &mut state.pane_replacement)
                .closable(true)
                .max_height(260.0)
                .id_salt("document")
                .show(ui);
            if let Some((replacement, key)) = &pane.replace {
                replace_one(&mut state.sections, &results, key, replacement, query_len);
            }
            if let Some(replacement) = &pane.replace_all {
                for result in results
                    .iter()
                    .rev()
                    .filter(|result| !result.id().starts_with(&format!("{}-", DOCUMENT.len() - 1)))
                {
                    replace_one(
                        &mut state.sections,
                        &results,
                        result.id(),
                        replacement,
                        query_len,
                    );
                }
            }
            if pane.close {
                state.pane_open = false;
            }
            log_pane(ui, "Document", &pane);
        },
    );
    section(
        ui,
        "Pages of results",
        "Only a page of rows is drawn at once, five here; the count and stepping still cover \
         every result.",
        |ui| {
            let mut sections: Vec<(String, String)> = Vec::new();
            for round in 1..=3 {
                for (title, text) in DOCUMENT.iter().take(3) {
                    sections.push((format!("{title}, copy {round}"), (*text).to_owned()));
                }
            }
            let results = search(&sections, &state.long_query, &BTreeSet::new());
            let pane = SearchPane::new(&mut state.long_query, &results, &mut state.long_current)
                .max_mounted(5)
                .max_height(240.0)
                .id_salt("pages")
                .show(ui);
            log_pane(ui, "Pages", &pane);
        },
    );
    section(
        ui,
        "States",
        "No query, searching, a failed search and no search possible.",
        |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let statuses = [
                ("No query", SearchStatus::Ready, None),
                ("Searching", SearchStatus::Pending, None),
                ("Failed", SearchStatus::Error, None),
                (
                    "Unavailable",
                    SearchStatus::Unavailable,
                    Some("Search opens once the document has loaded."),
                ),
            ];
            let [q0, q1, q2, q3] = &mut state.state_queries;
            let [c0, c1, c2, c3] = &mut state.state_current;
            for ((name, status, message), (query, current)) in
                statuses
                    .into_iter()
                    .zip([(q0, c0), (q1, c1), (q2, c2), (q3, c3)])
            {
                caption(ui, name);
                let mut pane = SearchPane::new(query, &[], current)
                    .status(status)
                    .id_salt(name);
                if let Some(message) = message {
                    pane = pane.message(message);
                }
                let _ = pane.show(ui);
            }
        },
    );
}

/// The plans the form offers.
fn plans() -> Vec<PickerOption> {
    vec![
        PickerOption::new("basic", "Basic"),
        PickerOption::new("team", "Team"),
        PickerOption::new("business", "Business"),
    ]
}

/// The form lab.
pub fn form(ui: &mut Ui, state: &mut FormState) {
    section(
        ui,
        "Validate on submit",
        "Fields show nothing until the first submit; a submit with errors focuses the first \
         one, and the problem list follows the fields as they are fixed. Enter in a text field \
         submits too; the read-only field never blocks.",
        |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let form = Form::new("signup").show(ui, |ui, form| {
                ProblemList::new().show(ui);
                TextField::new("Name", &mut state.name)
                    .required(true)
                    .show(ui);
                TextField::new("Email", &mut state.email)
                    .kind(TextFieldType::Email)
                    .required(true)
                    .show(ui);
                SelectField::single("Plan", &mut state.plan)
                    .options(plans())
                    .required(true)
                    .show(ui);
                BooleanField::new("Accept the terms", &mut state.terms)
                    .validate(|value| {
                        if value == Some(true) {
                            Vec::new()
                        } else {
                            vec![Issue::error("Accept the terms to go on.")]
                        }
                    })
                    .show(ui);
                TextField::new("Account", &mut state.account)
                    .read_only(true)
                    .validate(|_| vec![Issue::warning("Assigned by the system.")])
                    .show(ui);
                ui.horizontal(|ui| {
                    if ui
                        .add(Button::new("Create account").variant(Variant::Primary))
                        .clicked()
                    {
                        form.submit();
                    }
                    if ui.add(Button::new("Check")).clicked() {
                        form.validate();
                    }
                });
            });
            if form.submitted {
                log(ui, "Sign-up: submitted");
            }
            if form.blocked {
                log(ui, format!("Sign-up: blocked by {}", form.blockers.len()));
            }
        },
    );
    section(
        ui,
        "Validate as you go",
        "A form in change mode: each field shows its validation once its value changes.",
        |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let [code, short] = &mut state.live;
            let _ = Form::new("live")
                .validation_mode(ValidationMode::Change)
                .show(ui, |ui, _| {
                    TextField::new("Code", code)
                        .required(true)
                        .description("Type and clear it to see the message.")
                        .show(ui);
                    TextField::new("Short name", short)
                        .validate(|text| {
                            if text.chars().count() < 3 {
                                vec![Issue::error("Use 3 characters or more.")]
                            } else {
                                Vec::new()
                            }
                        })
                        .show(ui);
                });
        },
    );
    section(
        ui,
        "One record after another",
        "While the save runs, neither Add nor Enter submits again; then the form starts over \
         without errors. A submit opens the collapsed section for its empty required field.",
        |ui| contact_form(ui, state),
    );
}

/// A form that saves for a second and then starts over for the next record.
fn contact_form(ui: &mut Ui, state: &mut FormState) {
    ui.spacing_mut().item_spacing.y = 12.0;
    let saving = state.saving.is_waiting();
    let [first, last, city] = &mut state.contact;
    let form = Form::new("contact").pending(saving).show(ui, |ui, form| {
        ui.horizontal(|ui| {
            for (label, value) in [("First name", first), ("Last name", last)] {
                TextField::new(label, value)
                    .required(true)
                    .width(180.0)
                    .show(ui);
            }
        });
        Disclosure::new("address", "Address").show(ui, |ui| {
            TextField::new("City", city).required(true).show(ui);
        });
        ui.horizontal(|ui| {
            if ui.add(Button::new("Add").pending(saving)).clicked() {
                form.submit();
            }
            if ui.add(Button::new("Start over")).clicked() {
                form.reset();
            }
        });
    });
    if form.submitted {
        state.saving = Later::due_in(ui, 1.0, ());
    }
    if state.saving.take(ui).is_some() {
        log(ui, format!("Contact: added {}", state.contact[0]));
        state.contact = <[String; 3]>::default();
        Form::reset(ui.ctx(), form.id);
    }
}

/// The problem list lab.
pub fn problem_list(ui: &mut Ui) {
    let checks = [
        Problem::new("title", "The title is empty.").label("Title"),
        Problem::new("date", "The review date is in the past.")
            .label("Review date")
            .severity(Severity::Warning),
        Problem::new("links", "Two links lead nowhere."),
    ];
    section(
        ui,
        "A document's checks",
        "Problems a caller gives, errors and warnings; choosing one reports it.",
        |ui| {
            let list = ProblemList::new()
                .title("Checks")
                .problems(&checks)
                .actions(true)
                .id_salt("checks")
                .show(ui);
            if let Some(id) = list.action {
                log(ui, format!("Checks: open {id}"));
            }
        },
    );
    section(
        ui,
        "Warnings only, and none",
        "The tone follows the worst severity; with nothing to list it reads No problems.",
        |ui| {
            let _ = ProblemList::new()
                .problems(&checks[1..2])
                .id_salt("warnings")
                .show(ui);
            let _ = ProblemList::new().problems(&[]).id_salt("none").show(ui);
        },
    );
}

/// The types of the form layout labs: sections nest anything, rows and grids take fields.
fn layout_types() -> FormLayoutTypes {
    FormLayoutTypes::new()
        .with(
            "section",
            FormLayoutType::container("Section", Arrangement::Stack),
        )
        .with(
            "row",
            FormLayoutType::container("Row", Arrangement::Row).accepts(|kind| kind == "text"),
        )
        .with(
            "grid",
            FormLayoutType::container("Grid", Arrangement::Grid).accepts(|kind| kind == "text"),
        )
        .with("text", FormLayoutType::leaf("Text field"))
        .root_accepts(|kind| kind == "section")
}

/// A text node; `data` says whether the field is required.
fn text_node(id: &str, label: &str, required: bool) -> FormLayoutNode<bool> {
    FormLayoutNode::new(id, "text").label(label).data(required)
}

fn sample_layout() -> Vec<FormLayoutNode<bool>> {
    vec![
        FormLayoutNode::new("contact", "section")
            .label("Contact")
            .children([
                FormLayoutNode::new("names", "row")
                    .label("Names")
                    .children([
                        text_node("first", "First name", true),
                        text_node("last", "Last name", true),
                    ]),
                text_node("email", "Email", false),
            ]),
        FormLayoutNode::new("visit", "section")
            .label("Visit")
            .children([FormLayoutNode::new("times", "grid")
                .label("Times")
                .columns(2)
                .children([
                    text_node("arrive", "Arrives", false),
                    text_node("leave", "Leaves", false),
                ])]),
    ]
}

fn locked_layout() -> Vec<FormLayoutNode<bool>> {
    vec![
        FormLayoutNode::new("address", "section")
            .label("Address")
            .locked(true)
            .children([
                text_node("street", "Street", true).locked(true),
                text_node("town", "Town", false),
            ]),
    ]
}

/// The palette: each entry makes a node with a fresh id.
fn layout_palette(next: &Arc<AtomicUsize>) -> Vec<FormLayoutPaletteEntry<bool>> {
    let fresh = |prefix: &'static str| {
        let next = Arc::clone(next);
        move || format!("{prefix}-{}", next.fetch_add(1, Ordering::Relaxed))
    };
    let text = fresh("text");
    let row = fresh("row");
    let section = fresh("section");
    vec![
        FormLayoutPaletteEntry::new("text", "Text field", "text", move || {
            FormLayoutNode::new(text(), "text")
                .label("New field")
                .data(false)
        }),
        FormLayoutPaletteEntry::new("row", "Row", "row", move || {
            FormLayoutNode::new(row(), "row")
                .label("New row")
                .children([])
        }),
        FormLayoutPaletteEntry::new("section", "Section", "section", move || {
            FormLayoutNode::new(section(), "section")
                .label("New section")
                .children([])
        }),
    ]
}

/// A leaf of the labs: a text field, read-only in the designer's preview.
fn layout_field(
    ui: &mut Ui,
    node: &FormLayoutNode<bool>,
    mode: FormLayoutMode,
    values: &mut BTreeMap<String, String>,
) {
    let label = node.label.clone().unwrap_or_else(|| "Text".to_owned());
    let required = node.data == Some(true);
    match mode {
        FormLayoutMode::Render => {
            // A field drawn in a node fills the node's width (RC-FORM-LAYOUT-2.1).
            let width = ui.available_width();
            let value = values.entry(node.id.clone()).or_default();
            TextField::new(label, value)
                .required(required)
                .width(width)
                .show(ui);
        }
        FormLayoutMode::Design => {
            let mut preview = String::new();
            // A preview shows no validation.
            let width = ui.available_width();
            TextField::new(label, &mut preview)
                .required(required)
                .read_only(true)
                .validation_mode(ValidationMode::Submit)
                .width(width)
                .show(ui);
        }
    }
}

/// The form layout lab.
pub fn form_layout(ui: &mut Ui, state: &mut FormState) {
    let types = layout_types();
    let palette = layout_palette(&state.layout_next);
    section(
        ui,
        "Designer",
        "Add from the palette, drag a node by its handle, or move it with Alt+Arrow keys; the \
         inspector edits the selected node. Rows and grids take only fields.",
        |ui| {
            let mut values = BTreeMap::new();
            let designer =
                FormLayoutDesigner::new(&mut state.layout, &mut state.layout_selected, &types)
                    .palette(&palette)
                    .label("Visit request layout")
                    .inspector(|ui, node| {
                        let mut changed = false;
                        let mut label = node.label.clone().unwrap_or_default();
                        if TextField::new("Label", &mut label)
                            .show(ui)
                            .committed
                            .is_some()
                        {
                            node.label = Some(label);
                            changed = true;
                        }
                        if node.kind == "text" {
                            let mut required = node.data == Some(true);
                            if ui.add(Checkbox::new(&mut required, "Required")).changed() {
                                node.data = Some(required);
                                changed = true;
                            }
                        }
                        changed
                    })
                    .id_salt("designer")
                    .show(ui, |ui, node, mode| {
                        layout_field(ui, node, mode, &mut values);
                    });
            if let Some(change) = designer.change {
                log(ui, format!("Layout: {change:?}"));
            }
        },
    );
    section(
        ui,
        "The same layout as a form",
        "The host draws each field; the form around the layout validates them on submit.",
        |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let values = &mut state.layout_values;
            let form = Form::new("layout-form").show(ui, |ui, form| {
                let _ = FormLayout::new(&state.layout, &types)
                    .show(ui, |ui, node, mode| layout_field(ui, node, mode, values));
                if ui
                    .add(Button::new("Send").variant(Variant::Primary))
                    .clicked()
                {
                    form.submit();
                }
            });
            if form.submitted {
                log(ui, "Layout form: submitted");
            }
        },
    );
    section(
        ui,
        "Locked nodes, read-only",
        "A locked node has no handle or Remove button; a read-only designer edits nothing but \
         still selects.",
        |ui| {
            let mut values = BTreeMap::new();
            let _ = FormLayoutDesigner::new(
                &mut state.locked_layout,
                &mut state.locked_selected,
                &types,
            )
            .read_only(true)
            .label("Read-only layout")
            .id_salt("read-only")
            .show(ui, |ui, node, mode| {
                layout_field(ui, node, mode, &mut values);
            });
        },
    );
}

/// The values the property labs edit.
#[derive(Debug)]
struct PropertyLabState {
    query: String,
    width: String,
    height: String,
    font_size: String,
    size_overridden: bool,
    line_height: String,
    align: usize,
    wrap: bool,
    border: String,
    shadow: String,
    offset: [String; 2],
    narrow_query: String,
    /// Which box the filling panel shows, and whether it goes to its top.
    subject: usize,
    to_top: bool,
    filtered_query: String,
    margin: [String; 4],
    margin_linked: [bool; 2],
    padding: [String; 4],
    padding_linked: [bool; 2],
    inset: [String; 4],
    wrong: [String; 4],
}

impl Default for PropertyLabState {
    fn default() -> Self {
        let text = |value: &str| value.to_owned();
        Self {
            query: String::new(),
            width: text("320"),
            height: text("auto"),
            font_size: text("18"),
            size_overridden: true,
            line_height: text("1.5"),
            align: 0,
            wrap: true,
            border: text("1"),
            shadow: text("4"),
            offset: [text("0"), text("2")],
            narrow_query: String::new(),
            subject: 0,
            to_top: false,
            filtered_query: text("size"),
            margin: [text("8"), text("8"), text("16"), text("16")],
            margin_linked: [true, false],
            padding: [text("4"), text("4"), text("4"), text("4")],
            padding_linked: [true, true],
            inset: [text("0"), text("0"), text("12"), text("12")],
            wrong: [text("8"), text("-4"), text("abc"), text("8")],
        }
    }
}

/// A text input filling its property row.
fn property_input(ui: &mut Ui, label: &str, value: &mut String) {
    ui.add(
        Input::new(value)
            .label(label)
            .size(Size::Sm)
            .width(ui.available_width()),
    );
}

/// The sample panel's sections, shared by the wide and the narrow panel.
fn property_sections(ui: &mut Ui, values: &mut PropertyLabState) {
    let _ = PropertySection::new("Layout").key("layout").show(ui, |ui| {
        let _ = PropertyRow::new("Width")
            .unit("px")
            .show(ui, |ui| property_input(ui, "Width", &mut values.width));
        let _ = PropertyRow::new("Height")
            .hint("auto follows the content.")
            .show(ui, |ui| property_input(ui, "Height", &mut values.height));
        let _ = PropertyRow::new("Offset")
            .keywords(["X", "Y"])
            .show(ui, |ui| {
                PropertyStrip::new().show(ui, |ui| {
                    for (axis, offset) in ["X", "Y"].iter().zip(&mut values.offset) {
                        PropertyStripCell::new(*axis, format!("Offset {axis}")).show(ui, |ui| {
                            ui.add(
                                Input::new(offset)
                                    .label(format!("Offset {axis}"))
                                    .size(Size::Sm)
                                    .width(56.0),
                            );
                        });
                    }
                });
            });
    });
    let reset = std::cell::Cell::new(false);
    let _ = PropertySection::new("Typography")
        .key("typography")
        .actions(|ui| {
            if ui
                .add(
                    Button::icon(Glyph::ArrowPath, "Reset typography")
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                )
                .clicked()
            {
                reset.set(true);
            }
        })
        .show(ui, |ui| {
            PropertyGroup::new().title("Font").show(ui, |ui| {
                let size = PropertyRow::new("Size")
                    .unit("px")
                    .overridden(values.size_overridden)
                    .inherited(PropertyInheritance::new("16 px").source("Body text"))
                    .resettable(true)
                    .show(ui, |ui| property_input(ui, "Size", &mut values.font_size));
                if size.reset {
                    values.size_overridden = false;
                    "16".clone_into(&mut values.font_size);
                    log(ui, "Size: reset to inherited");
                }
                let _ = PropertyRow::new("Line height")
                    .required(true)
                    .show(ui, |ui| {
                        property_input(ui, "Line height", &mut values.line_height);
                    });
            });
            PropertyGroup::new().title("Paragraph").show(ui, |ui| {
                let _ = PropertyRow::new("Alignment").show(ui, |ui| {
                    let glyphs = [
                        (Glyph::Bars3BottomLeft, "Align start"),
                        (Glyph::Bars3CenterMiddle, "Align center"),
                        (Glyph::Bars3, "Justify"),
                    ];
                    let mut group = PropertyIconGroup::new("Alignment")
                        .variant(PropertyIconGroupVariant::Segmented);
                    for (index, (glyph, name)) in glyphs.iter().enumerate() {
                        group = group.button(
                            Button::icon(*glyph, *name)
                                .variant(Variant::Ghost)
                                .size(Size::Sm)
                                .selected(values.align == index),
                        );
                    }
                    for (index, response) in group.show(ui).iter().enumerate() {
                        if response.clicked() {
                            values.align = index;
                        }
                    }
                });
                let _ = PropertyRow::new("Wrap text")
                    .description("Long words break at the edge of the box.")
                    .show(ui, |ui| ui.add(Switch::new(&mut values.wrap, "Wrap text")));
            });
        });
    if reset.get() {
        log(ui, "Typography: reset");
    }
    let _ = PropertySection::new("Appearance")
        .key("appearance")
        .meta("2 effects")
        .show(ui, |ui| {
            let _ = PropertyCard::new("Border")
                .summary(format!("{} px solid", values.border))
                .default_expanded(true)
                .show(ui, |ui| {
                    let _ = PropertyRow::new("Border width").unit("px").show(ui, |ui| {
                        property_input(ui, "Border width", &mut values.border);
                    });
                });
            let _ = PropertyCard::new("Shadow")
                .summary(format!("{} px blur", values.shadow))
                .overridden(true)
                .show(ui, |ui| {
                    let _ = PropertyRow::new("Blur")
                        .unit("px")
                        .show(ui, |ui| property_input(ui, "Blur", &mut values.shadow));
                });
        });
    let _ = PropertySection::new("Advanced")
        .key("advanced")
        .default_expanded(false)
        .description("Settings most boxes leave alone.")
        .show(ui, |ui| {
            let _ = PropertyRow::new("Layer")
                .keywords(["z-index", "stacking"])
                .show(ui, |ui| ui.label("Auto"));
        });
}

/// A panel as tall as its place, on one of several boxes.
fn filling_panel(ui: &mut Ui, values: &mut PropertyLabState) {
    at_width(ui, 420.0, |ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(420.0, 280.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_height(280.0);
                let title = format!("Text box {}", values.subject + 1);
                let to_top = std::mem::take(&mut values.to_top);
                let mut next = None;
                let _ = PropertyPanel::new("filling")
                    .label("Box properties")
                    .title(title)
                    .header(|ui| {
                        if ui.add(Button::new("Next").size(Size::Sm)).clicked() {
                            next = Some(false);
                        }
                        let top = Button::new("Next, from the top").size(Size::Sm);
                        if ui.add(top).clicked() {
                            next = Some(true);
                        }
                    })
                    .fill(true)
                    .scroll_to_top(to_top)
                    .show(ui, |ui| property_sections(ui, values));
                if let Some(to_top) = next {
                    values.subject = (values.subject + 1) % 3;
                    values.to_top = to_top;
                    ui.ctx().request_repaint();
                }
            },
        );
    });
}

/// The property panel lab.
pub fn property_panel(ui: &mut Ui, state: &mut FormState) {
    section(
        ui,
        "A searchable panel",
        "Sections with counts, groups, cards, inherited values and a filter; try “size” or “x”.",
        |ui| {
            at_width(ui, 560.0, |ui| {
                let mut query = std::mem::take(&mut state.property.query);
                let panel = PropertyPanel::new("text-box")
                    .label("Text box properties")
                    .searchable(true)
                    .placeholder("Filter properties")
                    .query(&mut query)
                    .show(ui, |ui| {
                        property_sections(ui, &mut state.property);
                    });
                if panel.query_changed {
                    log(ui, format!("Filter: “{query}”"));
                }
                state.property.query = query;
            });
        },
    );
    section(
        ui,
        "A filtered panel",
        "The query “size” keeps the rows that match, opens their sections and marks the terms; the header’s own text stands before the search box.",
        |ui| {
            at_width(ui, 560.0, |ui| {
                let mut query = std::mem::take(&mut state.property.filtered_query);
                let _ = PropertyPanel::new("filtered")
                    .label("Filtered properties")
                    .header(|ui| {
                        ui.label("Text box");
                    })
                    .searchable(true)
                    .query(&mut query)
                    .show(ui, |ui| {
                        property_sections(ui, &mut state.property);
                    });
                state.property.filtered_query = query;
            });
        },
    );
    section(
        ui,
        "A narrow panel",
        "Below 360 pixels the labels stack over their controls.",
        |ui| {
            at_width(ui, 300.0, |ui| {
                let mut query = std::mem::take(&mut state.property.narrow_query);
                let _ = PropertyPanel::new("narrow")
                    .label("Narrow properties")
                    .query(&mut query)
                    .show(ui, |ui| {
                        property_sections(ui, &mut state.property);
                    });
                state.property.narrow_query = query;
            });
        },
    );
    section(
        ui,
        "A panel that fills its place",
        "The title and the actions stay while the sections scroll. Next shows other values where the panel stands; Next, from the top goes back to the first one.",
        |ui| filling_panel(ui, &mut state.property),
    );
    section(
        ui,
        "Details of a row",
        "Where a value comes from, closed until it is asked for: behind an arrow at the label, behind the hint, or in a card that moves nothing.",
        |ui| {
            for (name, style) in [
                ("Arrow", PropertyDetails::Arrow),
                ("Hint", PropertyDetails::Hint),
                ("Card", PropertyDetails::Card),
            ] {
                detailed_rows(ui, name, style);
            }
        },
    );
    section(
        ui,
        "An accordion, disabled",
        "One section open at a time; a disabled panel keeps its triggers.",
        |ui| {
            at_width(ui, 420.0, |ui| {
                let values = &mut state.property;
                let panel = PropertyPanel::new("accordion")
                    .label("Box settings")
                    .accordion(true)
                    .enabled(false)
                    .show(ui, |ui| {
                        for (title, label) in
                            [("Size", "Width"), ("Spacing", "Gap"), ("Color", "Fill")]
                        {
                            let _ = PropertySection::new(title)
                                .default_expanded(title == "Size")
                                .show(ui, |ui| {
                                    let _ = PropertyRow::new(label).show(ui, |ui| {
                                        property_input(ui, label, &mut values.width);
                                    });
                                });
                        }
                    });
                if panel.expanded_changed {
                    log(ui, "Box settings: a section opened or closed");
                }
            });
        },
    );
}

/// Two values that open their details in `style`, and one without.
fn detailed_rows(ui: &mut Ui, name: &str, style: PropertyDetails) {
    at_width(ui, 360.0, |ui| {
        let _ = PropertyPanel::new(name)
            .label(format!("Details, {name}"))
            .show(ui, |ui| {
                let _ = PropertySection::new(name).show(ui, |ui| {
                    for (label, value, source, page) in [
                        ("Depth", "12 cm", "Product sheet", "4"),
                        ("Weight", "1.8 kg", "Measured", "11"),
                    ] {
                        let _ = PropertyRow::new(label)
                            .hint(format!("{source}, page {page}"))
                            .details(format!("the source of {label}"), move |ui| {
                                ui.add(
                                    DescriptionList::new([
                                        DescriptionRow::new("Source", source),
                                        DescriptionRow::new("Page", page),
                                        DescriptionRow::new("Checked", "March 4, 2026"),
                                    ])
                                    .quiet(true)
                                    .selectable(true),
                                );
                            })
                            .details_style(style)
                            .show(ui, |ui| ui.label(value));
                        ui.add_space(6.0);
                    }
                    let _ = PropertyRow::new("Material").show(ui, |ui| ui.label("Oak"));
                });
            });
    });
}

/// The four-side property strip lab.
pub fn four_side_property_strip(ui: &mut Ui, state: &mut FormState) {
    let values = &mut state.property;
    section(
        ui,
        "Linked sides",
        "One toggle for all sides, or one per pair; linked boxes take a dashed border.",
        |ui| {
            at_width(ui, 560.0, |ui| {
                let _ = PropertyPanel::new("spacing")
                    .label("Spacing")
                    .show(ui, |ui| {
                        let margin = FourSidePropertyStrip::new("Margin", &mut values.margin)
                            .link(FourSideLink::Pairs)
                            .linked(&mut values.margin_linked)
                            .unit("px")
                            .show(ui);
                        if margin.changed {
                            log(ui, format!("Margin: {:?}", values.margin));
                        }
                        if margin.linked_changed {
                            log(ui, format!("Margin linked: {:?}", values.margin_linked));
                        }
                        let padding = FourSidePropertyStrip::new("Padding", &mut values.padding)
                            .link(FourSideLink::All)
                            .linked(&mut values.padding_linked)
                            .value_align(FourSideValueAlign::Center)
                            .unit("px")
                            .show(ui);
                        if padding.changed {
                            log(ui, format!("Padding: {:?}", values.padding));
                        }
                    });
            });
        },
    );
    section(
        ui,
        "Logical sides, and wrong values",
        "Flow-relative sides read Top, Bottom, Start and End; messages show once across the strip.",
        |ui| {
            at_width(ui, 560.0, |ui| {
                let _ = PropertyPanel::new("logical")
                    .label("Logical spacing")
                    .show(ui, |ui| {
                        let _ = FourSidePropertyStrip::new("Inset", &mut values.inset)
                            .sides(FourSides::Logical)
                            .link(FourSideLink::Pairs)
                            .unit("px")
                            .row(|row| row.hint("Start and end follow the reading direction."))
                            .show(ui);
                        let errors = values
                            .wrong
                            .clone()
                            .map(|value| match value.parse::<f64>() {
                                Ok(number) if number < 0.0 => {
                                    Some("Use a value of 0 or more.".to_owned())
                                }
                                Ok(_) => None,
                                Err(_) => Some("Enter a number.".to_owned()),
                            });
                        let _ = FourSidePropertyStrip::new("Border", &mut values.wrong)
                            .errors(errors)
                            .unit("px")
                            .show(ui);
                    });
            });
        },
    );
    section(
        ui,
        "A narrow panel",
        "The strip tightens its gaps and boxes below 360 pixels.",
        |ui| {
            at_width(ui, 300.0, |ui| {
                let _ = PropertyPanel::new("narrow-spacing")
                    .label("Narrow spacing")
                    .show(ui, |ui| {
                        let _ = FourSidePropertyStrip::new("Margin", &mut values.margin)
                            .link(FourSideLink::Pairs)
                            .linked(&mut values.margin_linked)
                            .show(ui);
                    });
            });
        },
    );
}

/// What the wizard and questionnaire labs keep.
#[derive(Debug)]
pub struct StepLabState {
    current: String,
    vertical_current: String,
    name: String,
    email: String,
    updates: bool,
    /// When the finish started, in seconds of the lab's clock.
    finishing: Option<f64>,
    /// When the account step's check started.
    checking: Option<f64>,
    survey: Answers,
    survey_current: String,
    all_at_once: Answers,
    read_only: Answers,
}

impl Default for StepLabState {
    fn default() -> Self {
        let mut read_only = Answers::new();
        read_only.insert("size".to_owned(), vec!["large".to_owned()]);
        read_only.insert(
            "tools".to_owned(),
            vec!["notes".to_owned(), "boards".to_owned()],
        );
        read_only.insert(
            "goal".to_owned(),
            vec!["Plan the spring planting".to_owned()],
        );
        Self {
            current: String::new(),
            vertical_current: "details".to_owned(),
            name: String::new(),
            email: String::new(),
            updates: true,
            finishing: None,
            checking: None,
            survey: Answers::new(),
            survey_current: String::new(),
            all_at_once: Answers::new(),
            read_only,
        }
    }
}

fn wizard_steps() -> Vec<WizardStep> {
    vec![
        WizardStep::new("account", "Account").description("Name and email"),
        WizardStep::new("details", "Preferences").optional(true),
        WizardStep::new("review", "Review"),
    ]
}

/// The wizard lab.
pub fn wizard(ui: &mut Ui, state: &mut FormState) {
    let steps = wizard_steps();
    let lab = &mut state.steps;
    let now = ui.input(|input| input.time);
    section(
        ui,
        "Steps above the panel",
        "Next checks the step's fields, then the step: the name \u{201c}taken\u{201d} fails with a \
         message. The check runs for a moment, in which the fields are read-only and keep focus. \
         Preferences can be skipped; Finish runs for a moment too.",
        |ui| {
            at_width(ui, 620.0, |ui| {
                let name = lab.name.clone();
                let finishing = &mut lab.finishing;
                let checking = &mut lab.checking;
                let response = Wizard::new("signup-wizard", &steps)
                    .current(&mut lab.current)
                    .cancellable(true)
                    .label("Create an account")
                    .validate(|step, first| {
                        if first && step.id == "account" {
                            *checking = Some(now);
                        }
                        if checking.is_some_and(|start| now - start < 1.2) {
                            return WizardCheck::Pending;
                        }
                        *checking = None;
                        if step.id == "account" && name.trim() == "taken" {
                            WizardCheck::Fail("That name is taken. Try another.".to_owned())
                        } else {
                            WizardCheck::Pass
                        }
                    })
                    .on_finish(|first| {
                        if first {
                            *finishing = Some(now);
                        }
                        match *finishing {
                            Some(start) if now - start < 1.2 => WizardCheck::Pending,
                            _ => {
                                *finishing = None;
                                WizardCheck::Pass
                            }
                        }
                    })
                    .show(ui, |ui, step| match step.id.as_str() {
                        "account" => {
                            TextField::new("Name", &mut lab.name)
                                .required(true)
                                .show(ui);
                            TextField::new("Email", &mut lab.email)
                                .kind(TextFieldType::Email)
                                .show(ui);
                        }
                        "details" => {
                            ui.add(Switch::new(&mut lab.updates, "Send me product updates"));
                        }
                        _ => {
                            caption(
                                ui,
                                &format!(
                                    "{} \u{b7} {} \u{b7} updates {}",
                                    if lab.name.is_empty() {
                                        "No name"
                                    } else {
                                        &lab.name
                                    },
                                    if lab.email.is_empty() {
                                        "no email"
                                    } else {
                                        &lab.email
                                    },
                                    if lab.updates { "on" } else { "off" },
                                ),
                            );
                        }
                    });
                if response.moved {
                    log(
                        ui,
                        format!("Wizard: moved to {}", response.current.unwrap_or_default()),
                    );
                }
                if response.finished {
                    log(ui, "Wizard: finished");
                }
                if response.cancelled {
                    log(ui, "Wizard: cancelled");
                }
            });
        },
    );
    section(
        ui,
        "Steps beside the panel",
        "The vertical wizard, opened on its second step: the first is complete and can be \
         pressed to go back.",
        |ui| {
            at_width(ui, 620.0, |ui| {
                let _ = Wizard::new("vertical-wizard", &steps)
                    .current(&mut lab.vertical_current)
                    .vertical(true)
                    .finish_label("Create account")
                    .show(ui, |ui, step| {
                        caption(
                            ui,
                            &format!("The {} step's content.", step.label.to_lowercase()),
                        );
                    });
            });
        },
    );
}

fn survey_questions() -> Vec<Question> {
    vec![
        Question::choices(
            "size",
            "How large is your team?",
            [
                QuestionChoice::new("small", "Just me or a few people"),
                QuestionChoice::new("medium", "A team").description("Up to twenty people"),
                QuestionChoice::new("large", "Several teams").description("More than twenty"),
            ],
            false,
        )
        .required(true),
        Question::choices(
            "tools",
            "What do you plan with today?",
            [
                QuestionChoice::new("notes", "Notes"),
                QuestionChoice::new("boards", "Boards"),
                QuestionChoice::new("sheets", "Spreadsheets"),
                QuestionChoice::new("paper", "Paper").disabled(true),
            ],
            true,
        )
        .description("Pick as many as apply."),
        Question::input("goal", "What is your main goal?")
            .placeholder("Type your answer")
            .required(true),
    ]
}

/// The questionnaire lab.
pub fn questionnaire(ui: &mut Ui, state: &mut FormState) {
    let questions = survey_questions();
    let lab = &mut state.steps;
    section(
        ui,
        "One question at a time",
        "Next stops at a required question without an answer; Skip passes over the optional one. \
         Enter in the last answer submits.",
        |ui| {
            at_width(ui, 520.0, |ui| {
                let response = Questionnaire::new("survey", &questions, &mut lab.survey)
                    .stepping(true)
                    .current(&mut lab.survey_current)
                    .label("Survey")
                    .show(ui);
                if let Some(answers) = response.submitted {
                    log(ui, format!("Survey: submitted {answers:?}"));
                }
            });
        },
    );
    section(
        ui,
        "Every question at once",
        "Without stepping every question shows, with Submit at the end.",
        |ui| {
            at_width(ui, 520.0, |ui| {
                let response = Questionnaire::new("all-at-once", &questions, &mut lab.all_at_once)
                    .label("Survey, all questions")
                    .show(ui);
                if let Some(answers) = response.submitted {
                    log(ui, format!("All at once: submitted {answers:?}"));
                }
            });
        },
    );
    section(
        ui,
        "Read-only answers",
        "The answers show but cannot change, and Submit is unavailable.",
        |ui| {
            at_width(ui, 520.0, |ui| {
                let _ = Questionnaire::new("read-only", &questions, &mut lab.read_only)
                    .read_only(true)
                    .label("Submitted survey")
                    .show(ui);
            });
        },
    );
}

/// What the filter bar lab keeps.
#[derive(Debug)]
pub struct FilterLabState {
    query: String,
    conditions: Vec<FilterCondition>,
    every: Vec<FilterCondition>,
    tree: ConditionGroup,
    empty_tree: ConditionGroup,
}

impl Default for FilterLabState {
    fn default() -> Self {
        let condition = |field: &str, operator, value| FilterCondition {
            field: field.to_owned(),
            operator,
            value,
        };
        Self {
            query: String::new(),
            conditions: vec![condition(
                "status",
                FilterOperator::AnyOf,
                FilterValue::List(vec!["open".to_owned(), "doing".to_owned()]),
            )],
            every: vec![
                condition(
                    "title",
                    FilterOperator::Contains,
                    FilterValue::Text("bed".to_owned()),
                ),
                condition(
                    "hours",
                    FilterOperator::Between,
                    FilterValue::NumberRange(NumberBounds {
                        min: Some(Decimal::from(2)),
                        max: Some(Decimal::from(8)),
                    }),
                ),
                condition(
                    "due",
                    FilterOperator::Between,
                    FilterValue::DateRange(DateRange::new("2026-03-01", "2026-03-31")),
                ),
                condition(
                    "owner",
                    FilterOperator::AnyOf,
                    FilterValue::List(vec!["ada".to_owned(), "lin".to_owned()]),
                ),
                condition("urgent", FilterOperator::Equals, FilterValue::Boolean(true)),
                condition("hours", FilterOperator::AtLeast, FilterValue::Null),
                condition(
                    "site",
                    FilterOperator::Equals,
                    FilterValue::Text("north".to_owned()),
                ),
            ],
            tree: sample_tree(),
            empty_tree: ConditionGroup::new("root"),
        }
    }
}

fn filter_fields() -> Vec<FilterField> {
    vec![
        FilterField::new("title", "Title", FilterFieldType::Text),
        FilterField::new("status", "Status", FilterFieldType::Choice).options([
            FilterOption::new("open", "Open"),
            FilterOption::new("doing", "In progress"),
            FilterOption::new("done", "Done"),
        ]),
        FilterField::new("hours", "Hours", FilterFieldType::Number),
        FilterField::new("due", "Due", FilterFieldType::Date),
        FilterField::new("owner", "Owner", FilterFieldType::Person).options([
            FilterOption::new("ada", "Ada Park").description("Gardener"),
            FilterOption::new("lin", "Lin Moreau").description("Planner"),
            FilterOption::new("sam", "Sam Okafor"),
        ]),
        FilterField::new("urgent", "Urgent", FilterFieldType::Boolean),
    ]
}

/// A sample task: title, status, hours, due day, owner, urgent.
type Task = (
    &'static str,
    &'static str,
    f64,
    &'static str,
    &'static str,
    bool,
);

/// What a filter reads of a task's field `id`.
fn task_value((title, status, hours, due, owner, urgent): &Task, id: &str) -> FilterRecordValue {
    match id {
        "title" => FilterRecordValue::from(*title),
        "status" => FilterRecordValue::from(*status),
        "hours" => FilterRecordValue::Number(*hours),
        "due" => FilterRecordValue::from(*due),
        "owner" => FilterRecordValue::from(*owner),
        "urgent" => FilterRecordValue::Boolean(*urgent),
        _ => FilterRecordValue::Null,
    }
}

/// The sample tasks.
const TASKS: [Task; 6] = [
    (
        "Test the north bed soil",
        "open",
        2.0,
        "2026-03-04",
        "ada",
        true,
    ),
    (
        "Order fern seedlings",
        "doing",
        1.0,
        "2026-03-10",
        "lin",
        false,
    ),
    (
        "Lay the south path",
        "open",
        12.0,
        "2026-04-02",
        "sam",
        false,
    ),
    (
        "Plant the tomato row",
        "done",
        4.0,
        "2026-05-15",
        "ada",
        false,
    ),
    (
        "Edge the marigold border",
        "open",
        3.0,
        "2026-03-21",
        "lin",
        true,
    ),
    (
        "Water the lettuce bed",
        "doing",
        0.5,
        "2026-03-05",
        "sam",
        false,
    ),
];

/// The filter bar lab.
pub fn filter_bar(ui: &mut Ui, state: &mut FormState) {
    let fields = filter_fields();
    let lab = &mut state.filters;
    section(
        ui,
        "Filters over a list",
        "A search leads the row; each chip opens its editor, Add filter lists the fields and the \
         list below keeps the tasks that pass every filter.",
        |ui| {
            let bar = FilterBar::new("tasks", &fields, &mut lab.conditions)
                .now(lab_now())
                .show_with_search(ui, |ui| {
                    SearchField::new("Search tasks", &mut lab.query).show(ui);
                });
            if bar.changed {
                log(ui, format!("Filters: {} conditions", lab.conditions.len()));
            }
            ui.add_space(8.0);
            let matcher = FilterMatcher::new(&lab.conditions, &fields).time_zone("UTC");
            let query = lab.query.to_lowercase();
            let kept: Vec<_> = TASKS
                .iter()
                .filter(|(title, ..)| title.to_lowercase().contains(&query))
                .filter(|task| matcher.matches(|id| task_value(task, id)))
                .collect();
            caption(ui, &format!("{} of {} tasks", kept.len(), TASKS.len()));
            for (title, status, hours, due, ..) in kept {
                ui.label(format!(
                    "{title} \u{b7} {status} \u{b7} {hours} h \u{b7} due {due}"
                ));
            }
        },
    );
    section(
        ui,
        "Every kind of value",
        "Text, a range of numbers, a range of days, people and a boolean; an incomplete condition \
         has a dashed border, and a condition on a field no longer listed keeps only its remove \
         button.",
        |ui| {
            let bar = FilterBar::new("every", &fields, &mut lab.every)
                .label("Every filter")
                .now(lab_now())
                .show(ui);
            if bar.changed {
                log(ui, format!("Every filter: {} conditions", lab.every.len()));
            }
        },
    );
    section(
        ui,
        "Read-only",
        "The first list's filters: each chip takes focus and is read, and nothing changes them.",
        |ui| {
            let _ = FilterBar::new("read", &fields, &mut lab.conditions)
                .label("Read-only filters")
                .read_only(true)
                .show(ui);
        },
    );
}

/// Open or in-progress tasks that are urgent or take at least 3 hours, and not owned by Sam.
fn sample_tree() -> ConditionGroup {
    let rule = |id: &str, field: &str, operator, value| {
        ConditionNode::Rule(ConditionRule {
            id: id.to_owned(),
            condition: FilterCondition {
                field: field.to_owned(),
                operator,
                value,
            },
        })
    };
    ConditionGroup {
        id: "root".to_owned(),
        combinator: ConditionCombinator::And,
        rules: vec![
            rule(
                "rule-1",
                "status",
                FilterOperator::AnyOf,
                FilterValue::List(vec!["open".to_owned(), "doing".to_owned()]),
            ),
            ConditionNode::Group(ConditionGroup {
                id: "group-1".to_owned(),
                combinator: ConditionCombinator::Or,
                rules: vec![
                    rule(
                        "rule-2",
                        "urgent",
                        FilterOperator::Equals,
                        FilterValue::Boolean(true),
                    ),
                    rule(
                        "rule-3",
                        "hours",
                        FilterOperator::AtLeast,
                        FilterValue::Number(Decimal::from(3)),
                    ),
                ],
            }),
            rule(
                "rule-4",
                "owner",
                FilterOperator::NoneOf,
                FilterValue::List(vec!["sam".to_owned()]),
            ),
            rule(
                "rule-5",
                "title",
                FilterOperator::Contains,
                FilterValue::Text(String::new()),
            ),
        ],
    }
}

/// The condition builder lab.
pub fn condition_builder(ui: &mut Ui, state: &mut FormState) {
    let fields = filter_fields();
    let lab = &mut state.filters;
    section(
        ui,
        "A nested expression",
        "All of the rules, with a nested Any group (framed in the warning tone). Each rule has a \
         menu to move, duplicate or delete it, also on a secondary click; the empty rule asks for \
         a value and filters nothing.",
        |ui| {
            let response = ConditionBuilder::new("tasks-tree", &fields, &mut lab.tree)
                .now(lab_now())
                .label("Task conditions")
                .show(ui);
            if response.changed {
                log(ui, "Conditions changed");
            }
            ui.add_space(8.0);
            let matcher = ConditionMatcher::new(&lab.tree, &fields).time_zone("UTC");
            let kept: Vec<_> = TASKS
                .iter()
                .filter(|task| matcher.matches(|id| task_value(task, id)))
                .collect();
            caption(
                ui,
                &format!("{} of {} tasks match", kept.len(), TASKS.len()),
            );
            for (title, status, hours, ..) in kept {
                ui.label(format!("{title} \u{b7} {status} \u{b7} {hours} h"));
            }
        },
    );
    section(
        ui,
        "An empty tree",
        "A group with no rules; groups nest at most three levels deep.",
        |ui| {
            let _ = ConditionBuilder::new("empty-tree", &fields, &mut lab.empty_tree)
                .now(lab_now())
                .show(ui);
        },
    );
    section(
        ui,
        "Read-only",
        "The first tree: its fields take focus and are read, and nothing changes them.",
        |ui| {
            let _ = ConditionBuilder::new("read-tree", &fields, &mut lab.tree)
                .label("Read-only conditions")
                .read_only(true)
                .show(ui);
        },
    );
}

/// The floating toolbar lab's passage: the selected word and each word's formats.
#[derive(Debug)]
struct ToolbarLabState {
    selected: Option<usize>,
    /// Bold, italic, underline and link per word.
    formats: BTreeMap<usize, [bool; 4]>,
}

impl Default for ToolbarLabState {
    fn default() -> Self {
        Self {
            selected: Some(9),
            formats: BTreeMap::from([(4, [true, false, false, false])]),
        }
    }
}

const TOOLBAR_PASSAGE: &str = "Spring planting starts once the soil warms. Sow the early beans \
    along the north fence, keep the seed trays under cover until the frosts pass, and water the \
    young plants in the morning so the leaves dry before evening. Mulch the beds with straw to \
    keep the moisture in, and thin the rows when the seedlings show their second leaves. Tall \
    crops go to the back of each bed so they never shade the shorter ones, and the paths between \
    the beds stay wide enough for a wheelbarrow. Mark every row with its sowing day, so the \
    harvest can be planned week by week.";

/// The floating toolbar lab.
pub fn floating_toolbar(ui: &mut Ui, state: &mut FormState) {
    let lab = &mut state.toolbar;
    section(
        ui,
        "Over a selected word",
        "Click a word to select it: the toolbar floats over it without taking focus, follows it \
         as the passage scrolls and hides while it is out of view. Tab into the toolbar and press \
         Escape to close it.",
        |ui| {
            let theme = Theme::of(ui);
            let mut target = None;
            let scroll = egui::ScrollArea::vertical()
                .id_salt("toolbar-passage")
                .max_height(64.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                        let tokens = theme.tokens;
                        let regular = theme.font(tokens.font_size_md, Weight::Regular);
                        let strong = theme.font(tokens.font_size_md, Weight::Strong);
                        ui.set_row_height(ui.fonts_mut(|fonts| fonts.row_height(&regular)));
                        for (index, word) in TOOLBAR_PASSAGE.split_whitespace().enumerate() {
                            let [bold, italic, underline, link] =
                                lab.formats.get(&index).copied().unwrap_or_default();
                            let font = if bold {
                                strong.clone()
                            } else {
                                regular.clone()
                            };
                            let mut text = egui::RichText::new(word).font(font);
                            if italic {
                                text = text.italics();
                            }
                            if underline || link {
                                text = text.underline();
                            }
                            if link {
                                text = text.color(theme.accent());
                            }
                            let chosen = lab.selected == Some(index);
                            if chosen {
                                text = text.background_color(theme.selected());
                            }
                            let response = ui.add(
                                egui::Label::new(text)
                                    .sense(egui::Sense::click())
                                    .selectable(false),
                            );
                            if response.clicked() {
                                lab.selected = Some(index);
                            }
                            if chosen {
                                target = Some(response.rect);
                            }
                            ui.label(egui::RichText::new(" ").font(regular.clone()));
                        }
                    });
                });
            let clip = scroll.inner_rect;
            let selected = lab.selected;
            let formats = selected.map(|index| lab.formats.entry(index).or_default());
            let response = FloatingToolbar::new("format", "Format")
                .open(selected.is_some())
                .target(target)
                .clip(clip)
                .show(ui, |ui| {
                    if let Some(formats) = formats {
                        let [bold, italic, underline, link] = formats;
                        let glyphs = [
                            (bold, Glyph::Bold, "Bold"),
                            (italic, Glyph::Italic, "Italic"),
                            (underline, Glyph::Underline, "Underline"),
                            (link, Glyph::Link, "Link"),
                        ];
                        for (on, glyph, label) in glyphs {
                            ui.add(
                                ToggleButton::icon(on, glyph, label)
                                    .button(|button| button.variant(Variant::Ghost).size(Size::Sm)),
                            );
                        }
                    }
                });
            if response.close {
                lab.selected = None;
                log(ui, "Toolbar closed with Escape");
            }
            if response.focus_entered {
                log(ui, "Focus entered the toolbar");
            }
            caption(
                ui,
                match lab.selected {
                    Some(_) => "A word is selected.",
                    None => "No word is selected: click one.",
                },
            );
        },
    );
}

/// The command palette lab: whether it is open, the commands and the last one run.
#[derive(Debug)]
struct PaletteLabState {
    open: bool,
    small_open: bool,
    entries: Vec<CommandEntry>,
    last: Option<String>,
}

impl Default for PaletteLabState {
    fn default() -> Self {
        let entries = vec![
            CommandEntry::section(
                "File",
                vec![
                    Command::new("new", "New file")
                        .glyph(Glyph::Document)
                        .shortcut("Ctrl+N")
                        .into(),
                    Command::new("open", "Open folder")
                        .glyph(Glyph::Folder)
                        .shortcut("Ctrl+O")
                        .into(),
                    Command::new("save", "Save all")
                        .glyph(Glyph::Disk)
                        .description("Nothing has changed since the last save.")
                        .enabled(false)
                        .into(),
                ],
            ),
            CommandEntry::section(
                "Edit",
                vec![
                    Command::new("copy-path", "Copy path")
                        .glyph(Glyph::Clipboard)
                        .keywords(["clipboard", "location"])
                        .into(),
                    Command::new("find", "Find in files")
                        .glyph(Glyph::MagnifyingGlass)
                        .shortcut("Ctrl+Shift+F")
                        .into(),
                ],
            ),
            CommandEntry::section(
                "View",
                vec![
                    Command::new("zoom", "Zoom in")
                        .glyph(Glyph::ArrowsPointingOut)
                        .keywords(["bigger", "larger"])
                        .shortcut("Ctrl++")
                        .into(),
                    Command::new("theme", "Change color theme")
                        .glyph(Glyph::Moon)
                        .keywords(["dark", "light"])
                        .page(vec![
                            Command::new("light", "Light").glyph(Glyph::Sun).into(),
                            Command::new("dark", "Dark").glyph(Glyph::Moon).into(),
                            Command::new("system", "Match the system")
                                .glyph(Glyph::ComputerDesktop)
                                .into(),
                        ])
                        .into(),
                ],
            ),
            CommandEntry::Separator,
            Command::new("delete", "Delete file")
                .glyph(Glyph::Trash)
                .tone(Tone::Danger)
                .into(),
        ];
        Self {
            open: false,
            small_open: false,
            entries,
            last: None,
        }
    }
}

/// The command palette lab.
pub fn command_palette(ui: &mut Ui, state: &mut FormState) {
    let lab = &mut state.palette;
    section(
        ui,
        "Find and run a command",
        "Press Ctrl+K (Command+K on macOS) anywhere, or the button. Type to narrow and rank the \
         commands (keywords such as \"bigger\" find them too), move with the arrows, run with \
         Enter. Change color theme opens a page; Backspace on its empty field goes back.",
        |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(Button::new("Open command palette").start_glyph(Glyph::CommandLine))
                    .clicked()
                {
                    lab.open = true;
                }
                if ui.add(Button::new("Small palette")).clicked() {
                    lab.small_open = true;
                }
            });
            caption(
                ui,
                &match &lab.last {
                    Some(id) => format!("Last command: {id}"),
                    None => "No command run yet.".to_owned(),
                },
            );
        },
    );
    let response = CommandPalette::new("lab-commands", &lab.entries).show(ui.ctx(), &mut lab.open);
    if let Some(action) = response.action {
        log(ui, format!("Ran {action}"));
        lab.last = Some(action);
    }
    let small = CommandPalette::new("lab-small-commands", &lab.entries)
        .size(Size::Sm)
        .shortcut(None)
        .show(ui.ctx(), &mut lab.small_open);
    if let Some(action) = small.action {
        log(ui, format!("Ran {action}"));
        lab.last = Some(action);
    }
}
