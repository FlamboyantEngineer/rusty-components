//! Facet list: the values of one facet of a collection as checkboxes with record counts, as
//! ui-components' `FacetList` (RC-FACET-LIST).

use egui::{Align, CursorIcon, Layout, Response, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo};
use rusty_theme::{Size, Theme, Weight};

use crate::choice::{CheckMark, FullRow, MARK_GAP, MarkRow, paint_focused_mark};
use crate::common::access::{accesskit_node, widget_info};
use crate::common::galley;
use crate::common::memory;
use crate::heading::next_level;
use crate::search_field::SearchField;
use crate::segmented_bar::format_count;
use crate::text_match::text_filter;
use crate::{
    button::{Button, Variant},
    common::setters,
};

/// How many more options each "Show more" reveals, and how many matches a query shows at first
/// (`facetPageSize`).
pub const FACET_PAGE_SIZE: usize = 100;

/// A list of more options than this is filterable unless told otherwise (RC-FACET-LIST-1.3).
pub const FACET_FILTERABLE_ABOVE: usize = 10;

/// One value of a facet (`FacetListOption`).
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FacetOption {
    /// The stored value.
    pub value: String,
    /// The visible text, matched by the search.
    pub label: String,
    /// How many records hold the value; `None` shows no count.
    pub count: Option<u64>,
    /// Whether the value cannot be ticked.
    pub disabled: bool,
}

impl FacetOption {
    /// A value `value` reading `label`.
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            count: None,
            disabled: false,
        }
    }

    setters! {
        /// How many records hold the value.
        count(count: u64) = Some(count);
        /// Whether the value cannot be ticked.
        disabled(disabled: bool) = disabled;
    }
}

/// Which options a facet list draws (`listFacetOptions`).
#[derive(Debug, PartialEq, Eq)]
pub struct FacetPage<'a> {
    /// The options to draw, in order.
    pub shown: Vec<&'a FacetOption>,
    /// How many matching options the fold hides.
    pub hidden: usize,
    /// How many of them the next "Show more" reveals.
    pub next: usize,
    /// How many options match the search.
    pub matches: usize,
}

/// The options a facet list draws: those whose label holds every word of `query` (in any order,
/// without case, composition or accents), `first` values before the others, the first `limit` (or a page of matches while
/// searching) plus `pages` pages more (RC-FACET-LIST-1.3 to RC-FACET-LIST-1.5).
pub fn list_facet_options<'a>(
    options: &'a [FacetOption],
    query: &str,
    first: Option<&[String]>,
    limit: usize,
    pages: usize,
) -> FacetPage<'a> {
    let filter = text_filter(query);
    let matches: Vec<&FacetOption> = options
        .iter()
        .filter(|option| filter.as_ref().is_none_or(|keeps| keeps(&option.label)))
        .collect();
    let match_count = matches.len();
    let mut ordered = matches;
    if let Some(first) = first.filter(|first| !first.is_empty()) {
        let (mut selected, others): (Vec<&FacetOption>, Vec<&FacetOption>) = ordered
            .into_iter()
            .partition(|option| first.contains(&option.value));
        selected.extend(others);
        ordered = selected;
    }
    let base = if filter.is_none() {
        limit
    } else {
        FACET_PAGE_SIZE
    };
    let shown_count = base + pages * FACET_PAGE_SIZE;
    ordered.truncate(shown_count);
    let hidden = match_count - ordered.len();
    FacetPage {
        shown: ordered,
        hidden,
        next: hidden.min(FACET_PAGE_SIZE),
        matches: match_count,
    }
}

/// The ticked values in option order, then the ticked values no option shows in their previous
/// order (RC-FACET-LIST-1.2).
pub fn order_ticked(options: &[FacetOption], ticked: &[String]) -> Vec<String> {
    let mut result: Vec<String> = options
        .iter()
        .filter(|option| ticked.contains(&option.value))
        .map(|option| option.value.clone())
        .collect();
    result.extend(
        ticked
            .iter()
            .filter(|value| !options.iter().any(|option| option.value == **value))
            .cloned(),
    );
    result
}

/// `showMoreValues`: the fold toggle's text while it reveals `count` more.
pub fn show_more_values_text(count: usize) -> String {
    format!("Show {count} more")
}

