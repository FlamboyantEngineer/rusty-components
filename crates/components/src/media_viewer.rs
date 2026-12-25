//! Media Viewer: a lightbox over the page, on the library's [`Dialog`], that shows one file of a set
//! at a time with its name and caption, moves through the set from buttons, a thumbnail strip and
//! the keys, and zooms, turns and scrolls images (RC-MEDIA-VIEWER-1 to 4). Other files render
//! through the caller's closure.

use crate::common::memory;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{access, setters};
use std::cell::{Cell, RefCell};

use egui::accesskit::{AriaCurrent, Live, Role as AkRole};
use egui::load::TexturePoll;
use egui::{
    Context, Id, Key, Modifiers, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    Vec2, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::button::Button;
use crate::common::{focus_visible, live_region, paint_focus_halo, zoom_or_fit};
use crate::file_upload::file_glyph;
use crate::glyph::Glyph;
use crate::overlay::Focus;
use crate::strings;
use crate::theme::radius;
use crate::zoom_control::{DEFAULT_ZOOM_LEVELS, ZoomControl, find_next_zoom_level, zoom_key};
use crate::zoom_view::{self, ZoomView};
use crate::{BodyLayout, Dialog, DialogFocus, DialogSize};

/// One file a media viewer shows: an image it draws itself, or another file the caller renders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaItem {
    /// Unique among the viewer's items; keep it for a new image address to keep the view.
    pub id: String,
    /// The image's address, or the file's for the caller's rendering.
    pub src: String,
    /// The title while the item shows, and its thumbnail's name.
    pub name: String,
    /// The media type: images (`image/*`, or none) draw built in.
    pub media_type: Option<String>,
    /// The image's text alternative; the name without one.
    pub alt: Option<String>,
    /// Describes the item under the title.
    pub caption: Option<String>,
    /// A smaller image for the thumbnail strip; an image's `src` without one.
    pub thumbnail_url: Option<String>,
    /// Where the file downloads from; the viewer then offers Download
    /// (RC-MEDIA-VIEWER-4.2).
    pub download_url: Option<String>,
}

impl MediaItem {
    /// An item named `name` at `src`.
    pub fn new(id: impl Into<String>, name: impl Into<String>, src: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            src: src.into(),
            ..Self::default()
        }
    }

    setters! {
        /// The media type.
        #[must_use]
        media_type(media_type: impl Into<String>) = Some(media_type.into());
        /// The image's text alternative.
        #[must_use]
        alt(alt: impl Into<String>) = Some(alt.into());
        /// The caption under the title.
        #[must_use]
        caption(caption: impl Into<String>) = Some(caption.into());
        /// The thumbnail's address.
        #[must_use]
        thumbnail(url: impl Into<String>) => thumbnail_url = Some(url.into());
        /// Where the file downloads from.
        #[must_use]
        download(url: impl Into<String>) => download_url = Some(url.into());
    }

    /// Whether the viewer draws the item itself, as an image.
    pub fn is_image(&self) -> bool {
        self.media_type
            .as_deref()
            .is_none_or(|kind| kind.is_empty() || kind.to_ascii_lowercase().starts_with("image/"))
    }
}

/// Where the shown item's request stands (RC-MEDIA-VIEWER-2.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaStatus {
    /// The image is loading.
    #[default]
    Loading,
    /// The image loaded, or the item is not an image.
    Loaded,
    /// The image failed to load.
    Failed,
}

/// What [`MediaViewer::show`] reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaViewerResponse {
    /// The key of the item the reader moved to this frame.
    pub selected: Option<String>,
    /// The key of the item whose Download was pressed while the host downloads files itself.
    pub downloaded: Option<String>,
    /// The key of the shown image that failed to load this frame, for example to give it a
    /// fresh address.
    pub image_failed: Option<String>,
    /// The zoom the reader asked for this frame.
    pub zoom_requested: Option<f64>,
    /// The viewer closed this frame.
    pub closed: bool,
    /// The shown item's request.
    pub status: MediaStatus,
}

