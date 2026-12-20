//! Images in comments: the composer's add-image button, drops and uploads, and threads whose
//! comments lay images out in rows, alone at a size and inside sentences (RC-COMMENT-COMPOSER-3,
//! RC-COMMENT-THREAD-3.6).

use egui::Ui;
use rusty_components::{
    Checkbox, CommentAuthor, CommentComposer, CommentComposerImagesResponse, CommentFormat,
    CommentImageData, CommentImageSize, CommentThread, ImageUpload, ImageUploadStatus,
    ReplyOptions, ThreadComment, ThreadComposerKey, pending_image_source, serialize_comment_image,
};

use crate::{
    collection_labs::install_lab_images,
    section::{caption, section},
};

/// The lab's host: the sources it keeps (`scene:<n>`, `badge:<n>`) as the lab image loader's
/// addresses; anything else, such as a web address, it keeps nothing for.
pub(crate) fn resolve(source: &str) -> Option<String> {
    if let Some(seed) = source.strip_prefix("scene:") {
        return Some(format!("lab://scene/{seed}"));
    }
    source
        .strip_prefix("badge:")
        .map(|seed| format!("lab://badge/{seed}"))
}

/// An upload the lab's host runs: done after two seconds, or failed when asked.
#[derive(Debug, Clone)]
struct Running {
    upload: ImageUpload,
    started: f64,
    fails: bool,
    /// The scene it stores.
    seed: u32,
}

/// What the image samples keep between frames.
#[derive(Debug, Default)]
pub struct ImageLabState {
    uploads: Vec<Running>,
    picked: u32,
    fail_next: bool,
    posted: Vec<String>,
    insert_reply: Vec<CommentImageData>,
    insert_thread: Option<(ThreadComposerKey, Vec<CommentImageData>)>,
    replies: Vec<ThreadComment>,
    last: Option<String>,
}

const UPLOAD_SECONDS: f64 = 2.0;

impl ImageLabState {
    /// Moves the uploads on: each reports its share, then is stored or fails.
    fn tick(&mut self, now: f64, ui: &Ui) {
        for run in &mut self.uploads {
            if !matches!(run.upload.status, ImageUploadStatus::Uploading(_)) {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)] // A share from 0 to 1.
            let share = ((now - run.started) / UPLOAD_SECONDS) as f32;
            run.upload.status = if share < 1.0 {
                ui.ctx().request_repaint();
                ImageUploadStatus::Uploading(Some(share.max(0.0)))
            } else if run.fails {
                ImageUploadStatus::Failed
            } else {
                ImageUploadStatus::Stored {
                    source: format!("scene:{}", run.seed),
                    alt: Some(format!("Sample scene {}", run.seed)),
                }
            };
        }
    }

    /// Starts an upload for the next sample scene, as if the reader chose its file; answers the
    /// pending image to put into the draft.
    fn pick(&mut self, now: f64) -> CommentImageData {
        self.picked += 1;
        self.start(&format!("lab-{}", self.picked), now)
    }

    fn start(&mut self, id: &str, now: f64) -> CommentImageData {
        let seed = self.picked % 5;
        self.uploads.push(Running {
            upload: ImageUpload::new(id).preview(format!("lab://scene/{seed}")),
            started: now,
            fails: std::mem::take(&mut self.fail_next),
            seed,
        });
        CommentImageData::new(pending_image_source(id), "")
    }

    /// Acts on what a composer reported: the add-image button, drops, retries and removals.
    fn host(&mut self, images: CommentComposerImagesResponse, now: f64) -> Vec<CommentImageData> {
        let mut insert = Vec::new();
        if images.add_image {
            insert.push(self.pick(now));
        }
        for dropped in images.dropped {
            self.picked += 1;
            let _ = self.start(&dropped.id, now);
        }
        for id in images.retried {
            if let Some(run) = self.uploads.iter_mut().find(|r| r.upload.id == id) {
                run.started = now;
                run.fails = false;
                run.upload.status = ImageUploadStatus::Uploading(Some(0.0));
            }
        }
        self.uploads
            .retain(|run| !images.dropped_uploads.contains(&run.upload.id));
        if images.refused > 0 {
            self.last = Some(format!("{} dropped files refused", images.refused));
        }
        insert
    }

    fn uploads(&self) -> Vec<ImageUpload> {
        self.uploads.iter().map(|run| run.upload.clone()).collect()
    }
}

fn token(source: &str, alt: &str, size: Option<CommentImageSize>) -> String {
    let mut image = CommentImageData::new(source, alt);
    image.size = size;
    serialize_comment_image(&image).unwrap_or_default()
}

