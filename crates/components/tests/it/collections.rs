//! Behaviour of text matches, pagination, load more, segmented bars, prose tables and images,
//! driven through their accessibility tree.

use crate::drawing::painted_text;
use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    BarSize, Image, ImageStatus, LoadMore, MAX_MATCH_TERMS, MatchOptions, PageItem, Pagination,
    ProseColumn, ProseRow, ProseTable, Segment, SegmentShape, SegmentedBar, TextMatch,
    TextMatchQuery, Tone, find_term_ranges, format_count, format_share, load_more_text,
    normalize_match_text, pagination_items, segment_shares, split_match_terms, text_matches_terms,
    with_text_match,
};

use super::support::Drive as _;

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
    assert!(harness.is_disabled(Role::Button, "Previous page"));
    harness.click(Role::Button, "Next page").run();
    assert_eq!(*harness.state(), 2);
    harness.click(Role::Button, "Page 5").run();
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
    assert_eq!(
        load_more_text("Load more", Some(12_345)),
        "Load more (12,345 remaining)"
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
    harness.click(Role::Button, name).run();
    assert_eq!(harness.state().count, 1);
    harness.state_mut().pending = true;
    // A pending control spins, so it never settles: step instead of run.
    harness.run_steps(2);
    harness.click(Role::Button, name).run_steps(2);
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
    let first = harness.rect_of_label("row 0");
    let step = harness.rect_of_label("row 1").top() - first.top();
    *harness.state_mut() = step * 1_000.0;
    harness.run();
    let shown = harness.rect_of_label("row 1000");
    assert!(
        (shown.top() - first.top()).abs() < 1.0,
        "{shown:?} {first:?}"
    );
    assert!(!harness.shows_label("row 0"));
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
    harness.press(egui::Key::Tab).run();
    assert!(harness.has_focus(Role::Button, "After"));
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
    harness.click(Role::Button, "Page 4").run();
    harness.click_label("Load more").run();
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
    let heading = harness.rect_of(Role::ColumnHeader, "Planet");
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
    let saturn = harness.rect_of(Role::Cell, "Saturn");
    let total = harness.rect_of(Role::Cell, "Total");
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
    let cell = |label: &str| harness.rect_of(Role::Cell, label);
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
    let width = |label: &str| harness.rect_of(Role::ColumnHeader, label).width();
    assert!(
        width("Notes") > width("Moons"),
        "{} {}",
        width("Notes"),
        width("Moons")
    );
}

/// A bar of three checks: passed in success, failed in danger, skipped neutral.
fn checks_bar(size: BarSize, shape: SegmentShape) -> SegmentedBar {
    SegmentedBar::new([
        Segment::new("Passed", 6.0).tone(Tone::Success),
        Segment::new("Failed", 2.0).tone(Tone::Danger),
        Segment::new("Skipped", 2.0),
    ])
    .label("Checks")
    .size(size)
    .shape(shape)
    .show_legend(true)
}

/// The rectangles painted in the last frame, with the clip each is drawn in.
fn painted_rects(harness: &Harness<'_>) -> Vec<(egui::Rect, egui::Color32, egui::Rect)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                Some((rect.rect, rect.fill, clipped.clip_rect))
            } else {
                None
            }
        })
        .collect()
}

/// The open lines painted in the last frame: their points and stroke.
fn painted_lines(harness: &Harness<'_>) -> Vec<(Vec<egui::Pos2>, egui::Stroke)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Path(path) = &clipped.shape
                && !path.closed
                && let egui::epaint::ColorMode::Solid(color) = path.stroke.color
            {
                Some((
                    path.points.clone(),
                    egui::Stroke::new(path.stroke.width, color),
                ))
            } else {
                None
            }
        })
        .collect()
}

