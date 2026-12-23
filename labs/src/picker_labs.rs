//! The picker labs: combobox, combobox field and select field.

use egui::Ui;
use rusty_components::{
    CascaderField, CascaderOption, ChipPlacement, ColorField, ColorFormat, Combobox, ComboboxField,
    ComboboxVariant, Date, DatePreset, DateRange, DateTimeField, DateUnit, Glyph, Granularity,
    HourCycle, LabelLayout, MenuTrigger, MultiDateField, PeoplePicker, PeriodField, PickerEntry,
    PickerOption, PickerPerson, PickerSection, PresetValue, RelativeDateField, RelativePreset,
    SelectField, Size, Switch, TimeZoneField, TreeNode, ValidationMode, ValueDisplay,
};

use crate::section::{caption, section};

/// A row of controls aligned at their tops, wrapping when narrow.
fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), layout, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(16.0, 12.0);
        content(ui);
    });
}

/// A captioned column of `width` inside a row.
fn column(ui: &mut Ui, width: f32, title: &str, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            caption(ui, title);
            content(ui);
        },
    );
}

/// What the picker samples keep between frames.
#[derive(Debug)]
pub struct PickerState {
    events: Vec<String>,
    singles: [Option<String>; 12],
    multiples: [Vec<String>; 3],
    fruits: Vec<PickerOption>,
    field: Option<String>,
    field_tags: Vec<String>,
    open_on_focus: bool,
    selects: [Option<String>; 8],
    select_many: [Vec<String>; 4],
    tree_one: [Option<String>; 2],
    tree_many: [Vec<String>; 2],
    dates: [Option<String>; 14],
    ranges: [Option<DateRange>; 2],
    date_sets: [Vec<String>; 8],
    relative: [Option<String>; 10],
    relative_ranges: [Option<DateRange>; 2],
    periods: [Option<String>; 9],
    zones: [Option<String>; 7],
    colors: [Option<String>; 12],
    color_format: ColorFormat,
    paths: [Option<Vec<String>>; 6],
    places: Vec<CascaderOption>,
    /// Loads the lab answers after a delay: the branch path and when it was asked.
    loads: Vec<(Vec<String>, f64)>,
    failed_once: bool,
    owners: [Option<String>; 5],
    reviewers: Vec<String>,
    /// The lab's search: the query it answered, the query asked and when.
    people_answer: (String, Vec<PickerPerson>),
    people_asked: Option<(String, f64)>,
}

impl Default for PickerState {
    fn default() -> Self {
        let mut singles: [Option<String>; 12] = Default::default();
        singles[1] = Some("pear".to_owned());
        singles[4] = Some("plum".to_owned());
        singles[5] = Some("fig".to_owned());
        Self {
            events: Vec::new(),
            singles,
            multiples: [
                vec!["apple".to_owned(), "kiwi".to_owned()],
                vec!["tomato".to_owned(), "basil".to_owned(), "pepper".to_owned()],
                vec!["fig".to_owned()],
            ],
            fruits: fruits(),
            field: None,
            field_tags: vec!["plum".to_owned()],
            open_on_focus: false,
            selects: [
                None,
                Some("pear".to_owned()),
                Some("basil".to_owned()),
                None,
                Some("fig".to_owned()),
                Some("plum".to_owned()),
                None,
                None,
            ],
            select_many: [
                vec!["apple".to_owned(), "kiwi".to_owned()],
                vec!["mint".to_owned(), "tomato".to_owned()],
                vec!["cherry".to_owned()],
                Vec::new(),
            ],
            tree_one: [Some("oslo".to_owned()), Some("nordics".to_owned())],
            relative: {
                let mut values: [Option<String>; 10] = Default::default();
                values[0] = Some("2026-03-06".to_owned());
                values[1] = Some("2026-03-05T07:10".to_owned());
                values[3] = Some("2026-03-27".to_owned());
                values[6] = Some("2026-13-01".to_owned());
                values[7] = Some("2026-03-02".to_owned());
                values[8] = Some("2026-03-04".to_owned());
                values[9] = Some("2026-03-12".to_owned());
                values
            },
            colors: [
                Some("#3366ff".to_owned()),
                Some("#e11d48".to_owned()),
                Some("#33669980".to_owned()),
                None,
                Some("rgb(16, 185, 129)".to_owned()),
                Some("#f59e0b".to_owned()),
                None,
                Some("not a color".to_owned()),
                Some("#7c3aed".to_owned()),
                Some("#64748b".to_owned()),
                Some("#0ea5e9".to_owned()),
                None,
            ],
            color_format: ColorFormat::Hex,
            paths: [
                None,
                Some(vec![
                    "south".to_owned(),
                    "coast".to_owned(),
                    "harbour".to_owned(),
                ]),
                None,
                Some(vec!["north".to_owned(), "gone".to_owned()]),
                Some(vec!["east".to_owned(), "plain".to_owned()]),
                None,
            ],
            places: cascader_places(),
            loads: Vec::new(),
            failed_once: false,
            owners: [
                None,
                Some("u4".to_owned()),
                None,
                Some("u2".to_owned()),
                Some("u3".to_owned()),
            ],
            reviewers: vec!["u2".to_owned(), "g1".to_owned()],
            people_answer: (String::new(), Vec::new()),
            people_asked: None,
            zones: {
                let mut zones: [Option<String>; 7] = Default::default();
                zones[0] = Some("Europe/Paris".to_owned());
                zones[2] = Some("US/Eastern".to_owned());
                zones[3] = Some("Mars/Olympus_Mons".to_owned());
                zones[5] = Some("Asia/Kathmandu".to_owned());
                zones[6] = Some("Pacific/Auckland".to_owned());
                zones
            },
            periods: {
                let mut periods: [Option<String>; 9] = Default::default();
                periods[0] = Some("2026-03".to_owned());
                periods[1] = Some("2026".to_owned());
                periods[2] = Some("2026-04".to_owned());
                periods[5] = Some("2026-14".to_owned());
                periods[6] = Some("2025-11".to_owned());
                periods[7] = Some("2026-01".to_owned());
                periods[8] = Some("2026-02".to_owned());
                periods
            },
            relative_ranges: [Some(DateRange::new("2026-02-27", "2026-03-05")), None],
            date_sets: {
                let mut sets: [Vec<String>; 8] = Default::default();
                sets[0] = vec![
                    "2026-03-20".to_owned(),
                    "2026-03-09".to_owned(),
                    "2026-03-09".to_owned(),
                ];
                sets[1] = vec!["2026-03-10".to_owned(), "2026-03-11".to_owned()];
                sets[2] = vec!["2026-04-06".to_owned(), "2026-04-13".to_owned()];
                sets[4] = vec!["2026-03-12".to_owned(), "next week".to_owned()];
                sets[5] = vec!["2026-03-03".to_owned(), "2026-03-04".to_owned()];
                sets[6] = vec!["2026-03-16".to_owned(), "2026-03-17".to_owned()];
                sets
            },
            dates: {
                let mut dates: [Option<String>; 14] = Default::default();
                dates[1] = Some("09:30".to_owned());
                dates[2] = Some("2026-03-12T14:45".to_owned());
                dates[5] = Some("2026-03-02".to_owned());
                dates[7] = Some("2026-02-30".to_owned());
                dates[8] = Some("2026-03-20".to_owned());
                dates[9] = Some("2026-03-20".to_owned());
                dates[11] = Some("21:15:40".to_owned());
                dates
            },
            ranges: [Some(DateRange::new("2026-03-09", "2026-03-13")), None],
            tree_many: [
                vec!["bergen".to_owned(), "oslo".to_owned(), "lyon".to_owned()],
                vec!["norway".to_owned()],
            ],
        }
    }
}

