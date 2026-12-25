//! The editable surface: lays the document out for the visible part, paints it, and turns
//! pointer, keyboard, input method and clipboard input into canvist edits.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use egui::{
    Context, CursorIcon, Event, EventFilter, Id, ImeEvent, Pos2, Rect, Response, Sense, Ui,
    accesskit, pos2, vec2,
};
use rusty_theme::Theme;

use super::access::tell_text;
use super::engine::{
    self, BlockId, Changed, EditorLook, Engine, Keys, PaintOptions, RichTextError,
};
use super::{BlockDirection, RichTextCommand, RichTextDocument};
use crate::choice::{CheckMark, paint_checkbox_mark, paint_focus_outline};
use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::{drag, focus_visible, hidden, memory};

/// `taskDone`: names a task item's checkbox.
const TASK_DONE: &str = "Task done";

/// `.ui-rich-text-editor__content { padding: 10px 12px 10px 0 }` inside
/// `.ui-rich-text-editor__surface { padding-inline-start: 12px }`.
const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 10.0;
/// `.ui-rich-text-editor__content { min-height: 96px }`.
const MIN_HEIGHT: f32 = 96.0;
/// The overlay scrollbar's width and inset.
const BAR: f32 = 6.0;

/// The surface's kept state: the open document, the value it shows and its scroll.
#[derive(Default)]
pub(super) struct Surface {
    engine: Option<Engine>,
    error: Option<RichTextError>,
    /// The value the engine holds, to tell a change from outside from the editor's own.
    shown: Option<RichTextDocument>,
    /// How far the surface has scrolled, when its height is bounded.
    scroll: f32,
    /// Where a drag started, in document coordinates.
    anchor: Option<Pos2>,
    /// What the chrome ran, applied before the document draws.
    pending: Vec<Pending>,
    /// The selected text's box on screen, as last drawn.
    selection: Option<Rect>,
    /// Alt+F10 asked to move focus into the selection toolbar.
    toolbar_focus: bool,
    /// Where the document's top-left corner and the surface were on screen, as last drawn.
    origin: Pos2,
    rect: Option<Rect>,
    /// An open slash menu takes the arrow keys, Enter and Tab: asked by the menu each frame.
    menu_keys: bool,
    /// The gutter before the document a block handle asked for, each frame (`data-gutter`).
    gutter: Option<f32>,
}

/// What the chrome asked the document to do.
pub(super) enum Pending {
    /// Runs a command at the selection.
    Command(RichTextCommand),
    /// Runs a command in place of the slash query.
    Slash(RichTextCommand),
    /// Selects a top-level block for its block menu.
    Select(BlockId),
    /// Drops a dragged top-level block into a gap, unless the document changed since the drag
    /// started.
    Drop {
        block: BlockId,
        gap: usize,
        version: u64,
    },
}

impl Surface {
    /// The open document, once it opened.
    pub(super) fn engine(&self) -> Option<&Engine> {
        self.engine.as_ref()
    }

    /// Queues `pending` for the next time the document draws.
    pub(super) fn queue(&mut self, pending: Pending) {
        self.pending.push(pending);
    }

    /// The document's top-left corner and the surface's box on screen, as last drawn.
    pub(super) fn placement(&self) -> Option<(Pos2, Rect)> {
        self.rect.map(|rect| (self.origin, rect))
    }

    /// An open slash menu takes the list keys from the document on the next frame.
    pub(super) fn take_menu_keys(&mut self) {
        self.menu_keys = true;
    }

    /// Keeps a gutter of `width` before the document, from the next frame on.
    pub(super) fn keep_gutter(&mut self, width: f32) {
        self.gutter = Some(width);
    }

    /// The selected text's box on screen, as last drawn.
    pub(super) fn selection_rect(&self) -> Option<Rect> {
        self.selection
    }

    /// Takes a request to focus the selection toolbar.
    pub(super) fn take_toolbar_focus(&mut self) -> bool {
        std::mem::take(&mut self.toolbar_focus)
    }
}

pub(super) type SharedSurface = Arc<Mutex<Surface>>;

