//! Filter bar: structured filters as a row of chips that each open an editor, an add menu, a
//! clear button and an optional search (`specs/FILTER-BAR.md`, after ui-components' `FilterBar`).

use std::{fmt, sync::Arc};

use egui::{
    Align, CornerRadius, CursorIcon, Galley, Id, IdSalt, Layout, Rect, Response, Sense, Stroke,
    StrokeKind, TextFormat, Ui, UiBuilder, Vec2, WidgetInfo, pos2, text::LayoutJob, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::memory;
use crate::common::part::slice_part;
use crate::common::{
    access::{accesskit_node, widget_info},
    setters,
};
use crate::fit::one_line_job;
use crate::{
    Button, DropdownMenu, FilterCondition, FilterField, Glyph, Popover, Variant,
    common::{focus_visible, paint_focus_inset},
    filter::{
        editor::{EditorLayout, condition_fields},
        filter_condition_text,
    },
    overlay::{Placement, PlacementAlign},
    strings,
};

/// Which chip's editor is open: its field and its occurrence among that field's conditions.
type ChipKey = (String, usize);

/// What a filter bar keeps between frames.
#[derive(Clone, Debug, Default)]
struct BarMemory {
    open: Option<ChipKey>,
    /// Focus goes to the add button next frame.
    focus_add: bool,
}

/// What [`FilterBar::show`] reports.
#[derive(Debug)]
pub struct FilterBarResponse<R> {
    /// The bar.
    pub response: Response,
    /// The conditions changed this frame (`onChange`).
    pub changed: bool,
    /// What the search slot returned.
    pub search: Option<R>,
}

/// A row of filter chips over `conditions`, as ui-components' `FilterBar` (RC-FILTER-BAR-1).
#[must_use = "show it with `.show(ui)` or `.show_with_search(ui, |ui| …)`"]
pub struct FilterBar<'a> {
    id_salt: IdSalt,
    fields: &'a [FilterField],
    conditions: &'a mut Vec<FilterCondition>,
    label: Option<String>,
    now: Option<f64>,
    read_only: bool,
}

impl fmt::Debug for FilterBar<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilterBar")
            .field("fields", &self.fields.len())
            .field("conditions", &self.conditions)
            .finish_non_exhaustive()
    }
}

