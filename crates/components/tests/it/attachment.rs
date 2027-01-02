//! Behaviour of attachments and attachment lists, driven by role and label as a user would.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{AttachmentData, AttachmentList, AttachmentListResponse, AttachmentStatus};

use super::drawing::rects;
#[cfg(feature = "conversation")]
use super::support::window;
use super::support::{
    DOWNLOAD_URLS, Drive as _, Pictures, assert_stable_state, test_images, window_of,
};

struct Host {
    files: Vec<AttachmentData>,
    events: Vec<AttachmentListResponse>,
    schemes: Vec<String>,
}

fn harness(files: Vec<AttachmentData>) -> Harness<'static, Host> {
    window_of(
        egui::vec2(800.0, 500.0),
        Host {
            files,
            events: Vec::new(),
            schemes: vec!["test".to_owned()],
        },
        move |ui, host| {
            ui.ctx().add_image_loader(Pictures::new(test_images));
            let response = AttachmentList::new(&host.files)
                .schemes(&host.schemes)
                .removes(true)
                .retries(true)
                .host_downloads(true)
                .show(ui);
            if let Some(id) = &response.removed {
                host.files.retain(|file| file.id != *id);
            }
            if response != AttachmentListResponse::default() {
                host.events.push(response);
            }
        },
    )
}

fn pdf(id: &str, name: &str) -> AttachmentData {
    AttachmentData {
        size: Some(1536),
        url: Some(format!("https://example.com/{name}")),
        ..AttachmentData::new(id, name, "application/pdf")
    }
}

fn image(id: &str, name: &str, url: &str) -> AttachmentData {
    AttachmentData {
        url: Some(url.to_owned()),
        ..AttachmentData::new(id, name, "image/png")
    }
}

// RC-ATTACHMENT-1.3, 1.6, 1.7, 2.1, 2.3: a named list of chips, each with its name, size,
// Download and remove, reporting by id.
#[test]
fn lists_chips_with_their_controls() {
    let mut harness = harness(vec![pdf("a", "plan.pdf"), pdf("b", "notes.pdf")]);
    harness.run();
    assert!(harness.shows(Role::List, "Attachments"));
    harness.get_by_label("plan.pdf");
    assert_eq!(harness.query_all_by_label("1.5 KB").count(), 2);
    harness.click(Role::Button, "Download notes.pdf").run();
    assert_eq!(harness.state().events[0].downloaded.as_deref(), Some("b"));
    harness.click(Role::Button, "Remove plan.pdf").run();
    assert_eq!(harness.state().files.len(), 1);
}

// RC-ATTACHMENT-1.4, 1.5, 2.3: an upload in progress names its bar; a failed one says why and
// offers Retry.
#[test]
fn shows_progress_and_errors() {
    let uploading = AttachmentData {
        status: Some(AttachmentStatus::Uploading),
        progress: Some(0.5),
        ..AttachmentData::new("u", "big.zip", "application/zip")
    };
    let failed = AttachmentData {
        error: None,
        status: Some(AttachmentStatus::Error),
        ..AttachmentData::new("f", "bad.txt", "text/plain")
    };
    let mut harness = harness(vec![uploading, failed]);
    harness.run();
    harness.get_by_label("Uploading big.zip");
    assert!(!harness.shows(Role::Button, "Download big.zip"));
    harness.get_by_label("bad.txt could not be uploaded.");
    harness.click_label("Retry").run();
    assert_eq!(harness.state().events[0].retried.as_deref(), Some("f"));
}

// RC-ATTACHMENT-1.2, 1.8, 2.2: an image shows as a preview button; one whose address fails, or
// is unsafe, is a chip.
#[test]
fn images_preview_and_fall_back_to_chips() {
    let mut harness = harness(vec![
        image("ok", "sky.png", "test://40x30"),
        image("gone", "lost.png", "test://gone"),
        image("bad", "trick.png", "javascript:alert(1)"),
    ]);
    harness.run();
    harness.click(Role::Button, "View sky.png").run();
    assert_eq!(harness.state().events[0].previewed.as_deref(), Some("ok"));
    // RC-ATTACHMENT-2.2: the preview opens the gallery's viewer on that image.
    harness.get_by_role_and_label(Role::Dialog, "sky.png");
    harness.press(egui::Key::Escape).run();
    assert!(harness.query_by_role(Role::Dialog).is_none());
    assert!(!harness.shows(Role::Button, "View lost.png"));
    harness.get_by_label("lost.png");
    harness.get_by_label("trick.png");
}

