//! Behaviour of the find bar and the search pane, driven by role and label with keys and clicks
//! as a user would.

use std::collections::BTreeSet;

use egui::{Key, Modifiers, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    Button, FindBar, FindOption, ReplaceMode, SearchPane, SearchResult, SearchStatus,
};

use super::support::{Drive as _, key_held, names_of, page_of, window, window_of};

/// A host of one find bar over `count` matches.
#[derive(Default)]
struct BarHost {
    query: String,
    count: Option<usize>,
    current: Option<usize>,
    pending: bool,
    replacement: Option<String>,
    replace_disabled: bool,
    closable: bool,
    options: Vec<FindOption>,
    selected: BTreeSet<String>,
    nexts: u32,
    previouses: u32,
    replaced: Vec<String>,
    replaced_all: Vec<String>,
    closes: u32,
    empty_after_next: bool,
    focus_query: bool,
    focus_replacement: bool,
}

fn bar_harness(host: BarHost) -> Harness<'static, BarHost> {
    page_of(host, |ui, host: &mut BarHost| {
        let mut replacement = host.replacement.take();
        let mut bar = FindBar::new(&mut host.query)
            .matches(host.count, host.current)
            .pending(host.pending)
            .closable(host.closable)
            .replace_disabled(host.replace_disabled);
        if !host.options.is_empty() {
            bar = bar.options(&host.options, &mut host.selected);
        }
        if let Some(text) = replacement.as_mut() {
            bar = bar.replacement(text);
        }
        let bar = bar
            .focus_query(std::mem::take(&mut host.focus_query))
            .focus_replacement(std::mem::take(&mut host.focus_replacement))
            .show(ui);
        host.replacement = replacement;
        if bar.next {
            host.nexts += 1;
            if host.empty_after_next {
                host.count = Some(0);
            }
        }
        host.previouses += u32::from(bar.previous);
        host.closes += u32::from(bar.close);
        host.replaced.extend(bar.replace);
        host.replaced_all.extend(bar.replace_all);
        ui.add(Button::new("Elsewhere"));
    })
}

fn focus_find(harness: &mut Harness<'_, BarHost>) {
    harness.click(Role::SearchInput, "Find").run();
}

// RC-FIND-BAR-1.1, 1.2: the bar is a search landmark named "Find", and its count reads the
// current match of the total, the total, no results or searching.
#[test]
fn find_bar_reads_its_count() {
    let mut harness = bar_harness(BarHost {
        query: "bed".to_owned(),
        count: Some(5),
        current: Some(1),
        ..BarHost::default()
    });
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::Search).count(), 1);
    assert!(harness.shows_label("2 of 5"));
    harness.state_mut().current = None;
    harness.run();
    assert!(harness.shows_label("5 matches"));
    harness.state_mut().count = Some(0);
    harness.run();
    assert!(harness.shows_label("No results"));
    harness.state_mut().pending = true;
    harness.run_steps(2);
    assert!(harness.shows_label("Searching…"));
}

// RC-FIND-BAR-1.3: Enter steps forward and Shift+Enter back; the arrows step and are disabled
// without matches.
#[test]
fn find_bar_steps_with_enter_and_the_arrows() {
    let mut harness = bar_harness(BarHost {
        query: "bed".to_owned(),
        count: Some(3),
        current: Some(0),
        ..BarHost::default()
    });
    harness.run();
    focus_find(&mut harness);
    harness.press(Key::Enter).run();
    harness.press_with(Modifiers::SHIFT, Key::Enter).run();
    harness.click(Role::Button, "Next match").run();
    assert_eq!(harness.state().nexts, 2);
    assert_eq!(harness.state().previouses, 1);
    harness.state_mut().count = Some(0);
    harness.run();
    let next = harness.get_by_role_and_label(Role::Button, "Next match");
    assert!(next.accesskit_node().is_disabled());
    focus_find(&mut harness);
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().nexts, 2);
}

/// Enter pressed once, then held for `repeats` more key repeats, with `modifiers`.
fn hold_enter(harness: &mut Harness<'_, BarHost>, modifiers: Modifiers, repeats: usize) {
    for step in 0..=repeats {
        harness.event_modifiers(key_held(Key::Enter, modifiers, step), modifiers);
        harness.run();
    }
}

