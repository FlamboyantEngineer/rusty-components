//! File upload: chooses files through the owner's file chooser or by drag and drop, checks them
//! and hands the accepted ones to the owner, then lists the files the owner gives back with their
//! upload progress or error (`specs/FILE-UPLOAD.md`, after ui-components' `FileUpload`).

mod list;
mod rules;

use std::hash::{Hash, Hasher};

use egui::{
    Align, Color32, CornerRadius, Id, IdSalt, Layout, Margin, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, DropPosition, Glyph, InlineError,
    common::{file_drop::is_file_target, galley},
    overlay::announcer::Announcer,
    strings,
};

pub use rules::{
    FileRejection, FileValidator, FileVerdict, MultipleFileBehavior, OfferedFile, RejectionReason,
    file_glyph, format_bytes, is_file_type_accepted,
};
use rules::{FileRules, rejection_message};

/// The command: a button, or a drop zone that also offers Browse (RC-FILE-UPLOAD-1.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FileUploadVariant {
    /// A button with the upload glyph: one command among others. The default.
    #[default]
    Button,
    /// A drop target with a title, the description and a Browse button.
    Dropzone,
}

/// Where a listed file's upload stands (`data-status`, RC-FILE-UPLOAD-3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileStatus {
    /// Listed, with no upload progress.
    Selected,
    /// Its progress is below 100.
    Uploading,
    /// Its progress reached 100.
    Complete,
    /// It has an error.
    Error,
}

/// A file the upload lists: what the owner reports about a chosen file or a stored one.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct FileUploadItem {
    /// Unique among the listed files.
    pub id: String,
    /// The file's name.
    pub name: String,
    /// The size in bytes.
    pub size: Option<u64>,
    /// The MIME type, which picks the type glyph.
    pub mime: Option<String>,
    /// An image source for the thumbnail (any URI egui's loaders read).
    pub preview: Option<String>,
    /// The upload's progress, from 0 to 100.
    pub progress: Option<f32>,
    /// Why the upload failed.
    pub error: Option<String>,
    /// An edit added the file to the committed list (`change: 'added'`).
    pub added: bool,
}

impl FileUploadItem {
    /// A file `id` named `name`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            ..Self::default()
        }
    }

    /// The size in bytes.
    pub fn size(mut self, size: u64) -> Self {
        self.size = Some(size);
        self
    }

    /// The MIME type.
    pub fn mime(mut self, mime: impl Into<String>) -> Self {
        self.mime = Some(mime.into());
        self
    }

    /// The thumbnail's image source.
    pub fn preview(mut self, uri: impl Into<String>) -> Self {
        self.preview = Some(uri.into());
        self
    }

    /// The upload's progress, from 0 to 100.
    pub fn progress(mut self, progress: f32) -> Self {
        self.progress = Some(progress);
        self
    }

    /// The upload's error.
    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }

    /// Marks the file added by an edit.
    pub fn added(mut self, added: bool) -> Self {
        self.added = added;
        self
    }

    /// Where its upload stands.
    pub fn status(&self) -> FileStatus {
        match (self.error.is_some(), self.progress) {
            (true, _) => FileStatus::Error,
            (false, Some(progress)) if progress < 100.0 => FileStatus::Uploading,
            (false, Some(_)) => FileStatus::Complete,
            (false, None) => FileStatus::Selected,
        }
    }
}

/// A reader's move of one listed file beside another (`FileUploadMove`, RC-FILE-UPLOAD-3.10).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileUploadMove {
    /// The moved file's id.
    pub key: String,
    /// The file it lands beside.
    pub target_key: String,
    /// Which side of it.
    pub position: DropPosition,
}

impl FileUploadMove {
    /// Applies the move to `items`, whose ids `id_of` reads (`moveFileUploadItem`); returns
    /// whether anything moved.
    pub fn apply<T>(&self, items: &mut Vec<T>, id_of: impl Fn(&T) -> &str) -> bool {
        let Some(from) = items.iter().position(|item| id_of(item) == self.key) else {
            return false;
        };
        if self.key == self.target_key {
            return false;
        }
        let item = items.remove(from);
        let Some(target) = items.iter().position(|item| id_of(item) == self.target_key) else {
            items.insert(from, item);
            return false;
        };
        let at = match self.position {
            DropPosition::Before => target,
            DropPosition::After => target + 1,
        };
        items.insert(at, item);
        true
    }
}