// RC-ATTACHMENT-1.2, 2.2: a thumbnail address that fails gives way to the file's own address,
// and to the chip only when that fails too.
#[test]
fn a_dead_thumbnail_gives_way_to_the_url() {
    let mut harness = harness(vec![
        AttachmentData {
            thumbnail_url: Some("test://gone".to_owned()),
            ..image("a", "sky.png", "test://40x30")
        },
        AttachmentData {
            thumbnail_url: Some("test://gone".to_owned()),
            ..image("b", "lost.png", "test://gone-too")
        },
    ]);
    harness.run();
    harness.click(Role::Button, "View sky.png").run();
    harness.get_by_role_and_label(Role::Dialog, "sky.png");
    harness.press(egui::Key::Escape).run();
    assert!(!harness.shows(Role::Button, "View lost.png"));
    harness.get_by_label("lost.png");
}

// RC-ATTACHMENT-1.1, 1.2, 2.2: a replacement URL restores the tile and the gallery draws the
// image even when only the file extension identifies it.
#[test]
fn a_repaired_picture_opens_by_its_extension() {
    let mut h = harness(vec![AttachmentData {
        media_type: "application/octet-stream".to_owned(),
        ..image("a", "sky.PNG", "test://gone")
    }]);
    h.run();
    h.get_by_label("sky.PNG");
    assert!(!h.shows(Role::Button, "View sky.PNG"));
    h.state_mut().files[0].url = Some("test://80x60".to_owned());
    h.run();
    h.click(Role::Button, "View sky.PNG").run();
    h.get_by_role_and_label(Role::Dialog, "sky.PNG");
    h.get_by_role_and_label(Role::Image, "sky.PNG");
}

// RC-ATTACHMENT-2.4: removing an attachment from its remove button moves focus to the next
// remove button, else the previous one.
#[test]
fn keeps_focus_after_removal() {
    let mut harness = harness(vec![
        pdf("a", "a.pdf"),
        pdf("b", "b.pdf"),
        pdf("c", "c.pdf"),
    ]);
    harness.run();
    harness.focus(Role::Button, "Remove b.pdf").run();
    harness.press(egui::Key::Enter).run();
    assert!(harness.has_focus(Role::Button, "Remove c.pdf"));
    harness.press(egui::Key::Enter).run();
    assert!(harness.has_focus(Role::Button, "Remove a.pdf"));
}

// RC-ATTACHMENT-2.1: a list wraps onto a new row when the next attachment would overflow.
#[test]
fn wraps_rows_to_the_available_width() {
    let mut harness = harness(vec![
        image("a", "a.png", "test://40x30"),
        image("b", "b.png", "test://40x30"),
        image("c", "c.png", "test://40x30"),
        image("d", "d.png", "test://40x30"),
        image("gone", "lost.png", "test://gone"),
    ]);
    harness.run();
    let rect = |label: &str| harness.rect_of_label(label);
    assert!(rect("View d.png").max.x <= 800.0);
    assert!(rect("View d.png").min.y > rect("View a.png").max.y);
    assert!(rect("lost.png").max.x <= 800.0);
}

// RC-ATTACHMENT-1.8: Download opens web addresses only; what only the host can save shows the
// button for a host that saves files, and reports.
#[test]
fn download_opens_web_addresses_only() {
    let file = |url: &str| AttachmentData {
        url: Some(url.to_owned()),
        ..AttachmentData::new("f", "page.html", "text/html")
    };
    for (url, opens) in DOWNLOAD_URLS {
        let mut own = Harness::new_ui(|ui| {
            let files = [file(url)];
            let _ = AttachmentList::new(&files).show(ui);
        });
        own.run();
        let button = own.query_by_role_and_label(Role::Button, "Download page.html");
        assert_eq!(button.is_some(), opens, "{url}");

        let mut host = harness(vec![file(url)]);
        host.run();
        host.click(Role::Button, "Download page.html").run();
        assert_eq!(
            host.state().events[0].downloaded.as_deref(),
            Some("f"),
            "{url}"
        );
    }
}

