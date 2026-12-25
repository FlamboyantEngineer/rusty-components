//! Signature pad: a field for a signature drawn with the pointer, typed as a name, or given as an
//! image (`specs/SIGNATURE-PAD.md`, after ui-components' `SignaturePad`).

mod image;
mod path;

use std::collections::HashMap;

use egui::{
    Align, Id, Key, Layout, Pos2, Rect, Response, Sense, Shape, Stroke, TextFormat, Ui, UiBuilder,
    Vec2, WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use image::DEFAULT_MAX_IMAGE_SIZE;
pub use path::{
    DrawnSignature, ImageSignature, SIGNATURE_SPACE, SignatureStroke, SignatureValue,
    format_signature_data_url, format_signature_svg, without_last_stroke,
};

use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::part::slice_part;
use crate::{
    Button, Glyph, Issue, SegmentedChoice, Validation,
    common::layer::{in_layer, on_top},
    field::{FrameState, paint_control_frame},
    field_value::{
        FieldOptions, Saved, field_option_setters, restore_button, validation_shown,
        validation_was_shown,
    },
    strings,
};

/// A way to sign (`modes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignatureMode {
    /// Drawing with the pointer.
    Draw,
    /// Typing the name.
    Type,
    /// Giving an image.
    Image,
}

impl SignatureMode {
    fn of(value: &SignatureValue) -> Self {
        match value {
            SignatureValue::Drawn(_) => Self::Draw,
            SignatureValue::Typed(_) => Self::Type,
            SignatureValue::Image(_) => Self::Image,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Draw => strings::SIGNATURE_DRAW,
            Self::Type => strings::SIGNATURE_TYPE,
            Self::Image => strings::SIGNATURE_IMAGE,
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Self::Draw => Glyph::PencilSquare,
            Self::Type => Glyph::Italic,
            Self::Image => Glyph::Photo,
        }
    }
}

/// What a signature pad did this frame.
#[derive(Debug)]
pub struct SignaturePadResponse {
    /// The control: the drawing area, the name input or the image area.
    pub response: Response,
    /// The value changed this frame.
    pub changed: bool,
    /// A stroke, Enter or leaving the name, an image, Undo stroke, Clear or a mode change
    /// committed the value this frame (`onCommit`); a restore commits nothing.
    pub committed: bool,
    /// The value differs from the committed value the caller gave.
    pub dirty: bool,
    /// The validation the field shows.
    pub validation: Validation,
    /// The mode shown.
    pub mode: SignatureMode,
    /// Upload image was pressed: open a file chooser for PNG, JPEG, WebP and GIF images and
    /// pass the chosen file to [`SignaturePad::offer_image`].
    pub upload_requested: bool,
    /// Paste image was pressed: read an image from the clipboard and pass it to
    /// [`SignaturePad::offer_image`], or call [`SignaturePad::no_image_pasted`].
    pub paste_requested: bool,
}

/// A caller's check of the signature.
type SignatureCheck<'a> = Box<dyn Fn(Option<&SignatureValue>) -> Vec<Issue> + 'a>;

/// What a pad remembers between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The mode last chosen or last held.
    mode: Option<SignatureMode>,
    /// The stroke under way.
    stroke: Option<LiveStroke>,
    /// Why the last image was refused.
    message: Option<String>,
    /// The typed name before it is committed.
    typing: bool,
    /// The held image's source as last registered with egui's loaders, so a steady frame
    /// neither decodes nor hashes the data URL again.
    image: Option<ShownImage>,
}

/// A stroke under way, in drawing space.
#[derive(Clone, Debug)]
struct LiveStroke {
    stroke: SignatureStroke,
    /// The drawing it is drawn against, as the last frame left it; it never lands on another one.
    against: Option<DrawnSignature>,
}

/// A held image source registered with egui's loaders under `uri`.
#[derive(Clone, Debug)]
struct ShownImage {
    key: SourceKey,
    uri: String,
}

/// A cheap identity of a data URL: where its text lives, its length and a hash of its two ends.
/// The full hash (in the URI) is taken only when this key changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SourceKey {
    address: usize,
    len: usize,
    ends: u64,
}

