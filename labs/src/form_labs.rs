//! The form and command labs: find bar, search pane, form, problem list and form layout.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui::{Ui, text::LayoutJob};
use rusty_components::{
    Arrangement, BooleanField, Button, Checkbox, EmptyNavigation, FindBar, FindBarResponse,
    FindOption, Form, FormLayout, FormLayoutDesigner, FormLayoutMode, FormLayoutNode,
    FormLayoutPaletteEntry, FormLayoutType, FormLayoutTypes, PickerOption, Problem, ProblemList,
    ReplaceMode, SearchPane, SearchPaneResponse, SearchResult, SearchStatus, SelectField, Severity,
    TextField, TextFieldType, Theme, ValidationMode, Variant, theme::Weight,
};

use crate::section::{caption, section};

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
                || (!is_word(text[..range.start].chars().next_back())
                    && !is_word(text[range.end..].chars().next()))
        })
        .collect()
}

/// What the form samples keep between frames.
#[derive(Debug)]
pub struct FormState {
    events: Vec<String>,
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
    layout: Vec<FormLayoutNode<bool>>,
    layout_selected: Option<String>,
    layout_values: BTreeMap<String, String>,
    layout_next: Arc<AtomicUsize>,
    locked_layout: Vec<FormLayoutNode<bool>>,
    locked_selected: Option<String>,
}

impl Default for FormState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            passage: DOCUMENT[0].1.to_owned() + " " + DOCUMENT[1].1,
            query: "bed".to_owned(),
            replacement: "border".to_owned(),
            selected: BTreeSet::new(),
            current: 0,
            open: true,
            states: [
                "fern".to_owned(),
                "gravel".to_owned(),
                String::new(),
                "bed".to_owned(),
            ],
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
            state_queries: [
                String::new(),
                "soil".to_owned(),
                "soil".to_owned(),
                "soil".to_owned(),
            ],
            state_current: [None, None, None, None],
            name: String::new(),
            email: "sam@".to_owned(),
            plan: None,
            terms: Some(false),
            account: "ACC-0042".to_owned(),
            live: [String::new(), "ab".to_owned()],
            layout: sample_layout(),
            layout_selected: None,
            layout_values: BTreeMap::new(),
            layout_next: Arc::new(AtomicUsize::new(1)),
            locked_layout: locked_layout(),
            locked_selected: Some("street".to_owned()),
        }
    }
}

impl FormState {
    /// What the samples reported, oldest first.
    pub fn events(&self) -> &[String] {
        &self.events
    }

    fn log(&mut self, event: String) {
        self.events.push(event);
        if self.events.len() > 40 {
            self.events.remove(0);
        }
    }

    fn log_bar(&mut self, name: &str, bar: &FindBarResponse) {
        if bar.next {
            self.log(format!("{name}: next match"));
        }
        if bar.previous {
            self.log(format!("{name}: previous match"));
        }
        if bar.options_changed {
            self.log(format!("{name}: options changed"));
        }
        if let Some(replacement) = &bar.replace {
            self.log(format!("{name}: replace with “{replacement}”"));
        }
        if let Some(replacement) = &bar.replace_all {
            self.log(format!("{name}: replace all with “{replacement}”"));
        }
        if bar.close {
            self.log(format!("{name}: close"));
        }
    }

    fn log_pane(&mut self, name: &str, pane: &SearchPaneResponse) {
        if let Some(key) = &pane.current_changed {
            self.log(format!("{name}: reveal {key}"));
        }
        if let Some((replacement, key)) = &pane.replace {
            self.log(format!("{name}: replace {key} with “{replacement}”"));
        }
        if let Some(replacement) = &pane.replace_all {
            self.log(format!("{name}: replace all with “{replacement}”"));
        }
        if pane.close {
            self.log(format!("{name}: close"));
        }
    }
}

/// Draws `text` with its matches on the highlight, the current one stronger.
fn passage(ui: &mut Ui, text: &str, matches: &[Range<usize>], current: Option<usize>) {
    let theme = Theme::of(ui);
    let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
    let mut job = LayoutJob::default();
    let mut at = 0;
    let plain = egui::TextFormat::simple(font.clone(), theme.text());
    for (index, range) in matches.iter().enumerate() {
        job.append(&text[at..range.start], 0.0, plain.clone());
        let background = if Some(index) == current {
            theme.tokens.highlight_current.color()
        } else {
            theme.tokens.highlight.color()
        };
        job.append(
            &text[range.clone()],
            0.0,
            egui::TextFormat {
                background,
                ..plain.clone()
            },
        );
        at = range.end;
    }
    job.append(&text[at..], 0.0, plain);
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
            if let (Some(replacement), Some(index)) = (&bar.replace, current) {
                state
                    .passage
                    .replace_range(matches[index].clone(), replacement);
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
            state.log_bar("Passage", &bar);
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
            caption(ui, "Twelve matches, none current, arrows hidden when empty");
            let _ = FindBar::new(hidden)
                .matches(Some(12), None)
                .empty_navigation(EmptyNavigation::Hidden)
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
            state.log_pane("Document", &pane);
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
            state.log_pane("Pages", &pane);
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
                            vec![rusty_components::Issue::error("Accept the terms to go on.")]
                        }
                    })
                    .show(ui);
                TextField::new("Account", &mut state.account)
                    .read_only(true)
                    .validate(|_| vec![rusty_components::Issue::warning("Assigned by the system.")])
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
                state.log("Sign-up: submitted".to_owned());
            }
            if form.blocked {
                state.log(format!("Sign-up: blocked by {}", form.blockers.len()));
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
                                vec![rusty_components::Issue::error("Use 3 characters or more.")]
                            } else {
                                Vec::new()
                            }
                        })
                        .show(ui);
                });
        },
    );
}

/// The problem list lab.
pub fn problem_list(ui: &mut Ui, state: &mut FormState) {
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
                state.log(format!("Checks: open {id}"));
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
                state.log(format!("Layout: {change:?}"));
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
                state.log("Layout form: submitted".to_owned());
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