// RC-ATTACHMENT-2: a file that left its list leaves no state behind.
#[test]
fn rc_attachment_2_files_shown_before_leave_no_state() {
    let mut harness = harness(Vec::new());
    assert_stable_state(&mut harness, |host, topic| {
        host.files = (0..4)
            .map(|index| {
                AttachmentData::new(
                    format!("{topic}-{index}"),
                    format!("notes-{index}.txt"),
                    "text/plain",
                )
            })
            .collect();
    });
}

// RC-ATTACHMENT-1.2, 2.1: the failed address of each departed file leaves no permanent state.
#[test]
fn failed_pictures_leave_no_permanent_state() {
    let mut h = harness(Vec::new());
    assert_stable_state(&mut h, |host, topic| {
        host.files = vec![image(&format!("a{topic}"), "missing.png", "test://gone")];
    });
    h.get_by_label("missing.png");
    assert!(!h.shows(Role::Button, "View missing.png"));
}

type Parts = fn() -> rusty_components::AttachmentParts;

/// A composed attachment in a wide row, recording the actions pressed.
fn composed(parts: Parts) -> Harness<'static, Vec<usize>> {
    window_of(
        egui::vec2(600.0, 400.0),
        Vec::new(),
        move |ui, pressed: &mut Vec<usize>| {
            pressed.extend(parts().show(ui).action);
        },
    )
}

/// The rectangles filled in `fill`.
fn filled(harness: &Harness<'_, Vec<usize>>, fill: egui::Color32) -> Vec<egui::Rect> {
    rects(&harness.output().shapes)
        .filter(|rect| rect.fill == fill)
        .map(|rect| rect.rect)
        .collect()
}

