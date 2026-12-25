//! The file labs: file upload and file field. The lab stands in for the system file chooser (each
//! press of the command offers the next sample files) and for the owner's uploads (they advance
//! over a second or two, then join the value).

use egui::Ui;
use rusty_components::{
    DrawnSignature, FileDropZone, FileField, FileFieldItem, FileFieldResponse, FileUpload,
    FileUploadItem, FileUploadResponse, FileUploadVariant, FileVerdict, ImageSignature,
    OfferedFile, SIGNATURE_SPACE, SignatureMode, SignaturePad, SignatureStroke, SignatureValue,
    file_drop_taken,
};

use crate::{
    collection_labs::install_lab_images,
    section::{caption, column, row_top_gap, section},
};

const MB: u64 = 1024 * 1024;
const KB: u64 = 1024;

/// An upload the lab runs: it advances from `started`, or stays where it is when `held`.
#[derive(Clone, Debug)]
struct Running {
    item: FileUploadItem,
    mime: String,
    started: f64,
    held: bool,
}

/// The file labs' state.
#[derive(Debug)]
pub struct FileState {
    attachments: Vec<FileFieldItem>,
    attachments_saved: Vec<FileFieldItem>,
    attachment_uploads: Vec<Running>,
    photo: Vec<FileFieldItem>,
    photo_uploads: Vec<Running>,
    listed: Vec<FileUploadItem>,
    zone: Vec<FileUploadItem>,
    chooser: usize,
    pending_offer: Option<Vec<OfferedFile>>,
    photo_offer: Vec<OfferedFile>,
    zone_offer: Vec<OfferedFile>,
    next_id: usize,
    events: Vec<String>,
    /// The files dropped on the two host panels, and what the window's own handler got.
    panels: [Vec<String>; 2],
    window_drops: usize,
    signature: Option<SignatureValue>,
    signature_offer: Option<SignatureOffer>,
    initials: Option<SignatureValue>,
    approver: Option<SignatureValue>,
}

/// What the lab's stand-in chooser or clipboard hands the signature pad next.
#[derive(Clone, Copy, Debug)]
enum SignatureOffer {
    Image,
    NoPaste,
}

fn stored(id: &str, name: &str, mime: &str, size: u64) -> FileFieldItem {
    FileFieldItem::new(id, name)
        .mime(mime)
        .size(size)
        .download_url(format!("https://example.com/files/{id}"))
}

impl Default for FileState {
    fn default() -> Self {
        let report = stored(
            "report",
            "Quarterly report.pdf",
            "application/pdf",
            1_250 * KB,
        );
        let photo =
            stored("photo", "Site photo.jpg", "image/jpeg", 640 * KB).preview("lab://landscape");
        let notes = stored("notes", "Meeting notes.txt", "text/plain", 3 * KB);
        let budget = stored(
            "budget",
            "Budget plan.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            48 * KB,
        );
        Self {
            attachments: vec![report.clone(), photo.clone(), budget],
            attachments_saved: vec![report, photo, notes],
            attachment_uploads: vec![
                Running {
                    item: FileUploadItem::new("plan", "Floor plan.png")
                        .mime("image/png")
                        .size(820 * KB)
                        .progress(45.0),
                    mime: "image/png".to_owned(),
                    started: 0.0,
                    held: true,
                },
                Running {
                    item: FileUploadItem::new("scan", "Broken scan.pdf")
                        .mime("application/pdf")
                        .size(2 * MB)
                        .error("The server refused the file."),
                    mime: "application/pdf".to_owned(),
                    started: 0.0,
                    held: true,
                },
            ],
            photo: Vec::new(),
            photo_uploads: Vec::new(),
            listed: vec![
                FileUploadItem::new("a", "Contract draft.pdf")
                    .mime("application/pdf")
                    .size(320 * KB),
                FileUploadItem::new("b", "Harbour.jpg")
                    .mime("image/jpeg")
                    .size(1_800 * KB)
                    .preview("lab://landscape")
                    .progress(100.0),
                FileUploadItem::new("c", "Interview.mp3")
                    .mime("audio/mpeg")
                    .size(6 * MB)
                    .progress(62.0),
                FileUploadItem::new("d", "Walkthrough.mp4")
                    .mime("video/mp4")
                    .size(48 * MB)
                    .error("The upload timed out."),
            ],
            zone: vec![
                FileUploadItem::new("z1", "contacts.csv")
                    .mime("text/csv")
                    .size(12 * KB),
            ],
            chooser: 0,
            pending_offer: None,
            photo_offer: Vec::new(),
            zone_offer: Vec::new(),
            next_id: 0,
            events: Vec::new(),
            panels: [Vec::new(), Vec::new()],
            window_drops: 0,
            signature: None,
            signature_offer: None,
            initials: Some(SignatureValue::Drawn(DrawnSignature {
                paths: sample_drawing().paths.get(..1).unwrap_or_default().to_vec(),
                ..sample_drawing()
            })),
            approver: Some(SignatureValue::Image(ImageSignature {
                src: String::new(),
                mime: "image/png".to_owned(),
                width: 320,
                height: 90,
            })),
        }
    }
}