/// The surface kept under `id`, and released once the editor is no longer shown
/// (RC-RICH-TEXT-EDITOR-3.8).
pub(super) fn surface_of(ui: &Ui, id: Id) -> SharedSurface {
    hidden::release_when_hidden(ui.ctx(), id, release);
    ui.data_mut(|data| {
        data.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(Surface::default())))
            .clone()
    })
}

/// Closes the document of the surface under `id`: its value is the caller's, and opens again. A
/// surface with something left to run keeps it until then; one that has scrolled stays where it was.
fn release(ctx: &Context, id: Id) -> bool {
    let Some(shared) = memory::load::<SharedSurface>(ctx, id) else {
        return true;
    };
    let mut surface = shared.lock().unwrap_or_else(PoisonError::into_inner);
    if !surface.pending.is_empty() {
        return false;
    }
    let scroll = surface.scroll;
    *surface = Surface {
        scroll,
        ..Surface::default()
    };
    if scroll <= 0.0 {
        ctx.data_mut(|data| data.remove::<SharedSurface>(id));
    }
    true
}

/// How the surface is drawn and what it accepts.
pub(super) struct SurfaceOptions<'a> {
    /// The content's id, which takes focus.
    pub id: Id,
    pub label: &'a str,
    pub placeholder: Option<&'a str>,
    pub read_only: bool,
    pub disabled: bool,
    pub invalid: bool,
    pub required: bool,
    /// Bounds the surface's height: past it the document scrolls (RC-RICH-TEXT-EDITOR-12.1).
    pub max_height: Option<f32>,
}

/// What the surface did this frame.
pub(super) struct SurfaceOutput {
    pub response: Response,
    /// The document changed: the value is the new one.
    pub changed: bool,
    /// The selected text's box on screen, clipped to the surface.
    pub selection: Option<Rect>,
    /// Alt+F10 was pressed in the document.
    pub toolbar_focus: bool,
    /// The document's top-left corner on screen.
    pub origin: Pos2,
}

/// What the chrome asked of this frame's input and layout.
#[derive(Clone, Copy)]
struct Input {
    /// An open slash menu takes the arrow keys, Enter and Tab.
    menu_keys: bool,
    /// The space before the document.
    gutter: f32,
}

fn now(ui: &Ui) -> Duration {
    Duration::from_secs_f64(ui.input(|input| input.time).max(0.0))
}

/// Shows the surface kept in `shared`, editing `value`.
pub(super) fn show(
    ui: &mut Ui,
    shared: &SharedSurface,
    value: &mut RichTextDocument,
    options: &SurfaceOptions<'_>,
) -> SurfaceOutput {
    let theme = Theme::of(ui);
    let look = EditorLook::new(&theme, ui.visuals().selection.bg_fill, options.disabled);
    let width = ui.available_width();
    let platform = engine::platform(ui.ctx());
    let time = now(ui);
    let mut surface = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let surface = &mut *surface;
    let gutter = surface.gutter.take().unwrap_or(PAD_X);
    let content_width = (width - gutter - PAD_X).max(1.0);
    {
        // Open the document, or take a value changed from outside (RC-RICH-TEXT-EDITOR-4.2).
        if surface.engine.is_none() {
            match Engine::open(value.json(), platform, look, content_width) {
                Ok(engine) => surface.engine = Some(engine),
                Err(error) => surface.error = Some(error),
            }
            surface.shown = Some(value.clone());
        } else if surface.shown.as_ref() != Some(value) {
            if let Some(engine) = &mut surface.engine
                && let Err(error) =
                    ui.fonts_mut(|fonts| engine.replace_document(fonts, time, value.json()))
            {
                surface.error = Some(error);
            }
            surface.shown = Some(value.clone());
        }
        let Some(engine) = surface.engine.as_mut() else {
            let error = surface.error.clone();
            let response = ui.label(error.map_or_else(String::new, |error| error.to_string()));
            return SurfaceOutput {
                origin: response.rect.min,
                response,
                changed: false,
                selection: None,
                toolbar_focus: false,
            };
        };
        engine.set_look(look);
        engine.set_width(content_width);
        // The chrome's commands (RC-RICH-TEXT-EDITOR-5.2).
        let pending = std::mem::take(&mut surface.pending);
        let mut ran = Changed::default();
        if !options.read_only && !options.disabled {
            for pending in &pending {
                ran = ran.or(ui.fonts_mut(|fonts| match pending {
                    Pending::Command(command) => engine.run(fonts, time, command),
                    Pending::Slash(command) => engine.run_slash(fonts, time, command),
                    Pending::Select(block) => engine.select_block(fonts, time, *block),
                    Pending::Drop {
                        block,
                        gap,
                        version,
                    } if engine.version() == *version => {
                        engine.drop_block(fonts, time, *block, *gap)
                    }
                    Pending::Drop { .. } => Changed::default(),
                }));
            }
        }
        let input = Input {
            menu_keys: std::mem::take(&mut surface.menu_keys),
            gutter,
        };
        let mut output = show_engine(
            ui,
            engine,
            &mut surface.scroll,
            &mut surface.anchor,
            options,
            (width, input),
            ran,
        );
        output.changed |= ran.doc;
        surface.selection = output.selection;
        surface.origin = output.origin;
        surface.rect = Some(output.response.rect);
        surface.toolbar_focus |= output.toolbar_focus;
        if output.changed {
            let json = engine.to_json();
            *value = RichTextDocument::from_engine(json);
            surface.shown = Some(value.clone());
        }
        output
    }
}