impl<'a> FilterBar<'a> {
    /// A bar editing `conditions` on `fields`, its open editor named by `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + fmt::Debug,
        fields: &'a [FilterField],
        conditions: &'a mut Vec<FilterCondition>,
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            fields,
            conditions,
            label: None,
            now: None,
            read_only: false,
        }
    }

    setters! {
        /// Names the bar's group; "Filters" by default.
        label(label: impl Into<String>) = Some(label.into());
        /// The clock, in seconds since 1970 on the local wall clock, for the date editors: their
        /// calendars open on today's month, mark today and offer it ([`crate::DateTimeField::now`]).
        now(now: f64) = Some(now);
        /// Shows the filters without letting the reader change them: the chips take focus and open
        /// nothing, and the add and clear buttons are disabled (RC-FILTER-BAR-2.6).
        read_only(read_only: bool) = read_only;
    }

    /// Draws the bar.
    pub fn show(self, ui: &mut Ui) -> FilterBarResponse<()> {
        self.show_inner(ui, None)
    }

    /// Draws the bar with `search` first, in a slot 160 to 220 pixels wide (RC-FILTER-BAR-2.5).
    pub fn show_with_search<R>(
        self,
        ui: &mut Ui,
        search: impl FnOnce(&mut Ui) -> R,
    ) -> FilterBarResponse<R> {
        let mut search = Some(search);
        let mut inner = None;
        let response = self.show_inner(
            ui,
            Some(&mut |ui| {
                if let Some(search) = search.take() {
                    inner = Some(search(ui));
                }
            }),
        );
        FilterBarResponse {
            response: response.response,
            changed: response.changed,
            search: inner,
        }
    }

    /// The bar, compiled once; `search` draws the search slot.
    fn show_inner(
        self,
        ui: &mut Ui,
        search: Option<&mut dyn FnMut(&mut Ui)>,
    ) -> FilterBarResponse<()> {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: BarMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let fields = self.fields;
        let conditions = self.conditions;
        let now = self.now;
        let read_only = self.read_only;
        let label = self.label.unwrap_or_else(|| strings::FILTERS.to_owned());
        let mut changed = false;
        let mut removed = None;
        let mut cleared = false;
        let mut added = None;
        let has_search = search.is_some();
        let focus_add = std::mem::take(&mut memory.focus_add);
        // An editor left open with its page stays behind with it (RC-OVERLAY-3.6).
        let mut open = memory
            .open
            .clone()
            .filter(|_| !read_only && !crate::overlay::left_open(ui.ctx(), id));
        // A controlled host that removed the open chip's condition closes its editor for good.
        if let Some((field, occurrence)) = &open
            && conditions
                .iter()
                .filter(|condition| condition.field == *field)
                .count()
                <= *occurrence
        {
            open = None;
        }

        let response = ui
            .scope_builder(UiBuilder::new().id_salt(id), |ui| {
                accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                    node.set_role(egui::accesskit::Role::Group);
                    node.set_label(label.clone());
                });
                ui.horizontal_wrapped(|ui| {
                    // `.ui-filter-bar { gap: 6px }`.
                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                    if let Some(search) = search {
                        // `.ui-filter-bar__search { flex: 0 1 220px; min-width: 160px }`.
                        let width = ui.available_width().clamp(160.0, 220.0);
                        crate::common::column(ui, width, |ui| {
                            ui.set_width(width);
                            search(ui);
                        });
                    }
                    let occurrences: Vec<usize> = conditions
                        .iter()
                        .enumerate()
                        .map(|(index, condition)| {
                            slice_part(conditions, ..index)
                                .iter()
                                .filter(|other| other.field == condition.field)
                                .count()
                        })
                        .collect();
                    for (index, (condition, &occurrence)) in
                        conditions.iter_mut().zip(&occurrences).enumerate()
                    {
                        let key = (condition.field.clone(), occurrence);
                        let chip_id = id.with(("chip", &key));
                        let field = fields.iter().find(|field| field.id == condition.field);
                        let outcome = match field {
                            Some(field) => {
                                let mut is_open = open.as_ref() == Some(&key);
                                let outcome = if read_only {
                                    read_only_chip(ui, chip_id, field, condition);
                                    ChipOutcome::default()
                                } else {
                                    chip(ui, chip_id, field, condition, &mut is_open, now)
                                };
                                if is_open {
                                    open = Some(key);
                                } else if open.as_ref() == Some(&key) {
                                    open = None;
                                }
                                outcome
                            }
                            None => unavailable_chip(ui, &condition.field, read_only),
                        };
                        changed |= outcome.changed;
                        if outcome.removed {
                            removed = Some(index);
                        }
                    }
                    // `.ui-filter-bar__add`: a ghost, small menu button in the accent ink.
                    let (add, chosen) = DropdownMenu::from_button(
                        Button::new(strings::ADD_FILTER)
                            .start_glyph(Glyph::Plus)
                            .variant(Variant::Ghost)
                            .content_color(Theme::of(ui).accent_ink())
                            .size(Size::Sm)
                            .enabled(!read_only),
                    )
                    .size(Size::Sm)
                    .show(ui, |menu| {
                        let mut chosen = None;
                        for (index, field) in fields.iter().enumerate() {
                            if menu.item(field.label.as_str()).clicked() {
                                chosen = Some(index);
                            }
                        }
                        chosen
                    });
                    added = chosen.flatten();
                    if focus_add {
                        add.request_focus();
                    }
                    if !conditions.is_empty()
                        && ui
                            .add(
                                // `.ui-filter-bar__clear { color: var(--ref-muted) }`.
                                Button::new(strings::CLEAR_ALL_FILTERS)
                                    .variant(Variant::Ghost)
                                    .content_color(Theme::of(ui).muted())
                                    .size(Size::Sm)
                                    .enabled(!read_only),
                            )
                            .clicked()
                    {
                        cleared = true;
                    }
                });
            })
            .response;

        // RC-FILTER-BAR-2.4: removing and clearing move focus to the add button.
        if let Some(index) = removed {
            conditions.remove(index);
            // The next condition on the field takes this one's place in `open`.
            open = None;
            changed = true;
            memory.focus_add = true;
        }
        if cleared {
            conditions.clear();
            changed = true;
            memory.focus_add = true;
            open = None;
        }
        // RC-FILTER-BAR-2.3: a chosen field appends a condition and opens its editor.
        if let Some(field) = added.and_then(|index| fields.get(index)) {
            let occurrence = conditions
                .iter()
                .filter(|condition| condition.field == field.id)
                .count();
            conditions.push(FilterCondition::new(field));
            open = Some((field.id.clone(), occurrence));
            changed = true;
        }
        if memory.focus_add || changed {
            ui.ctx().request_repaint();
        }
        crate::overlay::note_open(ui.ctx(), id, open.is_some());
        memory.open = open;
        memory::store(ui.ctx(), id, memory);
        FilterBarResponse {
            response: crate::common::marked(response, changed),
            changed,
            search: has_search.then_some(()),
        }
    }
}

/// What a chip did this frame.
#[derive(Clone, Copy, Debug, Default)]
struct ChipOutcome {
    changed: bool,
    removed: bool,
}