/// Renders a file that is not an image into the stage; returns whether it drew anything.
pub type MediaRenderer<'r> = &'r mut dyn FnMut(&mut Ui, &MediaItem) -> bool;

/// The view the viewer keeps between frames.
#[derive(Clone, Debug, Default)]
struct ViewerMemory {
    /// The item shown last frame.
    shown: Option<String>,
    zoom: f64,
    /// Quarter turns clockwise.
    turns: u8,
    /// The last decoded size of the shown image, kept while a new address loads.
    natural: Option<(String, Vec2)>,
    /// The failure already reported: item and address.
    reported: Option<(String, String)>,
    /// Passes since the viewer opened.
    open_passes: u32,
}

impl ViewerMemory {
    /// Shows the item `key` afresh: unturned, at `zoom` and from its start (RC-MEDIA-VIEWER-2.3).
    fn start(&mut self, ctx: &Context, view_id: Id, key: &str, zoom: f64) {
        zoom_view::forget(ctx, view_id);
        *self = Self {
            shown: Some(key.to_owned()),
            zoom,
            open_passes: self.open_passes,
            ..Self::default()
        };
    }
}

/// A lightbox for a set of images and files (RC-MEDIA-VIEWER-1).
#[must_use = "show it with `.show(ctx, &mut open)`"]
pub struct MediaViewer<'a> {
    id: Id,
    items: &'a [MediaItem],
    selected: Option<&'a mut String>,
    zoom: Option<&'a mut f64>,
    default_zoom: f64,
    zooms_on_wheel: bool,
    show_zoom_reset: bool,
    host_downloads: bool,
    render_item: Option<MediaRenderer<'a>>,
}