impl SourceKey {
    fn of(src: &str) -> Self {
        const END: usize = 256;
        let bytes = src.as_bytes();
        let head = slice_part(bytes, ..bytes.len().min(END));
        let tail = slice_part(bytes, bytes.len().saturating_sub(END)..);
        Self {
            address: src.as_ptr() as usize,
            len: src.len(),
            ends: hash_bytes(&[head, tail]),
        }
    }
}

/// A field for a signature: drawn with the pointer as smoothed strokes with Undo stroke and
/// Clear, typed as the signer's name, or given as an image the owner reads from a file or the
/// clipboard (RC-SIGNATURE-PAD-1 to 4). The value is plain data ([`SignatureValue`]), `None`
/// while empty.
#[must_use = "show it with `.show(ui)`"]
pub struct SignaturePad<'a> {
    options: FieldOptions,
    value: &'a mut Option<SignatureValue>,
    committed: Option<Saved<Option<SignatureValue>>>,
    modes: Vec<SignatureMode>,
    max_image_size: u64,
    offered: Option<(Vec<u8>, String)>,
    no_paste: bool,
    validate: Option<SignatureCheck<'a>>,
}

impl<'a> SignaturePad<'a> {
    /// A pad named `label` editing the signature in `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Option<SignatureValue>) -> Self {
        let mut options = FieldOptions::new(label.into());
        // `.ui-signature-pad__surface { width: 300px }`.
        options.width = Some(300.0);
        Self {
            options,
            value,
            committed: None,
            modes: vec![
                SignatureMode::Draw,
                SignatureMode::Type,
                SignatureMode::Image,
            ],
            max_image_size: DEFAULT_MAX_IMAGE_SIZE,
            offered: None,
            no_paste: false,
            validate: None,
        }
    }

    field_option_setters!();

    /// The saved signature, which the pad shows dirty against and restores.
    pub fn committed(mut self, committed: Option<SignatureValue>) -> Self {
        self.committed = Some(Saved(committed));
        self
    }

    /// The ways the signer may sign, in the order offered; all three by default, and an empty
    /// list counts as drawing (RC-SIGNATURE-PAD-3.1).
    pub fn modes(mut self, modes: &[SignatureMode]) -> Self {
        self.modes = if modes.is_empty() {
            vec![SignatureMode::Draw]
        } else {
            modes.to_vec()
        };
        self
    }

    /// The largest image accepted, in bytes; 2 MB by default.
    pub fn max_image_size(mut self, bytes: u64) -> Self {
        self.max_image_size = bytes;
        self
    }

    /// An image the owner read from a file or the clipboard, with its media type (empty when
    /// unknown): checked, and taken as the value when it passes (RC-SIGNATURE-PAD-4.2).
    pub fn offer_image(mut self, bytes: Vec<u8>, mime: impl Into<String>) -> Self {
        self.offered = Some((bytes, mime.into()));
        self
    }

    /// The clipboard held no image: the image area says so.
    pub fn no_image_pasted(mut self) -> Self {
        self.no_paste = true;
        self
    }

    /// The caller's check of the signature.
    pub fn validate(
        mut self,
        validate: impl Fn(Option<&SignatureValue>) -> Vec<Issue> + 'a,
    ) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Draws the pad.
    pub fn show(self, ui: &mut Ui) -> SignaturePadResponse {
        let Self {
            options,
            value,
            committed,
            modes,
            max_image_size,
            offered,
            no_paste,
            validate,
        } = self;
        let committed = committed.map(|saved| saved.0);
        let (field, salt) = options.field();
        let enabled = options.enabled && ui.is_enabled();
        let locked = !enabled || options.read_only;
        let decide = |value: &Option<SignatureValue>, shown: bool| {
            if shown {
                let issues = validate
                    .as_ref()
                    .map(|validate| validate(value.as_ref()))
                    .unwrap_or_default();
                Validation::decide(
                    options.required,
                    value.as_ref().is_none_or(SignatureValue::is_empty),
                    issues,
                    false,
                )
            } else {
                Validation::hidden()
            }
        };
        ui.add_enabled_ui(enabled, |ui| {
            field
                .show(ui, salt, |ui, context| {
                    let id = context.id;
                    let mut memory: Memory = crate::form::kept(ui, id).unwrap_or_default();
                    let was_shown = validation_was_shown(ui, id, options.validation_mode);
                    let status = decide(value, was_shown).status;
                    let differs = |value: &Option<SignatureValue>| {
                        committed
                            .as_ref()
                            .is_some_and(|committed| committed != value)
                    };
                    let dirty_before = differs(value);
                    let mut outcome = Outcome::default();
                    let mode = shown_mode(value.as_ref(), &modes, &memory);
                    let control = ui
                        .scope_builder(
                            UiBuilder::new().layout(Layout::top_down(Align::Min)),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                let mut chosen = mode;
                                if modes.len() > 1 {
                                    let choice = ui.add_enabled(
                                        !locked,
                                        SegmentedChoice::new(
                                            &mut chosen,
                                            modes.iter().map(|mode| (*mode, mode.label())),
                                        )
                                        .label(strings::SIGNATURE_METHOD)
                                        .size(Size::Sm)
                                        .icon_only(modes.iter().map(|mode| mode.glyph()).collect()),
                                    );
                                    outcome.focus_within |= ui
                                        .ctx()
                                        .memory(egui::Memory::focused)
                                        .is_some_and(|focused| {
                                            (0..modes.len())
                                                .any(|index| focused == choice.id.with(index))
                                        });
                                    let at = modes.iter().position(|mode| *mode == chosen);
                                    outcome.stop = Some(choice.id.with(at.unwrap_or(0)));
                                }
                                if chosen != mode {
                                    memory.mode = Some(chosen);
                                    memory.stroke = None;
                                    memory.message = None;
                                    // A value of the old mode never stays hidden.
                                    if value.is_some() {
                                        outcome.set(value, None, true);
                                    }
                                }
                                let look = Look {
                                    label: &options.label,
                                    state: FrameState {
                                        focused: false,
                                        dirty: dirty_before,
                                        status,
                                        read_only: options.read_only,
                                        disabled: !enabled,
                                    },
                                    locked,
                                    enabled,
                                };
                                if chosen != SignatureMode::Draw {
                                    // The drawing was replaced by a value of another mode.
                                    memory.stroke = None;
                                }
                                let control = match chosen {
                                    SignatureMode::Draw => {
                                        forget_image(ui, &mut memory);
                                        draw_mode(ui, id, value, &look, &mut memory, &mut outcome)
                                    }
                                    SignatureMode::Type => {
                                        forget_image(ui, &mut memory);
                                        type_mode(ui, id, value, &look, &mut memory, &mut outcome)
                                    }
                                    SignatureMode::Image => {
                                        if !locked {
                                            if let Some((bytes, mime)) = &offered {
                                                match image::read_image(bytes, mime, max_image_size)
                                                {
                                                    Ok(image) => {
                                                        memory.message = None;
                                                        outcome.set(
                                                            value,
                                                            Some(SignatureValue::Image(image)),
                                                            true,
                                                        );
                                                    }
                                                    Err(message) => {
                                                        memory.message = Some(message);
                                                    }
                                                }
                                            } else if no_paste {
                                                memory.message = Some(
                                                    strings::SIGNATURE_IMAGE_NO_PASTE.to_owned(),
                                                );
                                            }
                                        }
                                        image_mode(ui, value, &look, &mut memory, &mut outcome)
                                    }
                                };
                                if let Some(kind) = value.as_ref().map(SignatureMode::of) {
                                    memory.mode = Some(kind);
                                } else if outcome.changed && memory.mode.is_none() {
                                    memory.mode = Some(chosen);
                                }
                                (control, chosen)
                            },
                        )
                        .inner;
                    let (control, chosen) = control;
                    // Unchanged this frame, the value is as dirty as it was before.
                    let dirty_now = if outcome.changed {
                        differs(value)
                    } else {
                        dirty_before
                    };
                    let restore = (options.show_restore_button && dirty_now && !locked)
                        .then(|| restore_button(ui, id, &options.label, options.size));
                    crate::focus::recover(ui, id, ui.min_rect(), None);
                    if let Some(restore) = &restore {
                        outcome.focus_within |= restore.has_focus();
                        if restore.clicked()
                            && let Some(committed) = &committed
                        {
                            memory.stroke = None;
                            outcome.set(value, committed.clone(), false);
                            outcome.committed = false;
                        }
                    }
                    let shown = validation_shown(
                        ui,
                        id,
                        options.validation_mode,
                        outcome.changed,
                        outcome.focus_within,
                    );
                    let (validation, actual) = crate::form::split(shown, decide(value, true));
                    let dirty = if outcome.changed {
                        differs(value)
                    } else {
                        dirty_now
                    };
                    let mut response = control;
                    if outcome.changed {
                        response.mark_changed();
                        ui.ctx().request_repaint();
                    }
                    memory::store(ui.ctx(), id, memory);
                    let report = crate::FieldReport {
                        focus_id: outcome.stop,
                        ..crate::FieldReport::of(
                            response.id,
                            validation.clone(),
                            options.read_only,
                            actual,
                        )
                    };
                    (
                        SignaturePadResponse {
                            response,
                            changed: outcome.changed,
                            // Locking the pad takes its focus, which commits nothing
                            // (RC-FIELD-6.7).
                            committed: outcome.committed && !locked,
                            dirty,
                            validation,
                            mode: chosen,
                            upload_requested: outcome.upload,
                            paste_requested: outcome.paste,
                        },
                        report,
                    )
                })
                .inner
        })
        .inner
    }
}