// RC-SEGMENTED-BAR-1.3: segments fill with their tone's fill, neutral with the strong border, in
// spans as wide as their shares; ring arcs stroke with the tone color.
#[test]
fn segmented_bar_fills_segments_with_their_tones() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(checks_bar(BarSize::Md, SegmentShape::Linear).width(400.0));
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let rects = painted_rects(&harness);
    let track = rects
        .iter()
        .find(|rect| rect.1 == theme.border())
        .map_or_else(|| panic!("the track is painted: {rects:?}"), |rect| rect.0);
    let segments: Vec<(egui::Color32, i32)> = rects
        .iter()
        .filter(|rect| rect.0 == track && rect.1 != theme.border())
        .map(|rect| (rect.1, rect.2.width().round() as i32))
        .collect();
    let width = track.width();
    assert_eq!(
        segments,
        [
            (Tone::Success.fill(&theme), (width * 0.6).round() as i32),
            (Tone::Danger.fill(&theme), (width * 0.2).round() as i32),
            (theme.border_strong(), (width * 0.2).round() as i32),
        ]
    );
    let mut ring = Harness::new_ui(|ui| {
        ui.add(checks_bar(BarSize::Lg, SegmentShape::Donut));
    });
    ring.run();
    let arcs: Vec<egui::Color32> = painted_lines(&ring)
        .into_iter()
        .map(|(_, stroke)| stroke.color)
        .collect();
    assert_eq!(
        arcs,
        [
            theme.border(),
            Tone::Success.color(&theme),
            Tone::Danger.color(&theme),
            theme.border_strong(),
        ]
    );
}

// RC-SEGMENTED-BAR-1.6: `BarSize` draws 4 to 24 px tracks and 16 to 96 px rings; `Xl` and up draw
// the label, total and legend larger, `Xxxl`'s label larger still.
#[test]
fn segmented_bar_sizes_track_ring_and_text() {
    let tracks = [4.0, 8.0, 12.0, 16.0, 20.0, 24.0];
    let rings = [16.0, 24.0, 32.0, 48.0, 64.0, 96.0];
    for ((size, track), ring) in BarSize::ALL.into_iter().zip(tracks).zip(rings) {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(checks_bar(size, SegmentShape::Linear).width(400.0));
        });
        harness.run();
        let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
        let tokens = theme.tokens;
        let drawn = painted_rects(&harness)
            .into_iter()
            .find(|rect| rect.1 == theme.border())
            .map_or(0.0, |rect| rect.0.height());
        assert!((drawn - track).abs() < 0.01, "{size:?}: a {drawn} px track");
        let figure = matches!(size, BarSize::Xl | BarSize::Xxl | BarSize::Xxxl);
        let (label, small) = match (size, figure) {
            (BarSize::Xxxl, _) => (tokens.font_size_xl, tokens.font_size_md),
            (_, true) => (tokens.font_size_lg, tokens.font_size_md),
            (_, false) => (tokens.font_size_md, tokens.font_size_sm),
        };
        for (text, expected) in [("Checks", label), ("10 total", small), ("Passed", small)] {
            let drawn = painted_text(&harness, text).format.font_id.size;
            assert!(
                (drawn - expected).abs() < 0.01,
                "{size:?}: {text} at {drawn}"
            );
        }
        let mut donut = Harness::new_ui(move |ui| {
            ui.add(checks_bar(size, SegmentShape::Donut));
        });
        donut.run();
        let scale = ring / 32.0;
        let (track, stroke) = &painted_lines(&donut)[0];
        let radius = egui::Rect::from_points(track).width() / 2.0;
        assert!(
            (radius - 13.0 * scale).abs() < 0.1,
            "{size:?}: radius {radius}"
        );
        assert!(
            (stroke.width - 4.0 * scale).abs() < 0.01,
            "{size:?}: stroke {}",
            stroke.width
        );
    }
}

