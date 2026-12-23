//! Filter bar: structured filters as a row of chips that each open an editor, an add menu, a
//! clear button and an optional search (`specs/FILTER-BAR.md`, after ui-components' `FilterBar`).

use std::fmt;

use egui::{
    Align, CornerRadius, CursorIcon, Id, IdSalt, Layout, Rect, Response, Sense, Stroke, StrokeKind,
    TextFormat, Ui, UiBuilder, Vec2, WidgetInfo, pos2, text::LayoutJob, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::{accesskit_node, widget_info};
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
        }
    }

    /// Names the bar's group; "Filters" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The clock, in seconds since 1970 on the local wall clock, for the date editors: their
    /// calendars open on today's month, mark today and offer it ([`crate::DateTimeField::now`]).
    pub fn now(mut self, now: f64) -> Self {
        self.now = Some(now);
        self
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
        let mut memory: BarMemory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let fields = self.fields;
        let conditions = self.conditions;
        let now = self.now;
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
            .filter(|_| !crate::overlay::left_open(ui.ctx(), id));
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
                            conditions
                                .get(..index)
                                .unwrap_or_default()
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
                                let outcome =
                                    chip(ui, chip_id, field, condition, &mut is_open, now);
                                if is_open {
                                    open = Some(key);
                                } else if open.as_ref() == Some(&key) {
                                    open = None;
                                }
                                outcome
                            }
                            None => unavailable_chip(ui, &condition.field),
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
                            .size(Size::Sm),
                    )
                    .chevron(false)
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
                                Button::new(strings::CLEAR_ALL_FILTERS)
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm),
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
        ui.data_mut(|data| data.insert_temp(id, memory));
        FilterBarResponse {
            response,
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
    let text = filter_condition_text(condition, field);
    let incomplete = !condition.is_complete(field);
    let height = Size::Sm.control_height(tokens);
    let font = theme.control_font(Size::Sm, Weight::Regular);
    let mut job = LayoutJob::default();
    let strong = theme.control_font(Size::Sm, Weight::Strong);
    job.append(&text.field, 0.0, TextFormat::simple(strong, theme.text()));
    job.append(
        &format!(" {}", text.operator),
        0.0,
        TextFormat::simple(font.clone(), theme.muted()),
    );
    if !text.value.is_empty() {
        job.append(
            &format!(" {}", text.value),
            0.0,
            TextFormat::simple(font, theme.text()),
        );
    }
    // `.ui-filter-bar__chip-button { max-width: 320px; text-overflow: ellipsis }`.
    // A small button's 8-pixel padding (`.ui-button[data-size='sm']`).
    let padding = 8.0;
    job.wrap.max_width = 320.0 - 2.0 * padding;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let button_width = galley.size().x + 2.0 * padding;
    let remove_side = height - 4.0;
    // `.ui-filter-bar__chip-remove { margin-inline-end: 2px }`, inside a 1-pixel border.
    let size = vec2(button_width + remove_side + 2.0 + 2.0, height + 2.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let pill = rusty_theme::radius(tokens.radius_full);
    let border = if *open {
        theme.accent()
    } else {
        theme.border()
    };
    ui.painter().rect_filled(rect, pill, theme.surface());
    let button_rect = Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(button_width, height));
    let button =
        crate::common::press::once(ui.interact(button_rect, id.with("button"), Sense::click()));
    let joined = text.joined();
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
                nw: pill.nw,
                sw: pill.sw,
                ne: 0,
                se: 0,
            },
            theme.hover(),
        );
    }
    ui.painter().galley(
        pos2(
            button_rect.min.x + padding,
            button_rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        theme.text(),
    );
    if focus_visible(&button) {
        paint_focus_inset(ui.painter(), button_rect, pill, &theme);
    }
    let button = button.on_hover_cursor(CursorIcon::PointingHand);
    paint_border(ui, rect, pill, border, incomplete);

    let remove_rect = Rect::from_min_size(
        pos2(button_rect.max.x, rect.center().y - remove_side / 2.0),
        Vec2::splat(remove_side),
    );
    let removed = remove_button(ui, remove_rect, &strings::remove_filter(&joined));

    let mut edited = condition.clone();
    let _ = Popover::new(id.with("editor"))
        .title(field.label.clone())
        .placement(Placement::BOTTOM.align(PlacementAlign::Start))
        .show_open(
            &ui.ctx().clone(),
            open,
            Some(&button),
            button.rect,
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
fn unavailable_chip(ui: &mut Ui, field: &str) -> ChipOutcome {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let text = strings::condition_field_unavailable(field);
    let height = Size::Sm.control_height(tokens);
    let padding = 8.0;
    let galley = crate::common::galley(
        ui,
        text.as_str(),
        theme.control_font(Size::Sm, Weight::Strong),
    );
    let remove_side = height - 4.0;
    let size = vec2(
        galley.size().x + 2.0 * padding + remove_side + 4.0,
        height + 2.0,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    widget_info(&response, &|| {
        WidgetInfo::labeled(egui::Role::Label, true, &text)
    });
    let pill = rusty_theme::radius(tokens.radius_full);
    ui.painter().rect_filled(rect, pill, theme.surface());
    ui.painter().galley(
        pos2(
            rect.min.x + 1.0 + padding,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        theme.muted(),
    );
    paint_border(ui, rect, pill, theme.border(), true);
    let remove_rect = Rect::from_min_size(
        pos2(
            rect.max.x - 3.0 - remove_side,
            rect.center().y - remove_side / 2.0,
        ),
        Vec2::splat(remove_side),
    );
    let removed = remove_button(ui, remove_rect, &strings::remove_filter(&text));
    ChipOutcome {
        changed: false,
        removed,
    }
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
