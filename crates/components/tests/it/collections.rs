//! Behaviour of text matches, pagination, load more, segmented bars, prose tables and images,
//! driven through their accessibility tree.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Image, ImageStatus, LoadMore, MAX_MATCH_TERMS, MatchOptions, PageItem, Pagination, ProseColumn,
    ProseRow, ProseTable, Segment, SegmentedBar, TextMatch, TextMatchQuery, find_term_ranges,
    format_count, format_share, load_more_text, normalize_match_text, pagination_items,
    segment_shares, split_match_terms, text_matches_terms, with_text_match,
};

const NO_HITS: [(String, usize); 0] = [];

fn ranges(text: &str, query: &str, options: MatchOptions) -> Vec<(String, usize)> {
    find_term_ranges(text, &split_match_terms(query, options), options)
        .into_iter()
        .map(|hit| (text[hit.range].to_owned(), hit.term))
        .collect()
}

// RC-TEXT-MATCH-1.1: case, composition, final sigma and separators fold.
#[test]
fn match_text_folds() {
    let plain = MatchOptions::default();
    assert_eq!(
        normalize_match_text("Line-height/Size_x", plain),
        "line height size x"
    );
    assert_eq!(
        normalize_match_text("ΟΔΟΣ", plain),
        normalize_match_text("οδος", plain)
    );
    assert_eq!(normalize_match_text("cafe\u{301}", plain), "café");
    assert_eq!(
        split_match_terms(" Line height  LINE ", plain),
        ["line", "height"]
    );
}

// RC-TEXT-MATCH-1.2: hits advance past each other and touching hits merge under the first term.
#[test]
fn term_ranges_advance_and_merge() {
    let plain = MatchOptions::default();
    assert_eq!(ranges("aaa", "aa", plain), [("aa".to_owned(), 0)]);
    assert_eq!(
        ranges("Line-height", "line height", plain),
        [("Line".to_owned(), 0), ("height".to_owned(), 1)]
    );
    assert_eq!(
        ranges("open the door", "door open", plain),
        [("open".to_owned(), 1), ("door".to_owned(), 0)]
    );
    assert_eq!(ranges("anything", "", plain), NO_HITS);
    let no_terms: &[&str] = &[];
    assert!(text_matches_terms("anything", no_terms, plain));
    assert!(!text_matches_terms("anything", &[""], plain));
    assert!(text_matches_terms(
        "Line height",
        &["height", "line"],
        plain
    ));
    assert!(!text_matches_terms(
        "Line height",
        &["height", "width"],
        plain
    ));
}

// RC-TEXT-MATCH-1.3: with word matching, terms start words, and short terms end them.
#[test]
fn word_matching() {
    let words = MatchOptions {
        match_words: true,
        ..MatchOptions::default()
    };
    assert_eq!(
        ranges("to top separator", "to", words),
        [("to".to_owned(), 0)]
    );
    assert_eq!(ranges("Favorites", "fav", words), [("Fav".to_owned(), 0)]);
    assert_eq!(ranges("prefavor", "fav", words), NO_HITS);
}

// RC-TEXT-MATCH-1.4: accents count unless ignored; a match never stops inside a letter's marks.
#[test]
fn accents() {
    let plain = MatchOptions::default();
    let loose = MatchOptions {
        ignore_accents: true,
        ..MatchOptions::default()
    };
    assert_eq!(ranges("Café", "cafe", plain), NO_HITS);
    assert_eq!(
        ranges("cafe\u{301}", "café", plain),
        [("cafe\u{301}".to_owned(), 0)]
    );
    assert_eq!(ranges("Café", "cafe", loose), [("Café".to_owned(), 0)]);
    assert_eq!(ranges("résumé", "resume", loose).len(), 1);
    assert_eq!(ranges("ISPARTA", "ısparta", loose).len(), 1);
    assert_eq!(ranges("q\u{301}x", "q", plain), NO_HITS);
}

// RC-TEXT-MATCH-1.5: distinct terms once, at most 64.
#[test]
fn bounded_terms() {
    let plain = MatchOptions::default();
    let query = (0..100)
        .map(|n| format!("w{n} w{n}"))
        .collect::<Vec<_>>()
        .join(" ");
    let terms = split_match_terms(&query, plain);
    assert_eq!(terms.len(), MAX_MATCH_TERMS);
    assert_eq!(terms[1], "w1");
}