/// The mode shown: the value's own, else the mode last held or chosen while offered, else the
/// first offered (RC-SIGNATURE-PAD-3.1).
fn shown_mode(
    value: Option<&SignatureValue>,
    modes: &[SignatureMode],
    memory: &Memory,
) -> SignatureMode {
    if let Some(value) = value {
        return SignatureMode::of(value);
    }
    memory
        .mode
        .filter(|mode| modes.contains(mode))
        .or_else(|| modes.first().copied())
        .unwrap_or(SignatureMode::Draw)
}

#[derive(Default)]
struct Outcome {
    changed: bool,
    committed: bool,
    focus_within: bool,
    /// What a blocked form moves focus to: the name being typed, else the chosen method.
    stop: Option<Id>,
    upload: bool,
    paste: bool,
}

impl Outcome {
    fn set(
        &mut self,
        value: &mut Option<SignatureValue>,
        next: Option<SignatureValue>,
        commit: bool,
    ) {
        if *value != next {
            *value = next;
            self.changed = true;
        }
        self.committed |= commit;
    }
}

struct Look<'l> {
    label: &'l str,
    state: FrameState,
    locked: bool,
    enabled: bool,
}

/// The area's size: 300 by 100 pixels, narrower when the field is (`aspect-ratio: 3 / 1`).
fn area_size(ui: &Ui) -> Vec2 {
    let width = ui.available_width().min(300.0);
    vec2(width, width / 3.0)
}

