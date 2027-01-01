//! Code editor labs: the editor surface, its keys, sizes and states.

use egui::{Rect, Sense, Ui, vec2};
use rusty_components::{
    CodeDiagnostic, CodeEditor, CodeField, CodeResize, CodeWrap, Completion, CompletionAnswer,
    CompletionList, CompletionRequest, JsonSchema,
};
use rusty_theme::Size;

use crate::section::{caption, section};

const SCRIPT: &str = r"// Totals the hours logged per bed.
export function totals(entries) {
  const byBed = new Map();
  for (const entry of entries) {
    const hours = byBed.get(entry.bed) ?? 0;
    byBed.set(entry.bed, hours + entry.hours);
  }
  return [...byBed].sort((a, b) => b[1] - a[1]);
}
";

const SETTINGS: &str = r#"{
  "season": "spring",
  "beds": ["north", "south", "herbs"],
  "frostDates": { "last": "2026-04-12", "first": "2026-10-20" },
  "watering": { "minutesPerDay": 25, "skipWhenRaining": true },
  "notes": null
}
"#;

const LONG_LINE: &str = "SELECT bed, SUM(hours) AS total FROM entries WHERE season = 'spring' AND logged_at >= '2026-03-01' GROUP BY bed ORDER BY total DESC LIMIT 10;\n";

const EXCERPT: &str = "def water(bed, minutes):\n    if bed.dry:\n        bed.open_valve(minutes)\n    return bed.moisture\n";

const CHECKED: &str = r"// Schedules the next watering.
export function nextWatering(bed, today) {
  const interval = bed.dry ? 1 : 3;
  const last = bed.lastWatered ?? today;
  return addDays(last, intervall);
}

function unused(bed) {
  return bed;
}
";

/// The problems a checker reports for [`CHECKED`].
fn problems() -> Vec<CodeDiagnostic> {
    vec![
        CodeDiagnostic::error(5, "Unknown name intervall; did you mean interval?").column(24),
        CodeDiagnostic::warning(8, "unused is declared but never called.").column(10),
        CodeDiagnostic::error(5, "addDays is not imported.").column(10),
    ]
}

/// Documentation the hover tip shows for a few names of [`CHECKED`].
fn documentation(source: &str, offset: usize) -> Option<String> {
    let start = source
        .get(..offset)
        .unwrap_or_default()
        .rfind(|c: char| !c.is_alphanumeric())
        .map_or(0, |at| at + 1);
    let end = source
        .get(offset..)
        .unwrap_or_default()
        .find(|c: char| !c.is_alphanumeric())
        .map_or(source.len(), |at| offset + at);
    match source.get(start..end).unwrap_or_default() {
        "interval" => Some("const interval: number. Days between waterings.".to_owned()),
        "lastWatered" => Some("Bed.lastWatered: Date | undefined".to_owned()),
        _ => None,
    }
}

const FIND: &str = r"# Spring planting
north: kale, chard, kale starts
south: beans, squash
herbs: basil, chives, Kale sprouts
";

/// The names the completions sample offers.
fn vocabulary() -> Vec<Completion> {
    vec![
        Completion::new("water")
            .kind("function")
            .description("(bed, minutes)")
            .documentation("Opens the bed's valve for the given minutes."),
        Completion::new("weedCount")
            .kind("variable")
            .description("number"),
        Completion::new("watering")
            .kind("field")
            .description("Settings"),
        Completion::new("while").kind("keyword"),
        Completion::new("forEachBed")
            .kind("snippet")
            .description("loop over beds")
            .insert_text("for (const ${bed} of ${beds}) {\n  ${}\n}"),
        Completion::new("ifDry")
            .kind("snippet")
            .description("check moisture")
            .insert_text("if (${bed}.dry) {\n  water(${bed}, ${10});\n}"),
    ]
}

/// A source that completes a bed's fields after `bed.`, replacing what follows the dot.
fn bed_fields(request: &CompletionRequest<'_>) -> Option<CompletionAnswer> {
    let before = request.value.get(..request.caret).unwrap_or_default();
    let dot = before.rfind("bed.")? + 4;
    if before
        .get(dot..)
        .unwrap_or_default()
        .contains(|c: char| !c.is_alphanumeric())
    {
        return None;
    }
    let fields = [
        ("dry", "boolean"),
        ("moisture", "percent"),
        ("lastWatered", "Date"),
        ("rows", "number"),
    ];
    let options = fields
        .into_iter()
        .map(|(name, kind)| Completion::new(name).kind("property").description(kind))
        .collect();
    Some(CompletionAnswer::new(options).from(dot))
}

