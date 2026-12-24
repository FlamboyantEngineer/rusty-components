//! Asset picker: browses and searches the owner's assets as a grid of thumbnails and returns the
//! chosen one (`specs/ASSET-PICKER.md`).

use std::collections::{BTreeSet, HashMap};

use egui::{Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, vec2};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::Describe as _;
use crate::common::memory;
use crate::{
    Button, CardGrid, CardGridItem, EmptyState, EmptyVariant, Image, SearchField, SelectionMode,
    Variant, strings,
};

/// The default pause after the last keystroke before a search, in seconds (`searchDelay`, 240
/// ms).
pub const DEFAULT_SEARCH_DELAY: f64 = 0.24;

/// One asset a search returned (`AssetPickerItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetPickerItem {
    /// The asset's key.
    pub id: String,
    /// The asset's name, shown under its thumbnail and naming its result.
    pub name: String,
    /// The address of the thumbnail, loaded through the egui image loaders.
    pub thumbnail: String,
    /// A description the alternative text starts from.
    pub alt: Option<String>,
    /// The asset's own width in pixels.
    pub width: Option<u32>,
    /// The asset's own height in pixels.
    pub height: Option<u32>,
}

impl AssetPickerItem {
    /// An asset keyed by `id`, named `name`, with its thumbnail at `thumbnail`.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        thumbnail: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            thumbnail: thumbnail.into(),
            alt: None,
            width: None,
            height: None,
        }
    }

    /// The description the alternative text starts from.
    #[must_use]
    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self
    }

    /// The asset's own size in pixels.
    #[must_use]
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.width = Some(width);
        self.height = Some(height);
        self
    }
}

/// Where the owner's search stands, as it tells the picker each pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AssetSearchState {
    /// The results are the search's.
    #[default]
    Ready,
    /// The first page is loading.
    Loading,
    /// The search failed.
    Failed,
}

/// What [`AssetPicker::show`] reports.
#[derive(Debug)]
pub struct AssetPickerResponse {
    /// The whole picker.
    pub response: Response,
    /// Search for this query from its first page, dropping the running search: the empty query
    /// as the picker first shows (browsing), the typed query once typing pauses, and the shown
    /// query again when the search key changes (RC-ASSET-PICKER-1.1, 1.4).
    pub search: Option<String>,
    /// Load the next page of the running search (RC-ASSET-PICKER-1.1).
    pub load_more: bool,
    /// The key of the chosen result, if any.
    pub chosen: Option<String>,
    /// Insert was pressed: the chosen asset, with the details of the current results
    /// (RC-ASSET-PICKER-1.2).
    pub inserted: Option<AssetPickerItem>,
    /// Cancel was pressed (RC-ASSET-PICKER-1.3).
    pub cancelled: bool,
}

#[derive(Clone, Debug, Default)]
struct Memory {
    started: bool,
    query: String,
    typed_at: Option<f64>,
    chosen: Option<String>,
    search_key: Option<String>,
    /// The number of results when the next page was last asked for.
    asked_at: Option<usize>,
}

/// Browses and searches assets through the owner and returns the chosen one; the owner keeps
/// alternative text, size and placement (`AssetPicker`, RC-ASSET-PICKER-1).
///
/// egui has no asynchronous loader to hand the picker: the picker asks for searches and pages
/// through its response, and the owner passes what it found on later passes.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let found: Vec<rusty_components::AssetPickerItem> = Vec::new();
/// use rusty_components::AssetPicker;
/// let picker = AssetPicker::new("Insert an image").results(&found).show(ui);
/// if let Some(query) = picker.search {
///     // Start searching for `query`; pass the results next pass.
/// }
/// if let Some(asset) = picker.inserted {
///     // Place `asset`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct AssetPicker<'a> {
    label: String,
    id_salt: Option<egui::IdSalt>,
    results: &'a [AssetPickerItem],
    state: AssetSearchState,
    has_more: bool,
    loading_more: bool,
    more_failed: bool,
    search_key: Option<String>,
    search_delay: f64,
    cancellable: bool,
}

