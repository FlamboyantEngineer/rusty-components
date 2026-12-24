//! Images in comments: the composer's add-image button, uploads, image menu and drops, and the
//! images a comment's text shows, driven by role and label as a user would.

use std::sync::Arc;

use egui::{
    ColorImage, Context, Role,
    load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint},
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    CommentComposer, CommentFormat, CommentImageData, CommentImageSize, CommentText, ImageUpload,
    ImageUploadStatus, pending_image_source, serialize_comment_image,
};

/// Serves `test://<w>x<h>` as a picture of that size; anything else under `test://` fails.
struct TestImages;

impl ImageLoader for TestImages {
    fn id(&self) -> &'static str {
        "comment-image-test-images"
    }

    fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        let Some(size) = uri.strip_prefix("test://") else {
            return Err(LoadError::NotSupported);
        };
        let mut parts = size.split('x').map(str::parse::<usize>);
        match (parts.next(), parts.next()) {
            (Some(Ok(w)), Some(Ok(h))) => Ok(ImagePoll::Ready {
                image: Arc::new(ColorImage::filled([w, h], egui::Color32::BLUE)),
            }),
            _ => Err(LoadError::Loading("missing".to_owned())),
        }
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

/// A file dropped in a test: a path and no bytes.
#[derive(Debug)]
struct TestFile(std::path::PathBuf);

impl egui::DroppedFile for TestFile {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}

fn install(ctx: &Context) {
    let id = egui::Id::unique("comment-image-test-loader");
    if ctx.data(|d| d.get_temp::<bool>(id)).is_none() {
        ctx.add_image_loader(Arc::new(TestImages));
        ctx.data_mut(|d| d.insert_temp(id, true));
    }
}

/// The host keeps `stored:<w>x<h>` sources.
fn resolve(source: &str) -> Option<String> {
    source
        .strip_prefix("stored:")
        .map(|size| format!("test://{size}"))
}

fn token(source: &str, alt: &str, size: Option<CommentImageSize>) -> String {
    let mut image = CommentImageData::new(source, alt);
    image.size = size;
    serialize_comment_image(&image).unwrap()
}

#[derive(Default)]
struct Host {
    uploads: Vec<ImageUpload>,
    insert: Vec<CommentImageData>,
    add_pressed: u32,
    retried: Vec<String>,
    stopped: Vec<String>,
    dropped: Vec<String>,
    submitted: Option<String>,
    draft: String,
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 700.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                install(ui.ctx());
                let shown = CommentComposer::new("composer")
                    .label("Reply")
                    .width(480.0)
                    .images(&resolve)
                    .uploads(&host.uploads)
                    .insert_images(std::mem::take(&mut host.insert))
                    .show(ui);
                if shown.images.add_image {
                    host.add_pressed += 1;
                }
                host.retried.extend(shown.images.retried);
                host.stopped.extend(shown.images.dropped_uploads);
                host.dropped
                    .extend(shown.images.dropped.into_iter().map(|d| d.id));
                if shown.submitted.is_some() {
                    host.submitted = shown.submitted;
                }
                host.draft = shown.draft;
            },
            host,
        )
}

fn submit_enabled(harness: &Harness<'_, Host>) -> bool {
    !harness
        .get_by_role_and_label(Role::Button, "Comment")
        .accesskit_node()
        .is_disabled()
}

// RC-COMMENT-COMPOSER-3.2, RC-COMMENT-COMPOSER-3.3: the add-image button asks the host for files;
// a pending image uploads with its progress and holds the submit back until the host stores it,
// and the stored source replaces the pending one, keeping the host's alt text.
#[test]
fn added_images_upload_before_submitting() {
    let mut harness = harness(Host::default());
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Add image")
        .click();
    harness.run();
    assert_eq!(harness.state().add_pressed, 1);

    harness.state_mut().insert = vec![CommentImageData::new(pending_image_source("u1"), "")];
    harness.state_mut().uploads = vec![
        ImageUpload::new("u1")
            .status(ImageUploadStatus::Uploading(Some(0.4)))
            .preview("test://40x30"),
    ];
    harness.run();
    assert!(harness.state().draft.contains("pending-upload:u1"));
    harness.get_by_label("Uploading image");
    assert!(!submit_enabled(&harness));

    harness.state_mut().uploads[0].status = ImageUploadStatus::Stored {
        source: "stored:40x30".to_owned(),
        alt: Some("Chart".to_owned()),
    };
    harness.run();
    assert_eq!(harness.state().draft, "![Chart](stored:40x30)\n");
    assert!(harness.query_by_label("Uploading image").is_none());
    assert!(submit_enabled(&harness));
    harness
        .get_by_role_and_label(Role::Button, "Comment")
        .click();
    harness.run();
    assert_eq!(
        harness.state().submitted.as_deref(),
        Some("![Chart](stored:40x30)\n")
    );
}