// RC-FIND-BAR-1.3, RC-FIND-BAR-3.2: a held Enter steps, or replaces, on every repeat, and Enter
// with Control or Command is left to the surface around the bar.
#[test]
fn rc_find_bar_1_3_held_and_chorded_enter() {
    let mut harness = bar_harness(BarHost {
        query: "bed".to_owned(),
        count: Some(3),
        replacement: Some("border".to_owned()),
        ..BarHost::default()
    });
    harness.run();
    focus_find(&mut harness);
    hold_enter(&mut harness, Modifiers::NONE, 2);
    assert_eq!(harness.state().nexts, 3);
    hold_enter(&mut harness, Modifiers::SHIFT, 1);
    assert_eq!(harness.state().previouses, 2);
    for chord in [Modifiers::CTRL, Modifiers::COMMAND] {
        hold_enter(&mut harness, chord, 0);
    }
    assert_eq!((harness.state().nexts, harness.state().previouses), (3, 2));

    harness.click(Role::TextInput, "Replace with").run();
    for chord in [Modifiers::CTRL, Modifiers::COMMAND] {
        hold_enter(&mut harness, chord, 0);
    }
    assert_eq!(harness.state().replaced, Vec::<String>::new());
    hold_enter(&mut harness, Modifiers::NONE, 1);
    assert_eq!(harness.state().replaced, ["border", "border"]);
}

// RC-FIND-BAR-4.1: Escape anywhere in a closable bar closes it before the find box empties.
#[test]
fn find_bar_closes_on_escape() {
    let mut harness = bar_harness(BarHost {
        query: "bed".to_owned(),
        count: Some(1),
        closable: true,
        ..BarHost::default()
    });
    harness.run();
    focus_find(&mut harness);
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().closes, 1);
    assert_eq!(harness.state().query, "bed");
    harness.click(Role::Button, "Close").run();
    assert_eq!(harness.state().closes, 2);
}

// RC-FIND-BAR-3.1, 3.2: Replace and Enter in the replacement replace, Replace all replaces all,
// and a disabled Replace leaves Enter doing nothing.
#[test]
fn find_bar_replaces() {
    let mut harness = bar_harness(BarHost {
        query: "bed".to_owned(),
        count: Some(2),
        replacement: Some("border".to_owned()),
        ..BarHost::default()
    });
    harness.run();
    harness.click(Role::Button, "Replace").run();
    harness.click(Role::Button, "Replace all").run();
    harness.click(Role::TextInput, "Replace with").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().replaced, ["border", "border"]);
    assert_eq!(harness.state().replaced_all, ["border"]);
    harness.state_mut().replace_disabled = true;
    harness.run();
    assert!(harness.is_disabled(Role::Button, "Replace"));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().replaced.len(), 2);
}

// RC-FIND-BAR-2.1, RC-MENU-3.4: the options menu turns options on and off and stays open.
#[test]
fn find_bar_options_stay_open() {
    let mut harness = bar_harness(BarHost {
        options: vec![
            FindOption::new("case", "Match case"),
            FindOption::new("word", "Whole word"),
        ],
        ..BarHost::default()
    });
    harness.run();
    harness.click(Role::Button, "Find options").run();
    harness.click_label("Match case").run();
    assert!(harness.state().selected.contains("case"));
    harness.click_label("Whole word").run();
    assert_eq!(harness.state().selected.len(), 2);
}

// RC-FIND-BAR-4.2: a step button that disables itself as it is pressed hands focus to the box.
#[test]
fn find_bar_moves_focus_off_a_disabled_button() {
    let mut harness = bar_harness(BarHost {
        query: "bed".to_owned(),
        count: Some(1),
        empty_after_next: true,
        ..BarHost::default()
    });
    harness.run();
    focus_find(&mut harness);
    // The find box's clear button, Previous match, then Next match.
    for _ in 0..3 {
        harness.press(Key::Tab).run();
    }
    assert!(harness.has_focus(Role::Button, "Next match"));
    harness.press(Key::Enter).run();
    harness.run();
    assert_eq!(harness.state().nexts, 1);
    assert!(harness.has_focus(Role::SearchInput, "Find"));
}

/// A host of one search pane over a few paragraphs.
struct PaneHost {
    query: String,
    texts: Vec<String>,
    current: Option<String>,
    replacement: String,
    mode: ReplaceMode,
    status: SearchStatus,
    closable: bool,
    max_mounted: usize,
    revealed: Vec<String>,
    closes: u32,
}

impl Default for PaneHost {
    fn default() -> Self {
        Self {
            query: "bed".to_owned(),
            texts: vec![
                "The north bed is shaded.".to_owned(),
                "The south bed gets sun; the bed is warm.".to_owned(),
                "A path runs past the bed.".to_owned(),
            ],
            current: None,
            replacement: "border".to_owned(),
            mode: ReplaceMode::None,
            status: SearchStatus::Ready,
            closable: false,
            max_mounted: 200,
            revealed: Vec::new(),
            closes: 0,
        }
    }
}