/// A caller's drawing for a listed file: its actions or its preview.
pub type FileDrawing<'a> = Box<dyn Fn(&mut Ui, &FileUploadItem) -> bool + 'a>;

/// What a file upload did this frame.
#[derive(Debug)]
pub struct FileUploadResponse {
    /// The command's button (the drop zone's Browse button); the files list when read-only.
    pub response: Response,
    /// The command asked for the system file chooser: open it with the upload's accepted types
    /// and hand its files back through [`FileUpload::offer`].
    pub browse_requested: bool,
    /// The offered files that passed the checks, in order (`onSelect`).
    pub selected: Vec<OfferedFile>,
    /// The offered files that were refused, and why (`onReject`).
    pub rejected: Vec<FileRejection>,
    /// A dropped folder could not be read: the offer was abandoned (`onError`).
    pub read_failure: Option<String>,
    /// A listed file's remove button asked to remove it (`onRemove`).
    pub removed: Option<String>,
    /// The reader moved a listed file (`reorder.onMove`): apply it and list the files again.
    pub moved: Option<FileUploadMove>,
    /// The upload holds as many files as `max_files` allows, counting the files handed on.
    pub full: bool,
    /// Focus is somewhere in the upload.
    pub focus_within: bool,
}

/// Chooses files through the owner's file chooser or by drag and drop, checks them against the
/// accepted types, the size and count limits and the owner's own check, and hands the accepted
/// ones on; refusals show below the command. The files the owner lists show their thumbnail or
/// type glyph, size, upload progress or error, the owner's actions and a remove button, and can be
/// reordered (RC-FILE-UPLOAD-1 to 3).
///
/// egui has no system file chooser: the command reports [`FileUploadResponse::browse_requested`]
/// and the owner opens one (with `rfd`, say) and passes the files it returns to
/// [`FileUpload::offer`]. Files dropped on the window over the drop zone arrive by themselves.
#[must_use = "show it with `.show(ui)`"]
pub struct FileUpload<'a> {
    pub(crate) label: String,
    pub(crate) variant: FileUploadVariant,
    description: Option<String>,
    rules: FileRules<'a>,
    accept_directory: bool,
    files: &'a [FileUploadItem],
    files_label: Option<String>,
    offer: Vec<OfferedFile>,
    removable: bool,
    reorderable: bool,
    enabled: bool,
    read_only: bool,
    error: Option<String>,
    width: Option<f32>,
    id_salt: Option<IdSalt>,
    actions: Option<FileDrawing<'a>>,
    preview: Option<FileDrawing<'a>>,
    pub(crate) name_prefix: Option<String>,
    pub(crate) dashed: bool,
    pub(crate) invalid: bool,
}