// RC-SEGMENTED-BAR-3.1: donut and pie draw the shares as arcs from twelve o'clock clockwise, a
// ring of radius 13 and stroke 4 or radius 8 and stroke 16 in 32 units, the text after the ring.
#[test]
fn segmented_rings_sweep_clockwise_from_twelve() {
    for (shape, radius, stroke) in [
        (SegmentShape::Donut, 13.0, 4.0),
        (SegmentShape::Pie, 8.0, 16.0),
    ] {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(checks_bar(BarSize::Lg, shape));
        });
        harness.run();
        let mut arcs = painted_lines(&harness);
        assert_eq!(arcs.len(), 4, "{shape:?}: the track and one arc per share");
        let (track, line) = arcs.remove(0);
        let bounds = egui::Rect::from_points(&track);
        let center = bounds.center();
        assert!(
            (bounds.width() / 2.0 - radius).abs() < 0.05 && (line.width - stroke).abs() < 0.01,
            "{shape:?}: {bounds:?}"
        );
        // The track is drawn within its 32 units, where the arcs are.
        let ctx = &harness.ctx;
        let shape_of_track = egui::epaint::ClippedShape {
            clip_rect: egui::Rect::EVERYTHING,
            shape: egui::Shape::line(track, line),
            transform_after_tessellation: egui::emath::TSTransform::IDENTITY,
        };
        for drawn in ctx.tessellate(vec![shape_of_track], 1.0) {
            if let egui::epaint::Primitive::Mesh(mesh) = drawn.primitive {
                let box_of_ring = egui::Rect::from_center_size(center, egui::vec2(34.0, 34.0));
                assert!(box_of_ring.contains_rect(mesh.calc_bounds()), "{shape:?}");
            }
        }
        let first = &arcs[0].0;
        let top = first[0];
        assert!(
            (top.x - center.x).abs() < 0.01 && (top.y - (center.y - radius)).abs() < 0.01,
            "{shape:?}: the first arc starts at twelve o'clock: {top:?}"
        );
        assert!(first[1].x > top.x, "{shape:?}: and turns clockwise");
        // Each arc starts where the one before it ends, and the last closes the ring.
        for pair in arcs.windows(2) {
            let (end, start) = (pair[0].0[pair[0].0.len() - 1], pair[1].0[0]);
            assert!(
                end.distance(start) < 0.01,
                "{shape:?}: {end:?} then {start:?}"
            );
        }
        let last = arcs[2].0[arcs[2].0.len() - 1];
        assert!(
            last.distance(top) < 0.01,
            "{shape:?}: the shares close the ring"
        );
        let label = painted_text(&harness, "Checks").rect;
        assert!(
            label.min.x >= center.x + radius + stroke / 2.0,
            "{shape:?}: text after the ring"
        );
    }
}

// RC-LOAD-MORE-1.8: `scroll_offset` widens the reach of auto load by that many heights of the
// visible area below it.
#[test]
fn load_more_reach_widens_with_scroll_offset() {
    for (offset, below, expected) in [
        (0.0, 60.0, 0),
        (1.0, 60.0, 1),
        (1.0, 260.0, 0),
        (2.0, 260.0, 1),
    ] {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(300.0, 200.0))
            .build_ui_state(
                move |ui, loads: &mut Loads| {
                    ui.add_space(200.0 + below);
                    if LoadMore::new("pages")
                        .auto_load(true)
                        .scroll_offset(offset)
                        .show(ui)
                        .load
                    {
                        loads.count += 1;
                    }
                },
                Loads::default(),
            );
        harness.run_steps(3);
        assert_eq!(
            harness.state().count,
            expected,
            "{below} px under a 200 px view with an offset of {offset}"
        );
    }
}

/// Serves `pic://wide` (600 by 200) and `pic://small` (40 by 30), keeps `slow://` addresses
/// loading forever, fails other `pic://` addresses, and records every address it is asked for.
#[derive(Default)]
pub(crate) struct TestPictures {
    pub(crate) asked: std::sync::Mutex<Vec<String>>,
}

