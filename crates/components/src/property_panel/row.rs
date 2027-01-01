//! Property rows and strips (`PropertyRow`, `PropertyStrip`, `PropertyStripCell`).

use std::fmt;

use egui::{
    Align, Id, Layout, Rect, Response, Sense, Stroke, Ui, UiBuilder, accesskit, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{Actions, DynOnce, Part, Tally, panel_info, raise_grid, report, scope, space_before};
use crate::common::memory;
use crate::common::{
    access::{accesskit_node, name_node},
    setters,
};
use crate::{
    Button, Glyph, TextMatch, Variant,
    common::{galley, row_with_trail},
    strings,
};

/// `.ui-property-row { min-height: 32px }`.
const ROW_HEIGHT: f32 = 32.0;
/// `.ui-property-row { column-gap: 8px }`.
const COLUMN_GAP: f32 = 8.0;

/// The value a row takes from further up while it sets none of its own, and where it comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PropertyInheritance {
    /// The inherited value as it reads, such as `16 px`.
    pub value: String,
    /// What the value comes from, such as the name of a parent style.
    pub source: Option<String>,
}

impl PropertyInheritance {
    /// An inherited `value` of no named source.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            source: None,
        }
    }

    /// Names where the value comes from.
    #[must_use]
    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }
}

/// One labelled property of a panel, as ui-components' `PropertyRow`: the label, then the
/// control with its unit and hint, the inherited value, a description and actions. Under a query
/// it hides unless the enclosing texts, its label or its keywords hold every term
/// (RC-PROPERTY-PANEL-4).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertyRow<'a> {
    label: String,
    keywords: Vec<String>,
    unit: Option<String>,
    hint: Option<String>,
    description: Option<String>,
    actions: Option<Actions<'a>>,
    details: Option<Details<'a>>,
    overridden: bool,
    inherited: Option<PropertyInheritance>,
    resettable: bool,
    required: bool,
    wide: bool,
}

/// What a row shows under it once the reader opens it.
struct Details<'a> {
    name: String,
    content: Actions<'a>,
}

impl fmt::Debug for PropertyRow<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PropertyRow")
            .field("label", &self.label)
            .field("keywords", &self.keywords)
            .field("overridden", &self.overridden)
            .finish_non_exhaustive()
    }
}

/// What [`PropertyRow::show`] reports.
#[derive(Debug)]
pub struct PropertyRowResponse<R> {
    /// What the control returned.
    pub inner: R,
    /// The row; empty while a query hides it.
    pub response: Response,
    /// The reader pressed the reset button this frame (`onReset`).
    pub reset: bool,
    /// The row matches the active query (always without one).
    pub matched: bool,
}

/// The heights and the trailing width a row measured last frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct RowMemory {
    label: f32,
    control: f32,
    trail: f32,
    trail_width: f32,
}