impl<'a> FileUpload<'a> {
    /// An upload whose command reads `label` (the button's text, or the drop zone's title).
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: FileUploadVariant::Button,
            description: None,
            rules: FileRules::default(),
            accept_directory: false,
            files: &[],
            files_label: None,
            offer: Vec::new(),
            removable: false,
            reorderable: false,
            enabled: true,
            read_only: false,
            error: None,
            width: None,
            id_salt: None,
            actions: None,
            preview: None,
            name_prefix: None,
            dashed: false,
            invalid: false,
        }
    }

    /// The command: a button (the default) or a drop zone.
    pub fn variant(mut self, variant: FileUploadVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Help below the command; by default the accepted kinds and the size and count limits.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Extensions (`.pdf`), MIME types (`image/png`) or families (`image/*`); any file without.
    pub fn accepted_file_types<S: AsRef<str>>(mut self, types: &[S]) -> Self {
        self.rules.accepted = types.iter().map(|kind| kind.as_ref().to_owned()).collect();
        self
    }

    /// The largest accepted file, in bytes.
    pub fn max_size(mut self, bytes: u64) -> Self {
        self.rules.max_size = Some(bytes);
        self
    }

    /// The smallest accepted file, in bytes.
    pub fn min_size(mut self, bytes: u64) -> Self {
        self.rules.min_size = Some(bytes);
        self
    }

    /// The most files the upload holds, counting the listed ones.
    pub fn max_files(mut self, count: usize) -> Self {
        self.rules.max_files = Some(count);
        self
    }

    /// Takes several files from one offer.
    pub fn allows_multiple(mut self, multiple: bool) -> Self {
        self.rules.multiple = multiple || self.accept_directory;
        self
    }

    /// Several files offered at once in single-file mode: the first only, or all refused.
    pub fn multiple_file_behavior(mut self, behavior: MultipleFileBehavior) -> Self {
        self.rules.behavior = behavior;
        self
    }

    /// A dropped folder is read, through its subfolders, for its files; implies several files.
    /// Folders can be read only where the system gives paths (not on the web).
    pub fn accept_directory(mut self, accept: bool) -> Self {
        self.accept_directory = accept;
        self.rules.multiple |= accept;
        self
    }

    /// The owner's check of each file that passes the type and size checks.
    pub fn validate_file(
        mut self,
        validate: impl Fn(&OfferedFile, &[OfferedFile]) -> FileVerdict + 'a,
    ) -> Self {
        self.rules.validate = Some(Box::new(validate));
        self
    }

    /// The files to list below the command.
    pub fn files(mut self, files: &'a [FileUploadItem]) -> Self {
        self.files = files;
        self
    }

    /// Names the list of files; `Attachments` by default.
    pub fn files_label(mut self, label: impl Into<String>) -> Self {
        self.files_label = Some(label.into());
        self
    }

    /// The files the owner's chooser returned this frame, checked like dropped files.
    pub fn offer(mut self, files: Vec<OfferedFile>) -> Self {
        self.offer = files;
        self
    }

    /// Shows a remove button on each listed file; [`FileUploadResponse::removed`] reports it.
    pub fn removable(mut self, removable: bool) -> Self {
        self.removable = removable;
        self
    }

    /// Lets the reader reorder the listed files by their drag handles or Alt+ArrowUp and
    /// Alt+ArrowDown; [`FileUploadResponse::moved`] reports each move.
    pub fn reorderable(mut self, reorderable: bool) -> Self {
        self.reorderable = reorderable;
        self
    }

    /// Disables the command, the drop zone and the listed files' buttons.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Lists the files without the command, the refusals and the remove buttons.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Marks the upload invalid with this message (`isInvalid` and `errorMessage`).
    pub fn error(mut self, message: impl Into<String>) -> Self {
        self.error = Some(message.into());
        self
    }

    /// The upload's width; 360 pixels by default (`.ui-file-upload { width: 360px }`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Names the upload's kept state; its label by default.
    pub fn id_salt(mut self, id_salt: impl Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws a listed file's trailing actions, such as an open link (`renderFileActions`);
    /// return whether it drew any.
    pub fn file_actions(mut self, actions: impl Fn(&mut Ui, &FileUploadItem) -> bool + 'a) -> Self {
        self.actions = Some(Box::new(actions));
        self
    }

    /// Draws a listed file's preview in place of its thumbnail or glyph, such as a player
    /// (`renderFilePreview`); return `false` to keep the built-in one.
    pub fn file_preview(mut self, preview: impl Fn(&mut Ui, &FileUploadItem) -> bool + 'a) -> Self {
        self.preview = Some(Box::new(preview));
        self
    }

    /// Draws the upload.
    pub fn show(mut self, ui: &mut Ui) -> FileUploadResponse {
        let salt = self
            .id_salt
            .unwrap_or_else(|| IdSalt::new(self.label.as_str()));
        let id = ui.make_persistent_id(salt);
        let width = self.width.unwrap_or(360.0).min(ui.available_width());
        let mut memory: Memory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let enabled = self.enabled && ui.is_enabled();
        let locked = !enabled || self.read_only;
        // A drag let go while no list drew is over (RC-FOCUS-3.3).
        if crate::common::drag::over(ui.ctx()) {
            memory.drag = None;
        }
        // A new list is the owner's answer: the files handed on count again from it.
        let key = list_key(self.files);
        if key != memory.list_key {
            memory.list_key = key;
            memory.handed = 0;
            // A file removed during its drag takes the drag with it (RC-FILE-UPLOAD-3.10).
            let listed = |key: &String| self.files.iter().any(|file| file.id == *key);
            memory.drag = memory.drag.take().filter(listed);
        }
        let (max_files, listed) = (self.rules.max_files, self.files.len());
        let places =
            move |memory: &Memory| max_files.map(|max| max.saturating_sub(listed + memory.handed));
        let announcer = Announcer::new(id.with("moves"));
        let inner = ui.scope_builder(
            UiBuilder::new().layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut outcome = Outcome::default();
                let command = if self.read_only {
                    None
                } else {
                    let drag_places = places(&memory);
                    Some(match self.variant {
                        FileUploadVariant::Button => self.button_command(ui, enabled),
                        FileUploadVariant::Dropzone => {
                            self.dropzone(ui, id, enabled, drag_places, &mut outcome)
                        }
                    })
                };
                if let Some(command) = &command {
                    memory.command = Some(command.id);
                    outcome.browse = command.clicked();
                }
                // The chooser's files and the drop go through the same checks.
                let mut offer = std::mem::take(&mut self.offer);
                offer.append(&mut outcome.dropped);
                if locked {
                    offer.clear();
                }
                if let Some(failure) = outcome.read_failure.take() {
                    memory.message = Some(failure.clone());
                    outcome.failure = Some(failure);
                } else if !offer.is_empty() {
                    let (accepted, refused) = self.rules.partition(offer, places(&memory));
                    memory.handed += accepted.len();
                    memory.message = (!refused.is_empty()).then(|| rejection_message(&refused));
                    outcome.selected = accepted;
                    outcome.rejected = refused;
                }
                if let Some(error) = &self.error {
                    InlineError::new(error.clone()).show(ui);
                }
                if !self.read_only
                    && let Some(message) = &memory.message
                {
                    InlineError::new(message.clone()).show(ui);
                }
                // The last file went: nothing is left to take the focus but the command.
                if self.files.is_empty() && memory.removing.take().is_some() {
                    memory.focus_command();
                }
                let list = (!self.files.is_empty()).then(|| {
                    list::show(
                        ui,
                        id,
                        &list::ListOptions {
                            files: self.files,
                            label: self
                                .files_label
                                .clone()
                                .unwrap_or_else(|| strings::ATTACHMENTS.to_owned()),
                            removable: self.removable && !self.read_only,
                            reorderable: self.reorderable && !self.read_only,
                            enabled,
                            actions: self.actions.as_deref(),
                            preview: self.preview.as_deref(),
                            dashed: self.dashed,
                        },
                        &mut memory,
                        announcer,
                    )
                });
                if let Some(list) = &list {
                    outcome.removed.clone_from(&list.removed);
                    outcome.moved.clone_from(&list.moved);
                }
                announcer.show(ui);
                (command, list.map(|list| list.response), outcome)
            },
        );
        let (command, list, outcome) = inner.inner;
        // Focus leaves a removed row for the next file's remove button, else the previous one's,
        // else the command (RC-FILE-UPLOAD-3.4).
        if memory.focus_command.take().is_some()
            && let Some(command) = &command
        {
            command.request_focus();
        }
        let full = self
            .rules
            .max_files
            .is_some_and(|max| self.files.len() + memory.handed >= max);
        let focus_within = ui
            .ctx()
            .memory(egui::Memory::focused)
            .and_then(|focused| ui.ctx().read_response(focused))
            .is_some_and(|focused| inner.response.rect.contains_rect(focused.rect));
        ui.data_mut(|data| data.insert_temp(id, memory));
        let response = command.or(list).unwrap_or_else(|| inner.response.clone());
        FileUploadResponse {
            response,
            browse_requested: outcome.browse && !locked,
            selected: outcome.selected,
            rejected: outcome.rejected,
            read_failure: outcome.failure,
            removed: outcome.removed,
            moved: outcome.moved,
            full,
            focus_within,
        }
    }

    /// The command's accessible name: the owner's name, then the command's own text.
    fn command_name(&self, own: &str) -> String {
        match &self.name_prefix {
            Some(prefix) => format!("{prefix} {own}"),
            None => own.to_owned(),
        }
    }

    fn description_text(&self) -> String {
        self.description
            .clone()
            .unwrap_or_else(|| self.rules.description())
    }

    /// The `button` command: a button with the upload glyph, then the help
    /// (`.ui-file-upload { gap: 6px 10px }`).
    fn button_command(&self, ui: &mut Ui, enabled: bool) -> Response {
        let description = self.description_text();
        let name = self.command_name(&self.label);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let button = ui.add(
                Button::new(self.label.as_str())
                    .start_glyph(Glyph::ArrowUpTray)
                    .enabled(enabled)
                    .name(name),
            );
            if !description.is_empty() {
                hint(ui, &description, true);
                describe(ui, button.id, &description);
            }
            button
        })
        .inner
    }

    /// The `dropzone` command: a dashed drop target with the glyph, the title, the help and a
    /// Browse button (`.ui-file-upload__dropzone`); takes the files dropped over it.
    fn dropzone(
        &self,
        ui: &mut Ui,
        id: Id,
        enabled: bool,
        places: Option<usize>,
        outcome: &mut Outcome,
    ) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let description = self.description_text();
        let (hovered, dropped) = ui.input(|input| {
            (
                input
                    .raw
                    .hovered_files
                    .iter()
                    .map(|file| {
                        if file.mime.is_empty() {
                            let name = file
                                .path
                                .as_ref()
                                .and_then(|path| path.file_name())
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            rules::mime_of(&name).to_owned()
                        } else {
                            file.mime.clone()
                        }
                    })
                    .collect::<Vec<_>>(),
                input.raw.dropped_files.clone(),
            )
        });
        // What the drag tells of its files, kept for the drop: a file of an extension
        // `mime_of` does not know has no other type.
        let drag_id = id.with("drag-types");
        if !hovered.is_empty() {
            ui.data_mut(|data| data.insert_temp(drag_id, hovered.clone()));
        }
        let zone_id = id.with("zone-rect");
        let last_rect: Option<Rect> = ui.data(|data| data.get_temp(zone_id));
        // Of the places on the page that take files, only one takes these (RC-FILE-UPLOAD-2.9).
        let drop_target = enabled
            && last_rect.is_some_and(|rect| is_file_target(ui, zone_id, rect))
            && !hovered.is_empty();
        let acceptable = drop_target && self.rules.drag_acceptable(&hovered, places);
        let (border, fill, dashed) = if drop_target && acceptable {
            let success = tokens.success.color();
            (success, theme.tint(success, tokens.tint_subtle), false)
        } else if drop_target {
            let danger = tokens.danger.color();
            (danger, theme.tint(danger, tokens.tint_subtle), false)
        } else if self.error.is_some() || self.invalid {
            (tokens.danger.color(), theme.surface(), true)
        } else {
            (theme.border_strong(), theme.surface(), true)
        };
        let radius = rusty_theme::radius(tokens.radius);
        // `padding: 8px 12px; min-height: 56px; column-gap: 10px`.
        let frame = egui::Frame::new()
            .fill(fill)
            .corner_radius(radius)
            .inner_margin(Margin::symmetric(12, 8));
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(56.0 - 16.0);
            if !enabled {
                ui.set_opacity(tokens.disabled_opacity);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                // The glyph spans both lines (`grid-row: 1 / span 2`): drawn once the row's
                // height is known.
                let side = Size::Md.icon_size(tokens);
                let (icon, _) = ui.allocate_exact_size(vec2(side, 1.0), Sense::hover());
                // By the upload's own id: `ui.scope_id()` is shared by the uploads of one parent.
                let browse_id = id.with("browse-width");
                let browse_width = remembered(ui, browse_id);
                let text_width = (ui.available_width() - browse_width - 10.0).max(0.0);
                ui.allocate_ui_with_layout(
                    vec2(text_width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(text_width);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let title = galley(
                            ui,
                            self.label.as_str(),
                            theme.font(tokens.font_size_md, Weight::Strong),
                        );
                        let (rect, _) = ui.allocate_exact_size(title.size(), Sense::hover());
                        ui.painter().galley(rect.min, title, theme.text());
                        if !description.is_empty() {
                            hint(ui, &description, false);
                        }
                    },
                );
                let before = ui.cursor().min.x;
                let browse = ui.add(
                    Button::new(strings::BROWSE)
                        .size(Size::Sm)
                        .enabled(enabled)
                        .name(self.command_name(strings::BROWSE)),
                );
                ui.data_mut(|data| {
                    data.insert_temp(browse_id, browse.rect.max.x - before);
                });
                let described = if description.is_empty() {
                    self.label.clone()
                } else {
                    format!("{} {description}", self.label)
                };
                describe(ui, browse.id, &described);
                (browse, icon)
            })
            .inner
        });
        let (browse, icon) = shown.inner;
        let row = shown.response.rect.shrink2(vec2(12.0, 8.0));
        Glyph::ArrowUpTray.paint(
            ui.painter(),
            Rect::from_center_size(
                egui::pos2(icon.center().x, row.center().y),
                Vec2::splat(Size::Md.icon_size(tokens)),
            ),
            if enabled {
                theme.accent_ink()
            } else {
                theme.disabled(theme.accent_ink())
            },
        );
        let rect = shown.response.rect;
        ui.data_mut(|data| data.insert_temp(zone_id, rect));
        let hovered_zone = enabled && ui.rect_contains_pointer(rect);
        let border = if !drop_target && hovered_zone && self.error.is_none() && !self.invalid {
            theme.accent()
        } else {
            border
        };
        let border = if enabled {
            border
        } else {
            theme.disabled(border)
        };
        paint_border(ui, rect, radius, Stroke::new(1.0, border), dashed);
        if drop_target && !acceptable {
            ui.ctx().set_cursor_icon(egui::CursorIcon::NoDrop);
        }
        if enabled && !dropped.is_empty() && is_file_target(ui, zone_id, rect) {
            let types: Vec<String> = ui
                .data_mut(|data| data.remove_temp(drag_id))
                .filter(|types: &Vec<String>| types.len() == dropped.len())
                .unwrap_or_default();
            match read_dropped(&dropped, &types, self.accept_directory) {
                Ok(files) => outcome.dropped = files,
                Err(failure) => outcome.read_failure = Some(failure),
            }
        }
        if !hovered.is_empty() {
            ui.ctx().request_repaint();
        }
        browse
    }
}