/// The comment composer lab's image section.
pub fn composer_images(ui: &mut Ui, state: &mut ImageLabState) {
    install_lab_images(ui.ctx());
    let now = ui.input(|i| i.time);
    state.tick(now, ui);
    section(
        ui,
        "Images",
        "The image button adds a sample picture on a line of its own; image files dropped on the box go in too. Each uploads for two seconds, with Retry when it fails; its menu sets the size, the description or removes it. Submit waits for every upload.",
        |ui| {
            let uploads = state.uploads();
            let insert = std::mem::take(&mut state.insert_reply);
            let composer = CommentComposer::new("lab-images")
                .label("Comment")
                .width(460.0)
                .images(&resolve)
                .uploads(&uploads)
                .insert_images(insert)
                .show(ui);
            state.insert_reply = state.host(composer.images, now);
            if let Some(text) = composer.submitted {
                state.posted.push(text);
            }
            ui.add(Checkbox::new(&mut state.fail_next, "Fail the next upload"));
            caption(
                ui,
                state.posted.last().map_or(
                    "Post to see the stored text with its image tokens.",
                    String::as_str,
                ),
            );
            ui.add_space(12.0);
            let draft = format!(
                "Two views side by side:\n{} {}\nThe badge {} sits in the sentence.\n{}",
                token("scene:1", "Morning view", Some(CommentImageSize::Medium)),
                token("scene:2", "Evening view", Some(CommentImageSize::Medium)),
                token("badge:3", "Badge", None),
                token("https://example.com/a.png", "An outside address", None),
            );
            let _ = CommentComposer::new("lab-images-draft")
                .label("Edit comment")
                .default_value(draft)
                .width(460.0)
                .images(&resolve)
                .show(ui);
        },
    );
}

fn author(name: &str) -> CommentAuthor {
    CommentAuthor::new(name)
}

/// The comment thread lab's image section.
pub fn thread_images(ui: &mut Ui, state: &mut ImageLabState) {
    install_lab_images(ui.ctx());
    let now = ui.input(|i| i.time);
    state.tick(now, ui);
    section(
        ui,
        "Images",
        "A row of unsized images shares the width; small, medium and full set an image's own width; an image inside a sentence sits at the text's height; a source the host keeps nothing for shows its description. Pressing a picture opens the viewer. The reply box takes images too.",
        |ui| {
            let mut comments = vec![
                ThreadComment::new(
                    "i1",
                    author("Ana Lopez"),
                    format!(
                        "Three takes on the hills:\n{} {} {}\nWhich one reads best?",
                        token("scene:0", "First take", None),
                        token("scene:1", "Second take", None),
                        token("scene:2", "Third take", None),
                    ),
                )
                .time("2025-12-15T09:00:00Z"),
                ThreadComment::new(
                    "i2",
                    author("Ben Okafor"),
                    format!(
                        "The second, marked {} here. A close-up:\n{}\nAnd the full frame:\n{}",
                        token("badge:2", "Marker", None),
                        token("scene:3", "Close-up", Some(CommentImageSize::Small)),
                        token("scene:4", "Full frame", Some(CommentImageSize::Full)),
                    ),
                )
                .time("2025-12-15T09:30:00Z"),
                ThreadComment::new(
                    "i3",
                    author("Chloe Martin"),
                    format!(
                        "**Agreed.** Notes:\n\n- warmer sky\n- {} for scale\n\n{}",
                        token("badge:1", "Scale badge", None),
                        token(
                            "https://example.com/b.png",
                            "A picture from an outside address",
                            None
                        ),
                    ),
                )
                .format(CommentFormat::Markdown)
                .time("2025-12-15T10:00:00Z"),
            ];
            comments.extend(state.replies.iter().cloned());
            let uploads = state.uploads();
            let mut thread = CommentThread::new("lab-images-thread", &comments)
                .quote("The hills at dawn")
                .now(1_765_800_000.0)
                .images(&resolve)
                .uploads(&uploads)
                .reply(ReplyOptions::default())
                .width(480.0);
            if let Some((key, images)) = state.insert_thread.take() {
                thread = thread.insert_images(key, images);
            }
            let shown = thread.show(ui);
            let add_for = shown.add_image.clone();
            let insert = state.host(shown.images, now);
            if let Some(key) = add_for
                && !insert.is_empty()
            {
                state.insert_thread = Some((key, insert));
            }
            if let Some(text) = shown.replied {
                let id = format!("r{}", state.replies.len());
                state
                    .replies
                    .push(ThreadComment::new(id, author("You"), text).editable(true, true));
            }
            if let Some((id, text)) = shown.edited
                && let Some(reply) = state.replies.iter_mut().find(|r| r.id == id)
            {
                reply.text = text;
            }
            if let Some(last) = &state.last {
                caption(ui, last);
            }
        },
    );
}