impl PaneHost {
    fn results(&self) -> Vec<SearchResult> {
        let mut results = Vec::new();
        if self.query.trim().is_empty() {
            return results;
        }
        for (paragraph, text) in self.texts.iter().enumerate() {
            for (at, found) in text.match_indices(&self.query) {
                results.push(
                    SearchResult::new(
                        format!("{paragraph}-{at}"),
                        text.clone(),
                        at..at + found.len(),
                    )
                    .label(format!("Paragraph {}", paragraph + 1))
                    .replaceable(paragraph != 2),
                );
            }
        }
        results
    }
}

fn pane_harness(host: PaneHost) -> Harness<'static, PaneHost> {
    window_of(egui::vec2(520.0, 700.0), host, |ui, host: &mut PaneHost| {
        let results = host.results();
        let pane = SearchPane::new(&mut host.query, &results, &mut host.current)
            .status(host.status)
            .replace(host.mode, &mut host.replacement)
            .closable(host.closable)
            .max_mounted(host.max_mounted)
            .show(ui);
        host.revealed.extend(pane.current_changed);
        host.closes += u32::from(pane.close);
        if let Some((replacement, key)) = pane.replace
            && let Some((paragraph, at)) = key.split_once('-')
        {
            let paragraph: usize = paragraph.parse().unwrap_or_default();
            let at: usize = at.parse().unwrap_or_default();
            let end = at + host.query.len();
            host.texts[paragraph].replace_range(at..end, &replacement);
        }
    })
}

// RC-SEARCH-PANE-1.1, 3.1, 3.2: the results are options of the "Search results" list box, named
// by label and snippet; a press makes one current and reports it, also when chosen again.
#[test]
fn search_pane_lists_and_chooses_results() {
    let mut harness = pane_harness(PaneHost::default());
    harness.run();
    assert!(harness.shows(Role::Search, "Search"));
    assert!(harness.shows(Role::ListBox, "Search results"));
    let options: Vec<String> = names_of(&harness, Role::ListBoxOption);
    assert_eq!(options.len(), 4);
    assert_eq!(options[0], "Paragraph 1 The north bed is shaded.");
    assert!(harness.shows_label("4 matches"));
    harness
        .click(Role::ListBoxOption, "Paragraph 3 A path runs past the bed.")
        .run();
    assert_eq!(harness.state().current.as_deref(), Some("2-21"));
    assert!(harness.shows_label("4 of 4"));
    harness
        .click(Role::ListBoxOption, "Paragraph 3 A path runs past the bed.")
        .run();
    assert_eq!(harness.state().revealed, ["2-21", "2-21"]);
}

// RC-SEARCH-PANE-2.2, 3.2: stepping wraps at the ends, and Up and Down move between rows that
// Enter makes current.
#[test]
fn search_pane_steps_with_wrapping() {
    let mut harness = pane_harness(PaneHost::default());
    harness.run();
    harness.click(Role::Button, "Previous match").run();
    assert_eq!(harness.state().current.as_deref(), Some("2-21"));
    harness.click(Role::Button, "Next match").run();
    assert_eq!(harness.state().current.as_deref(), Some("0-10"));
    let first = "Paragraph 1 The north bed is shaded.";
    harness.focus(Role::ListBoxOption, first).run();
    assert!(harness.has_focus(Role::ListBoxOption, first));
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().current.as_deref(), Some("1-10"));
}

// RC-SEARCH-PANE-2.1: what the pane shows for no query, a failed and an unavailable search.
#[test]
fn search_pane_shows_its_states() {
    let mut harness = pane_harness(PaneHost {
        query: String::new(),
        ..PaneHost::default()
    });
    harness.run();
    assert!(harness.shows_label("Type to search."));
    harness.state_mut().query = "gravel".to_owned();
    harness.run();
    // The bar's count and the pane's message both read it.
    assert_eq!(harness.query_all_by_label("No results").count(), 2);
    harness.state_mut().status = SearchStatus::Error;
    harness.run();
    assert!(harness.shows_label("The search failed."));
    assert!(harness.query_by_role(Role::Alert).is_some());
    harness.state_mut().status = SearchStatus::Unavailable;
    harness.run();
    assert!(harness.shows_label("Search is unavailable."));
}