/// Muted small help text (`.ui-file-upload__description`).
/// `whole` keeps it on one line, which moves under the button when it does not fit beside it.
fn hint(ui: &mut Ui, text: &str, whole: bool) {
    let theme = Theme::of(ui);
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .size(theme.tokens.font_size_sm)
                .color(theme.muted()),
        )
        .wrap_mode(if whole {
            egui::TextWrapMode::Extend
        } else {
            egui::TextWrapMode::Wrap
        }),
    );
}

/// Adds `text` to a widget's accessible description.
fn describe(ui: &Ui, id: Id, text: &str) {
    let text = text.to_owned();
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_description(text));
}

fn remembered(ui: &Ui, id: Id) -> f32 {
    ui.data(|data| data.get_temp(id)).unwrap_or(64.0)
}

/// A rounded border, dashed while no drag is over the drop zone (`border: 1px dashed`).
pub(crate) fn paint_border(
    ui: &Ui,
    rect: Rect,
    radius: CornerRadius,
    stroke: Stroke,
    dashed: bool,
) {
    if dashed {
        let mut points = Vec::new();
        egui::epaint::tessellator::path::rounded_rectangle(
            &mut points,
            egui::epaint::RoundedRect::new(rect.shrink(0.5), radius),
        );
        if let Some(first) = points.first().copied() {
            points.push(first);
        }
        ui.painter()
            .extend(Shape::dashed_line(&points, stroke, 4.0, 3.0));
    } else {
        ui.painter()
            .rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    }
}