impl<'a> AssetPicker<'a> {
    /// A picker named `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            id_salt: None,
            results: &[],
            state: AssetSearchState::Ready,
            has_more: false,
            loading_more: false,
            more_failed: false,
            search_key: None,
            search_delay: DEFAULT_SEARCH_DELAY,
            cancellable: false,
        }
    }

    /// Keeps this picker's memory apart from another's with the same label.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::IdSalt::new(id_salt));
        self
    }

    /// The assets the running search found so far, its pages in order.
    pub fn results(mut self, results: &'a [AssetPickerItem]) -> Self {
        self.results = results;
        self
    }

    /// Where the search stands.
    pub fn state(mut self, state: AssetSearchState) -> Self {
        self.state = state;
        self
    }

    /// Another page follows the results.
    pub fn has_more(mut self, has_more: bool) -> Self {
        self.has_more = has_more;
        self
    }

    /// The next page is loading.
    pub fn loading_more(mut self, loading: bool) -> Self {
        self.loading_more = loading;
        self
    }

    /// The next page failed: a status and Retry below the grid (RC-ASSET-PICKER-1.1).
    pub fn more_failed(mut self, failed: bool) -> Self {
        self.more_failed = failed;
        self
    }

    /// Names what the owner searches, such as a folder: a new key searches the shown query again
    /// and clears the choice (RC-ASSET-PICKER-1.3, 1.4).
    pub fn search_key(mut self, key: impl Into<String>) -> Self {
        self.search_key = Some(key.into());
        self
    }

    /// The pause after the last keystroke before a search, in seconds; 0.24 by default. Infinity
    /// never searches what is typed.
    pub fn search_delay(mut self, seconds: f64) -> Self {
        self.search_delay = seconds.max(0.0);
        self
    }

    /// Offers Cancel before Insert (`onCancel`).
    pub fn cancellable(mut self, cancellable: bool) -> Self {
        self.cancellable = cancellable;
        self
    }

    /// Draws the picker.
    pub fn show(self, ui: &mut Ui) -> AssetPickerResponse {
        let id = match &self.id_salt {
            Some(salt) => ui.make_persistent_id(salt),
            None => ui.make_persistent_id(("asset picker", &self.label)),
        };
        let mut memory: Memory = memory::load(ui.ctx(), id).unwrap_or_default();
        let now = ui.input(|input| input.time);
        let mut search = None;
        let mut key_changed = false;
        if !memory.started {
            // Browsing starts at once, without the search delay.
            memory.started = true;
            memory.search_key.clone_from(&self.search_key);
            search = Some(memory.query.clone());
        } else if memory.search_key != self.search_key {
            memory.search_key.clone_from(&self.search_key);
            memory.chosen = None;
            memory.typed_at = None;
            key_changed = true;
            search = Some(memory.query.clone());
        }
        // The old source's results are gone the pass its key changes; the owner's answer
        // replaces them.
        let hiding = key_changed;
        if search.is_some() {
            memory.asked_at = None;
        }
        let results: &[AssetPickerItem] = if hiding { &[] } else { self.results };
        let state = if hiding {
            AssetSearchState::Loading
        } else {
            self.state
        };
        // A search that no longer lists the choice drops it; while the first page loads, the
        // choice waits for its results.
        if state != AssetSearchState::Loading
            && let Some(chosen) = &memory.chosen
            && !results.iter().any(|item| &item.id == chosen)
        {
            memory.chosen = None;
        }
        let mut load_more = false;
        let mut inserted = None;
        let mut cancelled = false;
        let inner = ui.scope_builder(
            UiBuilder::new()
                .id_salt(id.with("root"))
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                // `.ui-asset-picker { gap: 12px }`.
                ui.spacing_mut().item_spacing.y = 12.0;
                let mut query = memory.query.clone();
                let field = SearchField::new(strings::ASSET_SEARCH, &mut query)
                    .id_salt(id.with("search"))
                    // `.ui-asset-picker__search { max-width: 320px }`.
                    .width(ui.available_width().min(320.0))
                    .show(ui);
                if field.changed {
                    memory.query = query;
                    memory.typed_at = Some(now);
                }
                if let Some(at) = memory.typed_at {
                    let waited = now - at;
                    if waited >= self.search_delay {
                        memory.typed_at = None;
                        search = Some(memory.query.clone());
                        memory.asked_at = None;
                    } else {
                        crate::common::repaint_after_seconds(ui.ctx(), self.search_delay - waited);
                    }
                }
                load_more |= self.grid(ui, id, results, state, &mut memory);
                if self.more_failed && !results.is_empty() {
                    ui.horizontal(|ui| {
                        // `.ui-asset-picker__load-failed { gap: 8px }`.
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let theme = Theme::of(ui);
                        let status = ui.label(
                            egui::RichText::new(strings::SEARCH_FAILED)
                                .font(theme.font(theme.tokens.font_size, Weight::Regular))
                                .color(theme.muted()),
                        );
                        status.describe(&|| {
                            WidgetInfo::labeled(Role::Status, true, strings::SEARCH_FAILED)
                        });
                        if ui
                            .add(
                                Button::new(strings::RETRY)
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm),
                            )
                            .clicked()
                        {
                            load_more = true;
                        }
                    });
                }
                let choice = memory
                    .chosen
                    .as_ref()
                    .and_then(|chosen| results.iter().rev().find(|item| &item.id == chosen));
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 0.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        // `.ui-asset-picker__actions { justify-content: end; gap: 8px }`.
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let insert = ui.add(
                            Button::new(strings::INSERT)
                                .variant(Variant::Primary)
                                .enabled(choice.is_some()),
                        );
                        if insert.clicked() {
                            inserted = choice.cloned();
                        }
                        if self.cancellable && ui.add(Button::new(strings::CANCEL)).clicked() {
                            cancelled = true;
                        }
                    },
                );
            },
        );
        let label = self.label.clone();
        inner
            .response
            .describe(&|| WidgetInfo::labeled(Role::Group, true, &label));
        let chosen = memory.chosen.clone();
        memory::store(ui.ctx(), id, memory);
        AssetPickerResponse {
            response: inner.response,
            search,
            load_more,
            chosen,
            inserted,
            cancelled,
        }
    }

    /// The results grid, or the message in its place; reports whether the next page is wanted.
    fn grid(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        results: &[AssetPickerItem],
        state: AssetSearchState,
        memory: &mut Memory,
    ) -> bool {
        if results.is_empty() {
            let (variant, message) = match state {
                AssetSearchState::Loading => (EmptyVariant::Loading, strings::LOADING),
                AssetSearchState::Failed => (EmptyVariant::Error, strings::SEARCH_FAILED),
                AssetSearchState::Ready => (EmptyVariant::Empty, strings::ASSETS_EMPTY),
            };
            let shown = EmptyState::new("")
                .description(message)
                .variant(variant)
                .size(Size::Sm)
                .show(ui, |_| {});
            if variant != EmptyVariant::Loading {
                // The status says what the grid shows (RC-ASSET-PICKER-1.1).
                shown.describe(&|| WidgetInfo::labeled(Role::Status, true, message));
            }
            return false;
        }
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let assets: HashMap<&str, &AssetPickerItem> = results
            .iter()
            // Of two with one id the first counts.
            .rev()
            .map(|asset| (asset.id.as_str(), asset))
            .collect();
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let name_height = crate::common::galley(ui, "A", font.clone()).size().y;
        let mut wanted = false;
        egui::ScrollArea::vertical()
            .id_salt(id.with("results"))
            // `.ui-asset-picker__results { max-height: 280px }`.
            .max_height(280.0)
            // A parent of little height must not squeeze the results below their own height.
            .min_scrolled_height(280.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let items: Vec<CardGridItem> = results
                    .iter()
                    .map(|item| CardGridItem::new(item.id.clone(), item.name.clone()))
                    .collect();
                let mut selection: BTreeSet<String> = memory.chosen.iter().cloned().collect();
                let before = memory.chosen.clone();
                CardGrid::new(id.with("grid"))
                    .label(strings::ASSET_RESULTS)
                    .selection_mode(SelectionMode::Single)
                    // `grid-template-columns: repeat(auto-fill, minmax(120px, 1fr)); gap: 8px`.
                    .min_item_width(120.0)
                    .gap(8.0)
                    .show(ui, &items, &mut selection, |ui, item, slot| {
                        let Some(asset) = assets.get(item.key()) else {
                            return;
                        };
                        let width = ui.available_width();
                        // `.ui-asset-picker__item { padding: 4px; gap: 4px }`.
                        let inner = (width - 8.0).max(0.0);
                        // Out of view the item keeps its room, without its thumbnail and name
                        // (RC-ASSET-PICKER-1.5).
                        let size = vec2(width, inner * 0.75 + 4.0 + name_height + 8.0);
                        if !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, size)) {
                            ui.allocate_exact_size(size, Sense::hover());
                            return;
                        }
                        // `[data-selected] { background: var(--ref-selected) }`.
                        let fill = if slot.selected {
                            theme.selected()
                        } else {
                            egui::Color32::TRANSPARENT
                        };
                        let radius = rusty_theme::radius(tokens.radius);
                        let frame = egui::Frame::new()
                            .inner_margin(4.0)
                            .fill(fill)
                            .corner_radius(radius);
                        let frame = frame.show(ui, |ui| {
                            ui.set_width(inner);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            // `.ui-asset-picker__thumbnail { aspect-ratio: 4 / 3 }`.
                            let _ = Image::new(
                                id.with(("thumbnail", &asset.id)),
                                asset.thumbnail.clone(),
                                "",
                            )
                            .size(vec2(inner, inner * 0.75))
                            .fallback(strings::ASSET_THUMBNAIL_UNAVAILABLE)
                            .show(ui);
                            let mut job = egui::text::LayoutJob::single_section(
                                asset.name.clone(),
                                egui::TextFormat::simple(font.clone(), theme.text()),
                            );
                            job.wrap = egui::text::TextWrapping::truncate_at_width(inner);
                            let name = ui.fonts_mut(|fonts| fonts.layout_job(job));
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(inner, name.size().y), Sense::hover());
                            ui.painter().galley(rect.min, name, theme.text());
                        });
                        let rect = frame.response.rect;
                        let stroke = Stroke::new(1.0, theme.border());
                        ui.painter()
                            .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
                    });
                // One result stays chosen: pressing it again keeps it (`disallowEmptySelection`).
                memory.chosen = selection.into_iter().next().or(before);
                if self.has_more && !self.loading_more && !self.more_failed {
                    let (end, _) = ui.allocate_exact_size(vec2(1.0, 1.0), Sense::hover());
                    let seen = ui.clip_rect().intersects(end);
                    if seen && memory.asked_at != Some(results.len()) {
                        memory.asked_at = Some(results.len());
                        wanted = true;
                    }
                }
                if self.loading_more {
                    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    crate::Spinner::new()
                        .size(16.0)
                        .color(theme.muted())
                        .paint(ui, Rect::from_center_size(rect.center(), rect.size()));
                }
            });
        wanted
    }
}