// RC-ATTACHMENT-3.1: media beside a medium title and a small muted description, ghost actions at
// the end reported by index; sizes set the media box; vertical puts square media above in a
// 140 px attachment; an error draws the border, media and description in the danger tone.
#[test]
fn rc_attachment_3_1_composed_attachments() {
    use rusty_components::{AttachmentParts, AttachmentPartsSize, Glyph};
    let mut harness = composed(|| {
        AttachmentParts::new("plan.pdf")
            .description("1.5 KB")
            .glyph(Glyph::Document)
            .action(Glyph::ArrowDownTray, "Download")
            .action(rusty_components::Glyph::XMark, "Remove")
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let media = filled(&harness, theme.hover());
    assert_eq!(media.len(), 1, "one media box: {media:?}");
    let media = media.first().copied().unwrap_or(egui::Rect::NOTHING);
    assert_eq!(
        media.size(),
        egui::vec2(32.0, 32.0),
        "the default box is 32 px"
    );
    let title = crate::drawing::painted_text(&harness, "plan.pdf");
    let description = crate::drawing::painted_text(&harness, "1.5 KB");
    assert!(title.rect.left() > media.right(), "beside the media");
    assert!(
        description.rect.top() >= title.rect.bottom() - 1.0,
        "under the title"
    );
    assert_eq!(
        title.format.font_id,
        theme.font(theme.tokens.font_size_md, rusty_theme::Weight::Medium)
    );
    assert_eq!(description.color, theme.muted());
    assert!((description.format.font_id.size - theme.tokens.font_size_sm).abs() < 0.01);
    let remove = harness.get_by_role_and_label(Role::Button, "Remove");
    assert!(
        remove.rect().left() > title.rect.right(),
        "actions at the end"
    );
    remove.click();
    harness.run();
    assert_eq!(harness.state(), &vec![1], "reported by index");

    for (size, side) in [
        (AttachmentPartsSize::Sm, 24.0),
        (AttachmentPartsSize::Xs, 18.0),
    ] {
        let build: Parts = match size {
            AttachmentPartsSize::Sm => || {
                AttachmentParts::new("a.txt")
                    .glyph(Glyph::Document)
                    .size(AttachmentPartsSize::Sm)
            },
            AttachmentPartsSize::Xs | AttachmentPartsSize::Md => || {
                AttachmentParts::new("a.txt")
                    .glyph(Glyph::Document)
                    .size(AttachmentPartsSize::Xs)
            },
        };
        let mut small = composed(build);
        small.run();
        let boxes = filled(&small, theme.hover());
        assert_eq!(
            boxes.iter().map(egui::Rect::size).collect::<Vec<_>>(),
            [egui::vec2(side, side)]
        );
    }

    let mut vertical = composed(|| {
        AttachmentParts::new("photo.png")
            .glyph(Glyph::Photo)
            .vertical(true)
    });
    vertical.run();
    let media = filled(&vertical, theme.hover())
        .first()
        .copied()
        .unwrap_or(egui::Rect::NOTHING);
    let title = crate::drawing::painted_text(&vertical, "photo.png");
    assert!(
        (media.width() - media.height()).abs() < 0.5,
        "square media: {media:?}"
    );
    assert!(
        title.rect.top() >= media.bottom(),
        "the title under the media"
    );
    let outer = crate::drawing::rings_in(&vertical.output().shapes, theme.border());
    assert!(
        outer
            .iter()
            .any(|(rect, _)| (rect.width() - 140.0).abs() < 1.5),
        "140 px wide: {outer:?}"
    );

    let mut failed = composed(|| {
        AttachmentParts::new("big.zip")
            .description("Too large")
            .glyph(Glyph::Document)
            .status(AttachmentStatus::Error)
    });
    failed.run();
    let danger = theme.tokens.danger.color();
    assert!(
        !crate::drawing::rings_in(&failed.output().shapes, danger).is_empty(),
        "danger border"
    );
    assert_eq!(
        crate::drawing::painted_text(&failed, "Too large").color,
        danger
    );
    let tint =
        rusty_theme::Theme::mix(egui::Color32::TRANSPARENT, danger, theme.tokens.tint_subtle);
    assert_eq!(
        filled(&failed, tint).len(),
        1,
        "the media on the danger tint"
    );
    assert!(
        !crate::drawing::outline(&failed.output().shapes, danger).is_empty(),
        "the glyph in the danger tone"
    );
}

fn group(width: f32) -> Harness<'static, Vec<usize>> {
    window_of(
        egui::vec2(width, 200.0),
        Vec::new(),
        |ui, _: &mut Vec<usize>| {
            rusty_components::attachment_group(ui, "files", |ui| {
                for name in ["one.txt", "two.txt", "three.txt"] {
                    let _ = rusty_components::AttachmentParts::new(name).show(ui);
                }
            });
        },
    )
}

// RC-ATTACHMENT-3.2: a group lays attachments in a row 8 px apart that scrolls sideways when they
// do not fit.
#[test]
fn rc_attachment_3_2_a_group_is_a_scrolling_row() {
    let mut wide = group(800.0);
    // Frame after frame, as a running application draws it: the row keeps its height.
    wide.run_steps(12);
    let theme = rusty_theme::Theme::of_ctx(&wide.ctx);
    let mut frames: Vec<egui::Rect> =
        crate::drawing::rings_in(&wide.output().shapes, theme.border())
            .into_iter()
            .map(|(rect, _)| rect)
            .collect();
    frames.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(frames.len(), 3, "{frames:?}");
    assert!(
        frames.iter().all(|frame| frame.height() < 48.0),
        "no taller than their content: {frames:?}"
    );
    for pair in frames.windows(2) {
        if let [left, right] = pair {
            assert!(
                (right.left() - left.right() - 8.0).abs() < 1.5,
                "8 px apart: {pair:?}"
            );
            assert!(
                (right.top() - left.top()).abs() < 0.5,
                "one row: {frames:?}"
            );
        }
    }
    // In a narrow window the last attachment runs past the edge, clipped by the row that
    // scrolls.
    let mut narrow = group(150.0);
    narrow.run();
    let last = narrow
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                rect.stroke.color == theme.border() && rect.stroke.width > 0.0
            } else {
                false
            }
        })
        .max_by(|a, b| {
            a.shape
                .visual_bounding_rect()
                .right()
                .total_cmp(&b.shape.visual_bounding_rect().right())
        })
        .map(|clipped| (clipped.shape.visual_bounding_rect(), clipped.clip_rect));
    assert!(
        last.is_some_and(|(rect, clip)| rect.right() > 150.0 && clip.right() <= 150.5),
        "the row overflows into a clip: {last:?}"
    );
}