// RC-SEARCH-PANE-4.1, 4.2, 3.1: the toggle shows the replace controls; Replace is disabled on a
// result that cannot be replaced, which reads so, and after Replace the next result in its place
// becomes current.
#[test]
fn search_pane_replaces_one_after_another() {
    let mut harness = pane_harness(PaneHost {
        mode: ReplaceMode::Hidable,
        ..PaneHost::default()
    });
    harness.run();
    assert!(!harness.shows_label("Replace with"));
    harness.click(Role::Button, "Toggle replace").run();
    assert!(harness.shows_label("Replace with"));
    harness.click(Role::Button, "Next match").run();
    harness.click(Role::Button, "Replace").run();
    harness.run();
    assert_eq!(harness.state().texts[0], "The north border is shaded.");
    assert_eq!(harness.state().current.as_deref(), Some("1-10"));
    harness
        .click(
            Role::ListBoxOption,
            "Paragraph 3 Can’t be replaced A path runs past the bed.",
        )
        .run();
    assert!(harness.is_disabled(Role::Button, "Replace"));
}

// RC-SEARCH-PANE-3.3: only a page of rows is drawn; Show more turns to the next page.
#[test]
fn search_pane_pages_its_rows() {
    let mut harness = pane_harness(PaneHost {
        max_mounted: 3,
        ..PaneHost::default()
    });
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::ListBoxOption).count(), 3);
    harness.click(Role::Button, "Show 1 more result").run();
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::ListBoxOption).count(), 1);
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Show 3 earlier results")
            .accesskit_node()
            .label()
            .is_some()
    );
    assert!(harness.get_by_role(Role::ListBoxOption).is_focused());
}

// RC-SEARCH-PANE-1.3: Escape keeps the query in a pane that cannot close, and closes one that can.
#[test]
fn search_pane_escape_keeps_or_closes() {
    let mut harness = pane_harness(PaneHost::default());
    harness.run();
    harness.click(Role::SearchInput, "Find").run();
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().query, "bed");
    assert!(harness.has_focus(Role::SearchInput, "Find"));
    harness.state_mut().closable = true;
    harness.run();
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().closes, 1);
}

// RC-FIND-BAR-4.3: `focus_query(true)` focuses the find box and selects its text that frame, and
// `focus_replacement(true)` the replacement, as a caller's Ctrl+F and Ctrl+H do.
#[test]
fn find_bar_focuses_and_selects_on_request() {
    let mut harness = bar_harness(BarHost {
        query: "bed".to_owned(),
        replacement: Some("cot".to_owned()),
        ..BarHost::default()
    });
    harness.run();
    harness.focus_label("Elsewhere").run();
    harness.state_mut().focus_query = true;
    harness.run();
    harness.run();
    assert!(harness.has_focus(Role::SearchInput, "Find"));
    harness
        .input_mut()
        .events
        .push(egui::Event::Text("lamp".to_owned()));
    harness.run();
    assert_eq!(
        harness.state().query,
        "lamp",
        "typing replaces the selected text"
    );
    harness.state_mut().focus_replacement = true;
    harness.run();
    harness.run();
    harness
        .input_mut()
        .events
        .push(egui::Event::Text("rug".to_owned()));
    harness.run();
    assert_eq!(harness.state().replacement.as_deref(), Some("rug"));
    assert_eq!(harness.state().query, "lamp");
}

// RC-FOCUS-1.3, RC-SEARCH-PANE-3.2: the row a key moves to stays in the list's view, and the list
// never flashes back to its top on the way.
#[test]
fn search_pane_keeps_the_row_with_focus_in_view() {
    let results: Vec<SearchResult> = (0..40)
        .map(|at| SearchResult::new(format!("r{at}"), format!("bed {at}"), 0..3))
        .collect();
    let mut harness = window(egui::vec2(400.0, 600.0), move |ui| {
        let mut query = "bed".to_owned();
        let _ = SearchPane::new(&mut query, &results, &mut None)
            .max_height(300.0)
            .show(ui);
    });
    harness.run();
    let row = |harness: &Harness<'_>, at: usize| {
        let name = format!("bed {at}");
        let node = harness.get_by_role_and_label(Role::ListBoxOption, &name);
        (node.rect(), node.is_focused())
    };
    let top = row(&harness, 0).0.top();
    harness.focus(Role::ListBoxOption, "bed 0").run();
    let mut last = top;
    for at in 1..=12 {
        harness.key_press(Key::ArrowDown);
        for _ in 0..40 {
            harness.step();
            let first = row(&harness, 0).0.top();
            assert!(first <= last + 0.5, "row {at}: the list went back up");
            last = first;
        }
        let (rect, focused) = row(&harness, at);
        assert!(focused, "row {at} has focus");
        let view = top - 0.5..=top + 300.5;
        assert!(
            view.contains(&rect.top()) && view.contains(&rect.bottom()),
            "row {at} is out of view, at {rect:?}"
        );
    }
    harness.press(Key::End).run_steps(60);
    let (rect, focused) = row(&harness, 39);
    assert!(focused, "the last row has focus");
    assert!(rect.bottom() <= top + 300.5, "{rect:?}");
}

