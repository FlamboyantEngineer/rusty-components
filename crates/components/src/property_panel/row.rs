//! Property rows and strips (`PropertyRow`, `PropertyStrip`, `PropertyStripCell`).

use std::fmt;

use egui::{
    Align, CursorIcon, Id, Layout, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, accesskit, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{Actions, DynOnce, Part, Tally, panel_info, raise_grid, report, scope, space_before};
use crate::common::memory;
use crate::common::{
    access::{accesskit_node, name_node, widget_info},
    focus_visible, paint_focus_halo, setters,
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

/// The arrow of the details, in the small type's size, and the room before it.
const ARROW: f32 = 12.0;
const ARROW_GAP: f32 = 4.0;
/// The details from the line on their left: a popover's side padding without the line.
const DETAILS_INSET: f32 = 11.0;
/// The room between open details and the next row.
const DETAILS_END: f32 = 8.0;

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
    details_style: PropertyDetails,
    toggle: Option<Toggle>,
    /// Whether the label stands level with the value's first line, not with the middle of the row.
    level: bool,
    overridden: bool,
    inherited: Option<PropertyInheritance>,
    resettable: bool,
    required: bool,
    wide: bool,
}

/// How a row opens its [`PropertyRow::details`] (RC-PROPERTY-PANEL-4.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PropertyDetails {
    /// An arrow after the label opens them under the value, beside a line.
    #[default]
    Arrow,
    /// The hint is the button, and they open in a quiet box across the panel.
    Hint,
    /// A button at the end of the row opens them in a popover, so that no row moves.
    Card,
}

/// What a row shows once the reader asks for it.
struct Details<'a> {
    name: String,
    content: Actions<'a>,
}

/// The button of details that open under the row.
struct Toggle {
    style: PropertyDetails,
    /// "Show" or "Hide" and the name of the details.
    name: String,
    open: bool,
    open_id: Id,
}

impl Toggle {
    fn glyph(&self) -> Glyph {
        if self.open {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronRight
        }
    }

    /// Makes what was drawn in `rect` the button; returns whether the pointer is on it.
    fn press(&self, ui: &Ui, rect: Rect) -> Response {
        let enabled = ui.is_enabled();
        let id = self.open_id.with("toggle");
        let response = ui.interact(rect, id, crate::common::click_sense(enabled));
        let response = crate::common::press::once(response);
        widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Button, enabled, &self.name)
        });
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_expanded(self.open);
        });
        if response.clicked() {
            memory::store(ui.ctx(), self.open_id, !self.open);
            ui.ctx().request_repaint();
        }
        if focus_visible(&response) {
            let theme = Theme::of(ui);
            let corner = rusty_theme::radius(theme.tokens.radius_xs);
            paint_focus_halo(ui.painter(), rect, corner, &theme);
        }
        if enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    }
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
    /// The control without its hint.
    first: f32,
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
            details_style: PropertyDetails::Arrow,
            toggle: None,
            level: false,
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
        /// How the row opens its details (RC-PROPERTY-PANEL-4.6).
        details_style(style: PropertyDetails) = style;
    }

    /// More about the value, such as where it comes from, which the reader opens with a button
    /// of the row (RC-PROPERTY-PANEL-4.5) where [`Self::details_style`] says. `name` says what it is: the button reads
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
        let details = self.take_details(ui, id);
        let style = self.details_style;
        // Labels above their controls take no room in the label column.
        let label = if self.wide || stacked {
            0.0
        } else {
            self.natural_label_width(ui, stacked)
        };
        let (rect, reset, trail_width, value_x) = self.layout(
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
        if let Some(content) = details {
            if style == PropertyDetails::Hint {
                details_box(ui, content);
            } else {
                details_line(ui, id, value_x, content);
            }
        }
        // The reset button goes with the override; the control takes its focus.
        crate::focus::recover(ui, id, rect, None);
        (ui.interact(rect, id, Sense::hover()), reset, matched)
    }

    /// Gives the row the button of its details, and returns them where they stand open under it.
    fn take_details(&mut self, ui: &Ui, id: Id) -> Option<Actions<'a>> {
        let details = self.details.take()?;
        self.level = self.details_style != PropertyDetails::Card;
        if self.details_style == PropertyDetails::Card {
            let title = self.label.clone();
            let others = self.actions.take();
            self.actions = Some(Box::new(move |ui: &mut Ui| {
                if let Some(others) = others {
                    others(ui);
                }
                let name = format!("{} {}", strings::SHOW_DETAILS, details.name);
                let button = Button::icon(Glyph::InformationCircle, name)
                    .variant(Variant::Ghost)
                    .size(Size::Sm);
                let button = ui.add(button);
                crate::Popover::new("details")
                    .title(title)
                    .placement(crate::Placement::BOTTOM.align(crate::PlacementAlign::End))
                    .show(&button, |ui, _| (details.content)(ui));
            }));
            return None;
        }
        let open_id = id.with("details-open");
        let open = memory::load::<bool>(ui.ctx(), open_id).unwrap_or(false);
        let verb = if open {
            strings::HIDE_DETAILS
        } else {
            strings::SHOW_DETAILS
        };
        self.toggle = Some(Toggle {
            style: self.details_style,
            name: format!("{verb} {}", details.name),
            open,
            open_id,
        });
        open.then_some(details.content)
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

    /// The room of the arrow after the label.
    fn arrow_room(&self) -> f32 {
        let has_arrow = self
            .toggle
            .as_ref()
            .is_some_and(|toggle| toggle.style == PropertyDetails::Arrow);
        if has_arrow { ARROW_GAP + ARROW } else { 0.0 }
    }

    /// The label's width on one line, with the asterisk and the arrow.
    fn natural_label_width(&self, ui: &Ui, stacked: bool) -> f32 {
        let font = Self::label_font(ui, stacked);
        let mut width = galley(ui, self.label.as_str(), font.clone()).size().x;
        if self.required {
            // `.ui-property-row__required { margin-inline-start: 2px }`.
            width += 2.0 + galley(ui, "*", font).size().x;
        }
        width += self.arrow_room();
        width.ceil()
    }

    /// Lays the row out: label, control and trailing buttons on the first lines, then the
    /// inherited value and the description. Returns the row's rect, whether reset was pressed
    /// the trailing width and where the value starts.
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
    ) -> (Rect, bool, f32, f32) {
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
            let label_top = if self.level {
                (height - memory.control).max(0.0) / 2.0 + (memory.first - memory.label) / 2.0
            } else {
                (height - memory.label) / 2.0
            };
            let label = Rect::from_min_size(
                origin + vec2(0.0, label_top.max(0.0)),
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
        let first = self.draw_control(&mut control_child, id, disabled, control);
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
            first,
            trail: trail_height,
            trail_width: trail_used,
        };
        let changed = (next.label - memory.label).abs() > 0.5
            || (next.control - memory.control).abs() > 0.5
            || (next.first - memory.first).abs() > 0.5
            || (next.trail - memory.trail).abs() > 0.5
            || (next.trail_width - memory.trail_width).abs() > 0.5;
        if changed {
            memory::store(ui.ctx(), memory_id, next);
            crate::common::lay_out_again(ui.ctx(), known.is_none(), "a property row measured");
        }
        (rect, reset, trail_used, extra_x)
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
        } + self.arrow_room();
        let text = child.allocate_ui_with_layout(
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
        if let Some(toggle) = &self.toggle
            && toggle.style == PropertyDetails::Arrow
        {
            let line = text.response.rect;
            let at = pos2(child.min_rect().right() + ARROW_GAP, line.center().y);
            let arrow = Rect::from_min_size(at - vec2(0.0, ARROW / 2.0), Vec2::splat(ARROW));
            let response = toggle.press(&child, line.union(arrow));
            let color = if response.hovered() {
                theme.text()
            } else {
                theme.muted()
            };
            toggle.glyph().paint(child.painter(), arrow, color);
        }
        child.min_rect().height()
    }

    /// The control with its unit after it and its hint under it; returns the height without the hint.
    fn draw_control(
        &self,
        ui: &mut Ui,
        id: Id,
        disabled: bool,
        control: &mut dyn FnMut(&mut Ui),
    ) -> f32 {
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
        let first = ui.min_rect().height();
        if let Some(toggle) = &self.toggle
            && toggle.style == PropertyDetails::Hint
        {
            let text = self.hint.as_deref().unwrap_or(&toggle.name);
            hint_button(ui, &theme, text, toggle);
        } else if let Some(hint) = &self.hint {
            ui.label(crate::common::rich(&theme, hint, small).color(theme.muted()));
        }
        first
    }
}