impl<'a> MediaViewer<'a> {
    /// A viewer of `items`, keyed by `id_salt`, which is unique in the whole
    /// application: two at once that share a salt share one state, and `push_id` does not separate
    /// them.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, items: &'a [MediaItem]) -> Self {
        Self {
            id: Id::unique(("media-viewer", id_salt)),
            items,
            selected: None,
            zoom: None,
            default_zoom: 100.0,
            zooms_on_wheel: false,
            show_zoom_reset: false,
            host_downloads: false,
            render_item: None,
        }
    }

    setters! {
        /// The shown item's key, held by the caller; moving writes the new key. Left out, the viewer
        /// starts at the first item.
        selected(key: &'a mut String) = Some(key);
        /// The image's zoom in percent of its fit, held by the caller.
        zoom(zoom: &'a mut f64) = Some(zoom);
    }

    /// The zoom each image starts at (100 by default).
    pub fn default_zoom(mut self, zoom: f64) -> Self {
        self.default_zoom = zoom_or_fit(zoom);
        self
    }

    setters! {
        /// The wheel over the stage steps the zoom instead of scrolling.
        zooms_on_wheel(wheel: bool) = wheel;
        /// Adds the zoom control's reset button, which returns to the default zoom.
        show_zoom_reset(show: bool) = show;
        /// Download reports `downloaded` instead of opening the address, and is offered
        /// for addresses that only the host can save.
        host_downloads(host: bool) = host;
        /// Renders files that are not images.
        render_item(render: MediaRenderer<'a>) = Some(render);
    }

    /// Shows the viewer while `open` is true; Escape and Close set it false. With no items it
    /// draws nothing but keeps `open`.
    pub fn show(self, ctx: &Context, open: &mut bool) -> MediaViewerResponse {
        let memory_id = self.id.with("memory");
        let mut memory: ViewerMemory =
            memory::load(ctx, memory_id).unwrap_or_else(|| ViewerMemory {
                zoom: self.default_zoom,
                ..ViewerMemory::default()
            });
        let mut out = MediaViewerResponse::default();
        let items = self.items;
        let is_item = |key: &str| items.iter().any(|item| item.id == key);
        // RC-MEDIA-VIEWER-1.2: the caller's key, else the item shown before while it is there,
        // else the first.
        let index = self
            .selected
            .as_deref()
            .filter(|key| is_item(key))
            .map(String::as_str)
            .or(memory.shown.as_deref().filter(|key| is_item(key)))
            .and_then(|key| items.iter().position(|item| item.id == key))
            .unwrap_or(0);
        let Some(item) = items.get(index) else {
            return out;
        };
        if !*open {
            // Stores only on the frame that closes it, not on every closed frame.
            if memory.open_passes != 0 || memory.shown.is_some() {
                memory.open_passes = 0;
                memory.shown = None;
                memory::store(ctx, memory_id, memory);
            }
            let _ = Dialog::new(self.id).show(ctx, open, |_, _| ());
            return out;
        }
        // One stage for every item, so the focus it holds stays with it when another item shows.
        let view_id = self.id.with("view");
        if memory.shown.as_deref() != Some(item.id.as_str()) {
            memory.start(ctx, view_id, &item.id, self.default_zoom);
        }
        memory.open_passes += 1;
        let controlled_zoom = self.zoom.as_deref().copied().map(zoom_or_fit);
        let zoom = Cell::new(controlled_zoom.unwrap_or(memory.zoom));
        let asked = Cell::new(None::<f64>);
        let ask = |level: f64| {
            zoom.set(level);
            asked.set(Some(level));
        };
        let turns = Cell::new(memory.turns);
        let target = Cell::new(None::<usize>);
        let downloaded = Cell::new(false);
        // The dialog's layer, and whether a control of a rendered file holds the focus.
        let layer = Cell::new(None::<egui::LayerId>);
        let in_file = Cell::new(false);
        let status = Cell::new(if item.is_image() {
            MediaStatus::Loading
        } else {
            MediaStatus::Loaded
        });
        // The image's status is known only once the stage drew it: use last frame's for the header.
        let ready_id = self.id.with("ready");
        let ready = item.is_image() && memory::load::<bool>(ctx, ready_id).unwrap_or(false);
        let viewport = zoom_view::viewport_id(view_id);
        let count = items.len();

        let renderer = RefCell::new(Some(self.render_item));
        let zooms_on_wheel = self.zooms_on_wheel;
        let reset = self.show_zoom_reset.then_some(self.default_zoom);
        let host_downloads = self.host_downloads;
        let natural = RefCell::new(memory.natural.clone());
        let reported = RefCell::new(memory.reported.clone());
        let failed = Cell::new(None::<String>);
        // RC-MEDIA-VIEWER-4.1: the stage takes focus once the dialog has placed its own; the
        // dialog's opening passes can drop it again, so it asks while focus is lost early on.
        let focus_viewport = (2..=8).contains(&memory.open_passes);
        let mut dialog = Dialog::new(self.id)
            .title(item.name.clone())
            .size(DialogSize::Full)
            .body_layout(BodyLayout::Column)
            .show_close_button(true)
            .outside_dismiss_disabled(true)
            .initial_focus(DialogFocus::Dialog)
            .cancel_action(None)
            .header_actions(|ui| {
                // The dialog lays its header actions out from the right: draw them in reading
                // order inside last frame's width.
                let width_id = self.id.with("header-width");
                let width: f32 = memory::load(ui.ctx(), width_id).unwrap_or(0.0);
                // As tall as Close and the row's own small controls.
                let height = Size::Sm.control_height(Theme::of(ui).tokens);
                let row = ui.allocate_ui_with_layout(
                    vec2(width, height),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().interact_size.y = height;
                        ui.spacing_mut().item_spacing.x = 8.0;
                        header_actions(
                            ui,
                            item,
                            index,
                            count,
                            ready,
                            &zoom,
                            &asked,
                            reset,
                            &turns,
                            &downloaded,
                            host_downloads,
                        );
                    },
                );
                let drawn = row.response.rect.width();
                let reason = "a media viewer's header";
                crate::common::keep_size(ui, width_id, width, drawn, reason);
            });
        if let Some(caption) = &item.caption {
            dialog = dialog.description(caption.clone());
        }
        if count > 1 {
            dialog = dialog.footer_content(|ui| {
                if let Some(picked) = thumbnails(ui, self.id, items, index) {
                    target.set(Some(picked));
                }
            });
        }
        // The dialog's own stop holds focus while it opens.
        let dialog_stop = Focus::new(Id::unique(self.id)).anchor_id();
        let response = dialog.show(ctx, open, |ui, _| {
            layer.set(Some(ui.layer_id()));
            // Asked before the viewport registers this pass, as egui expects.
            let lost = ui
                .memory(egui::Memory::focused)
                .is_none_or(|focused| focused == dialog_stop);
            if focus_viewport && lost {
                ui.memory_mut(|m| m.request_focus(viewport));
                ui.ctx().request_repaint();
            }
            // `.ui-media-viewer__stage { gap: 8px; padding: 8px }`.
            let height = ui.available_height().max(240.0);

            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), height),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if count > 1
                        && ui
                            .add(
                                Button::icon(Glyph::ChevronLeft, strings::PREVIOUS)
                                    .enabled(index > 0)
                                    .focusable_when_disabled(true),
                            )
                            .clicked()
                        && index > 0
                    {
                        target.set(Some(index - 1));
                    }
                    let next_width = if count > 1 { 32.0 + 8.0 } else { 0.0 };
                    let width = (ui.available_width() - next_width).max(80.0);
                    ui.allocate_ui_with_layout(
                        vec2(width, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            let label = strings::media_stage(&item.name);
                            if item.is_image() {
                                let (state, requested) = image_stage(
                                    ui,
                                    view_id,
                                    item,
                                    &label,
                                    height,
                                    zoom.get(),
                                    turns.get(),
                                    zooms_on_wheel,
                                    &natural,
                                );
                                if let Some(level) = requested
                                    && ready
                                {
                                    ask(level);
                                }
                                status.set(state);
                                if state == MediaStatus::Failed {
                                    let key = (item.id.clone(), item.src.clone());
                                    if reported.borrow().as_ref() != Some(&key) {
                                        failed.set(Some(item.id.clone()));
                                        *reported.borrow_mut() = Some(key);
                                    }
                                }
                            } else {
                                let render = renderer.borrow_mut().take().flatten();
                                in_file.set(file_stage(ui, view_id, item, &label, height, render));
                            }
                        },
                    );
                    if count > 1
                        && ui
                            .add(
                                Button::icon(Glyph::ChevronRight, strings::NEXT)
                                    .enabled(index + 1 < count)
                                    .focusable_when_disabled(true),
                            )
                            .clicked()
                        && index + 1 < count
                    {
                        target.set(Some(index + 1));
                    }
                },
            );
        });
        // RC-MEDIA-VIEWER-1.4: the viewer's keys, unless a text field or slider uses them or they
        // are pressed in a dialog or menu above. A control of a rendered file keeps the arrows and
        // the page keys.
        // Runs after the dialog drew, so a focused slider or a panning viewport took its keys.
        let typing = ctx
            .memory(egui::Memory::focused)
            .is_some_and(|focused| egui::TextEdit::load_state(ctx, focused).is_some());
        if !typing && holds_keys(ctx, layer.get()) {
            let steps = !in_file.get();
            let moved = ctx.input_mut(|input| {
                let none = Modifiers::NONE;
                // `consume_key` lets Shift and Alt pass; Alt+Left is "back" in a browser.
                let plain = input.modifiers.is_none();
                if !plain && !input.modifiers.shift_only() {
                    return false;
                }
                let mut moved = true;
                if steps
                    && plain
                    && (input.consume_key(none, Key::PageUp)
                        || input.consume_key(none, Key::ArrowLeft))
                {
                    target.set(index.checked_sub(1));
                } else if steps
                    && plain
                    && (input.consume_key(none, Key::PageDown)
                        || input.consume_key(none, Key::ArrowRight))
                {
                    target.set((index + 1 < count).then_some(index + 1));
                } else {
                    moved = false;
                }
                if let Some(up) = zoom_key(input, none)
                    && ready
                    && let Some(level) = find_next_zoom_level(&DEFAULT_ZOOM_LEVELS, zoom.get(), up)
                {
                    ask(level);
                }
                moved
            });
            if moved {
                // egui read the arrows before this pass and would move the focus with them too.
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            }
        }

        out.closed = response.closed.is_some();
        out.status = status.get();
        out.image_failed = failed.take();
        out.zoom_requested = asked.get();
        if downloaded.get() {
            out.downloaded = Some(item.id.clone());
        }
        memory.turns = turns.get();
        memory.natural = natural.into_inner();
        memory.reported = reported.into_inner();
        if controlled_zoom.is_none() {
            memory.zoom = zoom.get();
        } else if let (Some(held), Some(level)) = (self.zoom, asked.get()) {
            *held = level;
        }
        memory::store(ctx, ready_id, status.get() == MediaStatus::Loaded);
        if let Some(next) = target.get()
            && next != index
            && let Some(moved) = items.get(next)
        {
            // RC-MEDIA-VIEWER-3.1: focus in what the stage showed (a rendering, Retry) moves to the
            // viewport.
            let rect_of = |id: Id| ctx.read_response(id).map(|response| response.rect);
            if let Some(focused) = ctx.memory(egui::Memory::focused)
                && focused != viewport
                && let (Some(stage), Some(part)) = (rect_of(viewport), rect_of(focused))
                && stage.contains(part.center())
            {
                ctx.memory_mut(|m| m.request_focus(viewport));
            }
            out.selected = Some(moved.id.clone());
            if let Some(selected) = self.selected {
                selected.clone_from(&moved.id);
            }
            memory.start(ctx, view_id, &moved.id, self.default_zoom);
            if controlled_zoom.is_some_and(|held| (held - self.default_zoom).abs() > f64::EPSILON) {
                out.zoom_requested = Some(self.default_zoom);
            }
        }
        memory::store(ctx, memory_id, memory);
        out
    }
}