impl egui::load::ImageLoader for TestPictures {
    fn id(&self) -> &'static str {
        "collections-test-pictures"
    }

    fn load(
        &self,
        _ctx: &egui::Context,
        uri: &str,
        _size_hint: egui::load::SizeHint,
    ) -> egui::load::ImageLoadResult {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(uri.to_owned());
        }
        let picture = |width, height| {
            Ok(egui::load::ImagePoll::Ready {
                image: std::sync::Arc::new(egui::ColorImage::filled(
                    [width, height],
                    egui::Color32::GRAY,
                )),
            })
        };
        match uri {
            "pic://wide" => picture(600, 200),
            "pic://small" => picture(40, 30),
            slow if slow.starts_with("slow://") => {
                Ok(egui::load::ImagePoll::Pending { size: None })
            }
            other if other.starts_with("pic://") => {
                Err(egui::load::LoadError::Loading("missing".to_owned()))
            }
            _ => Err(egui::load::LoadError::NotSupported),
        }
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

/// What a test picture shows: its address and reserved size, and what the image reported.
struct Picture {
    source: String,
    size: Option<egui::Vec2>,
    status: Option<ImageStatus>,
    loader: std::sync::Arc<TestPictures>,
    installed: bool,
}

/// An image of `source` in a column 300 px wide, under `TestPictures`.
fn picture(source: &str, size: Option<egui::Vec2>) -> Harness<'static, Picture> {
    let loader = std::sync::Arc::new(TestPictures::default());
    let mut harness = Harness::builder()
        .with_size(egui::vec2(316.0, 400.0))
        .build_ui_state(
            |ui, picture: &mut Picture| {
                if !picture.installed {
                    ui.ctx().add_image_loader(picture.loader.clone());
                    picture.installed = true;
                }
                let mut image = Image::new("picture", picture.source.clone(), "A harbor")
                    .placeholder("Loading the harbor")
                    .fallback("No harbor");
                if let Some(size) = picture.size {
                    image = image.size(size);
                }
                picture.status = Some(image.show(ui).status);
            },
            Picture {
                source: source.to_owned(),
                size,
                status: None,
                loader,
                installed: false,
            },
        );
    harness.run_steps(2);
    harness
}

// RC-IMAGE-1.4: while loading, the placeholder text draws muted in the middle of the box.
#[test]
fn image_placeholder_is_muted_and_centred() {
    let harness = picture("slow://harbor", Some(egui::vec2(200.0, 120.0)));
    assert_eq!(harness.state().status, Some(ImageStatus::Loading));
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let placeholder = painted_text(&harness, "Loading the harbor");
    assert_eq!(placeholder.color, theme.muted());
    let frame = harness.rect_of(Role::Image, "A harbor");
    assert!(
        (placeholder.rect.center() - frame.center()).length() < 1.0,
        "{:?} in {frame:?}",
        placeholder.rect
    );
}