/// The files of a drop, folders read for their files when `directories` (else ignored), in
/// entry order with each subfolder's files before the next entry (RC-FILE-UPLOAD-1.5).
/// `types` are the MIME types the drag told, for files whose extension tells none.
fn read_dropped(
    dropped: &[egui::DroppedFileHandle],
    types: &[String],
    directories: bool,
) -> Result<Vec<OfferedFile>, String> {
    let mut files = Vec::new();
    for (index, entry) in dropped.iter().enumerate() {
        let path = entry.path();
        if path.is_dir() {
            if directories {
                read_folder(path, &mut files)?;
            }
        } else {
            let mut file = OfferedFile::from_dropped(entry.as_ref());
            file.handle = Some(entry.clone());
            if file.mime.is_empty()
                && let Some(mime) = types.get(index)
            {
                file.mime.clone_from(mime);
            }
            files.push(file);
        }
    }
    Ok(files)
}

fn read_folder(path: &std::path::Path, files: &mut Vec<OfferedFile>) -> Result<(), String> {
    let failed = |error: std::io::Error| {
        let message = error.to_string();
        if message.is_empty() {
            strings::ACTION_FAILED.to_owned()
        } else {
            message
        }
    };
    let mut entries: Vec<std::path::PathBuf> = std::fs::read_dir(path)
        .map_err(failed)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    entries.sort();
    for entry in entries {
        // The entry itself, not what a link leads to: a link to a folder may lead out of the
        // dropped one or back up into it.
        let Ok(own) = std::fs::symlink_metadata(&entry) else {
            continue;
        };
        if own.is_dir() {
            read_folder(&entry, files)?;
        } else if let Ok(metadata) = std::fs::metadata(&entry)
            && !metadata.is_dir()
        {
            let name = entry
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mime = rules::mime_of(&name);
            files.push(OfferedFile::new(name, mime, metadata.len()).path(entry));
        }
    }
    Ok(())
}