/// A chip's text on one line, dimmed unless `enabled`, and as assistive technology reads it:
/// `.ui-filter-bar__chip-button { max-width: 320px; text-overflow: ellipsis }`.
fn chip_text(
    ui: &Ui,
    field: &FilterField,
    condition: &FilterCondition,
    enabled: bool,
) -> (Arc<Galley>, String) {
    let theme = Theme::of(ui);
    let text = filter_condition_text(condition, field);
    let ink = theme.faded(theme.text(), enabled);
    let muted = theme.faded(theme.muted(), enabled);
    let font = theme.control_font(Size::Sm, Weight::Regular);
    let strong = theme.control_font(Size::Sm, Weight::Strong);
    let mut job = LayoutJob::default();
    job.append(&text.field, 0.0, TextFormat::simple(strong, ink));
    job.append(
        &format!(" {}", text.operator),
        0.0,
        TextFormat::simple(font.clone(), muted),
    );
    if !text.value.is_empty() {
        job.append(
            &format!(" {}", text.value),
            0.0,
            TextFormat::simple(font, ink),
        );
    }
    let galley = one_line_job(ui, job, 320.0 - 2.0 * CHIP_PADDING);
    (galley, text.joined())
}

/// A chip of a read-only bar: its text, dimmed as a disabled button's, which takes focus so that
/// it can be read and does nothing else (RC-FILTER-BAR-2.6).
fn read_only_chip(ui: &mut Ui, id: Id, field: &FilterField, condition: &FilterCondition) {
    let theme = Theme::of(ui);
    let (galley, joined) = chip_text(ui, field, condition, false);
    let (frame, rect) = pill(ui, &theme, galley.size().x, false);
    let sense = Sense::focusable_noninteractive();
    let button = ui.interact(rect, id.with("button"), sense);
    widget_info(&button, &|| {
        WidgetInfo::labeled(egui::Role::Button, false, &joined)
    });
    let at = pos2(
        rect.min.x + CHIP_PADDING,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, theme.text());
    let corner = rusty_theme::radius(theme.tokens.radius_full);
    let dashed = !condition.is_complete(field);
    paint_border(ui, frame.rect, corner, theme.border(), dashed);
    if focus_visible(&button) {
        paint_focus_inset(ui.painter(), rect, corner, &theme);
    }
    button.on_hover_cursor(CursorIcon::NotAllowed);
}