impl PickerState {
    fn log(&mut self, event: String) {
        self.events.push(event);
        if self.events.len() > 6 {
            self.events.remove(0);
        }
    }
}

fn fruits() -> Vec<PickerOption> {
    [
        ("apple", "Apple"),
        ("apricot", "Apricot"),
        ("banana", "Banana"),
        ("cherry", "Cherry"),
        ("fig", "Fig"),
        ("grape", "Grape"),
        ("kiwi", "Kiwi"),
        ("lemon", "Lemon"),
        ("mango", "Mango"),
        ("pear", "Pear"),
        ("plum", "Plum"),
    ]
    .into_iter()
    .map(|(id, label)| PickerOption::new(id, label))
    .collect()
}

fn garden() -> Vec<PickerEntry> {
    vec![
        PickerSection::new(
            "fruit",
            [
                PickerOption::new("fig", "Fig").description("Two crops a year"),
                PickerOption::new("plum", "Plum").description("Wants a sunny wall"),
                PickerOption::new("quince", "Quince").disabled(true),
            ],
        )
        .label("Fruit trees")
        .into(),
        PickerSection::new(
            "herbs",
            [
                PickerOption::new("basil", "Basil").icon(Glyph::Sparkles),
                PickerOption::new("mint", "Mint").icon(Glyph::Sun),
                PickerOption::new("thyme", "Thyme").icon(Glyph::Star),
            ],
        )
        .label("Herbs")
        .into(),
        PickerSection::new(
            "vegetables",
            [
                PickerOption::new("pepper", "Pepper"),
                PickerOption::new("tomato", "Tomato"),
            ],
        )
        .label("Vegetables")
        .into(),
    ]
}

fn report(state: &mut PickerState, name: &str, response: &rusty_components::ComboboxResponse) {
    if let Some(reason) = response.changed {
        let value = response.value.join(", ");
        state.log(format!("{name}: value {value:?} ({reason:?})"));
    }
    if let Some((open, reason)) = response.open_changed {
        state.log(format!("{name}: open {open} ({reason:?})"));
    }
    if let Some(text) = &response.created {
        state.log(format!("{name}: add {text:?}"));
    }
}