impl<'a> PropertyRow<'a> {
    /// A row labelled `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            keywords: Vec::new(),
            unit: None,
            hint: None,
            description: None,
            actions: None,
            details: None,
            overridden: false,
            inherited: None,
            resettable: false,
            required: false,
            wide: false,
        }
    }

    /// More words a query may match, such as the names of a strip's cells
    /// (RC-PROPERTY-PANEL-5.1).
    pub fn keywords<S: Into<String>>(mut self, keywords: impl IntoIterator<Item = S>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    setters! {
        /// The unit after the control, such as `px`.
        unit(unit: impl Into<String>) = Some(unit.into());
        /// A short caption under the control.
        hint(hint: impl Into<String>) = Some(hint.into());
        /// Supporting text for the whole row.
        description(description: impl Into<String>) = Some(description.into());
        /// Buttons at the end of the row.
        actions(actions: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(actions));
        /// The value is set here rather than inherited: the sections and cards around show a mark
        /// (RC-PROPERTY-PANEL-4.2).
        overridden(overridden: bool) = overridden;
        /// The value the row inherits, shown under the control (RC-PROPERTY-PANEL-4.2).
        inherited(inherited: PropertyInheritance) = Some(inherited);
        /// Offers a reset button while the row is overridden; [`PropertyRowResponse::reset`] reports
        /// a press (`onReset`).
        resettable(resettable: bool) = resettable;
        /// Shows an asterisk after the label; the control announces the requirement itself.
        required(required: bool) = required;
        /// Puts the label above a large control that spans the row.
        wide(wide: bool) = wide;
    }

    /// More about the value, such as where it comes from, which the reader opens under the row
    /// with a button at its end (RC-PROPERTY-PANEL-4.5). `name` says what it is: the button reads
    /// "Show" or "Hide" and the name.
    pub fn details(mut self, name: impl Into<String>, content: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.details = Some(Details {
            name: name.into(),
            content: Box::new(content),
        });
        self
    }

    /// Draws the row; `control` draws its value or editable field.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        control: impl FnOnce(&mut Ui) -> R,
    ) -> PropertyRowResponse<R> {
        let mut control = DynOnce::new(control);
        let (response, reset, matched) = self.show_dyn(ui, &mut |ui| control.call(ui));
        PropertyRowResponse {
            inner: control.into_inner(),
            response,
            reset,
            matched,
        }
    }

    /// The body of [`Self::show`], compiled once: returns the row's response, whether reset was
    /// pressed and whether the row matched.
    fn show_dyn(mut self, ui: &mut Ui, control: &mut dyn FnMut(&mut Ui)) -> (Response, bool, bool) {
        let scope = scope(ui);
        let panel = panel_info(ui);
        let id = crate::common::memory::own_id(ui, ("property-row", &self.label));
        let texts: Vec<&str> = std::iter::once(self.label.as_str())
            .chain(self.keywords.iter().map(String::as_str))
            .collect();
        let matched = scope.as_ref().is_none_or(|scope| scope.matches(&texts));
        if let Some(scope) = &scope {
            report(
                ui,
                scope.tally,
                Tally {
                    count: 1,
                    matches: usize::from(matched),
                    overridden: self.overridden,
                },
            );
        }
        if !matched {
            // Hidden, its control still drawn invisibly so its state stays.
            let mut child = ui.new_child(UiBuilder::new().id_salt(id).invisible());
            control(&mut child);
            return (
                ui.interact(Rect::NOTHING, id, Sense::hover()),
                false,
                matched,
            );
        }
        ui.add_space(space_before(ui, scope.as_ref(), Part::Row));
        let stacked = panel.as_ref().is_some_and(|panel| panel.stacked);
        let disabled = panel.as_ref().is_some_and(|panel| panel.disabled);
        let wide_panel = panel.as_ref().is_some_and(|panel| panel.wide);
        let grid = scope.as_ref().and_then(|scope| scope.grid);
        // Labels above their controls take no room in the label column.
        let label = if self.wide || stacked {
            0.0
        } else {
            self.natural_label_width(ui, stacked)
        };
        let details = self.details.take().map(|details| {
            let open_id = id.with("details-open");
            let open = memory::load::<bool>(ui.ctx(), open_id).unwrap_or(false);
            let (glyph, verb) = if open {
                (Glyph::ChevronDown, strings::HIDE_DETAILS)
            } else {
                (Glyph::ChevronRight, strings::SHOW_DETAILS)
            };
            let label = format!("{verb} {}", details.name);
            let others = self.actions.take();
            self.actions = Some(Box::new(move |ui: &mut Ui| {
                if let Some(others) = others {
                    others(ui);
                }
                let toggle = ui.add(
                    Button::icon(glyph, label)
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                );
                accesskit_node(ui.ctx(), toggle.id, &mut |node| node.set_expanded(open));
                if toggle.clicked() {
                    memory::store(ui.ctx(), open_id, !open);
                    ui.ctx().request_repaint();
                }
            }));
            (open, details.content)
        });
        let (rect, reset, trail_width) = self.layout(
            ui,
            id,
            stacked,
            wide_panel,
            grid.as_ref(),
            disabled,
            control,
        );
        if let Some(grid) = &grid {
            raise_grid(ui, grid, label, trail_width);
        }
        if let Some((true, content)) = details {
            // As far in as the texts under a card's header, and clear of the next row.
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    left: 12,
                    right: 0,
                    top: 2,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    content(ui);
                });
        }
        // The reset button goes with the override; the control takes its focus.
        crate::focus::recover(ui, id, rect, None);
        (ui.interact(rect, id, Sense::hover()), reset, matched)
    }

    fn label_font(ui: &Ui, stacked: bool) -> egui::FontId {
        let theme = Theme::of(ui);
        // Stacked labels take the small size.
        let size = if stacked {
            theme.tokens.font_size_sm
        } else {
            theme.tokens.font_size
        };
        theme.font(size, Weight::Regular)
    }

    /// The label's width on one line, with the asterisk.
    fn natural_label_width(&self, ui: &Ui, stacked: bool) -> f32 {
        let font = Self::label_font(ui, stacked);
        let mut width = galley(ui, self.label.as_str(), font.clone()).size().x;
        if self.required {
            // `.ui-property-row__required { margin-inline-start: 2px }`.
            width += 2.0 + galley(ui, "*", font).size().x;
        }
        width.ceil()
    }

    /// Lays the row out: label, control and trailing buttons on the first lines, then the
    /// inherited value and the description. Returns the row's rect, whether reset was pressed
    /// and the trailing width.
    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn layout(
        self,
        ui: &mut Ui,
        id: Id,
        stacked: bool,
        wide_panel: bool,
        grid: Option<&super::Grid>,
        disabled: bool,
        control: &mut dyn FnMut(&mut Ui),
    ) -> (Rect, bool, f32) {
        let theme = Theme::of(ui);
        let memory_id = id.with("layout");
        let known: Option<RowMemory> = memory::load(ui.ctx(), memory_id);
        let memory = known.unwrap_or_default();
        let width = ui.available_width();
        let above = self.wide || stacked;
        let natural = self.natural_label_width(ui, stacked);
        // A lone row takes a fixed label column: 112px, 128px in a wide panel.
        let label_column = match grid {
            Some(grid) if grid.label > 0.0 => grid.label,
            Some(grid) => natural.min(grid.width * 0.4),
            None if wide_panel => 128.0,
            None => 112.0,
        };
        let trail_width = grid.map_or(memory.trail_width, |grid| {
            grid.actions.max(memory.trail_width)
        });
        let trail_room = if trail_width > 0.0 {
            trail_width + COLUMN_GAP
        } else {
            0.0
        };
        // Stacked rows: `padding-block: 4px`; wide rows: the label's `padding-top: 6px`.
        let pad = if stacked { 4.0 } else { 0.0 };
        let label_pad = if self.wide { 6.0 } else { 0.0 };
        let origin = ui.cursor().min + vec2(0.0, pad);
        let (label_rect, control_rect, trail_top, extra_x) = if above {
            let label_height = memory.label + label_pad;
            let main = (width - trail_room).max(0.0);
            let label =
                Rect::from_min_size(origin + vec2(0.0, label_pad), vec2(main, f32::INFINITY));
            let control =
                Rect::from_min_size(origin + vec2(0.0, label_height), vec2(main, f32::INFINITY));
            // Wide rows keep their buttons level with the label; stacked rows centre them
            // over both lines.
            let span = if stacked {
                label_height + memory.control
            } else {
                label_height
            };
            (
                label,
                control,
                origin.y + (span - memory.trail).max(0.0) / 2.0,
                origin.x,
            )
        } else {
            let height = ROW_HEIGHT
                .max(memory.label)
                .max(memory.control)
                .max(memory.trail);
            let label = Rect::from_min_size(
                origin + vec2(0.0, (height - memory.label).max(0.0) / 2.0),
                vec2(label_column, f32::INFINITY),
            );
            let control_x = label_column + COLUMN_GAP;
            let control = Rect::from_min_size(
                origin + vec2(control_x, (height - memory.control).max(0.0) / 2.0),
                vec2((width - control_x - trail_room).max(0.0), f32::INFINITY),
            );
            (
                label,
                control,
                origin.y + (height - memory.trail).max(0.0) / 2.0,
                origin.x + control_x,
            )
        };

        let label_height = self.draw_label(ui, label_rect, stacked);
        let mut control_child =
            ui.new_child(crate::common::column_in(control_rect).id_salt(id.with("control")));
        name_node(
            control_child.ctx(),
            control_child.unique_id(),
            accesskit::Role::Group,
            &self.label,
        );
        self.draw_control(&mut control_child, id, disabled, control);
        let control_used = control_child.min_rect();
        let control_height = control_used.height();

        let mut reset = false;
        let mut trail_used = 0.0;
        let mut trail_height = 0.0;
        let shows_reset = self.overridden && self.resettable;
        if shows_reset || self.actions.is_some() {
            let trail_x = origin.x + width - trail_width.max(0.0);
            let mut child = ui.new_child(
                crate::common::row_in(Rect::from_min_size(
                    pos2(trail_x, trail_top),
                    vec2(width, ROW_HEIGHT),
                ))
                .id_salt(id.with("actions")),
            );
            // `.ui-property-row__actions { gap: 2px }`.
            child.spacing_mut().item_spacing.x = 2.0;
            if shows_reset {
                let button = child.add(
                    Button::icon(Glyph::ArrowUturnLeft, strings::RESET_TO_INHERITED)
                        .variant(Variant::Ghost)
                        .size(Size::Sm),
                );
                crate::focus::watch(&button, id);
                reset = button.clicked();
            }
            if let Some(actions) = self.actions {
                actions(&mut child);
            }
            let used = child.min_rect();
            trail_used = used.width();
            trail_height = used.height();
        }

        let first_lines = if above {
            let label_height = label_height + label_pad;
            label_height + control_height
        } else {
            ROW_HEIGHT
                .max(label_height)
                .max(control_height)
                .max(trail_height)
        };
        let mut bottom = origin.y + first_lines;
        let extra_width = (origin.x + width - extra_x).max(0.0);
        if let Some(inherited) = &self.inherited {
            bottom = paint_text(
                ui,
                pos2(extra_x, bottom),
                extra_width,
                inherited_job(&theme, inherited, self.overridden),
            );
        }
        if let Some(description) = &self.description {
            let mut job = LayoutJob::default();
            job.append(
                description,
                0.0,
                TextFormat::simple(
                    theme.font(theme.tokens.font_size_sm, Weight::Regular),
                    theme.muted(),
                ),
            );
            // `.ui-property-row__description { padding-bottom: 4px }`.
            bottom = paint_text(ui, pos2(extra_x, bottom), extra_width, job) + 4.0;
        }
        let rect = Rect::from_min_max(ui.cursor().min, pos2(origin.x + width, bottom + pad));
        ui.allocate_rect(rect, Sense::hover());

        let next = RowMemory {
            label: label_height,
            control: control_height,
            trail: trail_height,
            trail_width: trail_used,
        };
        let changed = (next.label - memory.label).abs() > 0.5
            || (next.control - memory.control).abs() > 0.5
            || (next.trail - memory.trail).abs() > 0.5
            || (next.trail_width - memory.trail_width).abs() > 0.5;
        if changed {
            memory::store(ui.ctx(), memory_id, next);
            crate::common::lay_out_again(ui.ctx(), known.is_none(), "a property row measured");
        }
        (rect, reset, trail_used)
    }

    /// The label, marked by the query, and the asterisk; returns its height.
    fn draw_label(&self, ui: &mut Ui, rect: Rect, stacked: bool) -> f32 {
        let theme = Theme::of(ui);
        let font = Self::label_font(ui, stacked);
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Min)),
        );
        child.spacing_mut().item_spacing.x = 2.0;
        let star = if self.required {
            2.0 + galley(&child, "*", font.clone()).size().x
        } else {
            0.0
        };
        child.allocate_ui_with_layout(
            vec2((rect.width() - star).max(0.0), 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.add(
                    TextMatch::new(self.label.as_str())
                        .font(font.clone())
                        .color(theme.muted()),
                )
            },
        );
        if self.required {
            // Decorative: the control announces the requirement.
            let star = galley(&child, "*", font);
            let (star_rect, _) = child.allocate_exact_size(star.size(), Sense::hover());
            child
                .painter()
                .galley(star_rect.min, star, theme.tokens.danger.color());
        }
        child.min_rect().height()
    }

    /// The control with its unit after it and its hint under it.
    fn draw_control(&self, ui: &mut Ui, id: Id, disabled: bool, control: &mut dyn FnMut(&mut Ui)) {
        let theme = Theme::of(ui);
        let small = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let unit = self.unit.clone();
        // `.ui-property-row__control { display: flex; gap: 4px }`: the control fills the room
        // the unit leaves.
        row_with_trail(
            ui,
            id.with("control-row"),
            Align::Center,
            0.0,
            4.0,
            |ui| {
                crate::common::enabled_ui(ui, !disabled, |ui| control(ui));
            },
            |ui| {
                if let Some(unit) = &unit {
                    ui.label(crate::common::rich(&theme, unit, small.clone()).color(theme.muted()));
                }
            },
        );
        if let Some(hint) = &self.hint {
            ui.label(crate::common::rich(&theme, hint, small).color(theme.muted()));
        }
    }
}