// RC-TEXT-MATCH-2.1, RC-TEXT-MATCH-2.4: marks only split the text; the label reads the same.
#[test]
fn text_match_keeps_the_label() {
    let mut harness = Harness::new_ui(|ui| {
        with_text_match(ui, &TextMatchQuery::new("line"), |ui| {
            ui.add(TextMatch::new("Line height"));
        });
        ui.add(TextMatch::new("Plain line"));
    });
    harness.run();
    harness.get_by_role_and_label(Role::Label, "Line height");
    harness.get_by_role_and_label(Role::Label, "Plain line");
    assert!(TextMatchQuery::new("line").matches("Line height"));
    assert!(TextMatchQuery::new("").matches("anything"));
}

// RC-PAGINATION-1.4: up to seven pages all show; past that seven entries with gaps.
#[test]
fn page_lists() {
    use PageItem::{Gap, Page};
    assert_eq!(
        pagination_items(2, 5),
        (1..=5).map(Page).collect::<Vec<_>>()
    );
    assert_eq!(
        pagination_items(1, 20),
        [Page(1), Page(2), Page(3), Page(4), Page(5), Gap, Page(20)]
    );
    assert_eq!(
        pagination_items(10, 20),
        [Page(1), Gap, Page(9), Page(10), Page(11), Gap, Page(20)]
    );
    assert_eq!(
        pagination_items(99, 20),
        [
            Page(1),
            Gap,
            Page(16),
            Page(17),
            Page(18),
            Page(19),
            Page(20)
        ]
    );
    assert_eq!(pagination_items(1, 0), [Page(1)]);
}

// RC-PAGINATION-1.1 to RC-PAGINATION-1.3: a named navigation with previous, pages and next;
// previous is disabled on the first page; pressing pages moves.
#[test]
fn pagination_moves_between_pages() {
    let mut harness = Harness::new_ui_state(
        |ui, page: &mut usize| {
            Pagination::new(page, 12).label("Results pages").show(ui);
        },
        1_usize,
    );
    harness.run();
    harness.get_by_role_and_label(Role::Navigation, "Results pages");
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Previous page")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::Button, "Next page")
        .click();
    harness.run();
    assert_eq!(*harness.state(), 2);
    harness
        .get_by_role_and_label(Role::Button, "Page 5")
        .click();
    harness.run();
    assert_eq!(*harness.state(), 5);
    harness.get_by_role_and_label(Role::Button, "Page 12");
}

#[derive(Default)]
struct Loads {
    count: usize,
    pending: bool,
}

// RC-LOAD-MORE-1.1 to RC-LOAD-MORE-1.4: the text carries the count, the name the collection, a
// press loads, and a pending control refuses presses.
#[test]
fn load_more_loads_on_press() {
    assert_eq!(
        load_more_text("Load more", Some(0)),
        "Load more (0 remaining)"
    );
    let mut harness = Harness::new_ui_state(
        |ui, loads: &mut Loads| {
            let response = LoadMore::new("messages")
                .remaining(12)
                .item_label(" messages ")
                .pending(loads.pending)
                .show(ui);
            if response.load {
                loads.count += 1;
            }
        },
        Loads::default(),
    );
    harness.run();
    let name = "Load more (12 remaining) messages";
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run();
    assert_eq!(harness.state().count, 1);
    harness.state_mut().pending = true;
    // A pending control spins, so it never settles: step instead of run.
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, name).click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().count,
        1,
        "a pending control refuses presses"
    );
}

// RC-LOAD-MORE-1.7: with auto load, the control loads as it comes into reach, and stops when a
// page adds nothing.
#[test]
fn load_more_loads_in_view_until_no_progress() {
    let mut harness = Harness::new_ui_state(
        |ui, loads: &mut Loads| {
            if LoadMore::new("auto").auto_load(true).show(ui).load {
                loads.count += 1;
            }
        },
        Loads::default(),
    );
    harness.run_steps(6);
    assert_eq!(harness.state().count, 1, "nothing new arrived, so it stops");
}

