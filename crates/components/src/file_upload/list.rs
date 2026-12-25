//! The listed files of a file upload: each with its drag handle, preview, name, size, upload
//! progress or error, the owner's actions and a remove button (RC-FILE-UPLOAD-3).

use egui::{
    Align, Id, Key, Layout, Margin, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme};

use super::{FileStatus, FileUploadItem, FileUploadMove, Memory, file_glyph, tinted};
use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::fit::one_line;
use crate::{
    Button, DragHandle, DropPosition, Glyph, InlineError, ProgressBar,
    common::{
        memory::{keep_drawn, recall_drawn},
        reorder::{RowDrag, alt_step, drop_line, row_under_pointer},
    },
    overlay::announcer::{Announcer, Politeness},
    strings,
};

/// A caller's drawing for a listed file, borrowed.
pub(super) type Drawing<'o> = &'o dyn Fn(&mut Ui, &FileUploadItem) -> bool;

pub(super) struct ListOptions<'o> {
    pub files: &'o [FileUploadItem],
    pub label: String,
    pub removable: bool,
    pub reorderable: bool,
    pub enabled: bool,
    pub actions: Option<Drawing<'o>>,
    pub preview: Option<Drawing<'o>>,
    /// Draws the rows' borders dashed: a disabled file field's held files.
    pub dashed: bool,
}

pub(super) struct ListOutcome {
    pub response: Response,
    pub removed: Option<String>,
    pub moved: Option<FileUploadMove>,
}

/// `.ui-file-upload__files { gap: 4px }`.
const ROW_GAP: f32 = 4.0;
/// `.ui-file-upload__file { column-gap: 8px }`.
const COLUMN_GAP: f32 = 8.0;
/// `.ui-file-upload__file-preview { width: 24px; height: 24px }`.
const PREVIEW: f32 = 24.0;
/// `.ui-file-upload__file-media { max-width: 64px }`.
const MEDIA: f32 = 64.0;

/// A list of more files than this draws only the rows in view (RC-FILE-UPLOAD-3.11).
const WINDOWED: usize = 100;

/// What the height of a file's row depends on: the lines it shows, and for an error, which wraps,
/// the width.
fn row_shape(file: &FileUploadItem, width: f32) -> u64 {
    let error = file.error.as_ref().map(|error| (error, width.to_bits()));
    egui::util::hash((file.status() == FileStatus::Uploading, error))
}

/// Draws the list of files.
pub(super) fn show(
    ui: &mut Ui,
    id: Id,
    options: &ListOptions<'_>,
    memory: &mut Memory,
    announcer: Announcer,
) -> ListOutcome {
    let files = options.files;
    // Once the owner dropped a removed file, focus goes to the next file's remove button, else
    // the previous one's, else the command (RC-FILE-UPLOAD-3.4).
    if let Some((removed, index)) = memory.removing.clone()
        && !files.iter().any(|file| file.id == removed)
    {
        memory.removing = None;
        let neighbour = files
            .get(index)
            .or_else(|| index.checked_sub(1).and_then(|index| files.get(index)));
        match neighbour {
            Some(file) if options.removable => memory.focus_remove = Some(file.id.clone()),
            _ => memory.focus_command = true,
        }
    }
    let mut removed = None;
    let mut moved = None;
    let mut rows: Vec<Rect> = Vec::with_capacity(files.len());
    let list = ui.scope_builder(
        UiBuilder::new().layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            let view = ui.clip_rect().y_range();
            let focused = memory.focused.take();
            let focused = focused.and_then(|id| files.iter().position(|file| file.id == id));
            for (index, file) in files.iter().enumerate() {
                let kept_id = id.with(("row-height", &file.id));
                let shape = row_shape(file, ui.available_width());
                // The rows around the one with the focus stay, so that Tab goes on to them.
                let held = memory.drag.is(&file.id)
                    || memory.focus_remove.as_ref() == Some(&file.id)
                    || focused.is_some_and(|focused| focused.abs_diff(index) <= 1);
                if files.len() > WINDOWED
                    && !held
                    && let Some((of, height)) = recall_drawn::<(u64, f32)>(ui.ctx(), kept_id)
                    && of == shape
                {
                    let size = vec2(ui.available_width(), height);
                    let rect = Rect::from_min_size(ui.cursor().min, size);
                    if !view.expand(height).intersects(rect.y_range()) {
                        ui.allocate_space(size);
                        rows.push(rect);
                        continue;
                    }
                }
                let row = ui
                    .scope_builder(
                        crate::common::keyed(ui, id.with(("file", &file.id))),
                        |ui| row(ui, file, options, memory),
                    )
                    .inner;
                rows.push(row.rect);
                if files.len() > WINDOWED {
                    keep_drawn(ui.ctx(), kept_id, (shape, row.rect.height()));
                }
                if row.focused {
                    memory.focused = Some(file.id.clone());
                }
                if row.remove {
                    memory.removing = Some((file.id.clone(), index));
                    removed = Some(file.id.clone());
                }
                if let Some(down) = row.keyed {
                    let target = if down {
                        files
                            .get(index + 1)
                            .map(|target| (target, DropPosition::After))
                    } else {
                        index
                            .checked_sub(1)
                            .and_then(|index| files.get(index))
                            .map(|target| (target, DropPosition::Before))
                    };
                    if let Some((target, position)) = target {
                        moved = Some(FileUploadMove {
                            key: file.id.clone(),
                            target_key: target.id.clone(),
                            position,
                        });
                    }
                }
            }
        },
    );
    if options.reorderable && options.enabled && moved.is_none() {
        moved = drag_feedback(ui, files, &rows, memory);
    } else {
        memory.drag = RowDrag::default();
    }
    if let Some(step) = &moved
        && let (Some(from), Some(to)) = (
            files.iter().position(|file| file.id == step.key),
            files.iter().position(|file| file.id == step.target_key),
        )
    {
        // Where the file lands once the owner applies the move.
        let landing = match (step.position, from < to) {
            (DropPosition::After, true) | (DropPosition::Before, false) => to,
            (DropPosition::After, false) => to + 1,
            (DropPosition::Before, true) => to.saturating_sub(1),
        };
        announcer.announce(
            ui.ctx(),
            strings::file_moved(
                files.get(from).map_or("", |file| file.name.as_str()),
                landing + 1,
                files.len(),
            ),
            Politeness::Polite,
        );
    }
    let label = options.label.clone();
    let response = list
        .response
        .interact(Sense::hover())
        .on_hover_cursor(egui::CursorIcon::Default);
    response.describe(&|| WidgetInfo::labeled(Role::List, options.enabled, &label));
    ListOutcome {
        response,
        removed,
        moved,
    }
}