/// The draw mode: the drawing area, then Undo stroke and Clear (RC-SIGNATURE-PAD-1.2, 2).
fn draw_mode(
    ui: &mut Ui,
    id: Id,
    value: &mut Option<SignatureValue>,
    look: &Look<'_>,
    memory: &mut Memory,
    outcome: &mut Outcome,
) -> Response {
    let theme = Theme::of(ui);
    let mut drawing = usable_drawing(value.as_ref());
    let (space_width, space_height) = drawing
        .as_ref()
        .map_or(SIGNATURE_SPACE, |drawing| (drawing.width, drawing.height));
    let (rect, _) = ui.allocate_exact_size(area_size(ui), Sense::hover());
    let surface = ui.interact(rect, id.with("surface"), Sense::CLICK | Sense::DRAG);
    let to_space = |at: Pos2| {
        let x = ((at.x - rect.min.x) / rect.width() * space_width).clamp(0.0, space_width);
        let y = ((at.y - rect.min.y) / rect.height() * space_height).clamp(0.0, space_height);
        pos2(x, y)
    };
    // Becoming locked during a stroke abandons it (RC-SIGNATURE-PAD-1.4), and so does a drawing
    // replaced under it (RC-SIGNATURE-PAD-1.6).
    if look.locked
        || memory
            .stroke
            .as_ref()
            .is_some_and(|live| live.against != drawing)
    {
        memory.stroke = None;
    }
    if !look.locked {
        for path in finished_strokes(ui, &surface, &to_space, memory) {
            let next = drawing.get_or_insert_with(|| DrawnSignature {
                width: space_width,
                height: space_height,
                paths: Vec::new(),
            });
            next.paths.push(path);
            outcome.set(value, Some(SignatureValue::Drawn(next.clone())), true);
        }
    }
    if let Some(live) = &mut memory.stroke {
        live.against.clone_from(&drawing);
    }
    let drawing_now = drawing;
    let state = FrameState {
        focused: memory.stroke.is_some() || surface.has_focus(),
        ..look.state
    };
    paint_control_frame(ui.painter(), rect, &theme, state);
    let ink = if look.enabled {
        theme.text()
    } else {
        theme.muted()
    };
    // The drawing is stretched over the area (`preserveAspectRatio="none"`), as `to_space` reads it.
    let scale = vec2(rect.width() / space_width, rect.height() / space_height);
    let painter = ui.painter_at(rect);
    let mut paths: Vec<&str> = drawing_now
        .as_ref()
        .map(|drawing| drawing.paths.iter().map(String::as_str).collect())
        .unwrap_or_default();
    if let Some(live) = &memory.stroke {
        paths.push(live.stroke.path());
    }
    for path in paths {
        for subpath in crate::glyph::path::flatten(path, 0.25) {
            let points: Vec<Pos2> = subpath
                .points
                .iter()
                .map(|at| rect.min + at.to_vec2() * scale)
                .collect();
            // `.ui-signature-pad__stroke { stroke-width: 2.5px }`, a dot where it does not move.
            let still = points
                .array_windows()
                .all(|&[first, second]| first.distance(second) < 0.01);
            if still {
                if let Some(at) = points.first() {
                    painter.circle_filled(*at, 1.25, ink);
                }
            } else {
                painter.add(Shape::line(points, Stroke::new(2.5, ink)));
            }
        }
    }
    let count = drawing_now
        .as_ref()
        .map_or(0, |drawing| drawing.paths.len());
    let label = look.label.to_owned();
    surface.describe(&|| WidgetInfo::labeled(Role::Image, look.enabled, &label));
    let description = strings::signature_strokes(count);
    accesskit_node(ui.ctx(), surface.id, &mut |node| {
        node.set_value(description.as_str());
    });
    if memory.stroke.is_none() && look.enabled && !look.locked {
        surface.clone().on_hover_cursor(egui::CursorIcon::Crosshair);
    }
    let empty = count == 0;
    actions(ui, |ui| {
        let undo = action(ui, Glyph::ArrowUturnLeft, strings::UNDO_STROKE, look, empty);
        let clear = action(ui, Glyph::Trash, strings::CLEAR, look, empty);
        outcome.focus_within |= undo.has_focus() || clear.has_focus();
        if undo.clicked()
            && let Some(drawing) = &drawing_now
        {
            let next = without_last_stroke(drawing).map(SignatureValue::Drawn);
            outcome.set(value, next, true);
        }
        if clear.clicked() {
            outcome.set(value, None, true);
        }
    });
    surface
}