/// "Inherited" in the medium weight, the value (struck through while overridden) and the source
/// in italics, in the small muted type (`.ui-property-row__inherited`).
fn inherited_job(theme: &Theme, inherited: &PropertyInheritance, overridden: bool) -> LayoutJob {
    let tokens = theme.tokens;
    let plain = TextFormat::simple(
        theme.font(tokens.font_size_sm, Weight::Regular),
        theme.muted(),
    );
    let mut job = LayoutJob::default();
    job.append(
        strings::INHERITED_VALUE,
        0.0,
        TextFormat::simple(
            theme.font(tokens.font_size_sm, Weight::Medium),
            theme.muted(),
        ),
    );
    job.append(" ", 0.0, plain.clone());
    job.append(
        &inherited.value,
        0.0,
        TextFormat {
            strikethrough: if overridden {
                Stroke::new(1.0, theme.muted())
            } else {
                Stroke::NONE
            },
            ..plain.clone()
        },
    );
    if let Some(source) = &inherited.source {
        job.append(" ", 0.0, plain.clone());
        job.append(
            source,
            0.0,
            TextFormat {
                italics: true,
                ..plain
            },
        );
    }
    job
}

/// Adds `job` as a label at `at`, wrapped to `width`; returns where it ends.
fn paint_text(ui: &mut Ui, at: egui::Pos2, width: f32, mut job: LayoutJob) -> f32 {
    job.wrap.max_width = width;
    let mut child = ui.new_child(crate::common::column_in(Rect::from_min_size(
        at,
        vec2(width, f32::INFINITY),
    )));
    child.add(egui::Label::new(job));
    child.min_rect().max.y
}