// RC-COMMENT-COMPOSER-3.3: a failed upload shows the error with Retry, which the host hears.
#[test]
fn failed_uploads_offer_retry() {
    let host = Host {
        draft: format!("See {}", token(&pending_image_source("u2"), "", None)),
        uploads: vec![ImageUpload::new("u2").status(ImageUploadStatus::Failed)],
        ..Host::default()
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 700.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                install(ui.ctx());
                let shown = CommentComposer::new("failed")
                    .label("Reply")
                    .default_value(host.draft.clone())
                    .images(&resolve)
                    .uploads(&host.uploads)
                    .show(ui);
                host.retried.extend(shown.images.retried);
            },
            host,
        );
    harness.run();
    harness.get_by_label_contains("could not be uploaded");
    harness.get_by_label("Retry").click();
    harness.run();
    assert_eq!(harness.state().retried, vec!["u2".to_owned()]);
}

// RC-COMMENT-COMPOSER-3.4: the image's menu sets its size and removes it; removing a pending
// image tells the host to stop its upload.
#[test]
fn the_menu_sizes_and_removes() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.state_mut().insert = vec![CommentImageData::new("stored:40x30", "Plan")];
    harness.run();
    assert_eq!(harness.state().draft, "![Plan](stored:40x30)\n");
    harness
        .get_by_role_and_label(Role::Button, "Image options")
        .click();
    harness.run();
    harness.get_by_label("Small").click();
    harness.run();
    assert_eq!(harness.state().draft, "![Plan|small](stored:40x30)\n");

    harness.state_mut().insert = vec![CommentImageData::new(pending_image_source("u3"), "")];
    harness.state_mut().uploads = vec![ImageUpload::new("u3")];
    harness.run();
    let menus = harness.get_all_by_role_and_label(Role::Button, "Image options");
    menus.last().unwrap().click();
    harness.run();
    harness.get_by_label("Remove image").click();
    harness.run();
    assert!(!harness.state().draft.contains("pending-upload"));
    assert_eq!(harness.state().stopped, vec!["u3".to_owned()]);
}

// RC-COMMENT-COMPOSER-3.2: image files dropped on the composer go into the draft as pending
// images for the host to upload; other files are refused.
#[test]
fn dropped_images_go_in() {
    let mut harness = harness(Host::default());
    harness.run();
    let field = harness.get_by_role_and_label(Role::MultilineTextInput, "Reply");
    field.hover();
    harness.run();
    harness
        .input_mut()
        .dropped_files
        .push(Arc::new(TestFile("/tmp/diagram.png".into())));
    harness
        .input_mut()
        .dropped_files
        .push(Arc::new(TestFile("/tmp/notes.txt".into())));
    harness.run();
    assert_eq!(harness.state().dropped.len(), 1);
    let id = &harness.state().dropped[0];
    assert!(harness.state().draft.contains(&pending_image_source(id)));
}

/// Shows `text` with images.
fn text_harness(text: String, format: CommentFormat) -> Harness<'static> {
    Harness::builder()
        .with_size(egui::vec2(600.0, 800.0))
        .build_ui(move |ui| {
            install(ui.ctx());
            ui.add(
                CommentText::new(&text)
                    .format(format)
                    .images(&resolve)
                    .id_salt("text"),
            );
        })
}

// RC-COMMENT-THREAD-3.6: each image that loads is a button named by its alt text that opens the
// viewer; a source the host keeps nothing for shows its alt text.
#[test]
fn text_shows_images_and_opens_the_viewer() {
    let text = format!(
        "Look:\n{} {}\nThe mark {} sits inline. {}",
        token("stored:80x40", "Wide", None),
        token("stored:40x40", "Square", Some(CommentImageSize::Small)),
        token("stored:20x20", "Mark", None),
        token("https://example.com/a.png", "Outside picture", None),
    );
    let mut harness = text_harness(text, CommentFormat::Plain);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "View image: Wide");
    harness.get_by_role_and_label(Role::Button, "View image: Square");
    harness.get_by_role_and_label(Role::Button, "View image: Mark");
    harness.get_by_label_contains("Outside picture");
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "View image: Outside picture")
            .is_none()
    );
    harness
        .get_by_role_and_label(Role::Button, "View image: Square")
        .click();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Square");
    harness.get_by_label("2 of 3");
}