/// What the stand-in chooser offers on each press, in turn.
fn chooser_batch(index: usize) -> Vec<OfferedFile> {
    match index % 3 {
        0 => vec![OfferedFile::new("Floor plan v2.png", "image/png", 760 * KB)],
        1 => vec![
            OfferedFile::new("Site survey.pdf", "application/pdf", 2 * MB),
            OfferedFile::new("installer.dmg", "application/x-apple-diskimage", 80 * MB),
            OfferedFile::new("Survey video.mp4", "video/mp4", 48 * MB),
        ],
        _ => vec![OfferedFile::new(
            "Broken scan 2.pdf",
            "application/pdf",
            900 * KB,
        )],
    }
}

fn report(events: &mut Vec<String>, name: &str, upload: &FileUploadResponse) {
    if !upload.selected.is_empty() {
        let names: Vec<&str> = upload
            .selected
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        events.push(format!("{name}: selected {}", names.join(", ")));
    }
    if !upload.rejected.is_empty() {
        events.push(format!("{name}: refused {} file(s)", upload.rejected.len()));
    }
    if let Some(removed) = &upload.removed {
        events.push(format!("{name}: remove {removed}"));
    }
    if let Some(moved) = &upload.moved {
        events.push(format!(
            "{name}: move {} beside {}",
            moved.key, moved.target_key
        ));
    }
    if events.len() > 4 {
        events.drain(..events.len() - 4);
    }
}

/// Starts the owner's upload of each selected file.
fn start_uploads(
    uploads: &mut Vec<Running>,
    selected: &[OfferedFile],
    next_id: &mut usize,
    now: f64,
) {
    for file in selected {
        *next_id += 1;
        uploads.push(Running {
            item: FileUploadItem::new(format!("upload-{next_id}"), file.name.as_str())
                .mime(file.mime.as_str())
                .size(file.size)
                .progress(0.0),
            mime: file.mime.clone(),
            started: now,
            held: false,
        });
    }
}

/// Advances the running uploads; a finished one joins `value` as a stored file, and a file
/// named `Broken…` fails.
fn advance(ui: &Ui, uploads: &mut Vec<Running>, value: &mut Vec<FileFieldItem>, now: f64) {
    let mut done = Vec::new();
    for (index, running) in uploads.iter_mut().enumerate() {
        if running.held || running.item.error.is_some() {
            continue;
        }
        let progress = ((now - running.started) * 60.0).min(100.0) as f32;
        if running.item.name.starts_with("Broken") && progress > 30.0 {
            running.item.error = Some("The server refused the file.".to_owned());
            running.item.progress = Some(30.0);
            continue;
        }
        running.item.progress = Some(progress);
        if progress >= 100.0 {
            done.push(index);
        }
        ui.ctx().request_repaint();
    }
    for index in done.into_iter().rev() {
        let running = uploads.remove(index);
        let id = running.item.id.replace("upload-", "file-");
        let mut item = stored(
            &id,
            &running.item.name,
            &running.mime,
            running.item.size.unwrap_or(0),
        );
        if running.mime.starts_with("image/") {
            item = item.preview("lab://landscape");
        }
        value.push(item);
    }
}

fn field_events(state: &mut FileState, name: &str, response: &FileFieldResponse) {
    if !response.selected.is_empty() {
        let names: Vec<&str> = response
            .selected
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        state
            .events
            .push(format!("{name}: uploading {}", names.join(", ")));
    }
    if !response.rejected.is_empty() {
        state.events.push(format!(
            "{name}: refused {} file(s)",
            response.rejected.len()
        ));
    }
    if response.field.committed.is_some() {
        state.events.push(format!("{name}: committed"));
    }
    if state.events.len() > 4 {
        let extra = state.events.len() - 4;
        state.events.drain(..extra);
    }
}

