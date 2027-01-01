//! The Cargo features: which widget families each one adds, and what the others turn on
//! (specs/FEATURES.md). A user of the crate meets these as the manifests and the crate root
//! declare them, so these tests read those.

use std::collections::BTreeMap;
use std::path::Path;

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The `[features]` table of a manifest: each feature and what it turns on.
fn features(manifest: &str) -> BTreeMap<String, Vec<String>> {
    let mut table = BTreeMap::new();
    let mut inside = false;
    let mut entry = String::new();
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with('[') && !entry.is_empty() {
            entry.push_str(line);
        } else if line.starts_with('[') {
            inside = line == "[features]";
            continue;
        } else if inside {
            entry.push_str(line);
        }
        if inside && entry.contains('=') && entry.ends_with(']') {
            let (name, list) = entry.split_once('=').unwrap_or_default();
            let items = list
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .split(',')
                .map(|item| item.trim().trim_matches('"').to_owned())
                .filter(|item| !item.is_empty())
                .collect();
            table.insert(name.trim().to_owned(), items);
            entry.clear();
        }
    }
    table
}

/// Each module of the crate root and the `cfg` it stands behind, if any.
fn modules() -> BTreeMap<String, Option<String>> {
    let mut found = BTreeMap::new();
    let mut gate = None;
    for line in read("src/lib.rs").lines() {
        if let Some(cfg) = line
            .strip_prefix("#[cfg(")
            .and_then(|rest| rest.strip_suffix(")]"))
        {
            gate = Some(cfg.to_owned());
            continue;
        }
        let name = line
            .strip_prefix("pub mod ")
            .or_else(|| line.strip_prefix("mod "))
            .and_then(|rest| rest.strip_suffix(';'));
        if let Some(name) = name {
            found.insert(name.to_owned(), gate.take());
        } else if !line.starts_with('#') {
            gate = None;
        }
    }
    found
}

/// Asserts that every module stands behind exactly `feature`.
fn assert_behind(feature: &str, names: &[&str]) {
    let modules = modules();
    let gate = format!("feature = \"{feature}\"");
    for name in names {
        assert_eq!(
            modules.get(*name),
            Some(&Some(gate.clone())),
            "{name} is not behind {feature}"
        );
    }
}

// RC-FEATURES-1.1: without default features the actions, fields, forms, layouts, navigation,
// display pieces, overlays, lists, trees and the emoji picker are there; a family behind a
// feature is not.
#[test]
fn the_core_families_need_no_feature() {
    let modules = modules();
    for name in [
        "button",
        "menu",
        "select_field",
        "text_field",
        "form",
        "layout",
        "navigation_menu",
        "tabs",
        "content",
        "overlay",
        "list_view",
        "tree",
        "emoji_picker",
        "date_time_field",
    ] {
        assert_eq!(
            modules.get(name),
            Some(&None),
            "{name} stands behind a feature"
        );
    }
    assert!(
        modules
            .values()
            .flatten()
            .all(|gate| gate.contains("feature = ")),
        "a module stands behind something other than a feature"
    );
}

// RC-FEATURES-1.2: `charts` adds the charts.
#[test]
fn charts_add_the_charts() {
    assert_behind("charts", &["chart"]);
}

// RC-FEATURES-1.3: `data-views` adds the table, pivot table, timeline, calendar view, board,
// dashboard grid, filter bar, condition builder, facet and transfer lists, relation matrix and
// columns and the time zone field.
#[test]
fn data_views_add_the_data_views() {
    assert_behind(
        "data-views",
        &[
            "table",
            "pivot_table",
            "timeline",
            "calendar_view",
            "board",
            "dashboard_grid",
            "filter_bar",
            "condition_builder",
            "facet_list",
            "transfer_list",
            "relation_matrix",
            "relation_columns",
            "time_zone_field",
        ],
    );
}

// RC-FEATURES-1.4: `canvas` adds the diagram canvas, state machine views, annotation layer, image
// hotspots and signature pad; the layered graph layout is there without it.
#[test]
fn canvas_adds_the_canvases() {
    assert_behind(
        "canvas",
        &[
            "diagram_canvas",
            "state_machine_view",
            "annotation_layer",
            "image_hotspots",
            "signature_pad",
        ],
    );
    assert_eq!(modules().get("layered_layout"), Some(&None));
}

// RC-FEATURES-1.5 to 1.10: `compare`, `codes`, `code`, `math`, `rich-text` and `pdf` add their
// widgets; the completion list is there without `code`.
#[test]
fn each_family_feature_adds_its_widgets() {
    assert_behind(
        "compare",
        &[
            "diff",
            "text_diff",
            "tree_compare",
            "merge_view",
            "redline_compare",
        ],
    );
    assert_behind("codes", &["qr_code", "barcode"]);
    assert_behind(
        "code",
        &["code_block", "code_editor", "json", "expression_field"],
    );
    assert_eq!(modules().get("completion_list"), Some(&None));
    assert_behind("math", &["math_preview"]);
    assert_behind("rich-text", &["rich_text"]);
    assert_behind("pdf", &["pdf_viewer"]);
}