/// `.ui-filter-bar__chip`: a pill holding the chip's button and its remove button; the button
/// opens the condition's editor in a popover titled by the field.
fn chip(
    ui: &mut Ui,
    id: Id,
    field: &FilterField,
    condition: &mut FilterCondition,
    open: &mut bool,
    now: Option<f64>,
) -> ChipOutcome {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let incomplete = !condition.is_complete(field);
    let (galley, joined) = chip_text(ui, field, condition, true);
    let (frame, button_rect) = pill(ui, &theme, galley.size().x, true);
    let corner = rusty_theme::radius(tokens.radius_full);
    let border = if *open {
        theme.accent()
    } else {
        theme.border()
    };
    let button = crate::common::press::button(ui, button_rect, id.with("button"));
    let expanded = *open;
    widget_info(&button, &|| {
        WidgetInfo::labeled(egui::Role::Button, true, &joined)
    });
    accesskit_node(ui.ctx(), button.id, &mut |node| {
        node.set_has_popup(egui::accesskit::HasPopup::Dialog);
        node.set_expanded(expanded);
    });
    if button.hovered() {
        ui.painter().rect_filled(
            button_rect,
            CornerRadius {
                nw: corner.nw,
                sw: corner.sw,
                ne: 0,
                se: 0,
            },
            theme.hover(),
        );
    }
    let at = pos2(
        button_rect.min.x + CHIP_PADDING,
        button_rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, theme.text());
    if focus_visible(&button) {
        paint_focus_inset(ui.painter(), button_rect, corner, &theme);
    }
    let button = button.on_hover_cursor(CursorIcon::PointingHand);
    let removed = finish_pill(ui, (frame.rect, button_rect), (border, incomplete), &joined);

    let mut edited = condition.clone();
    let _ = Popover::new(id.with("editor"))
        .title(field.label.clone())
        .placement(Placement::BOTTOM.align(PlacementAlign::Start))
        .show_open(
            &ui.ctx().clone(),
            open,
            Some(&button),
            crate::common::layer::on_screen(&button.ctx, button.layer_id, button.rect),
            |ui, _| {
                // `.ui-filter-bar__editor { min-width: 260px }`, body `gap: 10px`.
                ui.set_min_width(260.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                condition_fields(
                    ui,
                    id.with("fields"),
                    field,
                    &mut edited,
                    EditorLayout {
                        label_layout: crate::LabelLayout::LabelControl,
                        operator_width: 260.0,
                        width: 260.0,
                        density: crate::Density::Default,
                        gap: 8.0,
                        read_only: false,
                        now,
                    },
                )
            },
        );
    let changed = edited != *condition;
    if changed {
        *condition = edited;
    }
    ChipOutcome { changed, removed }
}

/// A chip for a condition whose field the host no longer lists: its text and remove button.
fn unavailable_chip(ui: &mut Ui, field: &str, read_only: bool) -> ChipOutcome {
    let theme = Theme::of(ui);
    let text = strings::condition_field_unavailable(field);
    let font = theme.control_font(Size::Sm, Weight::Strong);
    let galley = crate::common::galley(ui, text.as_str(), font);
    let (frame, text_rect) = pill(ui, &theme, galley.size().x, !read_only);
    widget_info(&frame, &|| {
        WidgetInfo::labeled(egui::Role::Label, true, &text)
    });
    let at = pos2(
        text_rect.min.x + CHIP_PADDING,
        text_rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, theme.muted());
    if read_only {
        let corner = rusty_theme::radius(theme.tokens.radius_full);
        paint_border(ui, frame.rect, corner, theme.border(), true);
        return ChipOutcome::default();
    }
    let border = (theme.border(), true);
    ChipOutcome {
        changed: false,
        removed: finish_pill(ui, (frame.rect, text_rect), border, &text),
    }
}

/// A small button's padding around a chip's text (`.ui-button[data-size='sm']`).
const CHIP_PADDING: f32 = 8.0;

/// The filled pill of a chip with `text_width` of text, and the part of it the text stands in;
/// the remove button follows when the chip is `removable`.
fn pill(ui: &mut Ui, theme: &Theme, text_width: f32, removable: bool) -> (Response, Rect) {
    let height = Size::Sm.control_height(theme.tokens);
    let text = vec2(text_width + 2.0 * CHIP_PADDING, height);
    // `.ui-filter-bar__chip-remove { margin-inline-end: 2px }`, inside a 1-pixel border.
    let remove = if removable { height + 2.0 } else { 0.0 };
    let size = vec2(text.x + remove + 2.0, height + 2.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let corner = rusty_theme::radius(theme.tokens.radius_full);
    ui.painter().rect_filled(rect, corner, theme.surface());
    let text_rect = Rect::from_min_size(rect.min + vec2(1.0, 1.0), text);
    (response, text_rect)
}

/// The border of a chip's pill, dashed while incomplete, and the button that removes the filter
/// `name`; whether it was pressed.
fn finish_pill(
    ui: &mut Ui,
    (rect, text): (Rect, Rect),
    (border, dashed): (egui::Color32, bool),
    name: &str,
) -> bool {
    let corner = rusty_theme::radius(Theme::of(ui).tokens.radius_full);
    paint_border(ui, rect, corner, border, dashed);
    let side = text.height();
    let remove = Rect::from_min_size(
        pos2(text.max.x, rect.center().y - side / 2.0),
        Vec2::splat(side),
    );
    remove_button(ui, remove, &strings::remove_filter(name))
}

/// `.ui-filter-bar__chip-remove`: a small ghost icon button inside the chip, drawn in a child so
/// it takes no room from the row.
fn remove_button(ui: &mut Ui, rect: Rect, label: &str) -> bool {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child
        .add_sized(
            rect.size(),
            Button::icon(Glyph::XMark, label)
                .variant(Variant::Ghost)
                .size(Size::Sm),
        )
        .clicked()
}

/// The chip's 1-pixel border, dashed while incomplete.
fn paint_border(ui: &Ui, rect: Rect, corner: CornerRadius, color: egui::Color32, dashed: bool) {
    let stroke = Stroke::new(1.0, color);
    if !dashed {
        ui.painter()
            .rect_stroke(rect, corner, stroke, StrokeKind::Inside);
        return;
    }
    let inner = rect.shrink(0.5);
    let radius = inner.height() / 2.0;
    let mut points = Vec::new();
    // Top edge, right cap, bottom edge, left cap, as one closed path.
    let steps = 12;
    let left = inner.min.x + radius;
    let right = inner.max.x - radius;
    let center_y = inner.center().y;
    for step in 0..=steps {
        let angle =
            -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * step as f32 / steps as f32;
        points.push(pos2(
            right + radius * angle.cos(),
            center_y + radius * angle.sin(),
        ));
    }
    for step in 0..=steps {
        let angle = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * step as f32 / steps as f32;
        points.push(pos2(
            left + radius * angle.cos(),
            center_y + radius * angle.sin(),
        ));
    }
    if let Some(&first) = points.first() {
        points.push(first);
    }
    ui.painter()
        .extend(egui::Shape::dashed_line(&points, stroke, 4.0, 3.0));
}