/// What [`FacetList::show`] reports.
#[derive(Debug)]
pub struct FacetListResponse {
    /// The whole list.
    pub response: Response,
    /// The ticked values changed this frame (`onChange`).
    pub changed: bool,
}

/// What the list keeps between frames.
#[derive(Clone, Debug, Default)]
struct FacetMemory {
    query: String,
    /// The query the revealed pages belong to, and how many.
    revealed: (String, usize),
    /// The ticked values when focus came into the list (`selected_first`).
    frozen: Option<Vec<String>>,
}

/// `.ui-facet-list { gap: 6px }`.
const GAP: f32 = 6.0;
/// `.ui-facet-list__options { gap: 2px }`.
const OPTION_GAP: f32 = 2.0;

/// The values of one facet as small checkboxes with right-aligned record counts, under a small
/// uppercase heading, with a search past 10 values, a fold past `limit` and optionally the
/// ticked values first (RC-FACET-LIST-1, RC-FACET-LIST-2).
#[must_use = "show it with `list.show(ui, &mut value)`"]
pub struct FacetList<'a> {
    id_salt: egui::IdSalt,
    label: String,
    options: &'a [FacetOption],
    limit: usize,
    filterable: Option<bool>,
    selected_first: bool,
    starts_over: bool,
}

impl<'a> FacetList<'a> {
    /// A facet named `label` of `options`, its state kept under `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
        options: &'a [FacetOption],
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            options,
            limit: 5,
            filterable: None,
            selected_first: false,
            starts_over: false,
        }
    }

    setters! {
        /// How many values show before "Show more"; 5 by default.
        limit(limit: usize) = limit;
        /// Draws the search field; unset, a list of more than 10 values has one.
        filterable(filterable: bool) = Some(filterable);
        /// Lists the ticked values first; the order holds while focus is in the list.
        selected_first(selected_first: bool) = selected_first;
    }

    /// Forgets the search and the values revealed, as when the dialog around the list opens.
    pub(crate) fn starts_over(mut self, starts_over: bool) -> Self {
        self.starts_over = starts_over;
        self
    }

    /// Shows the list; `value` holds the ticked values.
    pub fn show(self, ui: &mut Ui, value: &mut Vec<String>) -> FacetListResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let kept = memory::load(ui.ctx(), id).filter(|_| !self.starts_over);
        let mut memory: FacetMemory = kept.unwrap_or_default();
        let theme = Theme::of(ui);
        let filterable = self
            .filterable
            .unwrap_or(self.options.len() > FACET_FILTERABLE_ABOVE);
        // A locked form around it keeps the ticks (RC-FORM-1.13).
        let locked = crate::form::read_only(ui);
        let mut focus_inside = false;
        let mut changed = false;
        let inner = ui.scope_builder(
            UiBuilder::new().layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing.y = GAP;
                let width = ui.available_width();
                self.heading(ui, &theme);
                if filterable {
                    let search =
                        SearchField::new(format!("Filter {}", self.label), &mut memory.query)
                            .of_view()
                            .size(Size::Sm)
                            .width(width)
                            .id_salt(id.with("search"))
                            .show(ui);
                    focus_inside |= search.response.has_focus();
                }
                // A query outlives its field when the options shrink; it must not narrow them unseen.
                let query = if filterable {
                    memory.query.clone()
                } else {
                    String::new()
                };
                let pages = if memory.revealed.0 == query {
                    memory.revealed.1
                } else {
                    0
                };
                let first = self
                    .selected_first
                    .then(|| memory.frozen.as_deref().unwrap_or(value))
                    .map(<[String]>::to_vec);
                let page =
                    list_facet_options(self.options, &query, first.as_deref(), self.limit, pages);
                let members = crate::common::access::Members::of(ui);
                let options = ui.scope_builder(
                    UiBuilder::new().layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = OPTION_GAP;
                        for option in &page.shown {
                            let response = facet_option(ui, &theme, width, option, value);
                            focus_inside |= response.has_focus()
                                || response.is_pointer_button_down_on()
                                || response.clicked();
                            if response.clicked() {
                                // A press focuses the checkbox, as a browser does.
                                response.request_focus();
                            }
                            if crate::form::flips(ui, &response) && !option.disabled && !locked {
                                let mut ticked = value.clone();
                                if let Some(at) =
                                    ticked.iter().position(|entry| *entry == option.value)
                                {
                                    ticked.remove(at);
                                } else {
                                    ticked.push(option.value.clone());
                                }
                                *value = order_ticked(self.options, &ticked);
                                changed = true;
                            }
                        }
                    },
                );
                let group = ui.interact(options.response.rect, id.with("group"), Sense::hover());
                let label = self.label.clone();
                widget_info(&group, &|| WidgetInfo::labeled(Role::Group, true, &label));
                members.join(&group);
                if page.matches == 0 {
                    let empty = galley(
                        ui,
                        crate::strings::NO_RESULTS,
                        theme.font(theme.tokens.font_size_md, Weight::Regular),
                    );
                    let (rect, response) = ui.allocate_exact_size(empty.size(), Sense::hover());
                    widget_info(&response, &|| {
                        WidgetInfo::labeled(Role::Label, true, crate::strings::NO_RESULTS)
                    });
                    ui.painter().galley(rect.min, empty, theme.muted());
                }
                if page.next > 0 || pages > 0 {
                    let text = if page.next == 0 {
                        "Show less".to_owned()
                    } else {
                        show_more_values_text(page.next)
                    };
                    let toggle = ui.add(
                        Button::new(egui::RichText::new(text).color(theme.accent_ink()))
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                    let expanded = page.next == 0;
                    accesskit_node(ui.ctx(), toggle.id, &mut |node| node.set_expanded(expanded));
                    focus_inside |= toggle.has_focus();
                    if toggle.clicked() {
                        let pages = if page.next > 0 { pages + 1 } else { 0 };
                        memory.revealed = (query.clone(), pages);
                    } else if memory.revealed.0 != query {
                        memory.revealed = (query.clone(), 0);
                    }
                }
            },
        );
        // The ticked order freezes while focus is in the list (RC-FACET-LIST-1.5).
        if focus_inside {
            if memory.frozen.is_none() {
                memory.frozen = Some(value.clone());
            }
        } else {
            memory.frozen = None;
        }
        memory::store(ui.ctx(), id, memory);
        FacetListResponse {
            response: crate::common::marked(inner.response, changed),
            changed,
        }
    }

    /// The small uppercase heading at the automatic level (RC-FACET-LIST-1.1).
    fn heading(&self, ui: &mut Ui, theme: &Theme) {
        let text = galley(
            ui,
            self.label.to_uppercase(),
            theme.font(theme.tokens.font_size_sm, Weight::Strong),
        );
        let (rect, response) = ui.allocate_exact_size(text.size(), Sense::hover());
        let level = next_level(ui);
        let label = self.label.clone();
        widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Heading, true, &label)
        });
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            crate::common::access::set_level(node, usize::from(level));
        });
        ui.painter().galley(rect.min, text, theme.muted());
    }
}