fn pane_of_width(width: f32) -> Harness<'static, PaneHost> {
    let mut harness = window_of(
        egui::vec2(width, 700.0),
        PaneHost {
            mode: ReplaceMode::Shown,
            ..PaneHost::default()
        },
        |ui, host| {
            let results = host.results();
            let _ = SearchPane::new(&mut host.query, &results, &mut host.current)
                .replace(host.mode, &mut host.replacement)
                .show(ui);
        },
    );
    harness.run_steps(3);
    harness
}

// RC-SEARCH-PANE-1.2: in the pane the find box grows from 128 px with no largest width; in a
// pane 300 px wide or less it takes a line of its own; the replace group takes the line below,
// its box filling what the buttons leave.
#[test]
fn rc_search_pane_1_2_the_find_row_in_the_pane() {
    let wide = pane_of_width(620.0);
    let find = wide.rect_of(Role::SearchInput, "Find");
    let next = wide.rect_of(Role::Button, "Next match");
    assert!(
        find.top() < next.bottom() && find.bottom() > next.top(),
        "one row: {find:?} {next:?}"
    );
    assert!(
        find.width() > 260.0,
        "grows past a bar's largest width: {find:?}"
    );
    let replace = wide.rect_of_label("Replace with");
    let button = wide.rect_of(Role::Button, "Replace");
    assert!(
        replace.top() >= find.bottom() - 0.5,
        "the replace group below the find row"
    );
    assert!(
        replace.top() < button.bottom() && replace.bottom() > button.top(),
        "the box beside its buttons: {replace:?} {button:?}"
    );
    let narrower = pane_of_width(500.0);
    let shrunk = narrower.rect_of_label("Replace with");
    assert!(
        (replace.width() - shrunk.width() - 120.0).abs() < 4.0,
        "the box takes what the buttons leave: {replace:?} {shrunk:?}"
    );

    let narrow = pane_of_width(280.0);
    let find = narrow.rect_of(Role::SearchInput, "Find");
    let next = narrow.rect_of(Role::Button, "Next match");
    assert!(
        next.top() >= find.bottom() - 0.5,
        "the find box on its own line: {find:?} {next:?}"
    );
    assert!(find.width() > 200.0, "and as wide as the pane: {find:?}");
}

// RC-SEARCH-PANE-1.2: the find box shares a row with its buttons only where it gets 128 px.
#[test]
fn the_find_box_wants_128_px_beside_its_buttons() {
    let shares = |width: f32| {
        let options = [FindOption::new("case", "Match case")];
        let results: Vec<SearchResult> = (0..3000)
            .map(|n| SearchResult::new(n.to_string(), "bed", 0..3))
            .collect();
        let mut state = ("bed".to_owned(), Some("2221".to_owned()), BTreeSet::new());
        let mut pane = window(egui::vec2(width, 400.0), move |ui| {
            let _ = SearchPane::new(&mut state.0, &results, &mut state.1)
                .options(&options, &mut state.2)
                .closable(true)
                .max_mounted(5)
                .show(ui);
        });
        pane.run_steps(3);
        let find = pane.rect_of(Role::SearchInput, "Find");
        let last = pane.rect_of(Role::Button, "Close");
        let frame = crate::drawing::painted_rects(&pane.output().shapes)
            .into_iter()
            .map(|drawn| drawn.rect)
            .filter(|drawn| drawn.contains(find.center()) && drawn.height() < 40.0)
            .max_by(|a, b| a.width().total_cmp(&b.width()))
            .expect("the find box's frame");
        (frame.width(), last.top() < find.bottom())
    };
    assert!(!shares(280.0).1);
    let first = (0..70)
        .map(|step| 301.0 + 2.0 * step as f32)
        .find(|width| shares(*width).1)
        .expect("a row of all");
    // In a pane as wide as the first that holds them all, the box has its 128 px and hardly more.
    let found = shares(first).0;
    assert!(
        (127.5..132.0).contains(&found),
        "{found} in a pane of {first}"
    );
}