/// The value's drawing, in the default space when the stored one has no usable width or height.
fn usable_drawing(value: Option<&SignatureValue>) -> Option<DrawnSignature> {
    let Some(SignatureValue::Drawn(drawing)) = value else {
        return None;
    };
    let mut drawing = drawing.clone();
    let usable = |length: f32| length.is_finite() && length > 0.0;
    if !usable(drawing.width) || !usable(drawing.height) {
        (drawing.width, drawing.height) = SIGNATURE_SPACE;
    }
    Some(drawing)
}

/// Follows the pointer through every event of the frame, in order, and gives the paths of the
/// strokes that ended in it: several positions, or a whole stroke, may arrive between two frames
/// (RC-SIGNATURE-PAD-1.2).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn finished_strokes(
    ui: &Ui,
    surface: &Response,
    to_space: &dyn Fn(Pos2) -> Pos2,
    memory: &mut Memory,
) -> Vec<String> {
    let area = surface.interact_rect;
    let layer = surface.layer_id;
    let to_layer = |at: Pos2| in_layer(ui.ctx(), layer, at);
    let on_surface =
        |at: Pos2| surface.enabled() && area.contains(to_layer(at)) && on_top(ui.ctx(), layer, at);
    let (events, down) = ui.input(|input| {
        let events: Vec<egui::Event> = input
            .events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton {
                            button: egui::PointerButton::Primary,
                            ..
                        }
                )
            })
            .cloned()
            .collect();
        (events, input.pointer.primary_down())
    });
    let mut finished: Vec<String> = Vec::new();
    let mut finish = |live: LiveStroke| finished.push(live.stroke.path().to_owned());
    for event in events {
        match event {
            egui::Event::PointerMoved(at) => {
                if let Some(live) = &mut memory.stroke {
                    live.stroke.add(to_space(to_layer(at)));
                }
            }
            egui::Event::PointerButton {
                pos, pressed: true, ..
            } if on_surface(pos) => {
                memory.stroke = Some(LiveStroke {
                    stroke: SignatureStroke::new(to_space(to_layer(pos))),
                    against: None,
                });
            }
            egui::Event::PointerButton {
                pos,
                pressed: false,
                ..
            } => {
                if let Some(mut live) = memory.stroke.take() {
                    live.stroke.add(to_space(to_layer(pos)));
                    finish(live);
                }
            }
            _ => {}
        }
    }
    // A release the events do not show still ends the stroke.
    if !down && let Some(live) = memory.stroke.take() {
        finish(live);
    }
    finished
}