/// One value's row: a small checkbox, the label (truncated) and the count at the end,
/// named "Label, count" (RC-FACET-LIST-1.1, RC-FACET-LIST-2.1).
fn facet_option(
    ui: &mut Ui,
    theme: &Theme,
    width: f32,
    option: &FacetOption,
    value: &[String],
) -> Response {
    let count = option.count.map(|count| format_count(count as f64));
    let enabled = ui.is_enabled() && !option.disabled;
    let label = option.label.as_str().into();
    let row = MarkRow {
        weight: Weight::Regular,
        id: None,
        size: Size::Sm,
        mark: Vec2::splat(Size::Sm.mark_size(theme.tokens)),
        gap: MARK_GAP,
        label: &label,
        full: Some(FullRow {
            width,
            trailing: count.as_deref(),
        }),
        sense: crate::common::click_sense(enabled),
        enabled,
    };
    let text = row.text(ui, theme);
    let (mark, response) = row.show(ui, text, theme);
    let checked = value.contains(&option.value);
    let name = match &count {
        // `labelWithCount`
        Some(count) => format!("{}, {count}", option.label),
        None => option.label.clone(),
    };
    widget_info(&response, &|| {
        WidgetInfo::selected(Role::CheckBox, enabled, checked, &name)
    });
    if ui.is_rect_visible(mark) {
        let state = CheckMark {
            checked,
            hovered: response.hovered(),
            enabled,
            read_only: crate::form::read_only(ui),
            ..CheckMark::default()
        };
        paint_focused_mark(ui, &response, mark, state, theme);
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}