struct Row {
    rect: Rect,
    remove: bool,
    /// The focus is in the row.
    focused: bool,
    /// Alt+ArrowDown (`true`) or Alt+ArrowUp (`false`) moved the row.
    keyed: Option<bool>,
}

fn row(ui: &mut Ui, file: &FileUploadItem, options: &ListOptions<'_>, memory: &mut Memory) -> Row {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let status = file.status();
    let success = tokens.success.color();
    let danger = tokens.danger.color();
    let border = match status {
        FileStatus::Error => danger,
        _ if file.added => success,
        FileStatus::Selected | FileStatus::Uploading | FileStatus::Complete => theme.border(),
    };
    let background = if file.added {
        tinted(&theme, success)
    } else {
        egui::Color32::TRANSPARENT
    };
    let dragging = memory.drag.is(&file.id);
    let radius = rusty_theme::radius(tokens.radius);
    // `padding: 4px 4px 4px 8px`, 4px at the start beside a handle.
    let start = if options.reorderable { 4 } else { 8 };
    let mut remove = false;
    let mut keyed_widgets: Vec<Response> = Vec::new();
    let frame = egui::Frame::new()
        .fill(background)
        .stroke(if options.dashed {
            Stroke::NONE
        } else {
            Stroke::new(1.0, border)
        })
        .corner_radius(radius)
        .inner_margin(Margin {
            left: start,
            right: 4,
            top: 4,
            bottom: 4,
        });
    let shown = frame.show(ui, |ui| {
        if dragging {
            ui.set_opacity(tokens.dragging_opacity);
        }
        ui.set_width(ui.available_width());
        // `column-gap: 8px`, none between the rows.
        ui.spacing_mut().item_spacing.y = 0.0;
        let line = Size::Sm.control_height(tokens);
        ui.spacing_mut().interact_size.y = line;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = COLUMN_GAP;
            ui.set_min_height(line);
            if options.reorderable {
                let handle = ui.add(
                    DragHandle::new(strings::move_file(&file.name))
                        .tab_stop(true)
                        .enabled(options.enabled),
                );
                memory.drag.follow(&handle, &file.id);
                keyed_widgets.push(handle);
            }
            preview(ui, file, options.preview);
            let trail_id = ui.scope_id().with("trail");
            let trail: f32 = memory::load(ui.ctx(), trail_id).unwrap_or(0.0);
            let name_width = (ui.available_width() - trail - COLUMN_GAP).max(0.0);
            name(ui, file, status, name_width, line);
            let before = ui.cursor().min.x;
            if let Some(size) = file.size {
                ui.label(
                    crate::common::rich(
                        &theme,
                        super::format_bytes(size),
                        theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
                    )
                    .color(theme.muted()),
                );
            }
            if let Some(actions) = options.actions {
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    actions(ui, file);
                });
            }
            if options.removable {
                let button = ui.add(
                    Button::icon(crate::Glyph::XMark, strings::remove_item(&file.name))
                        .size(Size::Sm)
                        .enabled(options.enabled),
                );
                if memory.focus_remove.as_deref() == Some(file.id.as_str()) {
                    button.request_focus();
                    memory.focus_remove = None;
                }
                remove = button.clicked();
                keyed_widgets.push(button);
            }
            let used = (ui.min_rect().max.x - before).max(0.0);
            crate::common::keep_size(ui, trail_id, trail, used, "a file row's controls");
        });
        if status == FileStatus::Uploading {
            let progress = file.progress.unwrap_or_default() / 100.0;
            let bar = ui.add(ProgressBar::new(progress).size(Size::Sm));
            let name = file.name.clone();
            accesskit_node(ui.ctx(), bar.id, &mut |node| node.set_label(name.as_str()));
        }
        if let Some(error) = &file.error {
            InlineError::new(error.clone())
                .font_size(tokens.font_size_md)
                .id_salt(&file.id)
                .show(ui);
        }
    });
    let rect = shown.response.rect;
    if options.dashed {
        super::paint_border(ui, rect, radius, Stroke::new(1.0, border), true);
    }
    let item = ui.interact(rect, ui.scope_id().with("row"), Sense::hover());
    let label = file.name.clone();
    item.describe(&|| WidgetInfo::labeled(Role::ListItem, options.enabled, &label));
    // Alt+ArrowUp and Alt+ArrowDown anywhere in the row but a text control move it one place.
    let focused =
        crate::focus::inside(ui, Some(rect)) || keyed_widgets.iter().any(Response::has_focus);
    let mut keyed = None;
    if options.reorderable && options.enabled && focused && !ui.ctx().text_edit_focused() {
        keyed = alt_step(ui, Key::ArrowUp, Key::ArrowDown);
    }
    Row {
        rect,
        remove,
        focused,
        keyed,
    }
}