/// The header's position, zoom and rotate controls for an image, and Download
/// (RC-MEDIA-VIEWER-1.2, 2.1, 2.2, 4.2).
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn header_actions(
    ui: &mut Ui,
    item: &MediaItem,
    index: usize,
    count: usize,
    ready: bool,
    zoom: &Cell<f64>,
    asked: &Cell<Option<f64>>,
    reset: Option<f64>,
    turns: &Cell<u8>,
    downloaded: &Cell<bool>,
    host_downloads: bool,
) {
    let theme = Theme::of(ui);
    if count > 1 {
        let text = strings::step_of_total(index + 1, count);
        let label = ui.label(
            crate::common::rich(
                &theme,
                &text,
                theme.font(theme.tokens.font_size_sm, Weight::Regular),
            )
            .color(theme.muted()),
        );
        live_region(ui, label.id, AkRole::Status, Live::Polite);
        access::accesskit_node(ui.ctx(), label.id, &mut |node| node.set_label(text.clone()));
    }
    if item.is_image() {
        let mut level = zoom.get();
        let mut control = ZoomControl::new(&mut level).size(Size::Sm).enabled(ready);
        if let Some(value) = reset {
            control = control.reset(value);
        }
        if let Some(requested) = control.show(ui).requested {
            zoom.set(requested);
            asked.set(Some(requested));
        }
        let rotate = Button::icon(Glyph::ArrowTurnUpRight, strings::ROTATE_CLOCKWISE)
            .size(Size::Sm)
            .enabled(ready);
        if ui.add(rotate).clicked() {
            turns.set((turns.get() + 1) % 4);
        }
    }
    if let Some(url) = &item.download_url
        && crate::safe_url::offers_download(url, host_downloads)
    {
        let button =
            Button::icon(Glyph::ArrowDownTray, strings::download_file(&item.name)).size(Size::Sm);
        if ui.add(button).clicked() {
            if host_downloads {
                downloaded.set(true);
            } else {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
    }
}

/// The image fitted, zoomed and turned in the zoomable viewport, its loading status, or the
/// failure with Retry (RC-MEDIA-VIEWER-2).
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn image_stage(
    ui: &mut Ui,
    view_id: Id,
    item: &MediaItem,
    label: &str,
    height: f32,
    zoom: f64,
    turns: u8,
    zooms_on_wheel: bool,
    natural: &RefCell<Option<(String, Vec2)>>,
) -> (MediaStatus, Option<f64>) {
    let theme = Theme::of(ui);
    let poll = if item.src.trim().is_empty() {
        None
    } else {
        egui::Image::new(item.src.clone())
            .load_for_size(ui.ctx(), Vec2::splat(4096.0))
            .ok()
    };
    let (status, texture) = match poll {
        Some(TexturePoll::Ready { texture }) if texture.size.x > 0.0 && texture.size.y > 0.0 => {
            *natural.borrow_mut() = Some((item.id.clone(), texture.size));
            (MediaStatus::Loaded, Some(texture))
        }
        Some(TexturePoll::Pending { .. }) => (MediaStatus::Loading, None),
        _ => (MediaStatus::Failed, None),
    };
    if status == MediaStatus::Failed {
        failure(ui, view_id, item, label, height, &theme);
        return (status, None);
    }
    // RC-MEDIA-VIEWER-2.7: a refresh keeps the last decoded size while it loads.
    let size = natural
        .borrow()
        .as_ref()
        .filter(|(id, _)| *id == item.id)
        .map_or(Vec2::ZERO, |(_, size)| *size);
    let sideways = turns % 2 == 1;
    let turned = if sideways { vec2(size.y, size.x) } else { size };
    let alt = item.alt.clone().unwrap_or_else(|| item.name.clone());
    let view = ZoomView {
        id: view_id,
        natural: turned,
        zoom,
        levels: &DEFAULT_ZOOM_LEVELS,
        steps_on_wheel: zooms_on_wheel && status == MediaStatus::Loaded,
        height,
        label,
        border: false,
        zoom_keys: status == MediaStatus::Loaded,
        focus_within: false,
    }
    .show(ui, |ui, canvas| {
        if let Some(texture) = &texture {
            let scale = if turned.x > 0.0 {
                canvas.width() / turned.x
            } else {
                1.0
            };
            let image_rect = Rect::from_center_size(canvas.center(), size * scale);
            let angle = f32::from(turns) * std::f32::consts::FRAC_PI_2;
            egui::Image::new((texture.id, texture.size))
                .rotate(angle, Vec2::splat(0.5))
                .paint_at(ui, image_rect);
            let node = ui.interact(canvas, view_id.with("image"), Sense::hover());
            access::widget_info(&node, &|| WidgetInfo::labeled(Role::Image, true, &alt));
        }
        if status == MediaStatus::Loading {
            // `.ui-media-viewer__loading { padding: 16px; color: muted }`, kept in view.
            let clip = ui.clip_rect();
            let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
            let text =
                ui.painter()
                    .layout_no_wrap(strings::LOADING.to_owned(), font, theme.muted());
            let at = if texture.is_none() && size == Vec2::ZERO {
                Rect::from_center_size(clip.center(), text.size())
            } else {
                Rect::from_min_size(clip.min + vec2(16.0, 16.0), text.size())
            };
            let node = ui.interact(at, view_id.with("loading"), Sense::hover());
            access::widget_info(&node, &|| {
                WidgetInfo::labeled(Role::Label, true, strings::LOADING)
            });
            live_region(ui, node.id, AkRole::Status, Live::Polite);
            ui.painter().galley(at.min, text, theme.muted());
        }
    });
    (status, view.requested)
}

/// The alert that replaces an image that failed: its glyph, why, and Retry (RC-MEDIA-VIEWER-2.4).
fn failure(ui: &mut Ui, view_id: Id, item: &MediaItem, label: &str, height: f32, theme: &Theme) {
    let rect = viewport_frame(ui, view_id, label, height, theme);
    let message = strings::image_load_failed(&item.name);
    let glyph = file_glyph(item.media_type.as_deref().unwrap_or("image/"));
    // Retry and the room above it: 12 + 32.
    let (mut child, text) = notice(ui, rect, glyph, &message, theme, 44.0);
    live_region(&child, text.id, AkRole::Alert, Live::Assertive);
    access::accesskit_node(child.ctx(), text.id, &mut |node| {
        node.set_label(message.clone());
    });
    child.add_space(4.0);
    if child
        .add(Button::new(strings::RETRY).size(Size::Sm))
        .clicked()
    {
        ui.ctx().forget_image(&item.src);
        ui.memory_mut(|m| m.request_focus(zoom_view::viewport_id(view_id)));
        ui.ctx().request_repaint();
    }
}

/// Whether presses go to the viewer in `layer`: nothing modal is above it, and what has the focus,
/// if anything, is in it.
fn holds_keys(ctx: &Context, layer: Option<egui::LayerId>) -> bool {
    let modal = ctx.memory(egui::Memory::top_modal_layer);
    let focused = ctx.memory(egui::Memory::focused);
    let holder = focused.and_then(|id| {
        ctx.viewport(|viewport| {
            let (this, last) = (&viewport.this_pass.widgets, &viewport.prev_pass.widgets);
            Some(this.get(id).or_else(|| last.get(id))?.layer_id)
        })
    });
    layer.is_some() && (modal.is_none() || modal == layer) && (holder.is_none() || holder == layer)
}

/// A file that is not an image: the caller's rendering, or the fallback (RC-MEDIA-VIEWER-3).
fn file_stage(
    ui: &mut Ui,
    view_id: Id,
    item: &MediaItem,
    label: &str,
    height: f32,
    render: Option<MediaRenderer<'_>>,
) -> bool {
    let theme = Theme::of(ui);
    let rect = viewport_frame(ui, view_id, label, height, &theme);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .id_salt(view_id.with(("content", &item.id)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    let drew = render.is_some_and(|render| render(&mut child, item));
    if !drew {
        let glyph = file_glyph(item.media_type.as_deref().unwrap_or_default());
        notice(ui, rect, glyph, strings::PREVIEW_UNAVAILABLE, &theme, 0.0);
    }
    crate::focus::focused_in(ui, rect).is_some_and(|id| id != zoom_view::viewport_id(view_id))
}

/// A glyph over a muted `text`, centred in `rect` with room for `extra` below them. More goes
/// into the returned `Ui`.
fn notice(
    ui: &mut Ui,
    rect: Rect,
    glyph: Glyph,
    text: &str,
    theme: &Theme,
    extra: f32,
) -> (Ui, Response) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    let content_height = 24.0 + 8.0 + 20.0 + extra;
    child.add_space(((rect.height() - content_height) / 2.0).max(0.0));
    child.spacing_mut().item_spacing.y = 8.0;
    let (glyph_rect, _) = child.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
    glyph.paint(child.painter(), glyph_rect, theme.muted());
    let text = child.label(
        crate::common::rich(
            theme,
            text,
            theme.font(theme.tokens.font_size_md, Weight::Regular),
        )
        .color(theme.muted()),
    );
    (child, text)
}

/// The viewport without a zoomable canvas: a focusable group on the canvas color.
fn viewport_frame(ui: &mut Ui, view_id: Id, label: &str, height: f32, theme: &Theme) -> Rect {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
    let response = ui.interact(rect, zoom_view::viewport_id(view_id), Sense::click());
    if response.clicked() {
        response.request_focus();
    }
    access::widget_info(&response, &|| WidgetInfo::labeled(Role::Group, true, label));
    let corner = radius(theme.tokens.radius);
    ui.painter().rect_filled(rect, corner, theme.canvas());
    if focus_visible(&response) {
        paint_focus_halo(ui.painter(), rect, corner, theme);
    }
    rect
}

/// The thumbnail strip: one button per item, the shown one marked (RC-MEDIA-VIEWER-1.3).
fn thumbnails(ui: &mut Ui, id: Id, items: &[MediaItem], shown: usize) -> Option<usize> {
    let theme = Theme::of(ui);
    let mut picked = None;
    let members = access::Members::of(ui);
    let strip = egui::ScrollArea::horizontal()
        .id_salt(id.with("thumbnails"))
        .auto_shrink([false, true])
        .show_revealing(ui, |ui| {
            ui.horizontal(|ui| {
                // `.ui-media-viewer__thumbnails { gap: 6px; padding: 4px }`.
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(4.0);
                for (index, item) in items.iter().enumerate() {
                    if thumbnail(ui, id, item, index == shown, &theme).clicked() && index != shown {
                        picked = Some(index);
                    }
                }
            })
        });
    let group = ui.interact(strip.inner_rect, id.with("thumbnail-group"), Sense::hover());
    access::widget_info(&group, &|| {
        WidgetInfo::labeled(Role::Group, true, strings::THUMBNAILS)
    });
    members.join(&group);
    picked
}

/// One thumbnail: a 64 by 48 frame around the item's preview or type glyph.
fn thumbnail(ui: &mut Ui, id: Id, item: &MediaItem, current: bool, theme: &Theme) -> Response {
    let (_, rect) = ui.allocate_space(vec2(64.0, 48.0));
    let response = crate::common::press::button(ui, rect, id.with(("thumbnail", &item.id)));
    access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::Button, true, &item.name)
    });
    if current {
        access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_aria_current(AriaCurrent::True);
        });
    }
    // A thumbnail scrolled out of the strip neither loads nor paints, as the reference's
    // `loading="lazy"` images do.
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let corner = radius(theme.tokens.radius);
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, corner, theme.hover());
    }
    // `.ui-media-viewer__thumbnail { padding: 2px; border: 2px }`; the image 56 by 40.
    let inner = Rect::from_center_size(rect.center(), vec2(56.0, 40.0));
    let url = item
        .thumbnail_url
        .clone()
        .or_else(|| item.is_image().then(|| item.src.clone()))
        .filter(|url| !url.trim().is_empty());
    let texture =
        url.and_then(
            |url| match egui::Image::new(url).load_for_size(ui.ctx(), inner.size()) {
                Ok(TexturePoll::Ready { texture }) => Some(texture),
                _ => None,
            },
        );
    if let Some(texture) = texture {
        // `object-fit: cover`.
        let uv = cover_uv(texture.size, inner.size());
        egui::Image::new((texture.id, texture.size))
            .uv(uv)
            .corner_radius(radius(theme.tokens.radius_sm))
            .paint_at(ui, inner);
    } else {
        let glyph = Rect::from_center_size(rect.center(), Vec2::splat(24.0));
        file_glyph(item.media_type.as_deref().unwrap_or_default()).paint(
            ui.painter(),
            glyph,
            theme.muted(),
        );
    }
    if current {
        ui.painter().rect_stroke(
            rect,
            corner,
            Stroke::new(2.0, theme.accent()),
            StrokeKind::Inside,
        );
    }
    if focus_visible(&response) {
        paint_focus_halo(ui.painter(), rect, corner, theme);
    }
    response
}