// RC-IMAGE-1.5: `size` reserves the box before the picture loads, scaled down to the width;
// without it the placeholder takes the width and 48 px; a loaded picture without a size draws at
// its own size, scaled down to the width, with the small radius.
#[test]
fn image_boxes_follow_size_width_and_picture() {
    let cases = [
        (
            "slow://harbor",
            Some(egui::vec2(200.0, 120.0)),
            egui::vec2(200.0, 120.0),
        ),
        (
            "slow://harbor",
            Some(egui::vec2(600.0, 300.0)),
            egui::vec2(300.0, 150.0),
        ),
        ("slow://harbor", None, egui::vec2(300.0, 48.0)),
        ("pic://wide", None, egui::vec2(300.0, 100.0)),
        ("pic://small", None, egui::vec2(40.0, 30.0)),
    ];
    for (source, size, expected) in cases {
        let harness = picture(source, size);
        let frame = harness.rect_of(Role::Image, "A harbor");
        assert!(
            (frame.size() - expected).length() < 0.5,
            "{source} with {size:?}: {frame:?}"
        );
    }
    let harness = picture("pic://small", None);
    assert_eq!(harness.state().status, Some(ImageStatus::Loaded));
    let radius = rusty_theme::radius(rusty_theme::Theme::of_ctx(&harness.ctx).tokens.radius_sm);
    let drawn: Vec<egui::CornerRadius> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape
                && rect.brush.is_some()
            {
                Some(rect.corner_radius)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(drawn, [radius], "the picture has the small radius");
}

// RC-IMAGE-2.2: a change of source starts a new request.
#[test]
fn image_source_change_starts_a_new_request() {
    let mut harness = picture("pic://gone", None);
    assert_eq!(harness.state().status, Some(ImageStatus::Error));
    harness.state_mut().source = "slow://harbor".to_owned();
    harness.run_steps(2);
    assert_eq!(
        harness.state().status,
        Some(ImageStatus::Loading),
        "the failed request does not carry over"
    );
    let asked = harness
        .state()
        .loader
        .asked
        .lock()
        .map(|asked| asked.clone())
        .unwrap_or_default();
    assert!(asked.iter().any(|uri| uri == "slow://harbor"), "{asked:?}");
    harness.state_mut().source = "pic://small".to_owned();
    harness.run_steps(2);
    assert_eq!(harness.state().status, Some(ImageStatus::Loaded));
}

/// Where the heading "Planet" of a 30-row table is painted, scrolled `offset` down in a 200 px
/// view, and the top of the view.
fn planet_heading(sticky: bool, offset: f32) -> (Vec<f32>, f32) {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 216.0))
        .build_ui(move |ui| {
            egui::ScrollArea::vertical()
                .vertical_scroll_offset(offset)
                .show(ui, |ui| {
                    let mut table = ProseTable::new([
                        ProseColumn::new("Planet").row_header(true),
                        ProseColumn::new("Moons"),
                    ])
                    .sticky_header(sticky);
                    for index in 0..30 {
                        table =
                            table.row(ProseRow::new([format!("World {index}"), index.to_string()]));
                    }
                    ui.add(table);
                });
        });
    harness.run_steps(2);
    let tops = crate::drawing::painted_texts(&harness)
        .into_iter()
        .filter(|text| text.text == "Planet")
        .map(|text| text.rect.top())
        .collect();
    (tops, 8.0)
}

// RC-PROSE-TABLE-2.5: `sticky_header` keeps the heading row at the top of the scroll area while
// the table passes under it, and the sticky table drops its top margin.
#[test]
fn sticky_prose_table_heading_stays_in_view() {
    let (plain, view_top) = planet_heading(false, 0.0);
    let (sticky, _) = planet_heading(true, 0.0);
    assert_eq!(plain.len(), 1, "{plain:?}");
    assert_eq!(sticky.len(), 1, "{sticky:?}");
    assert!(
        (plain[0] - sticky[0] - 8.0).abs() <= 1.0,
        "the sticky table drops its 8 px top margin: {plain:?} vs {sticky:?}"
    );
    let (scrolled, _) = planet_heading(false, 200.0);
    assert!(
        scrolled.iter().all(|top| *top < view_top),
        "a plain heading scrolls away: {scrolled:?}"
    );
    let (stuck, _) = planet_heading(true, 200.0);
    assert_eq!(stuck.len(), 1, "{stuck:?}");
    assert!(
        // Text snaps to whole pixels; the row may sit half a pixel off.
        (stuck[0] - sticky[0]).abs() <= 1.0,
        "the sticky heading stays at the top of the view: {stuck:?} vs {sticky:?}"
    );
}