/// File field: an attachments field with changes against the saved files, a photo drop zone,
/// and read-only and disabled fields.
pub fn file_field(ui: &mut Ui, state: &mut FileState) {
    install_lab_images(ui.ctx());
    let now = ui.input(|input| input.time);
    advance(
        ui,
        &mut state.attachment_uploads,
        &mut state.attachments,
        now,
    );
    advance(ui, &mut state.photo_uploads, &mut state.photo, now);
    section(
        ui,
        "Attachments",
        "Held files with download links, an upload in progress and a failed one; the edit added Budget plan.xlsx and removed Meeting notes.txt, which can be put back. Add files offers the next sample files.",
        |ui| {
            let uploads: Vec<FileUploadItem> = state
                .attachment_uploads
                .iter()
                .map(|running| running.item.clone())
                .collect();
            let offer = state.chooser_offer();
            let response = FileField::new("Attachments", &mut state.attachments)
                .committed(state.attachments_saved.clone())
                .allows_multiple(true)
                .allows_reordering(true)
                .show_restore_button(true)
                .accepted_file_types(&[".pdf", "image/*", ".xlsx", ".txt"])
                .max_size(10 * MB)
                .max_files(6)
                .uploads(&uploads)
                .offer(offer)
                .description("PDF, images, spreadsheets or text, up to 10 MB each")
                .show(ui);
            if response.browse_requested {
                state.chooser += 1;
                state.pending_offer = Some(chooser_batch(state.chooser - 1));
            }
            if let Some(removed) = &response.upload_removed {
                state
                    .attachment_uploads
                    .retain(|running| &running.item.id != removed);
            }
            start_uploads(
                &mut state.attachment_uploads,
                &response.selected,
                &mut state.next_id,
                now,
            );
            field_events(state, "Attachments", &response);
            for event in &state.events {
                caption(ui, event);
            }
        },
    );
    section(
        ui,
        "Photo drop zone",
        "A single-image field: drop an image on the zone or press Browse. Its description names the accepted kind and the limits.",
        |ui| {
            let uploads: Vec<FileUploadItem> = state
                .photo_uploads
                .iter()
                .map(|running| running.item.clone())
                .collect();
            let offer = std::mem::take(&mut state.photo_offer);
            let response = FileField::new("Profile photo", &mut state.photo)
                .variant(FileUploadVariant::Dropzone)
                .accepted_file_types(&["image/*"])
                .max_size(2 * MB)
                .uploads(&uploads)
                .offer(offer)
                .required(true)
                .show(ui);
            if response.browse_requested {
                state.photo_offer = vec![OfferedFile::new("Portrait.png", "image/png", 410 * KB)];
            }
            if let Some(removed) = &response.upload_removed {
                state
                    .photo_uploads
                    .retain(|running| &running.item.id != removed);
            }
            start_uploads(
                &mut state.photo_uploads,
                &response.selected,
                &mut state.next_id,
                now,
            );
        },
    );
    section(
        ui,
        "Read-only and disabled",
        "Read-only lists the files with their download links and no command; disabled dims the command and the remove buttons.",
        |ui| {
            row_top_gap(ui, 24.0, |ui| {
                let mut held = state.attachments_saved.clone();
                column(ui, 320.0, |ui| {
                    let _ = FileField::new("Signed copies", &mut held)
                        .allows_multiple(true)
                        .read_only(true)
                        .width(320.0)
                        .show(ui);
                });
                let mut held = state
                    .attachments_saved
                    .get(..2)
                    .unwrap_or_default()
                    .to_vec();
                column(ui, 320.0, |ui| {
                    let _ = FileField::new("Archived files", &mut held)
                        .allows_multiple(true)
                        .enabled(false)
                        .width(320.0)
                        .show(ui);
                });
            });
        },
    );
    crate::option_labs::file_field(ui);
}

impl FileState {
    fn chooser_offer(&mut self) -> Vec<OfferedFile> {
        self.pending_offer.take().unwrap_or_default()
    }
}

