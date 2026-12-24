//! Facet list: the values of one facet of a collection as checkboxes with record counts, as
//! ui-components' `FacetList` (RC-FACET-LIST).

use egui::{
    Align, Align2, CursorIcon, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, WidgetInfo,
    pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::button::{Button, Variant};
use crate::choice::{CheckMark, paint_checkbox_mark, paint_focus_outline};
use crate::common::access::{accesskit_node, widget_info};
use crate::common::{focus_visible, galley};
use crate::heading::next_level;
use crate::search_field::SearchField;
use crate::segmented_bar::format_count;
use crate::text_match::{MatchOptions, normalize_match_text};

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

    /// How many records hold the value.
    pub fn count(mut self, count: u64) -> Self {
        self.count = Some(count);
        self
    }

    /// Whether the value cannot be ticked.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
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

/// The options a facet list draws: those whose label holds `query` (case and composition
/// ignored), `first` values before the others, the first `limit` (or a page of matches while
/// searching) plus `pages` pages more (RC-FACET-LIST-1.3 to RC-FACET-LIST-1.5).
pub fn list_facet_options<'a>(
    options: &'a [FacetOption],
    query: &str,
    first: Option<&[String]>,
    limit: usize,
    pages: usize,
) -> FacetPage<'a> {
    let needle = normalize_match_text(query.trim(), MatchOptions::default());
    let matches: Vec<&FacetOption> = options
        .iter()
        .filter(|option| {
            needle.is_empty()
                || normalize_match_text(&option.label, MatchOptions::default()).contains(&needle)
        })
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
    let base = if needle.is_empty() {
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
/// `.ui-facet-list__count { padding-inline-start: 8px }`.
const COUNT_GAP: f32 = 8.0;
/// The checkbox's gap between its mark and its label (`.ui-checkbox { gap: 6px }`).
const MARK_GAP: f32 = 6.0;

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
        }
    }

    /// How many values show before "Show more"; 5 by default.
    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = limit;
        self
    }

    /// Draws the search field; unset, a list of more than 10 values has one.
    pub fn filterable(mut self, filterable: bool) -> Self {
        self.filterable = Some(filterable);
        self
    }

    /// Lists the ticked values first; the order holds while focus is in the list.
    pub fn selected_first(mut self, selected_first: bool) -> Self {
        self.selected_first = selected_first;
        self
    }

    /// Shows the list; `value` holds the ticked values.
    pub fn show(self, ui: &mut Ui, value: &mut Vec<String>) -> FacetListResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: FacetMemory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let theme = Theme::of(ui);
        let filterable = self
            .filterable
            .unwrap_or(self.options.len() > FACET_FILTERABLE_ABOVE);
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
                            if crate::form::flips(ui, &response) && !option.disabled {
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
        ui.data_mut(|data| data.insert_temp(id, memory));
        FacetListResponse {
            response: inner.response,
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
            node.set_level(usize::from(level));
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
    let tokens = theme.tokens;
    let font = theme.control_font(Size::Sm, Weight::Regular);
    let count = option.count.map(|count| format_count(count as f64));
    let count_galley = count.as_ref().map(|count| {
        galley(
            ui,
            count.as_str(),
            theme.font(tokens.font_size_sm, Weight::Regular),
        )
    });
    let mark_side = Size::Sm.mark_size(tokens);
    let count_width = count_galley
        .as_ref()
        .map_or(0.0, |galley| galley.size().x + COUNT_GAP);
    let label_width = (width - mark_side - MARK_GAP - count_width).max(0.0);
    let mut job =
        egui::text::LayoutJob::simple_singleline(option.label.clone(), font, theme.text());
    job.wrap = egui::text::TextWrapping::truncate_at_width(label_width);
    let label_galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let height = Size::Sm.control_height(tokens).max(label_galley.size().y);
    let enabled = ui.is_enabled() && !option.disabled;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let checked = value.contains(&option.value);
    let name = match &count {
        // `labelWithCount`
        Some(count) => format!("{}, {count}", option.label),
        None => option.label.clone(),
    };
    widget_info(&response, &|| {
        WidgetInfo::selected(Role::CheckBox, enabled, checked, &name)
    });
    if ui.is_rect_visible(rect) {
        let mark = Rect::from_min_size(
            pos2(rect.min.x, rect.center().y - mark_side / 2.0),
            vec2(mark_side, mark_side),
        );
        let corner = paint_checkbox_mark(
            ui,
            mark,
            CheckMark {
                checked,
                hovered: response.hovered(),
                enabled,
                ..CheckMark::default()
            },
            theme,
        );
        if focus_visible(&response) {
            paint_focus_outline(ui, mark, corner, theme);
        }
        let color = |color| {
            if enabled {
                color
            } else {
                theme.disabled(color)
            }
        };
        let at = Align2::LEFT_CENTER
            .anchor_size(
                pos2(mark.max.x + MARK_GAP, rect.center().y),
                label_galley.size(),
            )
            .min;
        ui.painter().galley(at, label_galley, color(theme.text()));
        if let Some(count) = count_galley {
            let at = Align2::RIGHT_CENTER
                .anchor_size(pos2(rect.max.x, rect.center().y), count.size())
                .min;
            ui.painter().galley(at, count, color(theme.muted()));
        }
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}