// RC-SEGMENTED-BAR-1.2, RC-SEGMENTED-BAR-1.4: shares of the whole, with a larger total leaving
// room; invalid values count as 0.
#[test]
fn segment_shares_of_the_whole() {
    let (whole, shares) = segment_shares(&[24.0, 3.0, 3.0], None);
    assert!((whole - 30.0).abs() < f64::EPSILON);
    assert_eq!(format_share(shares[0]), "80%");
    let (whole, shares) = segment_shares(&[40.0, f64::NAN, -2.0], Some(100.0));
    assert!((whole - 100.0).abs() < f64::EPSILON);
    assert_eq!(
        shares
            .iter()
            .map(|share| format_share(*share))
            .collect::<Vec<_>>(),
        ["40%", "0%", "0%"]
    );
    assert_eq!(format_share(1.0 / 3.0), "33.3%");
    assert_eq!(format_count(12_345.5), "12,345.5");
    let (_, empty) = segment_shares(&[0.0], None);
    assert_eq!(empty, [0.0]);
}

// RC-SEGMENTED-BAR-2.1: a named group whose list reads every segment, shown or not.
#[test]
fn segmented_bar_reads_its_segments() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            SegmentedBar::new([
                Segment::new("Passed", 24.0),
                Segment::new("Failed", 3.0),
                Segment::new("Skipped", 3.0),
            ])
            .label("Checks"),
        );
    });
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Checks");
    harness.get_by_role_and_label(Role::ListItem, "Passed 24 80%");
    harness.get_by_role_and_label(Role::ListItem, "Skipped 3 10%");
}

// RC-PROSE-TABLE-1.1 to RC-PROSE-TABLE-2.3: headings, padded rows, row headers and a caption.
#[test]
fn prose_table_keeps_table_semantics() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            ProseTable::new([
                ProseColumn::new("Planet").row_header(true),
                ProseColumn::new("Moons"),
                ProseColumn::new("Notes"),
            ])
            .caption("Outer planets")
            .row(ProseRow::new(["Jupiter", "95", "Largest"]))
            .row(ProseRow::new(["Saturn", "146"]))
            .footer(ProseRow::new(["Total", "241"])),
        );
    });
    harness.run();
    harness.get_by_role_and_label(Role::Table, "Outer planets");
    assert_eq!(harness.query_all_by_role(Role::Row).count(), 4);
    harness.get_by_role_and_label(Role::ColumnHeader, "Moons");
    harness.get_by_role_and_label(Role::RowHeader, "Saturn");
    harness.get_by_role_and_label(Role::Cell, "146");
    assert_eq!(
        harness.query_all_by_role(Role::Cell).count(),
        6,
        "short rows are padded"
    );
}

// RC-PROSE-TABLE-1.5: in a frame that clips at its width, as a Markdown table's scroll area does,
// every border, the outer right and bottom ones included, is drawn inside the clip.
#[test]
fn prose_table_borders_stay_inside_a_clipping_frame() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 240.0))
        .build_ui(|ui| {
            egui::ScrollArea::horizontal()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        ProseTable::new([ProseColumn::new("Pad"), ProseColumn::new("Net")])
                            .row(ProseRow::new(["left column", "SDA"]))
                            .row(ProseRow::new(["right column", "+3V3"])),
                    );
                });
        });
    harness.run();
    let mut strokes = 0;
    for clipped in &harness.output().shapes {
        if let egui::Shape::Rect(rect) = &clipped.shape
            && rect.stroke.width > 0.0
        {
            strokes += 1;
            let outer = rect.rect.expand(rect.stroke.width / 2.0);
            assert!(
                clipped.clip_rect.contains_rect(outer),
                "border {outer:?} reaches past the clip {:?}",
                clipped.clip_rect
            );
        }
    }
    assert_eq!(strokes, 6, "every cell draws its border");
}

#[derive(Default)]
struct Shown {
    status: Option<ImageStatus>,
}