/// A row of the pad's small icon buttons (`.ui-signature-pad__actions { gap: 6px }`).
fn actions(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        content(ui);
    });
}

/// One icon action, disabled while it has nothing to act on but still focusable in an editable
/// pad, so the press that empties the drawing keeps focus (RC-SIGNATURE-PAD-2.3).
fn action(ui: &mut Ui, glyph: Glyph, label: &str, look: &Look<'_>, empty: bool) -> Response {
    ui.add(
        Button::icon(glyph, label)
            .size(Size::Sm)
            .enabled(!look.locked && !empty)
            .focusable_when_disabled(!look.locked),
    )
}

/// The type mode: the name input, in the italic script type (RC-SIGNATURE-PAD-3.2).
fn type_mode(
    ui: &mut Ui,
    id: Id,
    value: &mut Option<SignatureValue>,
    look: &Look<'_>,
    memory: &mut Memory,
    outcome: &mut Outcome,
) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    // `height: calc(var(--ref-control-height-lg) + 0.5rem); padding: 0 10px`.
    let size = vec2(
        ui.available_width().min(300.0),
        tokens.control_height_lg + 8.0,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let frame_slot = ui.painter().add(Shape::Noop);
    let mut text = match value {
        Some(SignatureValue::Typed(text)) => text.clone(),
        _ => String::new(),
    };
    let font = theme.font(tokens.font_size_xl, Weight::Regular);
    let ink = theme.text();
    let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = LayoutJob::single_section(
            buffer.as_str().to_owned(),
            TextFormat {
                font_id: font.clone(),
                color: ink,
                italics: true,
                ..TextFormat::default()
            },
        );
        job.wrap.max_width = wrap;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    crate::common::typing::settle_composition(ui.ctx(), id.with("name"));
    let before = crate::common::typing::before_edit(ui, id.with("name"), &text);
    // Read-only, the name takes focus to be read and copied, and no edit (RC-SIGNATURE-PAD-1.4).
    let locked_text = look.locked.then(|| text.clone());
    let mut fixed = locked_text.as_deref().unwrap_or_default();
    let buffer: &mut dyn egui::TextBuffer = if look.locked { &mut fixed } else { &mut text };
    let edit = egui::TextEdit::singleline(buffer)
        .id(id.with("name"))
        .frame(egui::Frame::NONE)
        .hint_text(
            crate::common::rich(
                &theme,
                strings::SIGNATURE_TYPE_PLACEHOLDER,
                theme.font(tokens.font_size_md, rusty_theme::Weight::Regular),
            )
            .color(theme.muted()),
        )
        .desired_width(rect.width() - 20.0)
        .align(egui::Align2::LEFT_CENTER)
        .return_key(None)
        .interactive(look.enabled)
        .layouter(&mut layouter);
    let inner = Rect::from_min_max(rect.min + vec2(10.0, 0.0), rect.max - vec2(10.0, 0.0));
    let mut response = ui.put(inner, edit);
    before.settle(&mut response, &text);
    crate::common::reveal_focus_at(&response, rect);
    if response.changed() {
        memory.typing = true;
        let next = (!text.trim().is_empty()).then(|| SignatureValue::Typed(text.clone()));
        outcome.set(value, next, false);
    }
    let enter = response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if memory.typing && (enter || response.lost_focus()) {
        memory.typing = false;
        outcome.committed = true;
    }
    outcome.focus_within |= response.has_focus();
    outcome.stop = Some(response.id);
    let state = FrameState {
        focused: response.has_focus(),
        ..look.state
    };
    let shapes = crate::field::control_frame_shapes(rect, &theme, state);
    ui.painter().set(frame_slot, Shape::Vec(shapes));
    let label = look.label.to_owned();
    accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_label(label.as_str());
    });
    response
}