// RC-ATTACHMENT-2.2, RC-ATTACHMENT-2.5: a list of more than 100 attachments draws those in view, and
// the viewer still pages through every image.
#[test]
fn a_long_list_draws_the_attachments_in_view() {
    let files = |count: usize| {
        (0..count)
            .map(|index| {
                if index % 10 == 0 {
                    AttachmentData {
                        url: Some("test://40x30".to_owned()),
                        ..AttachmentData::new(
                            format!("a{index}"),
                            format!("{index}.png"),
                            "image/png",
                        )
                    }
                } else {
                    pdf(&format!("a{index}"), &format!("{index}.pdf"))
                }
            })
            .collect::<Vec<_>>()
    };
    let removes = |harness: &Harness<'_, Host>| {
        harness
            .query_all_by_role(Role::Button)
            .filter_map(|node| node.accesskit_node().label())
            .filter(|label| label.starts_with("Remove"))
            .count()
    };
    let mut short = harness(files(100));
    short.run_steps(4);
    assert_eq!(removes(&short), 100);
    let mut long = harness(files(300));
    long.run_steps(4);
    let drawn = removes(&long);
    assert!((10..60).contains(&drawn), "{drawn} of 300 drawn");
    // The whole list keeps its height: a third of it is the shorter one's.
    let height = |harness: &Harness<'_, Host>| harness.get_by_role(Role::List).rect().height();
    let ratio = height(&long) / height(&short);
    assert!((2.8..3.2).contains(&ratio), "{ratio}");
    long.click(Role::Button, "View 0.png").run_steps(4);
    assert!(long.query_by_label_contains("of 30").is_some());
    // RC-ATTACHMENT-1.8: revoking an image scheme removes even off-screen thumbnails.
    long.state_mut().schemes.clear();
    long.run_steps(30);
    assert!(long.query_by_role(Role::Dialog).is_none());
    assert!(!long.shows(Role::Button, "View 0.png"));
}

/// A list whose host uploads again on Retry, and shows a field after it that takes over the focus.
fn retried(removes: bool) -> Harness<'static, Vec<AttachmentData>> {
    let failed = AttachmentData {
        status: Some(AttachmentStatus::Error),
        ..AttachmentData::new("f", "bad.txt", "text/plain")
    };
    window_of(
        egui::vec2(800.0, 300.0),
        vec![failed],
        move |ui, files: &mut Vec<AttachmentData>| {
            let field = egui::Id::unique("message");
            let response = AttachmentList::new(files)
                .removes(removes)
                .retries(true)
                .final_focus(field)
                .show(ui);
            if response.retried.is_some() {
                for file in files.iter_mut() {
                    file.status = Some(AttachmentStatus::Uploading);
                    file.progress = Some(0.1);
                }
            }
            let rect = ui.available_rect_before_wrap();
            ui.interact(rect, field, egui::Sense::click())
                .widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, "Message"));
        },
    )
}

// RC-ATTACHMENT-2.4, RC-FOCUS-1.5: Retry goes with its error, and leaves the focus to the remove
// button, else to where the list hands its focus on.
#[test]
fn retry_leaves_the_focus_to_its_attachment() {
    for (removes, heir) in [(true, "Remove bad.txt"), (false, "Message")] {
        let mut harness = retried(removes);
        harness.run();
        harness.focus(Role::Button, "Retry").run();
        harness.press(egui::Key::Enter).run_steps(4);
        harness.get_by_label("Uploading bad.txt");
        assert!(harness.has_focus(Role::Button, heir), "{heir}");
    }
}