/// File upload: the button with listed files in each state, a drop zone with the owner's check,
/// and a read-only list.
pub fn file_upload(ui: &mut Ui, state: &mut FileState) {
    install_lab_images(ui.ctx());
    section(
        ui,
        "Button and listed files",
        "Listed files in each state: selected, complete, uploading and failed, each with its preview or type glyph, size and remove button; drag a handle or press Alt+Arrow to reorder.",
        |ui| {
            let offer = state.pending_offer.take().unwrap_or_default();
            let response = FileUpload::new("Upload files")
                .allows_multiple(true)
                .max_size(50 * MB)
                .files(&state.listed)
                .offer(offer)
                .removable(true)
                .reorderable(true)
                .show(ui);
            if response.browse_requested {
                state.chooser += 1;
                state.pending_offer = Some(chooser_batch(state.chooser - 1));
            }
            for file in &response.selected {
                state.next_id += 1;
                state.listed.push(
                    FileUploadItem::new(format!("n{}", state.next_id), file.name.as_str())
                        .mime(file.mime.as_str())
                        .size(file.size),
                );
            }
            if let Some(removed) = &response.removed {
                state.listed.retain(|file| &file.id != removed);
            }
            if let Some(moved) = &response.moved {
                moved.apply(&mut state.listed, |file| file.id.as_str());
            }
            report(&mut state.events, "Upload", &response);
            for event in &state.events {
                caption(ui, event);
            }
        },
    );
    section(
        ui,
        "Drop zone with the owner's check",
        "Accepts CSV and text files, up to five; the owner refuses a name already listed. Drop files here or press Browse.",
        |ui| {
            let listed: Vec<String> = state.zone.iter().map(|file| file.name.clone()).collect();
            let offer = std::mem::take(&mut state.zone_offer);
            let response = FileUpload::new("Import contacts")
                .variant(FileUploadVariant::Dropzone)
                .accepted_file_types(&[".csv", ".txt"])
                .allows_multiple(true)
                .max_files(5)
                .files(&state.zone)
                .offer(offer)
                .removable(true)
                .validate_file(move |file, _| {
                    if listed.contains(&file.name) {
                        FileVerdict::Refuse("is already listed".to_owned())
                    } else {
                        FileVerdict::Accept
                    }
                })
                .show(ui);
            if response.browse_requested {
                state.zone_offer = vec![
                    OfferedFile::new("contacts.csv", "text/csv", 12 * KB),
                    OfferedFile::new("suppliers.csv", "text/csv", 8 * KB),
                    OfferedFile::new("logo.png", "image/png", 40 * KB),
                ];
            }
            for file in &response.selected {
                state.next_id += 1;
                state.zone.push(
                    FileUploadItem::new(format!("z{}", state.next_id), file.name.as_str())
                        .mime(file.mime.as_str())
                        .size(file.size),
                );
            }
            if let Some(removed) = &response.removed {
                state.zone.retain(|file| &file.id != removed);
            }
        },
    );
    section(
        ui,
        "Host panels that take files",
        "Two plain panels of the host's own, which take files as the drop zone does: drop a file on one and only that one lists it. The window's own drop handler counts the drops no panel took.",
        |ui| host_panels(ui, state),
    );
    section(
        ui,
        "Read-only",
        "The files keep their previews and sizes; there is no command and no removal.",
        |ui| {
            let _ = FileUpload::new("Upload files")
                .files(
                    state
                        .listed
                        .get(..2.min(state.listed.len()))
                        .unwrap_or_default(),
                )
                .files_label("Shared files")
                .read_only(true)
                .id_salt("read-only upload")
                .show(ui);
        },
    );
    crate::option_labs::file_upload(ui);
}

/// Two host panels that take files (RC-FILE-UPLOAD-4), and the window's own handler, which
/// leaves the drops a panel took alone.
fn host_panels(ui: &mut Ui, state: &mut FileState) {
    ui.horizontal_top(|ui| {
        for (index, label) in ["Inbox", "Archive"].into_iter().enumerate() {
            let shown = FileDropZone::new(label).label(label).show(ui, |ui| {
                ui.set_width(220.0);
                ui.set_min_height(96.0);
                ui.vertical(|ui| {
                    ui.strong(label);
                    let names = state.panels.get(index).map_or(&[][..], Vec::as_slice);
                    if names.is_empty() {
                        caption(ui, "Drop files here");
                    }
                    for name in names {
                        ui.label(name);
                    }
                });
            });
            if let Some(names) = state.panels.get_mut(index) {
                names.extend(shown.dropped.into_iter().map(|file| file.name));
            }
        }
    });
    let dropped = ui.input(|input| !input.raw.dropped_files.is_empty());
    if dropped && !file_drop_taken(ui.ctx()) {
        state.window_drops += 1;
    }
    caption(
        ui,
        &format!("Drops the window's handler took: {}", state.window_drops),
    );
}