// RC-COMMENT-THREAD-3.6: in Markdown, a line of images is a row of buttons too.
#[test]
fn markdown_rows_show_images() {
    let text = format!(
        "**Before**\n\n{}\n\nAfter",
        token("stored:80x40", "Diagram", Some(CommentImageSize::Full)),
    );
    let mut harness = text_harness(text, CommentFormat::Markdown);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "View image: Diagram");
    harness.get_by_label_contains("After");
}

/// Opens the description editor of the `index`th image of the draft from its menu.
fn describe(harness: &mut Harness<'_, Host>, index: usize) {
    harness
        .get_all_by_role_and_label(Role::Button, "Image options")
        .nth(index)
        .unwrap()
        .click();
    harness.run();
    harness.get_by_label("Edit description").click();
    harness.run();
}

fn description(harness: &Harness<'_, Host>) -> Option<(String, bool)> {
    harness
        .query_by_role_and_label(Role::TextInput, "Image description")
        .map(|field| {
            (
                field.accesskit_node().value().unwrap_or_default(),
                field.is_focused(),
            )
        })
}

// RC-COMMENT-COMPOSER-3.4: Edit description opens a focused field; Enter and Save write it,
// Escape and Cancel leave the image as it was.
#[test]
fn the_menu_edits_the_description() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.state_mut().insert = vec![CommentImageData::new("stored:40x30", "")];
    harness.run();
    describe(&mut harness, 0);
    assert_eq!(description(&harness), Some((String::new(), true)));
    harness
        .get_by_role_and_label(Role::TextInput, "Image description")
        .type_text("Plan");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(harness.state().draft, "![Plan](stored:40x30)\n");
    assert_eq!(description(&harness), None);

    for by_key in [true, false] {
        describe(&mut harness, 0);
        assert_eq!(description(&harness), Some(("Plan".to_owned(), true)));
        harness
            .get_by_role_and_label(Role::TextInput, "Image description")
            .type_text(" B");
        harness.run();
        if by_key {
            harness.key_press(egui::Key::Escape);
        } else {
            harness
                .get_all_by_role_and_label(Role::Button, "Cancel")
                .next()
                .unwrap()
                .click();
        }
        harness.run();
        assert_eq!(description(&harness), None);
        assert_eq!(harness.state().draft, "![Plan](stored:40x30)\n");
    }

    describe(&mut harness, 0);
    harness
        .get_by_role_and_label(Role::TextInput, "Image description")
        .type_text(" C");
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().draft, "![Plan C](stored:40x30)\n");
}

// RC-COMMENT-COMPOSER-3.4: the description goes to the image it was opened for, also when an
// earlier image leaves the draft meanwhile or its own upload is stored.
#[test]
fn a_description_follows_its_image() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.state_mut().insert = vec![
        CommentImageData::new("stored:40x30", "A"),
        CommentImageData::new(pending_image_source("u1"), ""),
        CommentImageData::new("stored:20x20", "C"),
    ];
    harness.state_mut().uploads =
        vec![ImageUpload::new("u1").status(ImageUploadStatus::Uploading(Some(0.5)))];
    harness.run();
    describe(&mut harness, 1);
    harness
        .get_by_role_and_label(Role::TextInput, "Image description")
        .type_text("B");
    harness.run();
    harness
        .get_all_by_role_and_label(Role::Button, "Image options")
        .next()
        .unwrap()
        .click();
    harness.run();
    harness.get_by_label("Remove image").click();
    harness.run();
    harness.state_mut().uploads[0].status = ImageUploadStatus::Stored {
        source: "stored:30x30".to_owned(),
        alt: None,
    };
    harness.run();
    assert_eq!(description(&harness).map(|d| d.0).as_deref(), Some("B"));
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(
        harness.state().draft,
        "![B](stored:30x30) ![C](stored:20x20)\n"
    );
}

// RC-COMMENT-COMPOSER-3.5: an image's address reaches the composer only through `resolve`; a
// source it answers nothing for, such as a web address, shows its alt text and loads nothing.
#[test]
fn rc_comment_composer_3_5_unresolved_sources_show_their_alt_text() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.state_mut().insert = vec![
        CommentImageData::new("stored:40x30", "Kept chart"),
        CommentImageData::new("https://example.com/a.png", "Web picture"),
    ];
    harness.run_steps(3);
    let texts: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|text| text.text)
        .collect();
    assert!(
        texts.iter().any(|text| text.contains("Web picture")),
        "the unresolved image reads as its alt text: {texts:?}"
    );
    assert_eq!(
        texts
            .iter()
            .filter(|text| *text == "Image unavailable")
            .count(),
        1,
        "only the unresolved one has no picture: {texts:?}"
    );
    // The draft's text shows the resolved picture inline, and its row a thumbnail; the
    // unresolved one's row shows none.
    let row = crate::drawing::painted_text(&harness, "Web picture").rect;
    let in_row = harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| matches!(&clipped.shape, egui::Shape::Rect(rect)
            if rect.brush.is_some() && rect.rect.center().y > row.top() - 16.0 && rect.rect.center().y < row.bottom() + 16.0))
        .count();
    assert_eq!(in_row, 0, "the unresolved image loads nothing");
    assert_eq!(
        pictures(&harness),
        2,
        "the resolved one, inline and in its row"
    );
}