// RC-ATTACHMENT-2.2: the viewer ends with the last image and stays closed when the next one
// arrives; a list of other files keeps the focus.
#[test]
fn an_emptied_gallery_ends_its_viewer() {
    let image = |id: &str| image(id, &format!("{id}.png"), "test://200x100");
    for kept in [Vec::new(), vec![pdf("p", "plan.pdf")]] {
        let mut files = kept.clone();
        files.push(image("one"));
        let mut harness = harness(files);
        harness.run();
        harness.click(Role::Button, "View one.png").run();
        harness.get_by_role_and_label(Role::Dialog, "one.png");
        harness.state_mut().files.clone_from(&kept);
        harness.run_steps(30);
        assert!(harness.query_by_role(Role::Dialog).is_none());
        if !kept.is_empty() {
            assert!(harness.has_focus(Role::Button, "Download plan.pdf"));
        }
        harness.state_mut().files.push(image("two"));
        harness.run_steps(30);
        harness.get_by_role_and_label(Role::Button, "View two.png");
        assert!(harness.query_by_role(Role::Dialog).is_none());
    }
}

// RC-ATTACHMENT-1.3, 3.1: a chip centres its name over its size, and composed texts likewise.
#[test]
fn chips_centre_their_texts() {
    let mut harness = harness(vec![pdf("a", "plan.pdf")]);
    harness.run();
    let texts = harness
        .rect_of_label("plan.pdf")
        .union(harness.rect_of_label("1.5 KB"));
    let remove = harness.rect_of(Role::Button, "Remove plan.pdf");
    assert!(
        (texts.center().y - remove.center().y).abs() <= 1.0,
        "{texts:?} {remove:?}"
    );
    let list = harness.rect_of(Role::List, "Attachments");
    // Two lines of 20 and 18 px, 4 px apart, in 6 px of padding and the border.
    assert_eq!(list.height(), 56.0);

    let mut parts = composed(|| {
        rusty_components::AttachmentParts::new("Report")
            .description("PDF")
            .action(rusty_components::Glyph::XMark, "Remove")
    });
    parts.run();
    let texts = parts
        .rect_of_label("Report")
        .union(parts.rect_of_label("PDF"));
    let action = parts.rect_of(Role::Button, "Remove");
    assert!(
        (texts.center().y - action.center().y).abs() <= 1.0,
        "{texts:?} {action:?}"
    );
}

// RC-ATTACHMENT-2.1: the rows of a list stand 8 px apart, as its columns do.
#[test]
fn rows_stand_8_px_apart() {
    let mut harness = harness(
        (0..6)
            .map(|n| pdf(&format!("{n}"), &format!("{n}.pdf")))
            .collect(),
    );
    harness.run();
    let button = |name: &str| harness.rect_of(Role::Button, &format!("Remove {name}.pdf"));
    assert_eq!(button("1").left() - button("0").left(), 228.0);
    assert_eq!(button("3").top() - button("0").top(), 64.0);
}