/// The combobox lab.
pub fn combobox(ui: &mut Ui, state: &mut PickerState) {
    section(
        ui,
        "Variants and sizes",
        "A plain combobox and the search variant, then the four sizes. Type to filter, use the arrow keys and Enter, or open the list with its button.",
        |ui| {
            row(ui, |ui| {
                column(ui, 240.0, "default", |ui| {
                    let response = Combobox::single("plain", &mut state.singles[0])
                        .label("Fruit")
                        .placeholder("Pick a fruit")
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "default", &response);
                });
                column(ui, 240.0, "search", |ui| {
                    let response = Combobox::single("search", &mut state.singles[1])
                        .label("Find a fruit")
                        .variant(ComboboxVariant::Search)
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "search", &response);
                });
            });
            row(ui, |ui| {
                let fruits = &state.fruits;
                for ((index, size), single) in [Size::Xs, Size::Sm, Size::Md, Size::Lg]
                    .into_iter()
                    .enumerate()
                    .zip(state.singles.iter_mut().skip(6))
                {
                    column(ui, 200.0, &format!("{size:?}").to_lowercase(), |ui| {
                        Combobox::single(("size", index), single)
                            .label("Fruit")
                            .size(size)
                            .width(200.0)
                            .placeholder("Fruit")
                            .default_items(fruits.clone())
                            .show(ui);
                    });
                }
            });
        },
    );
    section(
        ui,
        "States",
        "Disabled, read-only, invalid and loading.",
        |ui| {
            row(ui, |ui| {
                column(ui, 200.0, "disabled", |ui| {
                    Combobox::single("disabled", &mut state.singles[2])
                        .label("Fruit")
                        .width(200.0)
                        .placeholder("Pick a fruit")
                        .enabled(false)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
                column(ui, 200.0, "read-only", |ui| {
                    Combobox::single("read-only", &mut state.singles[4])
                        .label("Fruit")
                        .width(200.0)
                        .read_only(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
                column(ui, 200.0, "invalid", |ui| {
                    Combobox::single("invalid", &mut state.singles[3])
                        .label("Fruit")
                        .width(200.0)
                        .placeholder("Pick a fruit")
                        .invalid(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
                column(ui, 200.0, "loading", |ui| {
                    Combobox::single("loading", &mut state.singles[5])
                        .label("Fruit")
                        .width(200.0)
                        .loading(true)
                        .items(Vec::<PickerEntry>::new())
                        .known_options([PickerOption::new("fig", "Fig")])
                        .show(ui);
                });
            });
        },
    );
    section(
        ui,
        "Sections, descriptions and icons",
        "Options in headed sections, with descriptions, icons and a disabled option; typed terms are marked in the labels.",
        |ui| {
            row(ui, |ui| {
                column(ui, 260.0, "sections", |ui| {
                    ui.add(Switch::new(&mut state.open_on_focus, "Open on focus"));
                    let trigger = if state.open_on_focus {
                        MenuTrigger::Focus
                    } else {
                        MenuTrigger::Input
                    };
                    let response = Combobox::single("garden", &mut state.singles[10])
                        .label("Plant")
                        .width(260.0)
                        .placeholder("Search the garden")
                        .menu_trigger(trigger)
                        .highlight_matches(true)
                        .default_items(garden())
                        .show(ui);
                    report(state, "garden", &response);
                });
            });
        },
    );
    section(
        ui,
        "Several values",
        "Picked options become chips before the input; picking toggles an option and keeps the list open. Remove a chip with its button, or Delete on it.",
        |ui| {
            row(ui, |ui| {
                column(ui, 300.0, "multiple", |ui| {
                    let response = Combobox::multiple("tags", &mut state.multiples[0])
                        .label("Fruit")
                        .width(300.0)
                        .placeholder("Add fruit")
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "multiple", &response);
                });
                column(ui, 300.0, "with icons", |ui| {
                    Combobox::multiple("garden-tags", &mut state.multiples[1])
                        .label("Plants")
                        .width(300.0)
                        .default_items(garden())
                        .show(ui);
                });
                column(ui, 200.0, "read-only", |ui| {
                    Combobox::multiple("read-only-tags", &mut state.multiples[2])
                        .label("Fruit")
                        .width(200.0)
                        .read_only(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
            });
        },
    );
    section(
        ui,
        "Typing",
        "Adding the typed text as an option, highlighting the first match, and completing inline: type \"ma\" to see \"mango\" completed.",
        |ui| {
            row(ui, |ui| {
                column(ui, 240.0, "add an option", |ui| {
                    let response = Combobox::single("create", &mut state.singles[11])
                        .label("Fruit")
                        .placeholder("Type a new fruit")
                        .allows_create(true)
                        .auto_highlight(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                    report(state, "create", &response);
                    if let Some(text) = response.created {
                        let id = text.to_lowercase();
                        state.fruits.push(PickerOption::new(id.clone(), text));
                        state.singles[11] = Some(id);
                    }
                });
                column(ui, 240.0, "inline completion", |ui| {
                    Combobox::single("inline", &mut state.singles[9])
                        .label("Fruit")
                        .completes_inline(true)
                        .default_items(state.fruits.clone())
                        .show(ui);
                });
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The combobox field lab.
pub fn combobox_field(ui: &mut Ui, state: &mut PickerState) {
    section(
        ui,
        "Field",
        "A label, a description and validation around the combobox: the required field reports once you leave it empty; the second marks itself dirty once its value changes.",
        |ui| {
            row(ui, |ui| {
                ComboboxField::new(
                    "Favourite fruit",
                    Combobox::single("field-fruit", &mut state.field)
                        .placeholder("Pick a fruit")
                        .default_items(state.fruits.clone()),
                )
                .description("Shown on your card.")
                .required(true)
                .validation_mode(ValidationMode::Blur)
                .show(ui);
                ComboboxField::new(
                    "Orchard",
                    Combobox::multiple("field-tags", &mut state.field_tags)
                        .default_items(state.fruits.clone()),
                )
                .description("The trees to plant this year.")
                .show(ui);
            });
        },
    );
}

fn places() -> Vec<TreeNode> {
    vec![
        TreeNode::new("europe", "Europe").children(vec![
            TreeNode::new("nordics", "Nordics").children(vec![
                TreeNode::new("norway", "Norway").children(vec![
                    TreeNode::new("oslo", "Oslo"),
                    TreeNode::new("bergen", "Bergen"),
                ]),
                TreeNode::new("sweden", "Sweden").children(vec![
                    TreeNode::new("stockholm", "Stockholm"),
                    TreeNode::new("malmo", "Malmö"),
                ]),
            ]),
            TreeNode::new("france", "France").children(vec![
                TreeNode::new("paris", "Paris"),
                TreeNode::new("lyon", "Lyon"),
                TreeNode::new("nice", "Nice").disabled(true),
            ]),
        ]),
        TreeNode::new("asia", "Asia").children(vec![
            TreeNode::new("japan", "Japan").children(vec![
                TreeNode::new("tokyo", "Tokyo"),
                TreeNode::new("osaka", "Osaka"),
            ]),
            TreeNode::new("vietnam", "Vietnam").children(vec![TreeNode::new("hanoi", "Hanoi")]),
        ]),
    ]
}

/// The select field lab.
pub fn select_field(ui: &mut Ui, state: &mut PickerState) {
    section(
        ui,
        "Single",
        "The trigger shows the choice. Press it or reach it with Tab, then use the arrows: they open the list and move through it, and never on to the next field. Open Plant and start typing to filter immediately, just like in the lab picker.",
        |ui| {
            row(ui, |ui| {
                let response = SelectField::single("Fruit", &mut state.selects[0])
                    .options(state.fruits.clone())
                    .description("Shown on your card.")
                    .show(ui);
                if response.changed {
                    state.log(format!("fruit: {:?}", response.value));
                }
                SelectField::single("Pear by default", &mut state.selects[1])
                    .options(state.fruits.clone())
                    .clearable(true)
                    .show(ui);
                SelectField::single("Plant", &mut state.selects[2])
                    .options(garden())
                    .filterable(true)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Multiple",
        "Several values as chips, below the select or inside its frame; a limit blocks further choices once reached.",
        |ui| {
            row(ui, |ui| {
                let response = SelectField::multiple("Fruits", &mut state.select_many[0])
                    .options(state.fruits.clone())
                    .clearable(true)
                    .show(ui);
                if response.changed {
                    state.log(format!("fruits: {:?}", response.value));
                }
                SelectField::multiple("Plants", &mut state.select_many[1])
                    .options(garden())
                    .chip_placement(ChipPlacement::Inside)
                    .width(280.0)
                    .show(ui);
                SelectField::multiple("Up to two", &mut state.select_many[2])
                    .options(state.fruits.clone())
                    .max_values(2)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "Required with an empty choice, a server error, read only, disabled, a side label and the small and large sizes.",
        |ui| {
            row(ui, |ui| {
                SelectField::single("Required", &mut state.selects[3])
                    .options(state.fruits.clone())
                    .required(true)
                    .empty_label("None")
                    .show(ui);
                SelectField::single("With error", &mut state.selects[4])
                    .options(state.fruits.clone())
                    .error(Some("This fruit is out of season."))
                    .show(ui);
                SelectField::single("Read only", &mut state.selects[5])
                    .options(state.fruits.clone())
                    .read_only(true)
                    .show(ui);
                SelectField::single("Disabled", &mut state.selects[6])
                    .options(state.fruits.clone())
                    .placeholder("Nothing to pick")
                    .enabled(false)
                    .show(ui);
            });
            row(ui, |ui| {
                SelectField::single("Side label", &mut state.selects[7])
                    .options(state.fruits.clone())
                    .label_layout(LabelLayout::LabelColonControl)
                    .show(ui);
                SelectField::multiple("Small", &mut state.select_many[3])
                    .options(state.fruits.clone())
                    .size(Size::Sm)
                    .show(ui);
                SelectField::single("Large", &mut state.selects[1])
                    .id_salt("large")
                    .options(state.fruits.clone())
                    .size(Size::Lg)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The tree select field lab.
pub fn select_tree_field(ui: &mut Ui, state: &mut PickerState) {
    section(
        ui,
        "Tree",
        "Choosing among nested nodes: branches expand (arrow keys, the chevron or a press on the row), the search shows matches with their ancestors, and a multiple choice propagates through branches.",
        |ui| {
            row(ui, |ui| {
                SelectField::single("City", &mut state.tree_one[0])
                    .tree(places())
                    .value_display(ValueDisplay::Path)
                    .clearable(true)
                    .show(ui);
                SelectField::single("Region", &mut state.tree_one[1])
                    .tree(places())
                    .selectable_branches(true)
                    .show(ui);
                SelectField::multiple("Cities", &mut state.tree_many[0])
                    .tree(places())
                    .width(260.0)
                    .show(ui);
                SelectField::multiple("Places", &mut state.tree_many[1])
                    .tree(places())
                    .selection_propagation(false)
                    .selectable_branches(true)
                    .show(ui);
            });
        },
    );
}

/// The lab's clock: 5 March 2026, 9:30, so shots stay the same.
pub(crate) fn lab_now() -> f64 {
    let day = Date::new(2026, 3, 5).map_or(0, Date::days);
    (day * 86_400 + 9 * 3_600 + 30 * 60) as f64
}

fn weekend(date: Date) -> bool {
    date.weekday() == 0 || date.weekday() == 6
}

/// The date time field lab.
pub fn date_time_field(ui: &mut Ui, state: &mut PickerState) {
    let now = lab_now();
    section(
        ui,
        "Modes",
        "A date, a time, a date and time and a range of dates. Type digits into a segment, step it with the arrow keys or the wheel (times), or open the calendar.",
        |ui| {
            row(ui, |ui| {
                let response = DateTimeField::date("Due date", &mut state.dates[0])
                    .description("Type it or pick it in the calendar.")
                    .now(now)
                    .show(ui);
                if response.committed {
                    state.log(format!("due date: commit {:?}", state.dates[0]));
                }
                DateTimeField::time("Start time", &mut state.dates[1])
                    .now(now)
                    .show(ui);
                DateTimeField::date_time("Meeting", &mut state.dates[2])
                    .now(now)
                    .show(ui);
                DateTimeField::date_range("Trip", &mut state.ranges[0])
                    .now(now)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Calendar rules",
        "Presets before the calendar, weekends refused, and bounds: days outside them cannot be picked, and a typed value outside them shows why.",
        |ui| {
            row(ui, |ui| {
                DateTimeField::date("Delivery", &mut state.dates[3])
                    .now(now)
                    .unavailable(weekend)
                    .presets([
                        DatePreset::new("Today", "2026-03-05"),
                        DatePreset::new("Next Monday", "2026-03-09"),
                        DatePreset::new("Saturday", "2026-03-07"),
                    ])
                    .show(ui);
                DateTimeField::date("In March", &mut state.dates[4])
                    .now(now)
                    .min_value("2026-03-01")
                    .max_value("2026-03-31")
                    .description("Between March 1 and March 31.")
                    .show(ui);
                DateTimeField::date("Too early", &mut state.dates[5])
                    .now(now)
                    .min_value("2026-03-05")
                    .show(ui);
                DateTimeField::date_range("Work week", &mut state.ranges[1])
                    .now(now)
                    .unavailable(weekend)
                    .presets([DatePreset::range("This week", "2026-03-02", "2026-03-06")])
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "Required, unreadable, an error, read only and disabled, a 24 hour clock with seconds, and the small and large sizes.",
        |ui| {
            row(ui, |ui| {
                DateTimeField::date("Required", &mut state.dates[6])
                    .required(true)
                    .now(now)
                    .show(ui);
                DateTimeField::date("Unreadable", &mut state.dates[7])
                    .now(now)
                    .show(ui);
                DateTimeField::date("With error", &mut state.dates[8])
                    .error(Some("This day is already booked."))
                    .now(now)
                    .show(ui);
                DateTimeField::date("Read only", &mut state.dates[9])
                    .read_only(true)
                    .show(ui);
                DateTimeField::date("Disabled", &mut state.dates[10])
                    .enabled(false)
                    .show(ui);
            });
            row(ui, |ui| {
                DateTimeField::time("24 hour", &mut state.dates[11])
                    .hour_cycle(HourCycle::H24)
                    .granularity(Granularity::Second)
                    .show(ui);
                DateTimeField::date("Small", &mut state.dates[12])
                    .size(Size::Sm)
                    .now(now)
                    .show(ui);
                DateTimeField::date("Large", &mut state.dates[13])
                    .size(Size::Lg)
                    .now(now)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The multi date field lab.
pub fn multi_date_field(ui: &mut Ui, state: &mut PickerState) {
    let now = lab_now();
    section(
        ui,
        "Picking",
        "Press days to add or remove them, or remove a date from its tag. The repeated March 9 shows once.",
        |ui| {
            row(ui, |ui| {
                let response = MultiDateField::new("Team days", &mut state.date_sets[0])
                    .now(now)
                    .show(ui);
                if response.changed {
                    state.log(format!("team days: {:?}", state.date_sets[0]));
                }
                MultiDateField::new("Office days", &mut state.date_sets[1])
                    .now(now)
                    .min_value("2026-03-02")
                    .max_value("2026-04-30")
                    .max_values(3)
                    .unavailable(weekend)
                    .description("Weekdays from March 2 to April 30, at most three.")
                    .show(ui);
                MultiDateField::new("Review dates", &mut state.date_sets[2])
                    .now(now)
                    .hide_tags(true)
                    .description("No tags: the calendar alone.")
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "Required, unreadable, an error, read only and disabled.",
        |ui| {
            row(ui, |ui| {
                MultiDateField::new("Required", &mut state.date_sets[3])
                    .required(true)
                    .now(now)
                    .show(ui);
                MultiDateField::new("Unreadable", &mut state.date_sets[4])
                    .now(now)
                    .show(ui);
                MultiDateField::new("With error", &mut state.date_sets[5])
                    .error(Some("These days are already booked."))
                    .now(now)
                    .show(ui);
            });
            row(ui, |ui| {
                MultiDateField::new("Read only", &mut state.date_sets[6])
                    .read_only(true)
                    .now(now)
                    .show(ui);
                MultiDateField::new("Disabled", &mut state.date_sets[7])
                    .enabled(false)
                    .now(now)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The last day of the month of a wall clock reading.
fn end_of_month(now: f64) -> PresetValue {
    let today = Date::from_days((now.floor() as i64).div_euclid(86_400));
    PresetValue::Single(today.month_start(1).add_days(-1).to_string())
}

/// The relative date field lab.
pub fn relative_date_field(ui: &mut Ui, state: &mut PickerState) {
    let now = lab_now();
    section(
        ui,
        "Modes",
        "A date, a date and time and a range of dates, read relative to now (5 March 2026, 9:30), with the date after the trigger. The last two put a calendar beside the presets.",
        |ui| {
            row(ui, |ui| {
                let response = RelativeDateField::date("Follow up", &mut state.relative[0])
                    .now(now)
                    .show(ui);
                if response.changed {
                    state.log(format!("follow up: {:?}", state.relative[0]));
                }
                RelativeDateField::date_time("Reminder", &mut state.relative[1])
                    .now(now)
                    .show(ui);
                RelativeDateField::date_range("Period", &mut state.relative_ranges[0])
                    .now(now)
                    .show(ui);
            });
            row(ui, |ui| {
                RelativeDateField::date("Due", &mut state.relative[2])
                    .now(now)
                    .show_calendar(true)
                    .show(ui);
                RelativeDateField::date_range("Report window", &mut state.relative_ranges[1])
                    .now(now)
                    .show_calendar(true)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Presets and bounds",
        "Own presets with a label and one computed from the clock; bounds disable the presets they refuse.",
        |ui| {
            row(ui, |ui| {
                RelativeDateField::date("Review", &mut state.relative[3])
                    .now(now)
                    .presets([
                        RelativePreset::new(3, DateUnit::Day),
                        RelativePreset::new(2, DateUnit::Week).label("In a fortnight"),
                        RelativePreset::new(1, DateUnit::Month),
                        RelativePreset::computed("End of the month", |now| Some(end_of_month(now))),
                    ])
                    .show(ui);
                RelativeDateField::date("This week only", &mut state.relative[4])
                    .now(now)
                    .min_value("2026-03-02")
                    .max_value("2026-03-08")
                    .description("Monday March 2 to Sunday March 8.")
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "Required, unreadable, out of bounds, an error, read only and disabled.",
        |ui| {
            row(ui, |ui| {
                RelativeDateField::date("Required", &mut state.relative[5])
                    .required(true)
                    .now(now)
                    .show(ui);
                RelativeDateField::date("Unreadable", &mut state.relative[6])
                    .now(now)
                    .show(ui);
                RelativeDateField::date("Too early", &mut state.relative[7])
                    .min_value("2026-03-05")
                    .now(now)
                    .show(ui);
            });
            row(ui, |ui| {
                RelativeDateField::date("With error", &mut state.relative[8])
                    .error(Some("This day is already booked."))
                    .now(now)
                    .show(ui);
                RelativeDateField::date("Read only", &mut state.relative[9])
                    .read_only(true)
                    .now(now)
                    .show(ui);
                let mut disabled = Some("2026-03-01".to_owned());
                RelativeDateField::date("Disabled", &mut disabled)
                    .enabled(false)
                    .now(now)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The period field lab.
pub fn period_field(ui: &mut Ui, state: &mut PickerState) {
    let now = lab_now();
    section(
        ui,
        "Months and years",
        "A month and a year; the grid opens on the chosen period, else on the current one (March 2026). Delete clears the clearable ones.",
        |ui| {
            row(ui, |ui| {
                let response = PeriodField::month("Billing month", &mut state.periods[0])
                    .now(now)
                    .clearable(true)
                    .show(ui);
                if response.changed {
                    state.log(format!("billing month: {:?}", state.periods[0]));
                }
                PeriodField::year("Fiscal year", &mut state.periods[1])
                    .now(now)
                    .clearable(true)
                    .show(ui);
                PeriodField::month("Report month", &mut state.periods[3])
                    .now(now)
                    .placeholder("Choose a month")
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Bounds",
        "Periods beyond the bounds are disabled, and the page buttons stop at them.",
        |ui| {
            row(ui, |ui| {
                PeriodField::month("This year", &mut state.periods[2])
                    .now(now)
                    .min_value("2026-01")
                    .max_value("2026-06-30")
                    .description("January to June 2026.")
                    .show(ui);
                PeriodField::year("Recent years", &mut state.periods[4])
                    .now(now)
                    .min_value("2020")
                    .max_value("2030")
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "Required, unreadable, out of bounds, an error, read only and disabled.",
        |ui| {
            row(ui, |ui| {
                let mut required = None;
                PeriodField::month("Required", &mut required)
                    .required(true)
                    .now(now)
                    .show(ui);
                PeriodField::month("Unreadable", &mut state.periods[5])
                    .now(now)
                    .show(ui);
                PeriodField::month("Too early", &mut state.periods[6])
                    .min_value("2026-01")
                    .now(now)
                    .show(ui);
            });
            row(ui, |ui| {
                PeriodField::month("With error", &mut state.periods[7])
                    .error(Some("This month is closed."))
                    .now(now)
                    .show(ui);
                PeriodField::month("Read only", &mut state.periods[8])
                    .read_only(true)
                    .now(now)
                    .show(ui);
                let mut disabled = Some("2026-05".to_owned());
                PeriodField::month("Disabled", &mut disabled)
                    .enabled(false)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The time zone field lab.
pub fn time_zone_field(ui: &mut Ui, state: &mut PickerState) {
    let now = lab_now();
    section(
        ui,
        "Zones",
        "Every geographic zone with its offset on March 5, 2026, west to east; type to filter by name or offset. The second lists a few zones of its own.",
        |ui| {
            row(ui, |ui| {
                let response = TimeZoneField::new("Time zone", &mut state.zones[0])
                    .reference_time(now)
                    .clearable(true)
                    .show(ui);
                if response.changed {
                    state.log(format!("time zone: {:?}", state.zones[0]));
                }
                TimeZoneField::new("Office", &mut state.zones[1])
                    .reference_time(now)
                    .zones([
                        "America/Los_Angeles",
                        "America/New_York",
                        "Europe/London",
                        "Europe/Berlin",
                        "Asia/Tokyo",
                    ])
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "An alias kept as given, an unknown zone, required, read only and disabled.",
        |ui| {
            row(ui, |ui| {
                TimeZoneField::new("Alias", &mut state.zones[2])
                    .reference_time(now)
                    .show(ui);
                TimeZoneField::new("Unknown", &mut state.zones[3])
                    .reference_time(now)
                    .show(ui);
                TimeZoneField::new("Required", &mut state.zones[4])
                    .required(true)
                    .reference_time(now)
                    .show(ui);
            });
            row(ui, |ui| {
                TimeZoneField::new("Read only", &mut state.zones[5])
                    .read_only(true)
                    .reference_time(now)
                    .show(ui);
                TimeZoneField::new("Disabled", &mut state.zones[6])
                    .enabled(false)
                    .reference_time(now)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

const PRESETS: [&str; 8] = [
    "#ef4444", "#f97316", "#eab308", "#22c55e", "#06b6d4", "#3b82f6", "#8b5cf6", "#ec4899",
];

pub fn color_field(ui: &mut Ui, state: &mut PickerState) {
    section(
        ui,
        "Picking a color",
        "The trigger shows the swatch and the color text; the picker has the saturation and brightness area, the hue slider, the hex input, preset swatches and Clear. Delete clears an optional color.",
        |ui| {
            row(ui, |ui| {
                let response = ColorField::new("Accent", &mut state.colors[0])
                    .swatches(PRESETS)
                    .show(ui);
                if response.changed {
                    state.log(format!("accent: {:?}", state.colors[0]));
                }
                if response.committed {
                    state.log(format!("accent committed: {:?}", state.colors[0]));
                }
                ColorField::new("Highlight", &mut state.colors[1])
                    .description("Without presets.")
                    .show(ui);
                ColorField::new("Border", &mut state.colors[3])
                    .placeholder("Pick a color")
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Formats and opacity",
        "A format choice switches the text and the inputs between hex, RGB, HSL and HSB. A translucent color offers the alpha slider; transparency is always offered on the last one, stored as RGB.",
        |ui| {
            row(ui, |ui| {
                let response = ColorField::new("Fill", &mut state.colors[4])
                    .formats([
                        ColorFormat::Hex,
                        ColorFormat::Rgb,
                        ColorFormat::Hsl,
                        ColorFormat::Hsb,
                    ])
                    .format(state.color_format)
                    .swatches(PRESETS)
                    .show(ui);
                if let Some(format) = response.format_changed {
                    state.color_format = format;
                    state.log(format!("format: {}", format.name()));
                }
                ColorField::new("Overlay", &mut state.colors[2]).show(ui);
                ColorField::new("Shadow", &mut state.colors[8])
                    .allows_transparency(true)
                    .value_format(ColorFormat::Rgb)
                    .default_format(ColorFormat::Rgb)
                    .formats([ColorFormat::Rgb, ColorFormat::Hex])
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "Typing a color",
        "With typing, a swatch button opens the picker beside an input that reads any CSS color: hex, rgb(), hsl(), hsb() or a name such as rebeccapurple.",
        |ui| {
            row(ui, |ui| {
                ColorField::new("Brand", &mut state.colors[5])
                    .allows_typing(true)
                    .swatches(PRESETS)
                    .show(ui);
                ColorField::new("Background", &mut state.colors[6])
                    .allows_typing(true)
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "Required (no Clear), an unreadable value, read only and disabled, and a large one.",
        |ui| {
            row(ui, |ui| {
                ColorField::new("Required", &mut state.colors[11])
                    .required(true)
                    .show(ui);
                ColorField::new("Unreadable", &mut state.colors[7]).show(ui);
                ColorField::new("Read only", &mut state.colors[9])
                    .read_only(true)
                    .show(ui);
                ColorField::new("Disabled", &mut state.colors[10])
                    .enabled(false)
                    .show(ui);
                ColorField::new("Large", &mut state.colors[0])
                    .id_salt("large")
                    .size(Size::Lg)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// A sample hierarchy of regions, areas and towns; the far islands load their children.
fn cascader_places() -> Vec<CascaderOption> {
    vec![
        CascaderOption::new("north", "North")
            .icon(Glyph::GlobeAlt)
            .children([
                CascaderOption::new("lakes", "Lakes").children([
                    CascaderOption::new("mere", "Mere"),
                    CascaderOption::new("tarn", "Tarn End"),
                    CascaderOption::new("fell", "Fellside").disabled(true),
                ]),
                CascaderOption::new("moor", "Moor").children([
                    CascaderOption::new("heath", "Heath Cross"),
                    CascaderOption::new("ridge", "Ridgeway"),
                ]),
            ]),
        CascaderOption::new("south", "South")
            .icon(Glyph::GlobeAlt)
            .children([
                CascaderOption::new("coast", "Coast")
                    .description("Towns by the sea")
                    .children([
                        CascaderOption::new("harbour", "Pine Harbour"),
                        CascaderOption::new("bay", "Shell Bay"),
                    ]),
                CascaderOption::new("downs", "Downs").children([
                    CascaderOption::new("harbour", "Pine Harbour").description("The inland one"),
                    CascaderOption::new("vale", "Vale"),
                ]),
            ]),
        CascaderOption::new("east", "East")
            .icon(Glyph::GlobeAlt)
            .children([
                CascaderOption::new("plain", "Plainfield"),
                CascaderOption::new("fen", "Fen Ditton"),
            ]),
        CascaderOption::new("islands", "Far islands")
            .icon(Glyph::GlobeAlt)
            .description("Loads its areas")
            .has_children(true),
        CascaderOption::new("west", "West").disabled(true),
    ]
}

/// The children the lab's loader answers for the far islands: the first load fails.
fn island_children() -> Vec<CascaderOption> {
    vec![
        CascaderOption::new("outer", "Outer isles").children([
            CascaderOption::new("gull", "Gull Rock"),
            CascaderOption::new("skerry", "Long Skerry"),
        ]),
        CascaderOption::new("inner", "Inner isles")
            .children([CascaderOption::new("ferry", "Ferry Point")]),
    ]
}

pub fn cascader_field(ui: &mut Ui, state: &mut PickerState) {
    // The lab's loader answers after 0.8 s; its first answer is a failure, so Retry shows.
    let now = ui.input(|input| input.time);
    let mut answered = Vec::new();
    state.loads.retain(|(path, at)| {
        let ready = now - at > 0.8;
        if ready {
            answered.push(path.clone());
        }
        !ready
    });
    for path in answered {
        if let Some(islands) = state
            .places
            .iter_mut()
            .find(|option| path == [option.id.clone()])
        {
            if state.failed_once {
                islands.children = Some(island_children());
                islands.load_failed = false;
            } else {
                islands.load_failed = true;
                state.failed_once = true;
            }
        }
    }
    if !state.loads.is_empty() {
        ui.ctx().request_repaint();
    }
    let places = state.places.clone();
    section(
        ui,
        "Choosing a place",
        "Each level opens beside the last; a leaf is chosen. Right opens a branch, Left goes back, typing moves to a match. The far islands load their areas (the first try fails: press Retry).",
        |ui| {
            row(ui, |ui| {
                let response = CascaderField::new("Place", &mut state.paths[0])
                    .options(&places)
                    .show(ui);
                if response.changed {
                    state.log(format!("place: {:?}", state.paths[0]));
                }
                for path in response.load_requested {
                    state.log(format!("load {path:?}"));
                    if let Some(islands) = state
                        .places
                        .iter_mut()
                        .find(|option| path == [option.id.clone()])
                    {
                        islands.load_failed = false;
                    }
                    state.loads.push((path, now));
                }
                CascaderField::new("Shipping town", &mut state.paths[1])
                    .options(&places)
                    .description("Two towns share a name; the path tells them apart.")
                    .show(ui);
            });
        },
    );
    section(
        ui,
        "States",
        "Required, an unknown id shown as itself, read only and disabled.",
        |ui| {
            row(ui, |ui| {
                CascaderField::new("Required", &mut state.paths[2])
                    .options(&places)
                    .required(true)
                    .show(ui);
                CascaderField::new("Unknown", &mut state.paths[3])
                    .options(&places)
                    .show(ui);
            });
            row(ui, |ui| {
                CascaderField::new("Read only", &mut state.paths[4])
                    .options(&places)
                    .read_only(true)
                    .show(ui);
                CascaderField::new("Disabled", &mut state.paths[5])
                    .options(&places)
                    .enabled(false)
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}

/// The lab's directory of people and groups.
fn directory() -> [PickerPerson; 9] {
    [
        PickerPerson::new("u1", "Ada Park").description("ada@example.com"),
        PickerPerson::new("u2", "Ben Ortiz").description("Design"),
        PickerPerson::new("u3", "Chloe Ng").description("Research"),
        PickerPerson::new("u4", "Dev Raman").description("Support"),
        PickerPerson::new("u5", "Eli Stone").disabled(true, Some("Account inactive")),
        PickerPerson::new("u6", "Farah Haddad").description("Design"),
        PickerPerson::new("u7", "Gus Lindqvist").description("Operations"),
        PickerPerson::group("g1", "Design team").description("6 members"),
        PickerPerson::group("g2", "Research guild").description("12 members"),
    ]
}

pub fn people_picker(ui: &mut Ui, state: &mut PickerState) {
    // The lab's search answers 0.4 s after the query changes.
    let now = ui.input(|input| input.time);
    if let Some((query, at)) = state.people_asked.clone() {
        if now - at > 0.4 {
            let needle = query.to_lowercase();
            let found = directory()
                .into_iter()
                .filter(|person| person.name.to_lowercase().contains(&needle))
                .collect();
            state.people_answer = (query, found);
            state.people_asked = None;
        } else {
            ui.ctx().request_repaint();
        }
    }
    let me = directory()[0].clone();
    let recent = vec![
        directory()[2].clone(),
        directory()[7].clone(),
        directory()[0].clone(),
    ];
    let loading = state.people_asked.is_some();
    let results = state.people_answer.1.clone();
    section(
        ui,
        "Choosing people",
        "Before a search the list starts with you, then recent people; typing searches the directory (after a short delay). A multiple picker shows chips with avatars.",
        |ui| {
            row(ui, |ui| {
                let response = PeoplePicker::single("Owner", &mut state.owners[0])
                    .current_user(me.clone())
                    .recent(recent.clone())
                    .results(results.clone())
                    .loading(loading)
                    .placeholder("Search people")
                    .show(ui);
                if response.query_changed {
                    state.people_asked = Some((response.query.clone(), now));
                }
                if response.field.combobox.changed.is_some() {
                    state.log(format!("owner: {:?}", state.owners[0]));
                }
                let response = PeoplePicker::multiple("Reviewers", &mut state.reviewers)
                    .current_user(me.clone())
                    .recent(recent.clone())
                    .known_people([directory()[1].clone(), directory()[7].clone()])
                    .results(results.clone())
                    .loading(loading)
                    .show(ui);
                if response.query_changed {
                    state.people_asked = Some((response.query, now));
                }
            });
        },
    );
    section(
        ui,
        "Sizes and states",
        "Small, required, read only and disabled.",
        |ui| {
            row(ui, |ui| {
                PeoplePicker::single("Small", &mut state.owners[1])
                    .size(Size::Sm)
                    .known_people([directory()[3].clone()])
                    .show(ui);
                PeoplePicker::single("Required", &mut state.owners[2])
                    .required(true)
                    .current_user(me.clone())
                    .show(ui);
            });
            row(ui, |ui| {
                PeoplePicker::single("Read only", &mut state.owners[3])
                    .read_only(true)
                    .known_people([directory()[1].clone()])
                    .show(ui);
                PeoplePicker::single("Disabled", &mut state.owners[4])
                    .enabled(false)
                    .known_people([directory()[2].clone()])
                    .show(ui);
            });
        },
    );
    if !state.events.is_empty() {
        caption(ui, &state.events.join("\n"));
    }
}