/// An inline run of small labelled controls inside one property row, such as the sides of a
/// margin, as ui-components' `PropertyStrip` (RC-PROPERTY-PANEL-6.1).
#[derive(Clone, Copy, Debug, Default)]
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertyStrip;

impl PropertyStrip {
    /// A strip.
    pub fn new() -> Self {
        Self
    }

    /// Draws the strip; `cells` draws its [`PropertyStripCell`]s.
    pub fn show<R>(self, ui: &mut Ui, cells: impl FnOnce(&mut Ui) -> R) -> R {
        // `.ui-property-strip { display: inline-flex; flex-wrap: wrap; gap: 8px }`: the cells of
        // a line start at its top, as flex items stretch.
        ui.with_layout(
            Layout::left_to_right(Align::Min).with_main_wrap(true),
            |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                cells(ui)
            },
        )
        .inner
    }
}

/// One cell of a [`PropertyStrip`]: a decorative letter before its control, the full name as its
/// tooltip.
#[derive(Clone, Debug)]
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertyStripCell {
    letter: String,
    label: String,
}

impl PropertyStripCell {
    /// A cell showing `letter`, which stands for `label`.
    pub fn new(letter: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            letter: letter.into(),
            label: label.into(),
        }
    }

    /// Draws the cell; `control` draws its control, which names itself.
    pub fn show<R>(self, ui: &mut Ui, control: impl FnOnce(&mut Ui) -> R) -> R {
        // The strip wraps a cell that no longer fits onto the next line: the cell asks for last
        // frame's width, which a wrapping row measures against the room left in it.
        // Kept by its place: another strip may hold a cell of the same name.
        let width_id = ui.next_auto_id().with("property-strip-cell");
        let last: Option<f32> = crate::common::memory::recall_drawn(ui.ctx(), width_id);
        let inner = ui.allocate_ui_with_layout(
            // As `ui.horizontal`, at least a control's height, so cells line up on one line.
            vec2(last.unwrap_or(0.0), ui.spacing().interact_size.y),
            Layout::left_to_right(Align::Center),
            |ui| {
                // `.ui-property-strip-cell { gap: 4px }`.
                ui.spacing_mut().item_spacing.x = 4.0;
                paint_letter(ui, &self.letter, &self.label);
                // Two cells may hold controls of one name.
                ui.push_id(("property-strip-cell", &self.label), control)
                    .inner
            },
        );
        let width = inner.response.rect.width();
        crate::common::memory::keep_drawn(ui.ctx(), width_id, width);
        if last.is_none_or(|last| (last - width).abs() > 0.5) {
            // Next frame, not a discarded pass: a replayed pass would run the control's edits
            // twice.
            ui.ctx().request_repaint();
        }
        inner.inner
    }
}

/// A strip cell's letter: muted, extra small, its full name as a tooltip; not read out.
pub(crate) fn paint_letter(ui: &mut Ui, letter: &str, label: &str) -> Rect {
    let size = letter_galley(ui, letter).size();
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    paint_letter_at(ui, rect.min, letter);
    response.on_hover_text(label);
    rect
}

fn letter_galley(ui: &Ui, letter: &str) -> std::sync::Arc<egui::Galley> {
    let theme = Theme::of(ui);
    galley(
        ui,
        letter,
        theme.font(theme.tokens.font_size_xs, Weight::Regular),
    )
}

/// Paints a strip cell's letter at `at`; returns its size.
pub(crate) fn paint_letter_at(ui: &Ui, at: egui::Pos2, letter: &str) -> egui::Vec2 {
    let text = letter_galley(ui, letter);
    let size = text.size();
    ui.painter().galley(at, text, Theme::of(ui).muted());
    size
}

/// The size a strip cell's letter takes.
pub(crate) fn letter_size(ui: &Ui, letter: &str) -> egui::Vec2 {
    letter_galley(ui, letter).size()
}