/// The image mode: the image area, then Upload image, Paste image and Clear, then why an image
/// was refused (RC-SIGNATURE-PAD-4).
fn image_mode(
    ui: &mut Ui,
    value: &mut Option<SignatureValue>,
    look: &Look<'_>,
    memory: &mut Memory,
    outcome: &mut Outcome,
) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let held = match &*value {
        Some(SignatureValue::Image(image)) if !image.src.is_empty() => Some(image),
        _ => None,
    };
    let (rect, area) = ui.allocate_exact_size(area_size(ui), Sense::hover());
    paint_control_frame(ui.painter(), rect, &theme, look.state);
    // `.ui-signature-pad__image-surface { padding: 8px }`, the image fitted inside it.
    let inner = rect.shrink(8.0);
    let has_image = held.is_some();
    let description = if let Some(image) = held {
        let description = format!("{} × {}", image.width, image.height);
        let fitted = fit(inner, image.width, image.height);
        let shown = registered_image(ui, image, memory).and_then(|uri| {
            let picture = egui::Image::from_uri(uri);
            picture
                .load_for_size(ui.ctx(), fitted.size())
                .is_ok()
                .then_some(picture)
        });
        if let Some(picture) = shown {
            picture.paint_at(ui, fitted);
        } else {
            // Without an image loader the area names the image instead.
            let text = format!("{} · {description}", image.mime);
            hint(ui, inner, &text, &theme);
        }
        description
    } else {
        forget_image(ui, memory);
        hint(ui, inner, strings::SIGNATURE_IMAGE_EMPTY, &theme);
        strings::SIGNATURE_IMAGE_EMPTY.to_owned()
    };
    let label = look.label.to_owned();
    area.describe(&|| WidgetInfo::labeled(Role::Image, look.enabled, &label));
    accesskit_node(ui.ctx(), area.id, &mut |node| {
        node.set_value(description.as_str());
    });
    actions(ui, |ui| {
        let upload = action(
            ui,
            Glyph::ArrowUpTray,
            strings::UPLOAD_SIGNATURE_IMAGE,
            look,
            false,
        );
        let paste = action(
            ui,
            Glyph::Clipboard,
            strings::PASTE_SIGNATURE_IMAGE,
            look,
            false,
        );
        let clear = action(ui, Glyph::Trash, strings::CLEAR, look, !has_image);
        outcome.stop = outcome.stop.or(Some(upload.id));
        outcome.focus_within |= upload.has_focus() || paste.has_focus() || clear.has_focus();
        outcome.upload = upload.clicked();
        outcome.paste = paste.clicked();
        if clear.clicked() {
            memory.message = None;
            outcome.set(value, None, true);
        }
    });
    if let Some(message) = &memory.message {
        let status = ui.label(
            crate::common::rich(
                &theme,
                message.as_str(),
                theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
            )
            .color(tokens.danger.color()),
        );
        let text = message.clone();
        status.describe(&|| WidgetInfo::labeled(Role::Status, true, &text));
    }
    area
}