// RC-IMAGE-2.3 to RC-IMAGE-2.5: an unreadable source and backup end in the fallback, named by
// alt, with a retry.
#[test]
fn image_falls_back_when_every_source_fails() {
    let mut harness = Harness::new_ui_state(
        |ui, shown: &mut Shown| {
            let response = Image::new("photo", "nowhere://photo.png", "A lighthouse at dusk")
                .fallback_source("nowhere://backup.png")
                .fallback("No picture")
                .show_retry(true)
                .show(ui);
            shown.status = Some(response.status);
        },
        Shown::default(),
    );
    harness.run();
    assert_eq!(harness.state().status, Some(ImageStatus::Error));
    harness.get_by_role_and_label(Role::Image, "A lighthouse at dusk");
    harness.get_by_role_and_label(Role::Button, "Reload image");
}

// RC-IMAGE-1.2, RC-IMAGE-1.3: a loaded image is named by alt; an empty alt is decorative.
#[test]
fn image_loads_from_a_texture() {
    let mut harness = Harness::new_ui_state(
        |ui, shown: &mut Shown| {
            let texture = ui.ctx().load_texture(
                "square",
                egui::ColorImage::filled([4, 4], egui::Color32::GRAY),
                egui::TextureOptions::default(),
            );
            let source =
                egui::ImageSource::Texture((texture.id(), texture.resolution_vec2()).into());
            shown.status = Some(
                Image::new("a", source.clone(), "A gray square")
                    .show(ui)
                    .status,
            );
            Image::new("b", source, "").show(ui);
        },
        Shown::default(),
    );
    harness.run();
    assert_eq!(harness.state().status, Some(ImageStatus::Loaded));
    harness.get_by_role_and_label(Role::Image, "A gray square");
    assert_eq!(harness.query_all_by_role(Role::Image).count(), 1);
}

// RC-PAGINATION-1.6: in a column narrower than its buttons, the pagination wraps.
#[test]
fn pagination_wraps_in_a_narrow_column() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(240.0, 200.0))
        .build_ui_state(
            |ui, (page, room): &mut (usize, f32)| {
                Pagination::new(page, 20).show(ui);
                *room = ui.available_width();
            },
            (10, 0.0),
        );
    harness.run();
    assert!(harness.state().1 < 240.0, "{}", harness.state().1);
    let next = harness.get_by_role_and_label(Role::Button, "Next page");
    let previous = harness.get_by_role_and_label(Role::Button, "Previous page");
    assert!(next.rect().max.x <= 240.0, "{:?}", next.rect());
    let gap = next.rect().min.y - previous.rect().max.y;
    assert!((gap - 2.0).abs() < 0.6, "the lines are 2 apart: {gap}");
}

// RC-PROSE-TABLE-1.6: a long table draws the rows and columns in view, and scrolling brings the
// others at their own place.
#[test]
fn a_long_prose_table_draws_what_is_in_view() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .build_ui_state(
            |ui, offset: &mut f32| {
                egui::ScrollArea::vertical()
                    .vertical_scroll_offset(*offset)
                    .show(ui, |ui| {
                        let columns = ["First", "Second", "Third"].map(ProseColumn::new);
                        let rows = (0..2_000).map(|row| {
                            ProseRow::new([format!("row {row}"), "b".to_owned(), "c".to_owned()])
                        });
                        ui.add(ProseTable::new(columns).rows(rows));
                        ui.label("after");
                    });
            },
            0.0,
        );
    harness.run();
    let cells = harness.query_all_by_role(Role::Cell).count();
    assert!((3..100).contains(&cells), "{cells} cells");
    let first = harness.get_by_label("row 0").rect();
    let step = harness.get_by_label("row 1").rect().top() - first.top();
    *harness.state_mut() = step * 1_000.0;
    harness.run();
    let shown = harness.get_by_label("row 1000").rect();
    assert!(
        (shown.top() - first.top()).abs() < 1.0,
        "{shown:?} {first:?}"
    );
    assert!(harness.query_by_label("row 0").is_none());
}