/// A wavy line through the drawing space, as a drawn stroke.
fn sample_stroke(points: &[(f32, f32)]) -> String {
    let Some((&(x, y), rest)) = points.split_first() else {
        return String::new();
    };
    let mut stroke = SignatureStroke::new(egui::pos2(x, y));
    for &(x, y) in rest {
        stroke.add(egui::pos2(x, y));
    }
    stroke.path().to_owned()
}

/// A drawn signature of two strokes: a looping name and an underline.
fn sample_drawing() -> DrawnSignature {
    let name: Vec<(f32, f32)> = (0..=120)
        .map(|step| {
            let t = step as f32 / 120.0;
            let x = 60.0 + t * 420.0;
            let y = 110.0 - 45.0 * (t * 18.0).sin() * (1.0 - t * 0.5) - 20.0 * (t * 3.0).cos();
            (x, y)
        })
        .collect();
    let underline: Vec<(f32, f32)> = (0..=20)
        .map(|step| {
            (
                80.0 + step as f32 * 21.0,
                165.0 - (step as f32 * 0.3).sin() * 6.0,
            )
        })
        .collect();
    DrawnSignature {
        width: SIGNATURE_SPACE.0,
        height: SIGNATURE_SPACE.1,
        paths: vec![sample_stroke(&name), sample_stroke(&underline)],
    }
}

/// A transparent PNG of a dark signature-like curve, 320 by 90 pixels: the lab's stand-in for
/// an image chosen from a file.
#[expect(
    clippy::expect_used,
    reason = "encoding a drawn image in memory cannot fail"
)]
fn sample_png() -> Vec<u8> {
    let (width, height) = (320_u32, 90_u32);
    let mut pixels = image::RgbaImage::new(width, height);
    for step in 0..4000 {
        let t = step as f32 / 4000.0;
        let x = 16.0 + t * 288.0;
        let y = 45.0 - 24.0 * (t * 14.0).sin() * (1.0 - t * 0.4);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let px = (x as u32).saturating_add_signed(dx).min(width - 1);
                let py = (y as u32).saturating_add_signed(dy).min(height - 1);
                pixels.put_pixel(px, py, image::Rgba([28, 40, 92, 255]));
            }
        }
    }
    let mut bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    image::ImageEncoder::write_image(
        encoder,
        pixels.as_raw(),
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )
    .expect("encoding a drawn image in memory cannot fail");
    bytes
}

/// Signature pad: every mode with a sample image upload, a drawn signature against its saved
/// one, and read-only and disabled pads.
pub fn signature_pad(ui: &mut Ui, state: &mut FileState) {
    rusty_components::install_picture_loader(ui.ctx());
    section(
        ui,
        "Draw, type or give an image",
        "Draw with the pointer, switch to Type to sign with your name, or to Image: Upload image offers a sample PNG and Paste image finds the clipboard empty.",
        |ui| {
            let mut pad = SignaturePad::new("Signature", &mut state.signature)
                .required(true)
                .description("Sign as you would on paper.");
            match state.signature_offer.take() {
                Some(SignatureOffer::Image) => pad = pad.offer_image(sample_png(), "image/png"),
                Some(SignatureOffer::NoPaste) => pad = pad.no_image_pasted(),
                None => {}
            }
            let response = pad.show(ui);
            if response.upload_requested {
                state.signature_offer = Some(SignatureOffer::Image);
            }
            if response.paste_requested {
                state.signature_offer = Some(SignatureOffer::NoPaste);
            }
            if response.committed {
                state.events.push("Signature: committed".to_owned());
            }
        },
    );
    section(
        ui,
        "Saved drawing",
        "A drawn signature with its saved copy: a new stroke or Undo stroke marks it changed, and the restore button puts the saved one back.",
        |ui| {
            let _ = SignaturePad::new("Initials", &mut state.initials)
                .modes(&[SignatureMode::Draw])
                .committed(Some(SignatureValue::Drawn(sample_drawing())))
                .show_restore_button(true)
                .show(ui);
        },
    );
    section(
        ui,
        "Read-only and disabled",
        "A typed signature, read-only, and an image signature, disabled: both refuse every change.",
        |ui| {
            row_top_gap(ui, 24.0, |ui| {
                column(ui, 300.0, |ui| {
                    let mut typed = Some(SignatureValue::Typed("Ada Park".to_owned()));
                    let _ = SignaturePad::new("Witness", &mut typed)
                        .read_only(true)
                        .show(ui);
                });
                column(ui, 300.0, |ui| {
                    let _ = SignaturePad::new("Approver", &mut state.approver)
                        .enabled(false)
                        .show(ui);
                });
            });
        },
    );
}