/// The empty area's hint, muted and centred (`.ui-signature-pad__image-hint`).
fn hint(ui: &Ui, rect: Rect, text: &str, theme: &Theme) {
    let galley = crate::common::galley(
        ui,
        text,
        theme.font(theme.tokens.font_size_sm, Weight::Regular),
    );
    let at = egui::Align2::CENTER_CENTER
        .anchor_size(rect.center(), galley.size())
        .min;
    ui.painter().galley(at, galley, theme.muted());
}

/// The largest rect of the image's aspect ratio inside `area` (`object-fit: contain`), never
/// larger than the image itself.
fn fit(area: Rect, width: u32, height: u32) -> Rect {
    let (width, height) = (width as f32, height as f32);
    let scale = (area.width() / width).min(area.height() / height).min(1.0);
    Rect::from_center_size(area.center(), vec2(width * scale, height * scale))
}

/// The URI under which `image` is registered with egui's bytes loader. The data URL is decoded
/// and hashed only when its source changed or the loader no longer holds it; the previous
/// source is then forgotten, so replaced images do not stay in egui's caches.
fn registered_image(ui: &Ui, image: &ImageSignature, memory: &mut Memory) -> Option<String> {
    let key = SourceKey::of(&image.src);
    if let Some(shown) = &memory.image
        && shown.key == key
        && ui.ctx().try_load_bytes(&shown.uri).is_ok()
    {
        mark_shown(ui.ctx(), &shown.uri);
        return Some(shown.uri.clone());
    }
    forget_image(ui, memory);
    let bytes = image::data_url_bytes(&image.src)?;
    let uri = format!(
        "bytes://signature-{}.{}",
        hash_bytes(&[image.src.as_bytes()]),
        extension(&image.mime)
    );
    ui.ctx().include_bytes(uri.clone(), bytes);
    mark_shown(ui.ctx(), &uri);
    memory.image = Some(ShownImage {
        key,
        uri: uri.clone(),
    });
    Some(uri)
}

/// Releases the image last registered, if any.
fn forget_image(ui: &Ui, memory: &mut Memory) {
    if let Some(shown) = memory.image.take() {
        ui.ctx().forget_image(&shown.uri);
    }
}

/// The passes of its window an image may miss before egui's loaders forget it: a form that closed
/// never asks for its image again. One that comes back is registered anew.
const HIDDEN_PASSES: u64 = 60;

/// The images registered with egui's loaders, with the window and the pass each was last shown in.
#[derive(Default)]
struct ShownImages(HashMap<String, (egui::ViewportId, u64)>);

/// Notes that the image under `uri` is shown in this pass.
fn mark_shown(ctx: &egui::Context, uri: &str) {
    let shown = (ctx.viewport_id(), ctx.cumulative_pass_nr());
    let images = ctx.plugin_or_default::<ShownImages>();
    images.lock().0.insert(uri.to_owned(), shown);
}

impl egui::Plugin for ShownImages {
    fn debug_name(&self) -> &'static str {
        "rusty-components/signature-images"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let (viewport, pass) = (ctx.viewport_id(), ctx.cumulative_pass_nr());
        self.0.retain(|uri, (window, last)| {
            let hidden = if *window == viewport {
                pass.saturating_sub(*last) > HIDDEN_PASSES
            } else {
                // Its window closed.
                ctx.input(|input| !input.raw.viewports.contains_key(window))
            };
            if hidden {
                ctx.forget_image(uri);
            }
            !hidden
        });
    }
}

fn hash_bytes(parts: &[&[u8]]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

fn extension(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "png",
    }
}