// RC-SEGMENTED-BAR-4.1: `animated` fills the segments once, the first time the bar shows, as one
// eased sweep over half the loop duration, each segment over its own part of the sweep; labels,
// totals and the list hold their final values throughout.
#[test]
fn an_animated_bar_sweeps_its_segments_in_once() {
    let steps = 20;
    let half = 0.6_f32;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 200.0))
        .with_step_dt(half / steps as f32)
        .build_ui(|ui| {
            ui.add(checks_bar(BarSize::Md, SegmentShape::Linear).animated(true));
        });
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    // `egui_kittest` starts with motion off, as reduced motion asks: turn it on.
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = theme.tokens.duration_fast);
    assert!((theme.tokens.duration_loop / 2.0 - half).abs() < 0.001);
    let tones = [
        theme.tokens.success.color(),
        theme.tokens.danger.color(),
        theme.border_strong(),
    ];
    let mut frames: Vec<[f32; 3]> = Vec::new();
    let mut texts: Vec<Vec<String>> = Vec::new();
    for _ in 0..=steps + 2 {
        harness.step();
        let rects = painted_rects(&harness);
        let track = rects
            .iter()
            .find(|(_, fill, _)| *fill == theme.border())
            .map_or(egui::Rect::NOTHING, |(rect, _, _)| *rect);
        frames.push(tones.map(|tone| {
            rects
                .iter()
                .filter(|(rect, fill, _)| *fill == tone && *rect == track)
                .map(|(_, _, clip)| clip.width())
                .sum::<f32>()
                / track.width()
        }));
        texts.push(
            crate::drawing::painted_texts(&harness)
                .into_iter()
                .map(|text| text.text)
                .collect(),
        );
    }
    let total = |frame: &[f32; 3]| frame.iter().sum::<f32>();
    let first = frames.first().copied().unwrap_or_default();
    assert!(total(&first) < 0.05, "starts empty: {first:?}");
    let last = frames.last().copied().unwrap_or_default();
    assert!(
        (last[0] - 0.6).abs() < 0.01
            && (last[1] - 0.2).abs() < 0.01
            && (last[2] - 0.2).abs() < 0.01,
        "ends whole: {last:?}"
    );
    for pair in frames.windows(2) {
        if let [before, after] = pair {
            assert!(
                total(after) >= total(before) - 0.001,
                "one sweep forward: {frames:?}"
            );
        }
    }
    for frame in &frames {
        assert!(
            frame[1] < 0.001 || frame[0] > 0.599,
            "failed waits for passed: {frame:?}"
        );
        assert!(
            frame[2] < 0.001 || frame[1] > 0.199,
            "skipped waits for failed: {frame:?}"
        );
    }
    // The sweep starts on the frame the bar first shows, which the harness draws before these.
    let full = frames
        .iter()
        .position(|frame| total(frame) > 0.999)
        .unwrap_or(frames.len());
    assert!(
        (steps - 4..=steps).contains(&full),
        "half the loop long: {full} {frames:?}"
    );
    let half = frames
        .iter()
        .position(|frame| total(frame) >= 0.5 - 0.001)
        .unwrap_or(frames.len());
    assert!(
        (steps / 2 - 1..=steps / 2 + 1).contains(&(full - half)),
        "half way at half time: {half} {full}"
    );
    let step = |at: usize| {
        frames.get(at + 1).map(total).unwrap_or_default()
            - frames.get(at).map(total).unwrap_or_default()
    };
    assert!(step(0) < step(half) / 2.0, "eased in: {frames:?}");
    assert!(step(full - 2) < step(half) / 2.0, "eased out: {frames:?}");
    assert!(
        texts.iter().all(|frame| *frame == texts[texts.len() - 1]),
        "labels hold"
    );
    harness.run();
    let again = painted_rects(&harness)
        .iter()
        .filter(|(_, fill, _)| *fill == tones[0])
        .map(|(_, _, clip)| clip.width())
        .sum::<f32>();
    assert!(again > 0.0, "drawn once, stays whole");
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

/// The parts of the painted `text` drawn on a background: its marks.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only text carries marks, and egui adds more"
)]
fn marks_in(harness: &Harness<'_>, text: &str) -> Vec<String> {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => Some(
                shape
                    .galley
                    .job
                    .sections
                    .iter()
                    .filter(|section| section.format.background != egui::Color32::TRANSPARENT)
                    .filter_map(|section| {
                        text.get(section.byte_range.start.0..section.byte_range.end.0)
                    })
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{text} is painted"))
}