const PLAN: &str = "{\n  \"name\": \"North bed\",\n  \"rows\": 40,\n  \"soil\": \"sand\"\n}\n";

/// The schema of the garden plan sample.
fn plan_schema() -> JsonSchema {
    JsonSchema::object()
        .property(
            "name",
            JsonSchema::string()
                .min_length(1)
                .description("What the bed is called."),
        )
        .property(
            "rows",
            JsonSchema::integer()
                .minimum(1.0)
                .maximum(20.0)
                .description("How many rows the bed holds."),
        )
        .property(
            "soil",
            JsonSchema::string()
                .enumeration(["loam", "clay", "silt"])
                .description("The bed's soil."),
        )
        .property(
            "shaded",
            JsonSchema::boolean().description("Whether the bed is in shade."),
        )
        .property(
            "crops",
            JsonSchema::array()
                .items(JsonSchema::string())
                .max_items(4)
                .description("What grows in the bed."),
        )
        .required(["name", "rows", "soil"])
        .additional_properties(false)
}

const COMPLETING: &str = "// Type w, ctrl+space or bed. to complete.\nconst bed = beds[0];\n";

/// What the code editor samples keep between frames.
#[derive(Debug)]
pub struct CodeEditorState {
    script: String,
    table: String,
    field: String,
    field_committed: Option<String>,
    broken: String,
    plan: String,
    plan_schema: JsonSchema,
    completing: String,
    fields: String,
    list_active: [usize; 3],
    checked: String,
    find: String,
    settings: String,
    query: String,
    excerpt: String,
    sql: String,
    small: String,
    large: String,
    read_only: String,
    disabled: String,
    single: String,
    submitted: Option<String>,
    edits: usize,
}

impl Default for CodeEditorState {
    fn default() -> Self {
        Self {
            script: SCRIPT.to_owned(),
            table: "bed\trows\tcrop\nnorth\t4\tkale\nsouth\t6\tbeans\n".to_owned(),
            field: "{\"season\":\"spring\",\"beds\":[\"north\",\"south\"],\"minutesPerDay\":25}"
                .to_owned(),
            field_committed: None,
            broken: "{\n  \"season\": \"spring\",\n  \"beds\": [\"north\", \"south\",]\n}\n"
                .to_owned(),
            plan: PLAN.to_owned(),
            plan_schema: plan_schema(),
            completing: COMPLETING.to_owned(),
            fields: "bed.".to_owned(),
            list_active: [0, 1, 0],
            checked: CHECKED.to_owned(),
            find: FIND.to_owned(),
            settings: SETTINGS.to_owned(),
            query: "season = \"spring\" and hours > 2".to_owned(),
            excerpt: EXCERPT.to_owned(),
            sql: LONG_LINE.to_owned(),
            small: "beds:\n  - north\n  - south\n".to_owned(),
            large: "<bed name=\"north\" rows=\"4\">\n  <plant>kale</plant>\n</bed>\n".to_owned(),
            read_only: SETTINGS.to_owned(),
            disabled: "echo \"watering $BED\" && sleep 5".to_owned(),
            single: String::new(),
            submitted: None,
            edits: 0,
        }
    }
}