/// The part of the document the window shows, in document coordinates, for a surface whose
/// document starts at `origin`.
fn visible(clip: Rect, origin: Pos2, height: f32) -> (f32, f32) {
    let top = (clip.top() - origin.y).max(0.0);
    let bottom = (clip.bottom() - origin.y).clamp(top, height.max(top));
    (top, bottom.max(top + 1.0))
}

fn show_engine(
    ui: &mut Ui,
    engine: &mut Engine,
    scroll: &mut f32,
    anchor: &mut Option<Pos2>,
    options: &SurfaceOptions<'_>,
    (width, input): (f32, Input),
    ran: Changed,
) -> SurfaceOutput {
    let id = options.id;
    let time = now(ui);
    let editable = !options.read_only && !options.disabled;

    // Measure what the top of the window shows first, so the height is close.
    let top_guess = (ui.clip_rect().top() - ui.cursor().top()).max(0.0) + *scroll;
    let viewport = ui.clip_rect().height().max(1.0);
    ui.fonts_mut(|fonts| engine.ensure(fonts, top_guess, top_guess + viewport));
    let content_height = engine.height();
    let full = (content_height + 2.0 * PAD_Y).max(MIN_HEIGHT);
    let height = options
        .max_height
        .map_or(full, |max| full.min(max.max(MIN_HEIGHT)));
    let max_scroll = (full - height).max(0.0);
    *scroll = scroll.clamp(0.0, max_scroll);

    let sense = if options.disabled {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let response = drag::primary(ui.interact(rect, id, sense));
    let mut changed = ran;
    let origin = |scroll: f32| pos2(rect.left() + input.gutter, rect.top() + PAD_Y - scroll);

    // Wheel scrolling inside a bounded surface.
    if max_scroll > 0.0 && response.hovered() {
        let delta = ui.input(|input| input.smooth_scroll_delta.y);
        if delta != 0.0 {
            let before = *scroll;
            *scroll = (*scroll - delta).clamp(0.0, max_scroll);
            if (*scroll - before).abs() > 0.0 {
                ui.input_mut(|input| input.smooth_scroll_delta.y = 0.0);
            }
        }
    }

    // A composition ends with the text it shows once the document no longer takes the input
    // method's text (RC-RICH-TEXT-EDITOR-3.6).
    if !(editable && response.has_focus()) {
        changed = changed.or(ui.fonts_mut(|fonts| engine.end_composition(fonts, time)));
    }
    let mut interrupt_composition = false;

    // Pointer: a press puts the caret, a drag selects, two clicks a word and three a block.
    if !options.disabled {
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
        let pointer = response.interact_pointer_pos();
        let shift = ui.input(|input| input.modifiers.shift);
        if response.drag_started() || (response.clicked() && !response.dragged()) {
            response.request_focus();
        }
        if let Some(at) = pointer {
            let at = engine::to_document(at, origin(*scroll));
            let press = drag::origin(&response)
                .map_or(at, |press| engine::to_document(press, origin(*scroll)));
            let (triple, double, started, dragged, clicked) = (
                response.triple_clicked(),
                response.double_clicked(),
                response.drag_started(),
                response.dragged(),
                response.clicked(),
            );
            if started {
                *anchor = Some(press);
            }
            let start = *anchor;
            // Moving the caret ends a composition, which the input method is told of.
            if engine.composing() && (triple || double || started || clicked) {
                interrupt_composition = true;
                changed = changed.or(ui.fonts_mut(|fonts| engine.end_composition(fonts, time)));
            }
            changed = changed.or(ui.fonts_mut(|fonts| {
                if triple {
                    engine.select_at(fonts, time, at, true)
                } else if double {
                    engine.select_at(fonts, time, at, false)
                } else if started {
                    engine.click(fonts, time, press, shift).or(match start {
                        Some(start) => engine.drag(fonts, time, start, at),
                        None => Changed::default(),
                    })
                } else if dragged {
                    start.map_or_else(Changed::default, |start| {
                        engine.drag(fonts, time, start, at)
                    })
                } else if clicked {
                    engine.click(fonts, time, at, shift)
                } else {
                    Changed::default()
                }
            }));
        }
        if response.drag_stopped() {
            *anchor = None;
        }
    }

    let focused = response.has_focus();
    if focused {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                id,
                EventFilter {
                    // Tab nests a list item; elsewhere it moves focus (RC-RICH-TEXT-EDITOR-3.3).
                    tab: editable && (engine.in_list() || input.menu_keys),
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    // Escape keeps focus in the document, as in a browser's editable content.
                    escape: true,
                },
            );
        });
        changed = changed.or(handle_input(
            ui,
            id,
            engine,
            editable,
            input.menu_keys,
            time,
        ));
    }
    // Alt+F10 moves focus into the selection toolbar (RC-RICH-TEXT-EDITOR-7.2).
    let toolbar_focus =
        focused && ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, egui::Key::F10));

    // Keep the caret in view after it moved.
    ui.fonts_mut(|fonts| engine.ensure(fonts, *scroll, *scroll + height));
    if changed.selection
        && let Some(caret) = engine.caret_rect()
    {
        let caret = caret.expand2(vec2(0.0, 4.0));
        if options.max_height.is_some() {
            let view_top = *scroll;
            let view_bottom = *scroll + height - 2.0 * PAD_Y;
            if caret.top() < view_top {
                *scroll = caret.top().max(0.0);
            } else if caret.bottom() > view_bottom {
                *scroll = caret.bottom() - (height - 2.0 * PAD_Y);
            }
            let full = (engine.height() + 2.0 * PAD_Y).max(MIN_HEIGHT);
            *scroll = scroll.clamp(0.0, (full - height).max(0.0));
        } else {
            ui.scroll_to_rect(caret.translate(origin(0.0).to_vec2()), None);
        }
    }

    // Paint what the window shows.
    let doc_origin = origin(*scroll);
    let painter = ui.painter_at(rect);
    let (top, bottom) = visible(ui.clip_rect().intersect(rect), doc_origin, engine.height());
    ui.fonts_mut(|fonts| engine.ensure(fonts, top, bottom));
    let paint = PaintOptions {
        top,
        bottom,
        show_selection: focused || options.read_only,
        show_caret: focused && editable,
        placeholder: options.placeholder.map(str::to_owned),
    };
    let mut shapes = Vec::new();
    let slots = ui.fonts_mut(|fonts| engine.paint(&mut shapes, fonts, doc_origin, &paint));
    painter.extend(shapes);
    let theme = Theme::of(ui);
    changed = changed.or(task_boxes(ui, engine, &slots, options, time));
    if max_scroll > 0.0 {
        paint_scrollbar(ui, rect, *scroll, height, height + max_scroll, &theme);
    }

    // The input method composes at the caret.
    if focused
        && editable
        && let Some(caret) = engine.caret_rect()
    {
        let caret = caret.translate(doc_origin.to_vec2());
        ui.output_mut(|output| {
            output.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect,
                cursor_rect: caret,
                should_interrupt_composition: interrupt_composition,
            });
        });
    }

    describe(ui, engine, options, &response);
    tell_text(ui, id, engine, (top, bottom), doc_origin);
    let selection = engine
        .selection_rect()
        .map(|selected| selected.translate(doc_origin.to_vec2()).intersect(rect))
        .filter(|selected| {
            selected.is_positive() || selected.area() == 0.0 && rect.contains(selected.min)
        });
    SurfaceOutput {
        response,
        changed: changed.doc,
        selection,
        toolbar_focus,
        origin: doc_origin,
    }
}