// RC-IMAGE-1.6: a loaded picture fades in once, not again when it is scrolled back into view.
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn a_picture_scrolled_back_into_view_is_there_at_once() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(300.0, 200.0))
        .build_ui_state(
            |ui, (offset, texture): &mut (f32, Option<egui::TextureHandle>)| {
                let texture = texture.get_or_insert_with(|| {
                    ui.ctx().load_texture(
                        "square",
                        egui::ColorImage::filled([4, 4], egui::Color32::GRAY),
                        egui::TextureOptions::default(),
                    )
                });
                let source =
                    egui::ImageSource::Texture((texture.id(), texture.resolution_vec2()).into());
                egui::ScrollArea::vertical()
                    .vertical_scroll_offset(*offset)
                    .show(ui, |ui| {
                        Image::new("a", source, "A gray square")
                            .size(egui::vec2(100.0, 100.0))
                            .show(ui);
                        ui.add_space(2000.0);
                    });
            },
            (0.0, None),
        );
    // `egui_kittest` turns motion off; this turns it back on.
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.1);
    // How opaque the picture is, if it is drawn.
    let alpha = |harness: &Harness<'_, (f32, Option<egui::TextureHandle>)>| {
        let texture = harness.state().1.as_ref()?.id();
        let mut shapes: Vec<&egui::Shape> = harness
            .output()
            .shapes
            .iter()
            .map(|clipped| &clipped.shape)
            .collect();
        while let Some(shape) = shapes.pop() {
            match shape {
                egui::Shape::Vec(inner) => shapes.extend(inner),
                egui::Shape::Rect(rect) if shape.texture_id() == texture => {
                    return Some(rect.fill.a());
                }
                _ => {}
            }
        }
        None
    };
    harness.run_steps(60);
    assert_eq!(alpha(&harness), Some(255));
    harness.state_mut().0 = 1000.0;
    harness.run_steps(10);
    assert_eq!(alpha(&harness), None);
    harness.state_mut().0 = 0.0;
    harness.step();
    assert_eq!(alpha(&harness), Some(255));
}

// RC-PAGINATION-1.4: the largest page count lists its last pages.
#[test]
fn pagination_reaches_the_largest_page_count() {
    use PageItem::{Gap, Page};
    let last = usize::MAX;
    assert_eq!(
        pagination_items(last, last),
        [
            Page(1),
            Gap,
            Page(last - 4),
            Page(last - 3),
            Page(last - 2),
            Page(last - 1),
            Page(last)
        ]
    );
}

// RC-PROSE-TABLE-1.2, RC-PROSE-TABLE-1.3, RC-PROSE-TABLE-2.6: a short row is padded with empty
// cells, `name` names a table with no caption, and the current row is marked.
#[test]
fn prose_table_pads_rows_takes_a_name_and_marks_the_current_row() {
    let harness = Harness::new_ui(|ui| {
        ui.add(
            ProseTable::new([ProseColumn::new("Planet"), ProseColumn::new("Moons")])
                .name("Planets")
                .row(ProseRow::new(["Jupiter", "95"]))
                .row(ProseRow::new(["Mercury"]).current(true)),
        );
    });
    harness.get_by_role_and_label(Role::Table, "Planets");
    let rows: Vec<_> = harness.query_all_by_role(Role::Row).collect();
    assert_eq!(rows.len(), 3, "the heading row and two rows");
    let cells = |row: &egui_kittest::Node<'_>| {
        row.query_all_by_role(Role::Cell)
            .map(|cell| cell.accesskit_node().label().unwrap_or_default())
            .collect::<Vec<_>>()
    };
    assert_eq!(cells(&rows[2]), ["Mercury", ""]);
    assert!(
        rows[2]
            .accesskit_node()
            .data()
            .aria_current()
            .is_some_and(|current| current != egui::accesskit::AriaCurrent::False)
    );
    assert!(rows[1].accesskit_node().data().aria_current().is_none());
}

// RC-SEGMENTED-BAR-1.5, RC-SEGMENTED-BAR-2.2: the total reads "N total" in the bar's format, can
// be hidden, and the bar takes no focus.
#[test]
fn segmented_bar_total_and_no_focus() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            SegmentedBar::new([Segment::new("Passed", 24.0), Segment::new("Failed", 6.0)])
                .label("Checks")
                .format(|value| format!("{value:.1}")),
        );
        ui.add(
            SegmentedBar::new([Segment::new("Read", 2.0)])
                .label("Pages")
                .show_total(false),
        );
        let _after = ui.button("After");
    });
    harness.run();
    let painted = |text: &str| {
        harness.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.text() == text)
        })
    };
    assert!(painted("30.0 total"));
    assert!(!painted("2.0 total"));
    harness.get_by_role_and_label(Role::ListItem, "Passed 24.0 80%");
    harness.key_press(egui::Key::Tab);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "After")
            .accesskit_node()
            .is_focused()
    );
}