/// Serves `https://pictures.example/<w>x<h>` as a picture of that size, as a web host would.
struct WebPictures;

impl ImageLoader for WebPictures {
    fn id(&self) -> &'static str {
        "comment-image-test-web-pictures"
    }

    fn load(&self, ctx: &Context, uri: &str, size_hint: SizeHint) -> ImageLoadResult {
        match uri.strip_prefix("https://pictures.example/") {
            Some(size) => TestImages.load(ctx, &format!("test://{size}"), size_hint),
            None => Err(LoadError::NotSupported),
        }
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

/// Shows Markdown `text` without a resolver, its images loading under `policy`.
fn markup_harness(
    text: &'static str,
    policy: rusty_components::MarkupImagePolicy,
) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui(move |ui| {
            let id = egui::Id::unique("comment-image-web-pictures");
            if ui.ctx().data(|d| d.get_temp::<bool>(id)).is_none() {
                ui.ctx().add_image_loader(Arc::new(WebPictures));
                ui.ctx().data_mut(|d| d.insert_temp(id, true));
            }
            ui.add(
                CommentText::new(text)
                    .format(CommentFormat::Markdown)
                    .markup_images(policy)
                    .id_salt("markup"),
            );
        });
    harness.run_steps(4);
    harness
}

// RC-COMMENT-THREAD-3.8: a Markdown image the host does not resolve loads from its address;
// `MarkupImagePolicy::Link` makes it a link instead.
#[test]
fn rc_comment_thread_3_8_unresolved_markdown_images_load_or_link() {
    let text = "See ![Plan](https://pictures.example/40x30) here.";
    let shown = markup_harness(text, rusty_components::MarkupImagePolicy::Show);
    assert_eq!(pictures(&shown), 1, "the picture loads from its address");
    assert!(shown.query_by_role_and_label(Role::Link, "Plan").is_none());
    let linked = markup_harness(text, rusty_components::MarkupImagePolicy::Link);
    assert_eq!(pictures(&linked), 0, "nothing loads");
    linked.get_by_role_and_label(Role::Link, "Plan");
}

// RC-COMMENT-THREAD-3.2: a mention shows as a chip: the name in the medium weight on the accent
// tinted subtly, with the small radius and 4 px padding.
#[test]
fn rc_comment_thread_3_2_mentions_are_chips() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(CommentText::new("Ask @[Ana Lopez](1) today").id_salt("chips"));
    });
    harness.run_steps(2);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let chip = harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) => shape
                .galley
                .job
                .sections
                .iter()
                .find(|section| {
                    shape
                        .galley
                        .job
                        .text
                        .get(section.byte_range.start.0..section.byte_range.end.0)
                        == Some("Ana Lopez")
                })
                .map(|section| section.format.clone()),
            egui::Shape::Noop
            | egui::Shape::Vec(_)
            | egui::Shape::Circle(_)
            | egui::Shape::Ellipse(_)
            | egui::Shape::LineSegment { .. }
            | egui::Shape::Path(_)
            | egui::Shape::Band(_)
            | egui::Shape::Rect(_)
            | egui::Shape::Clear(_)
            | egui::Shape::Mesh(_)
            | egui::Shape::QuadraticBezier(_)
            | egui::Shape::CubicBezier(_)
            | egui::Shape::Callback(_) => None,
        })
        .expect("the name is painted");
    assert_eq!(
        chip.font_id,
        theme.font(chip.font_id.size, rusty_theme::Weight::Medium)
    );
    assert_eq!(
        chip.background,
        rusty_theme::Theme::mix(
            egui::Color32::TRANSPARENT,
            theme.accent(),
            theme.tokens.tint
        )
    );
    assert_eq!(
        chip.background_corner_radius,
        rusty_theme::radius(theme.tokens.radius_sm)
    );
    assert_eq!(chip.background_margin.left, 4);
    assert_eq!(chip.background_margin.right, 4);
}

/// How many pictures the last frame painted: rectangles filled from a texture.
fn pictures<S>(harness: &Harness<'_, S>) -> usize {
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| matches!(&clipped.shape, egui::Shape::Rect(rect) if rect.brush.is_some()))
        .count()
}
