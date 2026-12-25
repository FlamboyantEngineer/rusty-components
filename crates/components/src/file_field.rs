//! File field: a field whose value is an ordered list of stored files, built on the file upload
//! (`specs/FILE-FIELD.md`, after ui-components' `FileField`).

use std::collections::HashMap;

use egui::{Align, Layout, Margin, Stroke, Ui, UiBuilder, Vec2, WidgetInfo};
use rusty_theme::{Size, Theme};

use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::{
    Button, FileRejection, FileUpload, FileUploadItem, FileUploadVariant, FileVerdict, Issue,
    MultipleFileBehavior, OfferedFile, PickResponse,
    common::setters,
    field_value::{
        Control, FieldOptions, PickRules, Saved, field_option_setters, restore_button,
        show_pick_field,
    },
    file_upload::{FileStatus, file_glyph, format_bytes},
    strings,
};

/// A file a file field holds: a reference to a file the owner stored, not its bytes
/// (`FileFieldItem`).
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct FileFieldItem {
    /// Unique among the field's files.
    pub id: String,
    /// The file's name.
    pub name: String,
    /// The size in bytes.
    pub size: Option<u64>,
    /// The MIME type, which picks the file's glyph.
    pub mime: Option<String>,
    /// An image source for the thumbnail.
    pub preview: Option<String>,
    /// Where the file downloads from: the file then offers a download link.
    pub download_url: Option<String>,
}

impl FileFieldItem {
    /// A stored file `id` named `name`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            ..Self::default()
        }
    }

    setters! {
        /// The size in bytes.
        size(size: u64) = Some(size);
        /// The MIME type.
        mime(mime: impl Into<String>) = Some(mime.into());
        /// The thumbnail's image source.
        preview(uri: impl Into<String>) = Some(uri.into());
        /// Where the file downloads from.
        download_url(url: impl Into<String>) = Some(url.into());
    }

    fn listed(&self, added: bool) -> FileUploadItem {
        FileUploadItem {
            id: self.id.clone(),
            name: self.name.clone(),
            size: self.size,
            mime: self.mime.clone(),
            preview: self.preview.clone(),
            progress: None,
            error: None,
            added,
        }
    }
}

/// The value with a removed committed file put back before the first file that follows it in
/// the committed order, or at the end (RC-FILE-FIELD-3.2).
pub fn restore_file_item(
    value: &[FileFieldItem],
    committed: &[FileFieldItem],
    item: &FileFieldItem,
) -> Vec<FileFieldItem> {
    let order = |id: &str| committed.iter().position(|file| file.id == id);
    let position = order(&item.id).unwrap_or(committed.len());
    let at = value
        .iter()
        .position(|file| order(&file.id).is_some_and(|index| index > position))
        .unwrap_or(value.len());
    let mut next = value.to_vec();
    next.insert(at, item.clone());
    next
}

/// What a file field did this frame.
#[derive(Debug)]
pub struct FileFieldResponse {
    /// The field's change, commit, dirty state and validation.
    pub field: PickResponse<Vec<FileFieldItem>>,
    /// The command asked for the system file chooser: open it and hand its files back through
    /// [`FileField::offer`].
    pub browse_requested: bool,
    /// The offered files that passed the checks (`onSelect`): upload them, list them through
    /// [`FileField::uploads`], then add the stored files to the value.
    pub selected: Vec<OfferedFile>,
    /// The offered files that were refused, and why (`onReject`).
    pub rejected: Vec<FileRejection>,
    /// A dropped folder could not be read (`onError`).
    pub read_failure: Option<String>,
    /// An upload row's remove button asked to cancel the upload or dismiss its error
    /// (`onUploadRemove`).
    pub upload_removed: Option<String>,
    /// An upload is still running, so a form waits for the field (RC-FILE-FIELD-2.4).
    pub pending: bool,
}

/// A caller's check of the list.
type ListCheck<'a> = Box<dyn Fn(&[FileFieldItem]) -> Vec<Issue> + 'a>;