// RC-TEXT-MATCH-2.2: without a query, or without a hit, the text draws plain.
#[test]
fn rc_text_match_2_2_no_query_or_hit_draws_plain_text() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(TextMatch::new("Line height"));
        with_text_match(ui, &TextMatchQuery::new("width"), |ui| {
            ui.add(TextMatch::new("Line spacing"));
        });
        with_text_match(ui, &TextMatchQuery::new("line"), |ui| {
            ui.add(TextMatch::new("Line weight"));
        });
    });
    harness.run();
    assert_eq!(
        marks_in(&harness, "Line height"),
        Vec::<String>::new(),
        "no query"
    );
    assert_eq!(
        marks_in(&harness, "Line spacing"),
        Vec::<String>::new(),
        "no hit"
    );
    assert_eq!(
        marks_in(&harness, "Line weight"),
        ["Line"],
        "a hit is marked"
    );
}

// RC-TEXT-MATCH-2.3: `with_text_match` publishes a query to the labels inside it and restores the
// outer one after; `TextMatch::query` gives one label its own; hosts filter by the same rule.
#[test]
fn rc_text_match_2_3_queries_nest_and_override() {
    let mut harness = Harness::new_ui(|ui| {
        with_text_match(ui, &TextMatchQuery::new("line"), |ui| {
            with_text_match(ui, &TextMatchQuery::new("height"), |ui| {
                ui.add(TextMatch::new("Line height"));
            });
            ui.add(TextMatch::new("Line spacing"));
            ui.add(TextMatch::new("Line weight").query(&TextMatchQuery::new("weight")));
        });
        ui.add(TextMatch::new("Line colour"));
    });
    harness.run();
    assert_eq!(
        marks_in(&harness, "Line height"),
        ["height"],
        "the inner query"
    );
    assert_eq!(
        marks_in(&harness, "Line spacing"),
        ["Line"],
        "the outer one again"
    );
    assert_eq!(marks_in(&harness, "Line weight"), ["weight"], "its own");
    assert_eq!(
        marks_in(&harness, "Line colour"),
        Vec::<String>::new(),
        "none outside"
    );
    let query = TextMatchQuery::new("hei");
    assert!(query.matches("Line height"));
    assert!(!query.matches("Line spacing"));
}

/// The stroked circles painted in the last frame: radius and stroke.
fn painted_rings(harness: &Harness<'_>) -> Vec<(egui::Pos2, f32, egui::Stroke)> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| {
            if let egui::Shape::Circle(circle) = &clipped.shape
                && circle.stroke.width > 0.0
            {
                Some((circle.center, circle.radius, circle.stroke))
            } else {
                None
            }
        })
        .collect()
}

// RC-STEPS-1.3: a marker is 20 px across with its edge inside, whatever the width of the edge;
// egui strokes a circle outside the radius it is given.
#[test]
fn step_markers_are_twenty_pixels_across() {
    let mut harness = Harness::new_ui(|ui| {
        rusty_components::Steps::new([
            rusty_components::Step::new("upload", "Upload"),
            rusty_components::Step::new("map", "Map"),
            rusty_components::Step::new("confirm", "Confirm"),
        ])
        .current("map")
        .show(ui);
    });
    harness.run();
    let rings = painted_rings(&harness);
    assert_eq!(rings.len(), 3);
    for (_, radius, stroke) in rings {
        assert_eq!(radius + stroke.width, 10.0, "{stroke:?}");
    }
}