/// The code editor lab.
pub fn code_editor(ui: &mut Ui, state: &mut CodeEditorState) {
    section(
        ui,
        "Editing keys",
        "Enter keeps the indentation and goes a level in after an opening bracket; Tab and \
         Shift+Tab indent and outdent (Escape, then Tab, leaves); brackets and quotes close \
         themselves, and the bracket at the caret shows its partner.",
        |ui| {
            let response = CodeEditor::new(&mut state.script)
                .label("Script")
                .language("javascript")
                .line_numbers(true)
                .indent_with_tab(true)
                .auto_close_brackets(true)
                .submits(true)
                .width(460.0)
                .toolbar(|ui| {
                    ui.label("totals.js");
                })
                .show(ui);
            if response.changed {
                state.edits += 1;
            }
            if let Some(source) = response.submitted {
                state.submitted = Some(format!("Submitted {} lines.", source.lines().count()));
            }
            caption(
                ui,
                &format!(
                    "{} edits. {}",
                    state.edits,
                    state
                        .submitted
                        .as_deref()
                        .unwrap_or("Ctrl+Enter submits the source.")
                ),
            );
        },
    );
    section(
        ui,
        "Tab characters",
        "A level of indentation is a tab here, so Tab adds a column to text whose columns tabs \
         separate.",
        |ui| {
            let _ = CodeEditor::new(&mut state.table)
                .label("Table")
                .language("text")
                .line_numbers(true)
                .indent_with_tab(true)
                .tab_characters(true)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Problems and hover tips",
        "Each problem underlines its range, colors its line number and marks the scroll track; \
         F8 and Shift+F8 step through them. Resting the pointer on a problem, or on interval, \
         shows a tip.",
        |ui| {
            let diagnostics = problems();
            let _ = CodeEditor::new(&mut state.checked)
                .label("Checked script")
                .language("javascript")
                .line_numbers(true)
                .auto_close_brackets(true)
                .diagnostics(&diagnostics)
                .hover(&documentation)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Completions",
        "Typing a word, or Ctrl+Space, opens the matches at the caret: arrows move, Enter or Tab \
         inserts, Escape closes. A snippet's fields are selected in turn with Tab. The second \
         editor's source completes a bed's fields after bed.",
        |ui| {
            let words = vocabulary();
            let _ = CodeEditor::new(&mut state.completing)
                .label("Completing script")
                .language("javascript")
                .line_numbers(true)
                .auto_close_brackets(true)
                .completions(&words)
                .width(460.0)
                .show(ui);
            ui.add_space(8.0);
            let _ = CodeEditor::new(&mut state.fields)
                .label("Field access")
                .language("javascript")
                .multiline(false)
                .completion_source(&bed_fields)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Find and replace",
        "Ctrl+F opens the find row, seeded with a one-line selection; Enter and Shift+Enter step \
         through the matches, and Escape returns to the source with the match selected.",
        |ui| {
            let _ = CodeEditor::new(&mut state.find)
                .label("Planting notes")
                .language("yaml")
                .line_numbers(true)
                .allows_search(true)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "JSON field",
        "The editor as a field: JSON is checked as it is typed, Format lays valid text out and \
         commits it, leaving the field commits, and the restore button puts the committed text \
         back.",
        |ui| {
            let response = CodeField::new("Garden settings", &mut state.field)
                .language("json")
                .description("Committed when focus leaves the field.")
                .auto_close_brackets(true)
                .show_restore_button(true)
                .width(460.0)
                .show(ui);
            if let Some(committed) = response.committed {
                state.field_committed = Some(committed);
            }
            caption(
                ui,
                &match &state.field_committed {
                    Some(text) => format!("Committed {} characters.", text.chars().count()),
                    None => "Nothing committed yet.".to_owned(),
                },
            );
            ui.add_space(8.0);
            let _ = CodeField::new("Draft settings", &mut state.broken)
                .language("json")
                .size(Size::Sm)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "JSON schema",
        "A schema marks the values that break it and reports the first, completes the keys an \
         object lacks and the values a key allows (type a quote after a comma, or a colon after a key), and hovering a key or value shows its description.",
        |ui| {
            let _ = CodeField::new("Garden plan", &mut state.plan)
                .language("json")
                .schema(&state.plan_schema)
                .auto_close_brackets(true)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "JSON",
        "Keys, strings, numbers, literals and punctuation each take their color.",
        |ui| {
            let _ = CodeEditor::new(&mut state.settings)
                .label("Settings")
                .language("json")
                .line_numbers(true)
                .auto_close_brackets(true)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Wrapping and excerpts",
        "Soft wrapping keeps one number per line; wrapping off scrolls long lines sideways. An \
         excerpt numbers its lines from where it starts.",
        |ui| {
            let _ = CodeEditor::new(&mut state.sql)
                .label("Wrapped query")
                .language("sql")
                .line_numbers(true)
                .size(Size::Sm)
                .width(360.0)
                .show(ui);
            ui.add_space(8.0);
            let _ = CodeEditor::new(&mut state.excerpt)
                .label("Excerpt")
                .language("python")
                .line_numbers(true)
                .first_line_number(41)
                .wrap(CodeWrap::Off)
                .size(Size::Sm)
                .width(360.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Sizes and states",
        "Small, medium and large sizes, the large one with a height of its own; a read-only editor keeps its text selectable; a disabled \
         one is dimmed.",
        |ui| {
            let _ = CodeEditor::new(&mut state.small)
                .label("Small source")
                .language("yaml")
                .size(Size::Sm)
                .width(360.0)
                .show(ui);
            ui.add_space(8.0);
            let _ = CodeEditor::new(&mut state.large)
                .label("Large source")
                .language("xml")
                .size(Size::Lg)
                .height(320.0)
                .resize(CodeResize::Both)
                .width(360.0)
                .show(ui);
            ui.add_space(8.0);
            let _ = CodeEditor::new(&mut state.read_only)
                .label("Read-only source")
                .language("json")
                .line_numbers(true)
                .read_only(true)
                .size(Size::Sm)
                .width(360.0)
                .show(ui);
            ui.add_space(8.0);
            let _ = CodeEditor::new(&mut state.disabled)
                .label("Disabled source")
                .language("shell")
                .enabled(false)
                .multiline(false)
                .width(360.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Single line",
        "One line for a query: Enter submits, pasted line breaks become spaces.",
        |ui| {
            let response = CodeEditor::new(&mut state.query)
                .label("Query")
                .language("sql")
                .multiline(false)
                .auto_close_brackets(true)
                .submits(true)
                .width(360.0)
                .show(ui);
            if let Some(query) = response.submitted {
                state.submitted = Some(format!("Ran \"{query}\"."));
            }
            ui.add_space(8.0);
            let _ = CodeEditor::new(&mut state.single)
                .label("Empty query")
                .placeholder("bed = \"north\"")
                .multiline(false)
                .width(360.0)
                .show(ui);
        },
    );
}

/// The completion list lab: lists on their own, against a marker standing in for a caret.
pub fn completion_list(ui: &mut Ui, state: &mut CodeEditorState) {
    let words = vocabulary();
    let cities = [
        Completion::new("Lyon").description("France").kind("value"),
        Completion::new("Lille").description("France").kind("value"),
        Completion::new("Leeds")
            .description("United Kingdom")
            .kind("value"),
        Completion::new("SUM").kind("function").group("Functions"),
        Completion::new("SUMIF").kind("function").group("Functions"),
        Completion::new("Sales").kind("column").group("Columns"),
        Completion::new("Season").kind("column").group("Columns"),
    ];
    section(
        ui,
        "Kinds, descriptions and documentation",
        "Each kind is a small tag tinted by what it names; the active option shows its \
         documentation under the list. The pointer makes an option active.",
        |ui| {
            let items: Vec<&Completion> = words.iter().collect();
            show_list(ui, "kinds", &items, &mut state.list_active[0], None, 250.0);
        },
    );
    section(
        ui,
        "Groups and a footer",
        "Neighbours of one group show under its heading; a footer closes the list.",
        |ui| {
            let items: Vec<&Completion> = cities.iter().collect();
            show_list(
                ui,
                "groups",
                &items,
                &mut state.list_active[1],
                Some("7 matches"),
                300.0,
            );
        },
    );
    section(
        ui,
        "Many matches",
        "2,000 options: only those near the view are drawn, at the width all of them need.",
        |ui| {
            let fields: Vec<Completion> = (1..=2000)
                .map(|n| Completion::new(format!("field_{n}")).kind("field"))
                .collect();
            let items: Vec<&Completion> = fields.iter().collect();
            show_list(ui, "many", &items, &mut state.list_active[2], None, 260.0);
        },
    );
    section(
        ui,
        "Empty state",
        "Without options the list shows its empty state, or else stays closed.",
        |ui| {
            show_list(ui, "empty", &[], &mut 0, None, 60.0);
        },
    );
}

/// A caret marker with `items` in a list under it, in a block `height` tall.
fn show_list(
    ui: &mut Ui,
    id: &str,
    items: &[&Completion],
    active: &mut usize,
    footer: Option<&str>,
    height: f32,
) {
    let (block, _) = ui.allocate_exact_size(
        vec2(ui.available_width().min(460.0), height),
        Sense::hover(),
    );
    let theme = rusty_theme::Theme::of(ui);
    let caret = Rect::from_min_size(block.min + vec2(24.0, 4.0), vec2(1.5, 18.0));
    ui.painter().rect_filled(caret, 0.0, theme.text());
    let mut list = CompletionList::new(ui.make_persistent_id(id), caret, items)
        .active(Some(*active))
        .flip(false)
        .empty_state("No matches");
    if let Some(footer) = footer {
        list = list.footer(footer);
    }
    if let Some(shown) = list.show(ui.ctx())
        && let Some(index) = shown.hovered
    {
        *active = index;
    }
}