/// The caller's preview, else the image thumbnail, else the type glyph; all decorative, since
/// the name stands beside them (RC-FILE-UPLOAD-3.5 to 3.7).
fn preview(ui: &mut Ui, file: &FileUploadItem, custom: Option<Drawing<'_>>) {
    if let Some(custom) = custom {
        let drew = ui
            .scope_builder(
                UiBuilder::new().layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.set_max_width(MEDIA);
                    custom(ui, file)
                },
            )
            .inner;
        if drew {
            return;
        }
    }
    let theme = Theme::of(ui);
    if let Some(uri) = &file.preview {
        let image = egui::Image::new(uri.as_str())
            .fit_to_exact_size(Vec2::splat(PREVIEW))
            .maintain_aspect_ratio(false)
            .corner_radius(rusty_theme::radius(theme.tokens.radius_sm));
        // An image that cannot load gives way to the glyph.
        if image.load_for_size(ui.ctx(), Vec2::splat(PREVIEW)).is_ok() {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(PREVIEW), Sense::hover());
            image.paint_at(ui, rect);
            return;
        }
    }
    let side = theme.tokens.icon_size_md;
    let (rect, _) = ui.allocate_exact_size(vec2(side, PREVIEW), Sense::hover());
    let glyph = file_glyph(file.mime.as_deref().unwrap_or_default());
    glyph.paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(side)),
        theme.muted(),
    );
}

/// The space before a complete upload's check.
const CHECK_GAP: f32 = 4.0;

/// The file's name cut with an ellipsis to `width`, a success check after a complete upload.
fn name(ui: &mut Ui, file: &FileUploadItem, status: FileStatus, width: f32, height: f32) {
    let theme = Theme::of(ui);
    let font = theme.control_font(Size::Md, rusty_theme::Weight::Regular);
    // The library's glyph: a font may lack a check mark.
    let check = theme.tokens.icon_size_sm;
    let complete = status == FileStatus::Complete;
    let room = if complete { check + CHECK_GAP } else { 0.0 };
    let (galley, _) = one_line(ui, &file.name, font, theme.text(), width - room);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let at = egui::Align2::LEFT_CENTER
        .anchor_size(rect.left_center(), galley.size())
        .min;
    if complete {
        let center = pos2(
            at.x + galley.size().x + CHECK_GAP + check / 2.0,
            rect.center().y,
        );
        Glyph::Check.paint(
            ui.painter(),
            Rect::from_center_size(center, Vec2::splat(check)),
            theme.tokens.success.color(),
        );
    }
    ui.painter().galley(at, galley, theme.text());
}

/// Follows a handle drag: the file under the pointer shows where the dragged one lands (after it
/// when dragged down, before it when dragged up), and the drop reports the move.
fn drag_feedback(
    ui: &Ui,
    files: &[FileUploadItem],
    rows: &[Rect],
    memory: &mut Memory,
) -> Option<FileUploadMove> {
    let (key, dropped) = memory.drag.moving()?;
    let target = row_under_pointer(ui, rows.iter().copied());
    // A file removed or replaced during the drag is never moved.
    let from = files.iter().position(|file| file.id == key)?;
    let to = target.filter(|to| *to != from)?;
    let position = if to > from {
        DropPosition::After
    } else {
        DropPosition::Before
    };
    if dropped {
        return Some(FileUploadMove {
            key,
            target_key: files.get(to)?.id.clone(),
            position,
        });
    }
    // `border-color: accent; box-shadow: 0 1px 0 accent`: two pixels over the edge.
    drop_line(ui, *rows.get(to)?, to > from, (2.0, 0.0));
    ui.ctx().request_repaint();
    None
}