// RC-MESSAGE-1.2: a footer that wrapped goes back to the message's end edge once it is short again.
#[test]
fn a_footer_that_wrapped_goes_back_to_the_end() {
    use rusty_components::{Button, Message, MessageAlign};
    let mut harness = Harness::builder()
        .with_size(egui::vec2(216.0, 300.0))
        .build_ui_state(
            |ui, count: &mut usize| {
                let count = *count;
                let _ = Message::new("Message from Ada")
                    .align(MessageAlign::End)
                    .footer(move |ui| {
                        for at in 0..count {
                            let button = Button::new(format!("Copy {at}"));
                            ui.add_sized(egui::vec2(115.0, 28.0), button);
                        }
                    })
                    .show(ui, |ui| {
                        ui.label("Hello");
                    });
            },
            1_usize,
        );
    harness.run_steps(4);
    let at_end = harness.rect_of(Role::Button, "Copy 0");
    assert!(at_end.left() > 80.0, "{at_end:?}");
    harness.state_mut().clone_from(&3);
    harness.run_steps(4);
    assert!(harness.rect_of(Role::Button, "Copy 0").left() < 20.0);
    harness.state_mut().clone_from(&1);
    harness.run_steps(6);
    assert_eq!(harness.rect_of(Role::Button, "Copy 0"), at_end);
}

// RC-PROSE-TABLE-2.2: the heading row, the footer and the cells of a row header column are strong,
// the other cells regular. The weights are families of their own only with the theme's fonts.
#[cfg(feature = "geist")]
#[test]
fn prose_table_headers_are_strong() {
    let mut harness = Harness::new_ui(|ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        ui.add(
            ProseTable::new([
                ProseColumn::new("Planet").row_header(true),
                ProseColumn::new("Moons"),
            ])
            .row(ProseRow::new(["Jupiter", "95"]))
            .footer(ProseRow::new(["Total", "241"])),
        );
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let family = |weight| theme.font(theme.tokens.font_size, weight).family;
    let strong = family(rusty_theme::Weight::Strong);
    assert_ne!(strong, family(rusty_theme::Weight::Regular));
    for (text, expected) in [
        ("Planet", &strong),
        ("Moons", &strong),
        ("Jupiter", &strong),
        ("95", &family(rusty_theme::Weight::Regular)),
        ("Total", &strong),
        ("241", &strong),
    ] {
        let drawn = painted_text(&harness, text).format.font_id.family;
        assert_eq!(&drawn, expected, "{text}");
    }
}

// RC-SEGMENTED-BAR-1.3: a slice, a ring's arc and a track's segment carry the color of their
// legend's swatch, in every tone and look.
#[test]
fn segments_match_their_legend_in_every_look() {
    for (flavor, mode) in [
        (rusty_components::Flavor::Reference, egui::Theme::Light),
        (rusty_components::Flavor::Reference, egui::Theme::Dark),
        (rusty_components::Flavor::Shadcn, egui::Theme::Light),
        (rusty_components::Flavor::Shadcn, egui::Theme::Dark),
    ] {
        for shape in [SegmentShape::Donut, SegmentShape::Pie] {
            let mut harness = Harness::new_ui(move |ui| {
                ui.add(
                    SegmentedBar::new(
                        Tone::ALL.map(|tone| Segment::new(tone.name(), 1.0).tone(tone)),
                    )
                    .label("Checks")
                    .size(BarSize::Lg)
                    .shape(shape)
                    .show_legend(true),
                );
            });
            rusty_components::theme::install(&harness.ctx, flavor);
            harness.ctx.set_theme(mode);
            harness.run();
            let arcs: Vec<egui::Color32> = painted_lines(&harness)
                .iter()
                .skip(1)
                .map(|(_, stroke)| stroke.color)
                .collect();
            let swatches: Vec<egui::Color32> = painted_rects(&harness)
                .iter()
                .filter(|(rect, _, _)| rect.size() == egui::vec2(8.0, 8.0))
                .map(|(_, fill, _)| *fill)
                .collect();
            assert_eq!(arcs.len(), Tone::ALL.len(), "{shape:?}: one arc per share");
            assert_eq!(arcs, swatches, "{shape:?} in {flavor:?} {mode:?}");
        }
    }
}