/// The part of an image that covers a box of another shape, centred.
fn cover_uv(image: Vec2, frame: Vec2) -> Rect {
    if image.x <= 0.0 || image.y <= 0.0 || frame.x <= 0.0 || frame.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let image_ratio = image.x / image.y;
    let frame_ratio = frame.x / frame.y;
    if image_ratio > frame_ratio {
        let width = frame_ratio / image_ratio;
        Rect::from_min_max(
            pos2((1.0 - width) / 2.0, 0.0),
            pos2(f32::midpoint(1.0, width), 1.0),
        )
    } else {
        let height = image_ratio / frame_ratio;
        Rect::from_min_max(
            pos2(0.0, (1.0 - height) / 2.0),
            pos2(1.0, f32::midpoint(1.0, height)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-MEDIA-VIEWER-2.1: images draw built in; other types go to the caller.
    #[test]
    fn tells_images_from_files() {
        assert!(MediaItem::new("a", "a", "x").is_image());
        assert!(
            MediaItem::new("a", "a", "x")
                .media_type("IMAGE/PNG")
                .is_image()
        );
        assert!(
            !MediaItem::new("a", "a", "x")
                .media_type("application/pdf")
                .is_image()
        );
    }

    #[test]
    fn covers_by_cropping_the_long_side() {
        let uv = cover_uv(vec2(200.0, 100.0), vec2(100.0, 100.0));
        assert!((uv.min.x - 0.25).abs() < 1e-6 && (uv.max.x - 0.75).abs() < 1e-6);
    }
}