/// The task items' checkboxes (RC-RICH-TEXT-EDITOR-2.3): each one a checkbox named "Task done"
/// and described by the task's text, which ticks the task where the editor is editable.
fn task_boxes(
    ui: &Ui,
    engine: &mut Engine,
    slots: &[engine::Slot],
    options: &SurfaceOptions<'_>,
    time: Duration,
) -> Changed {
    let theme = Theme::of(ui);
    let editable = !options.read_only && !options.disabled;
    let mut changed = Changed::default();
    for slot in slots {
        let mark =
            Rect::from_center_size(slot.rect.center(), vec2(14.0, 14.0).min(slot.rect.size()));
        let id = options.id.with(("task", slot.block));
        let sense = crate::common::click_sense(!options.disabled);
        let response = ui.interact(mark.expand(2.0), id, sense);
        let enabled = !options.disabled;
        let checked = slot.checked;
        response.describe(&|| {
            egui::WidgetInfo::selected(accesskit::Role::CheckBox, enabled, checked, TASK_DONE)
        });
        let description = engine.block_text(slot.block);
        let read_only = options.read_only;
        accesskit_node(ui.ctx(), id, &mut |node| {
            node.set_description(description.as_str());
            if read_only {
                node.set_read_only();
            }
        });
        if response.hovered() && editable {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let corner = paint_checkbox_mark(
            ui,
            mark,
            CheckMark {
                checked,
                enabled,
                hovered: response.hovered() && editable,
                ..CheckMark::default()
            },
            &theme,
        );
        if focus_visible(&response) {
            paint_focus_outline(ui, mark, corner, &theme);
        }
        if response.clicked() && editable {
            changed = changed
                .or(ui.fonts_mut(|fonts| engine.set_checked(fonts, time, slot.block, !checked)));
        }
    }
    changed
}

/// Keys, typed text, the input method and the clipboard, while the content has focus.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
fn handle_input(
    ui: &Ui,
    id: Id,
    engine: &mut Engine,
    editable: bool,
    menu_keys: bool,
    time: Duration,
) -> Changed {
    let events = ui.input(|input| input.events.clone());
    let mut changed = Changed::default();
    let mut copied = None;
    for event in events {
        let step = ui.fonts_mut(|fonts| match &event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                if engine.composing() || *key == egui::Key::Escape {
                    return Changed::default();
                }
                // An open slash menu takes these (RC-RICH-TEXT-EDITOR-8.2).
                let list_key = matches!(
                    key,
                    egui::Key::ArrowUp | egui::Key::ArrowDown | egui::Key::Enter | egui::Key::Tab
                );
                if menu_keys && list_key && modifiers.is_none() {
                    return Changed::default();
                }
                // Alt+Shift+Up and Down move the block (RC-RICH-TEXT-EDITOR-5.5).
                if editable
                    && modifiers.alt
                    && modifiers.shift
                    && !modifiers.ctrl
                    && !modifiers.command
                    && matches!(key, egui::Key::ArrowUp | egui::Key::ArrowDown)
                {
                    let direction = if *key == egui::Key::ArrowUp {
                        BlockDirection::Up
                    } else {
                        BlockDirection::Down
                    };
                    return engine.run(fonts, time, &RichTextCommand::move_block(direction));
                }
                // Typed characters arrive as text; their keys run only with a modifier.
                if *key == egui::Key::Space && !modifiers.ctrl && !modifiers.command {
                    return Changed::default();
                }
                if *key == egui::Key::Tab && !(editable && engine.in_list()) {
                    return Changed::default();
                }
                let Some(name) = engine::key_name(*key) else {
                    return Changed::default();
                };
                let keys = Keys {
                    shift: modifiers.shift,
                    // egui's `command` is Ctrl off Apple platforms.
                    ctrl: modifiers.ctrl || (modifiers.command && !modifiers.mac_cmd),
                    alt: modifiers.alt,
                    meta: modifiers.mac_cmd,
                };
                if !editable && !reads(name, keys) {
                    return Changed::default();
                }
                engine.key(fonts, time, name, keys).unwrap_or_default()
            }
            Event::Text(text) if editable && !engine.composing() => {
                engine.type_text(fonts, time, text)
            }
            Event::Ime(ImeEvent::Preedit { text, .. }) if editable => {
                if text.is_empty() {
                    engine.cancel_composition(fonts, time)
                } else {
                    engine.compose(fonts, time, text)
                }
            }
            // An empty commit only ends a composition: without one it would delete the selection.
            Event::Ime(ImeEvent::Commit(text))
                if editable && (engine.composing() || !text.is_empty()) =>
            {
                engine.commit_composition(fonts, time, text)
            }
            Event::Ime(ImeEvent::DeleteSurrounding {
                before_chars,
                after_chars,
            }) if editable => engine.delete_surrounding(fonts, time, *before_chars, *after_chars),
            Event::Copy => {
                copied = engine.copy().or(copied.take());
                Changed::default()
            }
            Event::Cut if editable => {
                let (text, changed) = engine.cut(fonts, time);
                copied = text.or(copied.take());
                changed
            }
            Event::Paste(text) if editable => engine.paste(fonts, time, text),
            // Dictation and the like put their text where the selection is.
            Event::AccessKitActionRequest(accesskit::ActionRequest {
                action: accesskit::Action::ReplaceSelectedText,
                target_node,
                data: Some(accesskit::ActionData::Value(text)),
                ..
            }) if editable && *target_node == id.accesskit_id() => engine.paste(fonts, time, text),
            _ => Changed::default(),
        });
        changed = changed.or(step);
    }
    if let Some(text) = copied {
        ui.ctx().copy_text(text);
    }
    changed
}