// RC-FEATURES-1.11: `conversation` turns `code` and `compare` on and adds Markdown, the chat
// family, the comment thread, the composers, the message reference and scroller; the plain bubble
// is there without it, and math in comments needs `math` too.
#[test]
fn conversation_adds_the_conversation_family() {
    let table = features(&read("Cargo.toml"));
    let conversation = table.get("conversation").cloned().unwrap_or_default();
    assert!(
        conversation.contains(&"code".to_owned()),
        "{conversation:?}"
    );
    assert!(
        conversation.contains(&"compare".to_owned()),
        "{conversation:?}"
    );
    assert_behind(
        "conversation",
        &[
            "markdown",
            "chat",
            "chat_list",
            "chat_transcript",
            "comment_thread",
            "comment_composer",
            "message_composer",
            "message_reference",
            "message_scroller",
        ],
    );
    let modules = modules();
    assert_eq!(modules.get("conversation"), Some(&None));
    assert_eq!(
        modules.get("comment_math"),
        Some(&Some(
            "all(feature = \"conversation\", feature = \"math\")".to_owned()
        ))
    );
}

// RC-FEATURES-2.1 to 2.5: the font, emoji, time zone and persistence features turn on what
// draws, bundles or keeps those.
#[test]
fn the_font_emoji_zone_and_persistence_features() {
    let table = features(&read("Cargo.toml"));
    let turns_on = |feature: &str, what: &str| {
        let list = table.get(feature).cloned().unwrap_or_default();
        assert!(
            list.iter().any(|item| item == what),
            "{feature} does not turn {what} on: {list:?}"
        );
    };
    turns_on("geist", "rusty-theme/geist");
    turns_on("fallback-fonts", "rusty-theme/fallback-fonts");
    // RC-FEATURES-1.8
    turns_on("math", "rusty-theme/math");
    turns_on("monochrome-emoji", "egui/monochrome_emoji_fonts");
    turns_on("color-emoji", "dep:twemoji-assets");
    turns_on("system-emoji", "dep:fontdb");
    turns_on("time-zones", "jiff?/tzdb-bundle-always");
    turns_on("system-time-zones", "jiff?/tzdb-zoneinfo");
    turns_on("persistence", "egui/persistence");
    // RC-FEATURES-1.10
    turns_on("pdf-cmaps", "pdf");
    turns_on("pdf-cmaps", "hayro/embed-cmaps");
}

// RC-FEATURES-3.1, 3.2: the defaults are the text fonts alone, and `full` is every feature but
// `persistence` and `system-time-zones`.
#[test]
fn the_defaults_and_full() {
    let table = features(&read("Cargo.toml"));
    assert_eq!(
        table.get("default"),
        Some(&vec!["geist".to_owned(), "fallback-fonts".to_owned()])
    );
    let full = table.get("full").cloned().unwrap_or_default();
    let mut every: Vec<&String> = table
        .keys()
        .filter(|name| {
            !["default", "full", "persistence", "system-time-zones"].contains(&name.as_str())
        })
        .collect();
    every.sort();
    let mut listed: Vec<&String> = full.iter().collect();
    listed.sort();
    assert_eq!(listed, every);
}

// RC-FEATURES-3.3, 3.4: the theme's defaults are its two text fonts; the labs' `a11y` is off by
// default.
#[test]
fn the_theme_and_lab_features() {
    let theme = features(&read("../theme/Cargo.toml"));
    assert_eq!(
        theme.get("default"),
        Some(&vec!["geist".to_owned(), "fallback-fonts".to_owned()])
    );
    assert!(theme.contains_key("math"), "{theme:?}");
    let labs = features(&read("../../labs/Cargo.toml"));
    assert!(labs.contains_key("a11y"), "{labs:?}");
    assert!(
        labs.get("default")
            .is_none_or(|default| !default.contains(&"a11y".to_owned())),
        "{labs:?}"
    );
}

// RC-FEATURES-2.6: `picture-loader` adds the picture loader and is part of `full`.
#[test]
fn the_picture_loader_is_a_feature_of_full() {
    assert_behind("picture-loader", &["picture_loader"]);
    let table = features(&read("Cargo.toml"));
    let full = table.get("full").cloned().unwrap_or_default();
    assert!(full.iter().any(|feature| feature == "picture-loader"));
}

// RC-FEATURES-2.7: `picture-formats` brings the picture loader and is part of `full`.
#[test]
fn more_picture_formats_bring_the_loader() {
    let table = features(&read("Cargo.toml"));
    for feature in ["full", "picture-formats"] {
        let brings = table.get(feature).cloned().unwrap_or_default();
        assert!(brings.contains(&"picture-loader".to_owned()), "{feature}");
    }
    let full = table.get("full").cloned().unwrap_or_default();
    assert!(full.contains(&"picture-formats".to_owned()));
}
