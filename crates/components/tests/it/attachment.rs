//! Behaviour of attachments and attachment lists, driven by role and label as a user would.

use std::sync::Arc;

use egui::{
    ColorImage, Context, Role,
    load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{AttachmentData, AttachmentList, AttachmentListResponse, AttachmentStatus};

/// Serves `test://ok` as a small picture; every other `test://` address fails.
struct TestImages;

impl ImageLoader for TestImages {
    fn id(&self) -> &'static str {
        "attachment-test-images"
    }

    fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        match uri {
            "test://ok" => Ok(ImagePoll::Ready {
                image: Arc::new(ColorImage::filled([40, 30], egui::Color32::BLUE)),
            }),
            other if other.starts_with("test://") => Err(LoadError::Loading("missing".to_owned())),
            _ => Err(LoadError::NotSupported),
        }
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

struct Host {
    files: Vec<AttachmentData>,
    events: Vec<AttachmentListResponse>,
}

fn harness(files: Vec<AttachmentData>) -> Harness<'static, Host> {
    let schemes = vec!["test".to_owned()];
    Harness::builder()
        .with_size(egui::vec2(800.0, 500.0))
        .build_ui_state(
            move |ui, host: &mut Host| {
                ui.ctx().add_image_loader(Arc::new(TestImages));
                let response = AttachmentList::new(&host.files)
                    .schemes(&schemes)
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
            Host {
                files,
                events: Vec::new(),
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

// RC-ATTACHMENT-1.3, 1.6, 1.7, 2.1, 2.3: a named list of chips, each with its name, size,
// Download and remove, reporting by id.
#[test]
fn lists_chips_with_their_controls() {
    let mut harness = harness(vec![pdf("a", "plan.pdf"), pdf("b", "notes.pdf")]);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::List, "Attachments")
            .is_some()
    );
    harness.get_by_label("plan.pdf");
    assert_eq!(harness.query_all_by_label("1.5 KB").count(), 2);
    harness
        .get_by_role_and_label(Role::Button, "Download notes.pdf")
        .click();
    harness.run();
    assert_eq!(harness.state().events[0].downloaded.as_deref(), Some("b"));
    harness
        .get_by_role_and_label(Role::Button, "Remove plan.pdf")
        .click();
    harness.run();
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
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Download big.zip")
            .is_none()
    );
    harness.get_by_label("bad.txt could not be uploaded.");
    harness.get_by_label("Retry").click();
    harness.run();
    assert_eq!(harness.state().events[0].retried.as_deref(), Some("f"));
}

// RC-ATTACHMENT-1.2, 1.8, 2.2: an image shows as a preview button; one whose address fails, or
// is unsafe, is a chip.
#[test]
fn images_preview_and_fall_back_to_chips() {
    let image = |id: &str, name: &str, url: &str| AttachmentData {
        url: Some(url.to_owned()),
        ..AttachmentData::new(id, name, "image/png")
    };
    let mut harness = harness(vec![
        image("ok", "sky.png", "test://ok"),
        image("gone", "lost.png", "test://gone"),
        image("bad", "trick.png", "javascript:alert(1)"),
    ]);
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "View sky.png")
        .click();
    harness.run();
    assert_eq!(harness.state().events[0].previewed.as_deref(), Some("ok"));
    // RC-ATTACHMENT-2.2: the preview opens the gallery's viewer on that image.
    harness.get_by_role_and_label(Role::Dialog, "sky.png");
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(harness.query_by_role(Role::Dialog).is_none());
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "View lost.png")
            .is_none()
    );
    harness.get_by_label("lost.png");
    harness.get_by_label("trick.png");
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
    harness
        .get_by_role_and_label(Role::Button, "Remove b.pdf")
        .focus();
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Remove c.pdf")
            .is_focused()
    );
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::Button, "Remove a.pdf")
            .is_focused()
    );
}

// RC-ATTACHMENT-2.1: a list wraps onto a new row when the next attachment would overflow.
#[test]
fn wraps_rows_to_the_available_width() {
    let image = |id: &str, name: &str, url: &str| AttachmentData {
        url: Some(url.to_owned()),
        ..AttachmentData::new(id, name, "image/png")
    };
    let mut harness = harness(vec![
        image("a", "a.png", "test://ok"),
        image("b", "b.png", "test://ok"),
        image("c", "c.png", "test://ok"),
        image("d", "d.png", "test://ok"),
        image("gone", "lost.png", "test://gone"),
    ]);
    harness.run();
    let rect = |label: &str| harness.get_by_label(label).rect();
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
    for (url, opens) in [
        ("https://example.com/page.html", true),
        ("http://example.com/page.html", true),
        // Nothing but a web page resolves a relative address (RC-ATTACHMENT-1.6).
        ("/files/page.html", cfg!(target_arch = "wasm32")),
        ("data:text/html,<p>Hello</p>", false),
        ("blob:https://example.com/1", false),
        ("bytes://page", false),
    ] {
        let mut own = Harness::new_ui(|ui| {
            let files = [file(url)];
            let _ = AttachmentList::new(&files).show(ui);
        });
        own.run();
        let button = own.query_by_role_and_label(Role::Button, "Download page.html");
        assert_eq!(button.is_some(), opens, "{url}");

        let mut host = harness(vec![file(url)]);
        host.run();
        host.get_by_role_and_label(Role::Button, "Download page.html")
            .click();
        host.run();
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
    let mut kept = |topic: u32| {
        harness.state_mut().files = (0..4)
            .map(|index| {
                AttachmentData::new(
                    format!("{topic}-{index}"),
                    format!("notes-{index}.txt"),
                    "text/plain",
                )
            })
            .collect();
        harness.run_steps(4);
        harness.ctx.data(egui::util::IdTypeMap::len)
    };
    let first = (0..3).map(&mut kept).last();
    let later = (3..9).map(&mut kept).last();
    assert_eq!(first, later);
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
                        url: Some("test://ok".to_owned()),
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
    long.get_by_role_and_label(Role::Button, "View 0.png")
        .click();
    long.run_steps(4);
    assert!(long.query_by_label_contains("of 30").is_some());
}