// RC-PAGINATION-1.5, RC-LOAD-MORE-1.5: disabled, every page button and the load control are
// disabled and do nothing.
#[test]
fn disabled_pagination_and_load_more_do_nothing() {
    let mut harness = Harness::new_ui_state(
        |ui, (page, loads): &mut (usize, u32)| {
            Pagination::new(page, 5).enabled(false).show(ui);
            if LoadMore::new("messages").enabled(false).show(ui).load {
                *loads += 1;
            }
        },
        (2_usize, 0),
    );
    harness.run();
    let buttons: Vec<_> = harness.query_all_by_role(Role::Button).collect();
    assert!(
        buttons.len() >= 7,
        "previous, five pages, next and load more"
    );
    assert!(
        buttons
            .iter()
            .all(|button| button.accesskit_node().is_disabled())
    );
    harness
        .get_by_role_and_label(Role::Button, "Page 4")
        .click();
    harness.run();
    harness.get_by_label("Load more").click();
    harness.run();
    assert_eq!(*harness.state(), (2, 0));
}

/// The text the frame painted, with its color and box.
fn painted_boxes<S>(harness: &Harness<'_, S>) -> Vec<(String, egui::Color32, egui::Rect)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Text(text) = &clipped.shape {
                let color = text
                    .galley
                    .job
                    .sections
                    .first()
                    .map(|section| section.format.color)
                    .filter(|color| *color != egui::Color32::PLACEHOLDER)
                    .unwrap_or(text.fallback_color);
                let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                Some((text.galley.text().to_owned(), color, rect))
            } else {
                None
            }
        })
        .collect()
}

fn planets(ui: &mut egui::Ui) {
    ui.add(
        ProseTable::new([
            ProseColumn::new("Planet"),
            ProseColumn::new("Moons").align(rusty_components::ColumnAlign::End),
            ProseColumn::new("Notes").align(rusty_components::ColumnAlign::Center),
        ])
        .caption("Outer planets")
        .row(ProseRow::new(["Jupiter", "95", "The largest of them all"]))
        .row(ProseRow::new(["Saturn", "146", "Rings"]))
        .footer(ProseRow::new(["Total", "241", ""])),
    );
}

// RC-PROSE-TABLE-2.1: the caption draws muted over the table, 4 px above it.
#[test]
fn prose_table_caption_sits_above() {
    let mut harness = Harness::new_ui(planets);
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let heading = harness
        .get_by_role_and_label(Role::ColumnHeader, "Planet")
        .rect();
    let caption = painted_boxes(&harness)
        .into_iter()
        .find(|(text, _, _)| text == "Outer planets");
    assert!(
        caption
            .as_ref()
            .is_some_and(|(_, color, rect)| *color == theme.muted()
                && (heading.top() - rect.bottom() - 4.0).abs() < 1.5),
        "{caption:?} {heading:?}"
    );
}

// RC-PROSE-TABLE-2.2: footer rows follow the body under a 2 px rule.
#[test]
fn prose_table_footer_follows_the_body() {
    let mut harness = Harness::new_ui(planets);
    harness.run();
    let saturn = harness.get_by_role_and_label(Role::Cell, "Saturn").rect();
    let total = harness.get_by_role_and_label(Role::Cell, "Total").rect();
    assert!(total.top() >= saturn.bottom() - 0.5, "{saturn:?} {total:?}");
    let thick = harness.output().shapes.iter().any(|clipped| {
        let line = matches!(&clipped.shape, egui::Shape::LineSegment { points, stroke }
            if (stroke.width - 2.0).abs() < 0.01 && (points[0].y - total.top()).abs() < 2.0);
        let bar = matches!(&clipped.shape, egui::Shape::Rect(rect)
            if (rect.rect.height() - 2.0).abs() < 0.01
                && (rect.rect.center().y - total.top()).abs() < 2.0);
        line || bar
    });
    assert!(thick, "a 2 px rule over the footer");
}