/// The hint as the button of the details, in the accent with an arrow after its last line.
fn hint_button(ui: &mut Ui, theme: &Theme, text: &str, toggle: &Toggle) {
    let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
    let room = (ui.available_width() - ARROW_GAP - ARROW).max(1.0);
    let color = theme.accent_ink();
    let text = ui.fonts_mut(|fonts| fonts.layout(text.to_owned(), font, color, room));
    let size = vec2(text.size().x + ARROW_GAP + ARROW, text.size().y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = toggle.press(ui, rect);
    let last = (text.rows.last()).map_or(rect, |row| row.rect().translate(rect.min.to_vec2()));
    let at = pos2(last.right() + ARROW_GAP, last.center().y - ARROW / 2.0);
    let painter = ui.painter();
    if response.hovered() {
        for row in &text.rows {
            let line = row.rect().translate(rect.min.to_vec2());
            painter.hline(line.x_range(), line.bottom() - 1.5, Stroke::new(1.0, color));
        }
    }
    painter.galley(rect.min, text, color);
    let arrow = Rect::from_min_size(at, Vec2::splat(ARROW));
    toggle.glyph().paint(painter, arrow, color);
}

/// The open details under the value, which starts at `x`, with a line on their left.
fn details_line(ui: &mut Ui, id: Id, x: f32, content: Actions<'_>) {
    let whole = ui.available_rect_before_wrap();
    let top = whole.top() + 2.0;
    let room = Rect::from_min_max(
        pos2(x + DETAILS_INSET, top),
        pos2(whole.right(), f32::INFINITY),
    );
    let mut child = ui.new_child(crate::common::column_in(room).id_salt(id.with("details")));
    content(&mut child);
    let bottom = child.min_rect().bottom();
    let line = Stroke::new(1.0, Theme::of(ui).border());
    ui.painter().vline(x + 0.5, top..=bottom, line);
    let used = Rect::from_min_max(whole.min, pos2(whole.right(), bottom + DETAILS_END));
    ui.allocate_rect(used, Sense::hover());
}

/// The open details in a quiet box across the panel.
fn details_box(ui: &mut Ui, content: Actions<'_>) {
    let theme = Theme::of(ui);
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(theme.hover())
        .corner_radius(rusty_theme::radius(theme.tokens.radius))
        // As `.ui-popover__body` has it at its sides.
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
    ui.add_space(DETAILS_END);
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