// RC-ATTACHMENT-1.2, RC-MESSAGE-COMPOSER-1.5: a picture in a composer is 112 px tall, and one
// without room in its row goes to the next line at its own width.
#[cfg(feature = "conversation")]
#[test]
fn a_composers_pictures_are_small_and_wrap() {
    let schemes = vec!["test".to_owned()];
    let image = |id: &str, size: &str| image(id, &format!("{id}.png"), &format!("test://{size}"));
    let files = [
        pdf("p", "plan.pdf"),
        image("small", "60x40"),
        image("large", "1250x1000"),
    ];
    let mut harness = window(egui::vec2(520.0, 500.0), move |ui| {
        ui.ctx().add_image_loader(Pictures::new(test_images));
        let _ = rusty_components::MessageComposer::new("composer")
            .attachments(|ui| {
                for file in &files {
                    rusty_components::Attachment::new(file)
                        .schemes(&schemes)
                        .show(ui);
                }
            })
            .show(ui);
        ui.horizontal_wrapped(|ui| {
            ui.set_width(300.0);
            rusty_components::Attachment::new(&files[1])
                .schemes(&schemes)
                .show(ui);
            rusty_components::Attachment::new(&files[2])
                .schemes(&schemes)
                .show(ui);
        });
    });
    harness.run();
    let shown = |name: &str| -> Vec<egui::Rect> {
        let nodes = harness.query_all_by_role_and_label(Role::Image, name);
        nodes.map(|node| node.rect()).collect()
    };
    let (small, large) = (shown("small.png"), shown("large.png"));
    assert_eq!(small[0].size(), egui::vec2(168.0, 112.0));
    assert_eq!(large[0].size(), egui::vec2(140.0, 112.0));
    assert!(large[0].top() > small[0].bottom(), "{small:?} {large:?}");
    assert_eq!(large[1].size(), egui::vec2(300.0, 240.0));
    assert!(large[1].top() > small[1].bottom(), "{small:?} {large:?}");
}

// RC-ATTACHMENT-1.2, 1.6: a finished picture keeps the frame's round corners, one with a progress
// bar under it is square there; the download arrow is accent-colored.
#[test]
fn a_finished_picture_is_round_at_every_corner() {
    for (status, round) in [
        (AttachmentStatus::Complete, true),
        (AttachmentStatus::Uploading, false),
    ] {
        let mut harness = harness(vec![AttachmentData {
            status: Some(status),
            ..image("sky", "sky.png", "test://200x120")
        }]);
        harness.run_steps(4);
        let at = harness.rect_of(Role::Button, "View sky.png");
        let picture = crate::drawing::painted_rects(&harness.output().shapes)
            .into_iter()
            .find(|rect| rect.rect == at && rect.brush.is_some());
        let corner = picture.map(|picture| picture.corner_radius);
        assert_eq!(corner.map(|corner| corner.sw > 0), Some(round));
        assert_eq!(corner.map(|corner| corner.nw > 0), Some(true));
        if round {
            let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
            let arrow = harness.rect_of(Role::Button, "Download sky.png");
            let drawn = crate::drawing::points_in(&harness.output().shapes, theme.accent_ink());
            assert!(drawn.iter().any(|point| arrow.contains(*point)));
        }
    }
}

// RC-ATTACHMENT-3.2: the wheel scrolls a row too long for its room to its last attachment.
#[test]
fn a_row_of_attachments_scrolls_to_its_end() {
    let mut narrow = group(150.0);
    narrow.run();
    let border = rusty_theme::Theme::of_ctx(&narrow.ctx).border();
    let end = |harness: &Harness<'_, Vec<usize>>| {
        let frames = crate::drawing::rings_in(&harness.output().shapes, border);
        frames
            .iter()
            .map(|(frame, _)| frame.right())
            .fold(0.0, f32::max)
    };
    assert!(end(&narrow) > 150.0);
    let row = crate::drawing::rings_in(&narrow.output().shapes, border)[0].0;
    narrow.hover_at(egui::pos2(75.0, row.center().y));
    for _ in 0..4 {
        narrow.event(super::support::wheel_event(egui::vec2(-400.0, 0.0)));
        narrow.run_steps(10);
    }
    assert!(end(&narrow) <= 150.0, "{}", end(&narrow));
}

/// A message composer `width` wide holding `count` PDFs as a list, and its frame's color.
#[cfg(feature = "conversation")]
fn composer_with_files(width: f32, count: usize) -> Harness<'static, ()> {
    let files: Vec<AttachmentData> = (0..count)
        .map(|index| pdf(&index.to_string(), &format!("Wiring diagram {index}.pdf")))
        .collect();
    window(egui::vec2(width + 40.0, 400.0), move |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        let _ = rusty_components::MessageComposer::new("composer")
            .width(width)
            .attachments(|ui| {
                let _ = AttachmentList::new(&files).removes(true).show(ui);
            })
            .show(ui);
    })
}