// RC-PROSE-TABLE-2.4: a column's alignment aligns its heading and cells.
#[test]
fn prose_table_columns_align() {
    let mut harness = Harness::new_ui(planets);
    harness.run();
    let text = painted_boxes(&harness);
    let placed = |word: &str| {
        text.iter()
            .find(|(painted, _, _)| painted == word)
            .map_or(egui::Rect::NOTHING, |(_, _, rect)| *rect)
    };
    let cell = |label: &str| harness.get_by_role_and_label(Role::Cell, label).rect();
    let moons = cell("146");
    assert!(
        (moons.right() - placed("146").right() - 8.0).abs() < 1.0,
        "end aligned"
    );
    let notes = cell("Rings");
    assert!(
        (notes.center().x - placed("Rings").center().x).abs() < 1.0,
        "centred"
    );
    let planet = cell("Saturn");
    assert!(
        (placed("Saturn").left() - planet.left() - 8.0).abs() < 1.0,
        "start aligned"
    );
}

// RC-PROSE-TABLE-1.4: a column with longer content takes more of the width.
#[test]
fn prose_table_columns_share_by_content() {
    let mut harness = Harness::new_ui(|ui| {
        ui.set_width(500.0);
        planets(ui);
    });
    harness.run();
    let width = |label: &str| {
        harness
            .get_by_role_and_label(Role::ColumnHeader, label)
            .rect()
            .width()
    };
    assert!(
        width("Notes") > width("Moons"),
        "{} {}",
        width("Notes"),
        width("Moons")
    );
}

/// A table whose heading sticks, of three rows.
fn sticky_table(ui: &mut egui::Ui) {
    ui.add(
        ProseTable::new([ProseColumn::new("Pad"), ProseColumn::new("Net")])
            .sticky_header(true)
            .rows((0..3).map(|row| ProseRow::new([format!("a{row}"), format!("b{row}")]))),
    );
}

/// The place in the paint list and the rectangle of each text that reads `text`.
fn painted(harness: &Harness<'_>, text: &str) -> Vec<(usize, egui::Rect)> {
    let shapes = harness.output().shapes.iter().enumerate();
    shapes
        .filter_map(|(at, clipped)| {
            let egui::Shape::Text(drawn) = &clipped.shape else {
                return None;
            };
            let place = egui::Rect::from_min_size(drawn.pos, drawn.galley.size());
            (drawn.galley.text() == text).then_some((at, place))
        })
        .collect()
}

// RC-PROSE-TABLE-2.5: a sticky heading draws on the table's own layer: over a dialog's surface,
// under a window that covers the table, and scaled with a zoomed scene.
#[test]
fn a_sticky_heading_stays_on_its_tables_layer() {
    let mut dialog = Harness::new_ui(|ui| {
        rusty_components::Dialog::new("d")
            .title("Pads")
            .show(ui.ctx(), &mut true, |ui, _| sticky_table(ui));
    });
    dialog.run();
    let (heading, _) = painted(&dialog, "Pad")[0];
    let (title, _) = painted(&dialog, "Pads")[0];
    let (row, _) = painted(&dialog, "a0")[0];
    assert!(
        heading > title && heading > row,
        "over the dialog's surface"
    );

    let mut covered = Harness::new_ui(|ui| {
        sticky_table(ui);
        egui::Window::new("Over")
            .fixed_pos(egui::pos2(0.0, 0.0))
            .show(ui.ctx(), |ui| ui.label("content"));
    });
    covered.run();
    let (heading, _) = painted(&covered, "Pad")[0];
    let (content, _) = painted(&covered, "content")[0];
    assert!(heading < content, "under the window");

    let mut scene = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 150.0));
    let mut zoomed = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui(move |ui| {
            egui::Scene::new()
                .zoom_range(0.5..=2.0)
                .show(ui, &mut scene, |ui| {
                    ui.set_width(180.0);
                    ui.add_space(30.0);
                    sticky_table(ui);
                });
        });
    zoomed.run();
    let (_, heading) = painted(&zoomed, "Pad")[0];
    let (_, row) = painted(&zoomed, "a0")[0];
    assert!(
        (heading.left() - row.left()).abs() < 1.0,
        "{heading:?} {row:?}"
    );
    assert!(heading.bottom() <= row.top() + 1.0, "{heading:?} {row:?}");
}