/// What an upload remembers between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct Memory {
    /// The ids of the files last listed, hashed.
    list_key: u64,
    /// The files handed on since the owner last gave a new list.
    handed: usize,
    /// The refusal or read-failure message the last offer left.
    message: Option<String>,
    /// The command's id, for focus after a removal.
    command: Option<Id>,
    /// Focus the command this frame.
    focus_command: Option<bool>,
    /// The file being dragged by its handle.
    pub drag: Option<String>,
    /// The file whose drag ended this frame.
    pub dropped: Option<String>,
    /// The removed file and its place, until the owner drops it from the list.
    pub removing: Option<(String, usize)>,
    /// The remove button to focus once the removed row is gone.
    pub focus_remove: Option<String>,
}

impl Memory {
    pub fn focus_command(&mut self) {
        self.focus_command = Some(true);
    }
}

fn list_key(files: &[FileUploadItem]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for file in files {
        file.id.hash(&mut hasher);
    }
    files.len().hash(&mut hasher);
    hasher.finish()
}

#[derive(Default)]
struct Outcome {
    browse: bool,
    dropped: Vec<OfferedFile>,
    read_failure: Option<String>,
    failure: Option<String>,
    selected: Vec<OfferedFile>,
    rejected: Vec<FileRejection>,
    removed: Option<String>,
    moved: Option<FileUploadMove>,
}

/// The fill a changed row takes: the tone tinted subtly into the canvas.
pub(crate) fn tinted(theme: &Theme, tone: Color32) -> Color32 {
    theme.tint(tone, theme.tokens.tint_subtle)
}