/// Whether a read-only editor takes key `name`: caret motion, selection and select-all, never an
/// edit (RC-RICH-TEXT-EDITOR-4.1).
fn reads(name: &str, keys: Keys) -> bool {
    let motion = matches!(
        name,
        "ArrowLeft"
            | "ArrowRight"
            | "ArrowUp"
            | "ArrowDown"
            | "Home"
            | "End"
            | "PageUp"
            | "PageDown"
    );
    motion || (name == "a" && (keys.ctrl || keys.meta) && !keys.shift && !keys.alt)
}

/// An overlay scrollbar thumb at the surface's end edge (RC-RICH-TEXT-EDITOR-12.1).
fn paint_scrollbar(ui: &Ui, rect: Rect, scroll: f32, view: f32, full: f32, theme: &Theme) {
    let track = Rect::from_min_max(
        pos2(rect.right() - BAR - 2.0, rect.top() + 2.0),
        pos2(rect.right() - 2.0, rect.bottom() - 2.0),
    );
    let length = (track.height() * view / full).max(16.0);
    let top = track.top() + (track.height() - length) * (scroll / (full - view).max(1.0));
    let thumb = Rect::from_min_size(pos2(track.left(), top), vec2(BAR, length));
    ui.painter()
        .rect_filled(thumb, BAR / 2.0, theme.border_strong());
}

/// The content's accessibility node: a labelled multi-line text box (RC-RICH-TEXT-EDITOR-1.1).
fn describe(ui: &Ui, engine: &Engine, options: &SurfaceOptions<'_>, response: &Response) {
    let label = options.label.to_owned();
    let placeholder = options.placeholder.map(str::to_owned);
    let enabled = !options.disabled;
    response.describe(&|| {
        egui::WidgetInfo::labeled(accesskit::Role::MultilineTextInput, enabled, &label)
    });
    accesskit_node(ui.ctx(), options.id, &mut |node| {
        node.set_role(accesskit::Role::MultilineTextInput);
        node.set_label(label.as_str());
        node.set_value(&*engine.plain_text());
        if let Some(placeholder) = placeholder.as_deref() {
            node.set_placeholder(placeholder);
        }
        if options.read_only {
            node.set_read_only();
        } else if enabled {
            node.add_action(accesskit::Action::ReplaceSelectedText);
        }
        if options.disabled {
            node.set_disabled();
        }
        if options.invalid {
            node.set_invalid(accesskit::Invalid::True);
        }
        if options.required {
            node.set_required();
        }
    });
}