// RC-ATTACHMENT-2.6, RC-MESSAGE-COMPOSER-1.5: a composer's files share one row, their chips
// narrowing from 220 to 180 points, and past that the row scrolls sideways instead of wrapping;
// the first row starts at the composer's padding.
#[cfg(feature = "conversation")]
#[test]
fn a_composers_files_share_one_row() {
    let remove = |harness: &Harness<'_, ()>, index: usize| {
        harness.rect_of(Role::Button, &format!("Remove Wiring diagram {index}.pdf"))
    };
    // Two chips in a 420-point composer: 406 points inside, 199 each.
    let mut two = composer_with_files(420.0, 2);
    two.run_steps(4);
    let (first, second) = (remove(&two, 0), remove(&two, 1));
    assert_eq!(first.top(), second.top(), "one row");
    assert!(
        (second.left() - first.left() - (199.0 + 8.0)).abs() < 0.5,
        "{first:?} {second:?}"
    );
    let border = rusty_theme::Theme::of_ctx(&two.ctx).border();
    // A chip is 199 points wide, the composer's own frame 420.
    let chip = crate::drawing::rings_in(&two.output().shapes, border)
        .into_iter()
        .find(|(ring, _)| ring.width() < 300.0)
        .expect("a chip's frame")
        .0;
    // The composer's frame is the widest outline drawn.
    let composer = crate::drawing::outlines(&two.output().shapes)
        .into_iter()
        .fold(egui::Rect::NOTHING, |widest, rect| {
            if rect.width() > widest.width() {
                rect
            } else {
                widest
            }
        });
    assert_eq!(chip.top() - composer.top(), 7.0, "{composer:?} {chip:?}");

    // Five at 180 points are wider than the composer: one row, the last ones out of view.
    let mut five = composer_with_files(420.0, 5);
    five.run_steps(4);
    let tops: Vec<f32> = (0..5).map(|index| remove(&five, index).top()).collect();
    assert!(
        tops.iter().all(|top| (top - tops[0]).abs() < 0.5),
        "{tops:?}"
    );
    assert!(
        (remove(&five, 1).left() - remove(&five, 0).left() - 188.0).abs() < 0.5,
        "180-point chips"
    );
    let row_end = five
        .output()
        .shapes
        .iter()
        .filter(|clipped| matches!(&clipped.shape, egui::Shape::Rect(rect) if rect.stroke.color == border))
        .map(|clipped| (clipped.shape.visual_bounding_rect().right(), clipped.clip_rect.right()))
        .fold((0.0_f32, f32::INFINITY), |(end, clip), (right, edge)| {
            (end.max(right), clip.min(edge))
        });
    assert!(row_end.1 <= 430.0, "{row_end:?}");
    assert!(remove(&five, 4).left() > 420.0, "the last ones out of view");
}

// RC-ATTACHMENT-2.6: a button after a composer's row says how many files are out of view and turns
// the row to them, until the last one shows.
#[cfg(feature = "conversation")]
#[test]
fn a_composers_row_tells_of_the_files_past_its_end() {
    let mut harness = composer_with_files(420.0, 5);
    harness.run_steps(6);
    let (more, file) = (
        harness.rect_of(Role::Button, "3 more files"),
        harness.rect_of(Role::Button, "Remove Wiring diagram 0.pdf"),
    );
    assert!(
        (more.center().y - file.center().y).abs() < 2.0,
        "{more:?} {file:?}"
    );
    harness.click(Role::Button, "3 more files").run_steps(12);
    assert!(!harness.shows(Role::Button, "3 more files"));
    for _ in 0..4 {
        let more = ["2 more files", "1 more file"]
            .into_iter()
            .find(|more| harness.shows(Role::Button, more));
        if let Some(more) = more {
            harness.click(Role::Button, more).run_steps(12);
        }
    }
    let last = harness.rect_of(Role::Button, "Remove Wiring diagram 4.pdf");
    assert!(last.right() < 440.0, "{last:?}");
    assert!(!harness.shows(Role::Button, "1 more file"));
    let mut two = composer_with_files(420.0, 2);
    two.run_steps(6);
    assert!(!two.shows(Role::Button, "1 more file"));
}