/// A caller's drawing for a held file.
type HeldDrawing<'a> = Box<dyn Fn(&mut Ui, &FileFieldItem) -> bool + 'a>;

/// A field whose value is a list of stored files: the file upload chooses and checks new files
/// and hands them to the owner, who uploads them, lists the uploads and adds the stored files to
/// the value. Held files show their preview or glyph, size, a download link and a remove button;
/// while the field is dirty, added files are marked and removed ones can be put back
/// (RC-FILE-FIELD-1 to 3).
#[must_use = "show it with `.show(ui)`"]
pub struct FileField<'a> {
    options: FieldOptions,
    value: &'a mut Vec<FileFieldItem>,
    committed: Option<Saved<Vec<FileFieldItem>>>,
    validate: Option<ListCheck<'a>>,
    upload: FileUpload<'a>,
    uploads: &'a [FileUploadItem],
    multiple: bool,
    directory: bool,
    max_files: Option<usize>,
    reordering: bool,
    hide_removed_label: bool,
    actions: Option<HeldDrawing<'a>>,
    preview: Option<HeldDrawing<'a>>,
}

impl<'a> FileField<'a> {
    /// A field named `label` holding the files in `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Vec<FileFieldItem>) -> Self {
        let mut options = FieldOptions::new(label.into());
        // `.ui-file-field .ui-file-field__upload { width: 100% }` of the upload's 360 pixels.
        options.width = Some(360.0);
        Self {
            options,
            value,
            committed: None,
            validate: None,
            upload: FileUpload::new(""),
            uploads: &[],
            multiple: false,
            directory: false,
            max_files: None,
            reordering: false,
            hide_removed_label: false,
            actions: None,
            preview: None,
        }
    }

    field_option_setters!();

    /// The saved files, which the field shows dirty against: added files are marked and
    /// removed ones listed below with a way back.
    pub fn committed(mut self, committed: Vec<FileFieldItem>) -> Self {
        self.committed = Some(Saved(committed));
        self
    }

    /// The caller's check of the list.
    pub fn validate(mut self, validate: impl Fn(&[FileFieldItem]) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// The command: a button (the default) or a drop zone.
    pub fn variant(mut self, variant: FileUploadVariant) -> Self {
        self.upload = self.upload.variant(variant);
        self
    }

    /// Extensions, MIME types or families the field accepts; any file without.
    pub fn accepted_file_types<S: AsRef<str>>(mut self, types: &[S]) -> Self {
        self.upload = self.upload.accepted_file_types(types);
        self
    }

    /// The largest accepted file, in bytes.
    pub fn max_size(mut self, bytes: u64) -> Self {
        self.upload = self.upload.max_size(bytes);
        self
    }

    /// The smallest accepted file, in bytes.
    pub fn min_size(mut self, bytes: u64) -> Self {
        self.upload = self.upload.min_size(bytes);
        self
    }

    setters! {
        /// The most files the field holds, counting the value and the uploads; 1 by default without
        /// [`FileField::allows_multiple`].
        max_files(count: usize) = Some(count);
        /// Holds several files.
        allows_multiple(multiple: bool) => multiple = multiple;
    }

    /// Several files offered at once to a single-file field: the first only, or all refused.
    pub fn multiple_file_behavior(mut self, behavior: MultipleFileBehavior) -> Self {
        self.upload = self.upload.multiple_file_behavior(behavior);
        self
    }

    /// Reads dropped folders for their files; implies several files.
    pub fn accept_directory(mut self, accept: bool) -> Self {
        self.directory = accept;
        self
    }

    /// The owner's check of each offered file.
    pub fn validate_file(
        mut self,
        validate: impl Fn(&OfferedFile, &[OfferedFile]) -> FileVerdict + 'a,
    ) -> Self {
        self.upload = self.upload.validate_file(validate);
        self
    }

    /// The files the owner's chooser returned this frame.
    pub fn offer(mut self, files: Vec<OfferedFile>) -> Self {
        self.upload = self.upload.offer(files);
        self
    }

    setters! {
        /// The owner's uploads in flight or failed, listed after the held files.
        uploads(uploads: &'a [FileUploadItem]) = uploads;
        /// Lets the reader reorder the held files; each move commits the value.
        allows_reordering(reordering: bool) => reordering = reordering;
        /// Leaves out the visible `Removed files` title; the group keeps it as its name.
        hide_removed_label(hide: bool) = hide;
        /// Draws a held file's actions after its download link (`renderFileActions`).
        file_actions(actions: impl Fn(&mut Ui, &FileFieldItem) -> bool + 'a)
            => actions = Some(Box::new(actions));
        /// Draws a held file's preview in place of its thumbnail or glyph (`renderFilePreview`).
        file_preview(preview: impl Fn(&mut Ui, &FileFieldItem) -> bool + 'a)
            => preview = Some(Box::new(preview));
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> FileFieldResponse {
        let Self {
            options,
            value,
            committed,
            validate,
            upload,
            uploads,
            multiple,
            directory,
            max_files,
            reordering,
            hide_removed_label,
            actions,
            preview,
        } = self;
        let multiple = multiple || directory;
        let max_files = max_files.or((!multiple).then_some(1));
        let committed = committed.map(|saved| saved.0);
        let empty = |value: &Vec<FileFieldItem>| value.is_empty();
        let issues = |value: &Vec<FileFieldItem>| {
            validate
                .as_ref()
                .map(|validate| validate(value))
                .unwrap_or_default()
        };
        // A form waits for the files on their way (RC-FILE-FIELD-2.4).
        let pending = uploads
            .iter()
            .any(|upload| upload.status() == FileStatus::Uploading);
        let rules = PickRules {
            empty: &empty,
            issues: &issues,
            pending,
        };
        // Each removed file has its own restore button; the field has none of its own.
        let mut field_options = options.clone();
        field_options.show_restore_button = false;
        let mut report = Report::default();
        let label = options.label.clone();
        let field = show_pick_field(
            ui,
            &field_options,
            value,
            committed.as_ref(),
            &rules,
            |ui, context, value, state| {
                ui.vertical(|ui| {
                    let changes = committed
                        .as_ref()
                        .filter(|committed| *committed != value)
                        .map(|committed| compare(value, committed));
                    let mut listed: Vec<FileUploadItem> = value
                        .iter()
                        .map(|item| {
                            let added = changes
                                .as_ref()
                                .is_some_and(|changes| changes.added.contains(&item.id));
                            item.listed(added)
                        })
                        .collect();
                    listed.extend(uploads.iter().cloned());
                    let held: HashMap<&str, &FileFieldItem> =
                        value.iter().map(|item| (item.id.as_str(), item)).collect();
                    let own = if multiple {
                        strings::ADD_FILES
                    } else {
                        strings::ADD_FILE
                    };
                    let mut upload: FileUpload<'_> = upload;
                    upload = upload
                        .allows_multiple(multiple)
                        .accept_directory(directory)
                        .files(&listed)
                        .files_label(label.as_str())
                        .removable(true)
                        .reorderable(reordering)
                        .enabled(state.enabled)
                        .read_only(options.read_only)
                        .width(ui.available_width())
                        .id_salt(("file-field", &label))
                        .file_actions(|ui, file| {
                            let Some(item) = held.get(file.id.as_str()) else {
                                return false;
                            };
                            let mut drew = false;
                            if let Some(url) = &item.download_url {
                                download_link(ui, item, url);
                                drew = true;
                            }
                            if let Some(actions) = &actions {
                                drew |= actions(ui, item);
                            }
                            drew
                        })
                        .file_preview(|ui, file| {
                            let Some(item) = held.get(file.id.as_str()) else {
                                return false;
                            };
                            preview.as_ref().is_some_and(|preview| preview(ui, item))
                        });
                    own.clone_into(&mut upload.label);
                    let command = if upload.variant == FileUploadVariant::Dropzone {
                        strings::BROWSE
                    } else {
                        own
                    };
                    upload.name_prefix = Some(label.clone());
                    upload.dashed = !state.enabled;
                    upload.invalid = state.invalid();
                    if let Some(max) = max_files {
                        upload = upload.max_files(max);
                    }
                    let shown = upload.show(ui);
                    let mut pick = None;
                    if let Some(removed) = &shown.removed {
                        if held.contains_key(removed.as_str()) {
                            pick = Some(
                                value
                                    .iter()
                                    .filter(|item| &item.id != removed)
                                    .cloned()
                                    .collect(),
                            );
                        } else {
                            report.upload_removed = Some(removed.clone());
                        }
                    }
                    if let Some(step) = &shown.moved
                        && held.contains_key(step.key.as_str())
                        && held.contains_key(step.target_key.as_str())
                    {
                        let mut next = value.clone();
                        if step.apply(&mut next, |item| item.id.as_str()) {
                            pick = Some(next);
                        }
                    }
                    let mut focus_within = shown.focus_within;
                    if let (Some(changes), Some(committed)) = (&changes, &committed)
                        && !changes.removed.is_empty()
                    {
                        let locked = !state.enabled || options.read_only;
                        let restored = removed_files(
                            ui,
                            &changes.removed,
                            RemovedOptions {
                                hide_label: hide_removed_label,
                                restore: options.show_restore_button,
                                enabled: !(shown.full || locked),
                                size: options.size,
                                field: context.id,
                            },
                        );
                        focus_within |= restored.focus_within;
                        if let Some(item) = restored.restored
                            && !shown.full
                        {
                            pick = Some(restore_file_item(value, committed, item));
                        }
                    }
                    report.browse_requested = shown.browse_requested;
                    report.selected = shown.selected;
                    report.rejected = shown.rejected;
                    report.read_failure = shown.read_failure;
                    let name = (!options.read_only).then(|| format!("{label} {command}"));
                    Control {
                        // The command takes the focus of a restore button that goes.
                        stop: Some(shown.response.id),
                        response: shown.response,
                        pick,
                        focus_within,
                        name,
                    }
                })
                .inner
            },
        );
        FileFieldResponse {
            field,
            browse_requested: report.browse_requested,
            selected: report.selected,
            rejected: report.rejected,
            read_failure: report.read_failure,
            upload_removed: report.upload_removed,
            pending,
        }
    }
}

#[derive(Default)]
struct Report {
    browse_requested: bool,
    selected: Vec<OfferedFile>,
    rejected: Vec<FileRejection>,
    read_failure: Option<String>,
    upload_removed: Option<String>,
}

/// The files an edit added to the committed files, and the committed files it removed.
struct Changes {
    added: Vec<String>,
    removed: Vec<FileFieldItem>,
}

fn compare(value: &[FileFieldItem], committed: &[FileFieldItem]) -> Changes {
    Changes {
        added: value
            .iter()
            .filter(|item| !committed.iter().any(|kept| kept.id == item.id))
            .map(|item| item.id.clone())
            .collect(),
        removed: committed
            .iter()
            .filter(|kept| !value.iter().any(|item| item.id == kept.id))
            .cloned()
            .collect(),
    }
}

/// A held file's download link: the download glyph, named `Download <name>`, opening the file
/// in a new tab (RC-FILE-FIELD-2.1).
fn download_link(ui: &mut Ui, item: &FileFieldItem, url: &str) {
    let link = ui.add(Button::download(&Theme::of(ui), &item.name));
    accesskit_node(ui.ctx(), link.id, &mut |node| {
        node.set_role(egui::accesskit::Role::Link);
    });
    if link.clicked() {
        crate::common::press::open_link(ui.ctx(), url, true);
    }
}

#[derive(Clone, Copy)]
struct RemovedOptions {
    hide_label: bool,
    restore: bool,
    enabled: bool,
    size: Size,
    /// The field, which hands on the focus of a restore button that goes.
    field: egui::Id,
}

struct Restored<'r> {
    restored: Option<&'r FileFieldItem>,
    focus_within: bool,
}

/// The committed files the value no longer holds, below the list in a group titled `Removed
/// files`: each with its glyph, its struck name, its size, its download link and a restore button
/// at the row's end (RC-FILE-FIELD-3.2).
fn removed_files<'r>(
    ui: &mut Ui,
    removed: &'r [FileFieldItem],
    options: RemovedOptions,
) -> Restored<'r> {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let danger = tokens.danger.color();
    let mut restored = None;
    let mut focus_within = false;
    let group = ui.scope_builder(
        UiBuilder::new().layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if !options.hide_label {
                ui.label(
                    crate::common::rich(
                        &theme,
                        strings::REMOVED_FILES,
                        theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
                    )
                    .color(theme.muted()),
                );
            }
            for item in removed {
                let radius = rusty_theme::radius(tokens.radius);
                let frame = egui::Frame::new()
                    .corner_radius(radius)
                    .inner_margin(Margin {
                        left: 8,
                        right: 4,
                        top: 4,
                        bottom: 4,
                    });
                let shown = frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let row = ui.scope_id().with(("removed-file", &item.id));
                    let side = tokens.icon_size_lg;
                    let name = |ui: &mut Ui| {
                        ui.add(
                            egui::Label::new(
                                crate::common::rich_body(ui, item.name.as_str())
                                    .strikethrough()
                                    .color(danger),
                            )
                            .truncate(),
                        );
                    };
                    let trail = |ui: &mut Ui| {
                        // As tall as its buttons, with them or without.
                        ui.set_min_height(Size::Sm.control_height(tokens));
                        if let Some(size) = item.size {
                            ui.label(
                                crate::common::rich(
                                    &theme,
                                    format_bytes(size),
                                    theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
                                )
                                .color(theme.muted()),
                            );
                        }
                        if let Some(url) = &item.download_url {
                            download_link(ui, item, url);
                        }
                        if options.restore {
                            let button = crate::common::enabled_ui(ui, options.enabled, |ui| {
                                restore_button(
                                    ui,
                                    ui.make_persistent_id(("restore-file", &item.id)),
                                    &item.name,
                                    options.size,
                                )
                            })
                            .inner;
                            crate::focus::watch(&button, options.field);
                            focus_within |= button.has_focus();
                            if button.clicked() {
                                restored = Some(item);
                            }
                        }
                    };
                    let gap = 8.0;
                    let drawn = crate::common::row_with_trail(
                        ui,
                        row,
                        Align::Center,
                        side,
                        gap,
                        name,
                        trail,
                    );
                    let icon = egui::Rect::from_min_size(
                        egui::pos2(drawn.left(), drawn.center().y - side / 2.0),
                        Vec2::splat(side),
                    );
                    file_glyph(item.mime.as_deref().unwrap_or_default()).paint(
                        ui.painter(),
                        icon,
                        theme.muted(),
                    );
                });
                crate::file_upload::paint_border(
                    ui,
                    shown.response.rect,
                    radius,
                    Stroke::new(1.0, danger),
                    true,
                );
            }
        },
    );
    group.response.describe(&|| {
        WidgetInfo::labeled(egui::accesskit::Role::Group, true, strings::REMOVED_FILES)
    });
    Restored {
        restored,
        focus_within,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_a_file_in_its_committed_place() {
        let files: Vec<FileFieldItem> = ["a", "b", "c"]
            .iter()
            .map(|id| FileFieldItem::new(*id, *id))
            .collect();
        let value = vec![files[0].clone(), files[2].clone()];
        let restored = restore_file_item(&value, &files, &files[1]);
        let ids: Vec<&str> = restored.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
    }
}
