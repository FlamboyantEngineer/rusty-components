//! An emoji picker: a search field, category tabs, a grid of emoji, the recently used emoji and
//! a skin tone choice, inline or in a popover from a button (ui-components `EmojiPicker` and
//! `EmojiPickerTrigger`; specs/EMOJI-PICKER.md).
//!
//! By default it draws emoji in the system's color emoji font, as ui-components does
//! (`system-emoji`), falling back to the bundled Twemoji images (`color-emoji`); with
//! [`EmojiArt::Font`], or without both features, it draws the font's monochrome glyphs and offers
//! only the emoji the font draws as one glyph (RC-EMOJI-PICKER-5.1).

mod art;
pub mod catalog;
pub mod search;
#[cfg(feature = "system-emoji")]
mod system;

pub use art::{
    EmojiArt, emoji_image_uri, install_color_emoji, install_emoji_images, system_emoji_font,
};

use std::collections::HashSet;
use std::hash::Hash;
use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, EventFilter, FontFamily, FontId, Frame, Id, IdSalt, Key, Margin,
    Rect, Response, ScrollArea, Sense, Stroke, Ui, UiBuilder, WidgetInfo,
    accesskit::{self, Role},
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use self::catalog::{
    CustomEmoji, EmojiCategory, EmojiEntry, EmojiFilter, EmojiSelection, NativeEmoji,
    RECENT_EMOJI_LIMIT, SkinTone, add_recent_emoji, bundled_emoji, filter_native_emoji,
    resolve_emoji_keys, to_emoji_selection,
};
use self::search::{EMOJI_SEARCH_LIMIT, IndexedEmoji, index_emoji, search_emoji_index};
use crate::common::access::{accesskit_node, placed_at, widget_info};
use crate::common::{focus_visible, memory, paint_focus_inset};
use crate::fit::{TYPEAHEAD_PAUSE, Typeahead, TypeaheadFold};
use crate::{InitialFocus, Placement, Popover};
use crate::{SearchField, strings};

/// `.ui-emoji-picker { width: 320px; height: 380px }`
const PICKER_WIDTH: f32 = 320.0;
const PICKER_HEIGHT: f32 = 380.0;
/// `.ui-emoji-picker__search { margin: 8px 8px 4px }`
const SEARCH_MARGIN: Margin = Margin {
    left: 8,
    right: 8,
    top: 8,
    bottom: 4,
};
/// `.ui-tabs` small: 30 px high; `.ui-emoji-picker__categories .ui-tabs__list { padding: 0 4px }`
const TAB_HEIGHT: f32 = 30.0;
const TAB_LIST_PADDING: f32 = 4.0;
/// `.ui-emoji-picker__section { padding: 4px 8px 8px }`
const SECTION_PADDING: Margin = Margin {
    left: 8,
    right: 8,
    top: 4,
    bottom: 8,
};
/// `.ui-emoji-picker__label { padding: 4px 0 }`
const LABEL_PADDING: f32 = 4.0;
/// `.ui-emoji-picker__grid { grid-template-columns: repeat(8, …); gap: 2px }`
const COLUMNS: usize = 8;
const CELL_GAP: f32 = 2.0;
/// Cells grow with the grid up to 64 px square (RC-EMOJI-PICKER-1.6).
const MAX_CELL: f32 = 64.0;
/// `.ui-emoji-picker__image { width: 22px; height: 22px }`
const IMAGE_SIZE: f32 = 22.0;
/// `.ui-emoji-picker__footer { min-height: 36px; padding: 4px 8px; gap: 8px; border-top: 1px }`
const FOOTER_HEIGHT: f32 = 36.0;
const FOOTER_PADDING: f32 = 8.0;
const FOOTER_GAP: f32 = 8.0;
/// `.ui-emoji-picker__preview { gap: 6px }`
const PREVIEW_GAP: f32 = 6.0;
/// `.ui-emoji-picker__skin-tone { width: 22px; height: 22px }`, `.ui-emoji-picker__skin-tones
/// { gap: 1px }`
const TONE_SIZE: f32 = 22.0;
const TONE_GAP: f32 = 1.0;
/// `.ui-emoji-picker__message { padding: 16px }`
const MESSAGE_PADDING: f32 = 16.0;
/// The raised hand each skin tone radio shows.
const TONE_HAND: &str = "\u{270B}";

/// A tab of the picker: the recently used emoji, the custom ones, or a standard category.
#[derive(Clone, Debug, PartialEq)]
struct PickerTab {
    id: &'static str,
    entries: Arc<Vec<EmojiEntry>>,
}

/// What the offered emoji and the tabs are built from: kept with them so an open picker
/// rebuilds them only when one of these changes, not every frame.
struct ListsKey {
    /// The owner's set, `None` for the bundled one; compared by pointer, as the emoji in it
    /// cannot change behind their `Arc`s.
    set: Option<Vec<Arc<NativeEmoji>>>,
    categories: Option<Vec<EmojiCategory>>,
    max_version: Option<f32>,
    hide_country_flags: bool,
    custom: Vec<Arc<CustomEmoji>>,
    recent: Vec<String>,
    drawable: Arc<HashSet<String>>,
}

impl ListsKey {
    fn matches(&self, picker: &EmojiPicker<'_>, recent: &[String], support: &Support) -> bool {
        let same_set = match (&self.set, picker.emoji) {
            (None, None) => true,
            (Some(kept), Some(set)) => {
                kept.len() == set.len() && kept.iter().zip(set).all(|(a, b)| Arc::ptr_eq(a, b))
            }
            _ => false,
        };
        let filter = &picker.filter;
        same_set
            && Arc::ptr_eq(&self.drawable, &support.drawable)
            && self.categories == filter.categories
            && self.max_version.map(f32::to_bits) == filter.max_version.map(f32::to_bits)
            && self.hide_country_flags == filter.hide_country_flags
            && self.recent == recent
            && self.custom.len() == picker.custom.len()
            && self.custom.iter().zip(&picker.custom).all(|(a, b)| a == b)
    }
}

/// The offered emoji, the tabs and, once searched, the search index (RC-EMOJI-PICKER-4.2: the
/// index is built once for its entries).
struct Lists {
    key: ListsKey,
    offered: Vec<Arc<NativeEmoji>>,
    tabs: Vec<PickerTab>,
    index: std::sync::OnceLock<Arc<Vec<IndexedEmoji>>>,
}

/// The last search's results, kept while its query and lists stay the same.
struct Found {
    lists: Arc<Lists>,
    query: String,
    entries: Arc<Vec<EmojiEntry>>,
}

/// The icon each tab shows (`categoryIcons`), when the font draws it.
fn tab_icon(id: &str) -> &'static str {
    match id {
        "recent" => "\u{1F558}",
        "custom" => "\u{2728}",
        "smileys" => "\u{1F600}",
        "people" => "\u{1F44B}",
        "nature" => "\u{1F43B}",
        "food" => "\u{1F354}",
        "travel" => "\u{1F697}",
        "activities" => "\u{26BD}",
        "objects" => "\u{1F4A1}",
        "symbols" => "\u{1F523}",
        _ => "\u{1F3C1}",
    }
}

/// Which standard emoji and skin tones the picker draws: those the system font or a bundled
/// image draws in color, or those its font draws as one glyph, no wider than one emoji
/// (RC-EMOJI-PICKER-5.1).
#[derive(Clone, Debug)]
struct Support {
    drawable: Arc<HashSet<String>>,
    tones: bool,
    /// How it draws them, as [`EmojiArt::available`] gives it.
    art: EmojiArt,
}

fn draws_as_one(ui: &Ui, font: &FontId, text: &str, width: f32) -> bool {
    ui.fonts_mut(|fonts| {
        fonts.has_glyphs(font, text)
            && fonts
                .layout_no_wrap(art::font_text(text), font.clone(), Color32::WHITE)
                .size()
                .x
                <= width * 1.25
    })
}

fn support(ui: &Ui, font: &FontId, art: EmojiArt) -> Support {
    let key = Id::unique(("emoji-support", art, &font.family));
    if let Some(known) = ui.data(|data| data.get_temp::<Support>(key)) {
        return known;
    }
    if art.is_color() {
        let known = Support {
            drawable: Arc::new(
                bundled_emoji()
                    .iter()
                    .filter(|emoji| art::draws_image(&emoji.unicode, art))
                    .map(|emoji| emoji.unicode.clone())
                    .collect(),
            ),
            tones: true,
            art,
        };
        ui.data_mut(|data| data.insert_temp(key, known.clone()));
        return known;
    }
    let one = art::drawn_text("\u{1F600}");
    let width = if ui.fonts_mut(|fonts| fonts.has_glyphs(font, &one)) {
        ui.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(art::font_text(&one), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    } else {
        font.size
    };
    let drawable: HashSet<String> = bundled_emoji()
        .iter()
        .filter(|emoji| draws_as_one(ui, font, &art::drawn_text(&emoji.unicode), width))
        .map(|emoji| emoji.unicode.clone())
        .collect();
    let probe = format!(
        "{TONE_HAND}{}",
        SkinTone::Medium.modifier().unwrap_or_default()
    );
    let known = Support {
        drawable: Arc::new(drawable),
        tones: draws_as_one(ui, font, &probe, width),
        art,
    };
    ui.data_mut(|data| data.insert_temp(key, known.clone()));
    known
}

/// What a picker keeps between frames.
#[derive(Clone, Default)]
struct PickerMemory {
    query: String,
    /// The selected tab, kept by id (RC-EMOJI-PICKER-1.2).
    tab: Option<String>,
    /// The list the grid shows (a tab id or `search`) and its active emoji.
    list: String,
    active: usize,
    /// The grid has focus that the keyboard moved there or within it.
    keyboard: bool,
    /// The emoji last hovered or focused (RC-EMOJI-PICKER-1.5).
    preview: Option<EmojiEntry>,
    /// The cell under the pointer, so only a new hover moves the preview.
    hovered: Option<usize>,
    /// The picker's own recent list and tone, when the owner holds none.
    recent: Vec<String>,
    tone: SkinTone,
    typeahead: Typeahead,
    /// Scroll the active emoji into view when the grid draws.
    reveal: bool,
    offset: f32,
    viewport: f32,
    max_offset: f32,
    focused_once: bool,
    /// The pass it last drew in.
    pass: u64,
}

/// What a picker works out from its emoji, kept while it is drawn.
#[derive(Clone, Default)]
struct Derived {
    /// The offered emoji and the tabs while what they come from stays the same.
    lists: Option<Arc<Lists>>,
    found: Option<Arc<Found>>,
}

/// What [`EmojiPicker::show`] reports.
#[derive(Debug)]
pub struct EmojiPickerResponse {
    /// The whole picker.
    pub response: Response,
    /// The emoji chosen this frame (`onSelect`), in the current skin tone.
    pub chosen: Option<EmojiSelection>,
    /// The emoji last hovered or focused, as choosing it would report (`useActiveEmoji`).
    pub active: Option<EmojiSelection>,
    /// The query changed this frame (`onSearchChange`).
    pub search_changed: bool,
}

/// What [`EmojiPicker::popover`] reports.
#[derive(Debug)]
pub struct EmojiPopoverResponse {
    /// Whether the popover is open after this frame.
    pub open: bool,
    /// The emoji chosen this frame; choosing closes the popover.
    pub chosen: Option<EmojiSelection>,
}

/// Chooses a standard or custom emoji: a search field, category tabs over a grid of emoji, the
/// recently used ones first, a preview and a skin tone choice (`EmojiPicker`;
/// RC-EMOJI-PICKER-1 to RC-EMOJI-PICKER-5).
#[must_use = "show it with `picker.show(ui)` or `picker.popover(&button)`"]
pub struct EmojiPicker<'a> {
    id_salt: IdSalt,
    label: Option<String>,
    emoji: Option<&'a [Arc<NativeEmoji>]>,
    custom: Vec<Arc<CustomEmoji>>,
    recent: Option<&'a mut Vec<String>>,
    persist: bool,
    skin_tone: Option<&'a mut SkinTone>,
    hide_skin_tones: bool,
    filter: EmojiFilter,
    font_family: Option<FontFamily>,
    art: EmojiArt,
    framed: bool,
    auto_focus: bool,
    /// Inside the trigger's popover, which is the dialog.
    nested: bool,
}

impl<'a> EmojiPicker<'a> {
    /// A picker of the bundled emoji, its state kept under `id_salt`.
    pub fn new(id_salt: impl Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            label: None,
            emoji: None,
            custom: Vec::new(),
            recent: None,
            persist: false,
            skin_tone: None,
            hide_skin_tones: false,
            filter: EmojiFilter::default(),
            font_family: None,
            art: EmojiArt::default(),
            framed: true,
            auto_focus: false,
            nested: false,
        }
    }

    /// Names the picker instead of "Emoji picker" (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Offers this set instead of the bundled English one (`loadEmoji`), such as one parsed
    /// with [`catalog::parse_emoji_data`] from another language's data.
    pub fn emoji(mut self, emoji: &'a [Arc<NativeEmoji>]) -> Self {
        self.emoji = Some(emoji);
        self
    }

    /// Adds image emoji under their own tab and to search results (`customEmoji`).
    pub fn custom_emoji(mut self, custom: impl IntoIterator<Item = CustomEmoji>) -> Self {
        self.custom = custom.into_iter().map(Arc::new).collect();
        self
    }

    /// The owner's recent emoji keys, most recent first (`recentEmoji`); a choice updates it
    /// (`onRecentEmojiChange`). Without it the picker keeps its own list.
    pub fn recent(mut self, recent: &'a mut Vec<String>) -> Self {
        self.recent = Some(recent);
        self
    }

    /// Keeps the picker's own recent list across runs in egui's persisted memory (`persistKey`;
    /// needs the `persistence` feature, else the list lasts as long as the app).
    pub fn persist(mut self, persist: bool) -> Self {
        self.persist = persist;
        self
    }

    /// The owner's skin tone (`skinTone`, `onSkinToneChange`). Without it the picker keeps its
    /// own, starting at the default tone.
    pub fn skin_tone(mut self, tone: &'a mut SkinTone) -> Self {
        self.skin_tone = Some(tone);
        self
    }

    /// Hides the skin tone choice, for a host that sets the tone elsewhere (`hideSkinTones`).
    pub fn hide_skin_tones(mut self, hide: bool) -> Self {
        self.hide_skin_tones = hide;
        self
    }

    /// The standard categories to offer, in this order (`categories`).
    pub fn categories(mut self, categories: impl IntoIterator<Item = EmojiCategory>) -> Self {
        self.filter.categories = Some(categories.into_iter().collect());
        self
    }

    /// Leaves out the standard emoji newer than this Emoji version (`emojiVersion`).
    pub fn emoji_version(mut self, version: f32) -> Self {
        self.filter.max_version = Some(version);
        self
    }

    /// Keeps only the standard emoji for which `keep` returns `true` (`filterEmoji`).
    pub fn filter_emoji(
        mut self,
        keep: impl Fn(&NativeEmoji) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.filter.keep = Some(Arc::new(keep));
        self
    }

    /// The family the emoji are drawn in; it decides which emoji are offered
    /// (RC-EMOJI-PICKER-5.1). The proportional family by default.
    pub fn font_family(mut self, family: FontFamily) -> Self {
        self.font_family = Some(family);
        self
    }

    /// How it draws the standard emoji (RC-EMOJI-PICKER-5.1): the system's color emoji font by
    /// default, falling back per emoji to the bundled Twemoji images; [`EmojiArt::Font`] draws
    /// the font's monochrome glyphs, offering only the emoji the font draws as one glyph.
    pub fn art(mut self, art: EmojiArt) -> Self {
        self.art = art;
        self
    }

    /// Draws no border or ground, for a picker inside a popover or panel.
    pub fn framed(mut self, framed: bool) -> Self {
        self.framed = framed;
        self
    }

    /// Focuses the search field each time the picker comes to show (`autoFocus`).
    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    /// Opens the picker in a popover from `trigger` (`EmojiPickerTrigger`): a click on the
    /// trigger opens it with focus in the search field; choosing an emoji, Escape or a press
    /// outside closes it and focus returns to the trigger (RC-EMOJI-PICKER-3.1).
    pub fn popover(self, trigger: &Response, placement: Placement) -> EmojiPopoverResponse {
        let name = self
            .label
            .clone()
            .unwrap_or_else(|| strings::EMOJI_PICKER.to_owned());
        let mut picker = self.framed(false).auto_focus(false);
        picker.nested = true;
        let mut chosen = None;
        let response = Popover::new(("emoji-picker", picker.id_salt))
            .label(name)
            .placement(placement)
            .flush(true)
            .initial_focus(InitialFocus::First)
            .show(trigger, |ui, close| {
                let shown = picker.show(ui);
                if shown.chosen.is_some() {
                    close.close();
                }
                chosen = shown.chosen;
            });
        EmojiPopoverResponse {
            open: response.open,
            chosen,
        }
    }

    /// Draws the picker.
    pub fn show(self, ui: &mut Ui) -> EmojiPickerResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> EmojiPickerResponse {
        crate::install_color_emoji(ui.ctx());
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory = load_memory(ui, id);
        if let Some(tone) = self.skin_tone.as_deref() {
            memory.tone = *tone;
        }
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::EMOJI_PICKER.to_owned());
        let frame = if self.framed {
            // `border: 1px solid var(--ref-border); border-radius: var(--ref-radius);
            // background: var(--ref-raised)`.
            Frame::new()
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(theme.tokens.radius)
                .fill(theme.raised())
        } else {
            Frame::new()
        };
        let size = vec2(
            (PICKER_WIDTH - 2.0).min(ui.available_width()),
            PICKER_HEIGHT - 2.0,
        );
        let mut out = Outcome::default();
        let mut root = None;
        let inner = frame.show(ui, |ui| {
            if !self.nested {
                root = Some(ui.unique_id());
                accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                    node.set_role(Role::Dialog);
                    node.set_label(label.as_str());
                });
            }
            ui.set_width(size.x);
            ui.set_height(size.y);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            out = self.contents(ui, id, &theme, &mut memory);
        });
        let mut response = inner.response;
        if let Some(root) = root {
            placed_at(ui.ctx(), root, response.rect);
        }
        if let Some(entry) = &out.chosen {
            let recent = self.recent.as_deref().unwrap_or(&memory.recent);
            let next = add_recent_emoji(recent, &entry.key(), RECENT_EMOJI_LIMIT);
            match self.recent.as_deref_mut() {
                Some(owned) => *owned = next,
                None => memory.recent = next,
            }
            response.mark_changed();
        }
        if let Some(tone) = self.skin_tone.as_deref_mut() {
            *tone = memory.tone;
        }
        let tone = memory.tone;
        let active = memory
            .preview
            .as_ref()
            .map(|entry| to_emoji_selection(entry, tone));
        store_memory(ui, id, memory, self.persist);
        EmojiPickerResponse {
            response,
            chosen: out.chosen.map(|entry| to_emoji_selection(&entry, tone)),
            active,
            search_changed: out.search_changed,
        }
    }

    /// The standard emoji offered: the set, filtered, without those the font cannot draw.
    fn offered(&self, support: &Support) -> Vec<Arc<NativeEmoji>> {
        let set = self.emoji.unwrap_or_else(|| bundled_emoji());
        filter_native_emoji(set, &self.filter)
            .into_iter()
            .filter(|emoji| support.drawable.contains(&emoji.unicode))
            .collect()
    }

    /// The tabs: the recently used emoji, the custom ones, then each category (RC-EMOJI-PICKER-1.2).
    fn tabs(&self, offered: &[Arc<NativeEmoji>], recent: &[String]) -> Vec<PickerTab> {
        let mut tabs = Vec::new();
        let recent = resolve_emoji_keys(recent, offered, &self.custom);
        if !recent.is_empty() {
            tabs.push(PickerTab {
                id: "recent",
                entries: Arc::new(recent),
            });
        }
        if !self.custom.is_empty() {
            tabs.push(PickerTab {
                id: "custom",
                entries: Arc::new(
                    self.custom
                        .iter()
                        .map(|emoji| EmojiEntry::Custom(emoji.clone()))
                        .collect(),
                ),
            });
        }
        let mut categories: Vec<EmojiCategory> = Vec::new();
        for emoji in offered {
            if !categories.contains(&emoji.category) {
                categories.push(emoji.category);
            }
        }
        for category in categories {
            tabs.push(PickerTab {
                id: category.id(),
                entries: Arc::new(
                    offered
                        .iter()
                        .filter(|emoji| emoji.category == category)
                        .map(|emoji| EmojiEntry::Native(emoji.clone()))
                        .collect(),
                ),
            });
        }
        tabs
    }

    /// The offered emoji and the tabs, built again only when what they come from changed. A
    /// caller's `keep` test may answer differently from one frame to the next, so a filter
    /// with one is built every frame.
    fn lists(&self, derived: &mut Derived, recent: &[String], support: &Support) -> Arc<Lists> {
        if self.filter.keep.is_none()
            && let Some(lists) = &derived.lists
            && lists.key.matches(self, recent, support)
        {
            return lists.clone();
        }
        let offered = self.offered(support);
        let tabs = self.tabs(&offered, recent);
        let lists = Arc::new(Lists {
            key: ListsKey {
                set: self.emoji.map(<[Arc<NativeEmoji>]>::to_vec),
                categories: self.filter.categories.clone(),
                max_version: self.filter.max_version,
                hide_country_flags: self.filter.hide_country_flags,
                custom: self.custom.clone(),
                recent: recent.to_vec(),
                drawable: support.drawable.clone(),
            },
            offered,
            tabs,
            index: std::sync::OnceLock::new(),
        });
        derived.lists = Some(lists.clone());
        lists
    }

    /// How the picker draws, as this build and platform allow.
    fn drawn_art(&self) -> EmojiArt {
        self.art.available()
    }

    fn font(&self, size: f32) -> FontId {
        FontId::new(
            size,
            self.font_family.clone().unwrap_or(FontFamily::Proportional),
        )
    }

    /// The search field, the tabs or the search results, and the footer.
    fn contents(&self, ui: &mut Ui, id: Id, theme: &Theme, memory: &mut PickerMemory) -> Outcome {
        let cell_font = self.font(theme.tokens.font_size_xl);
        let drawn_art = self.drawn_art();
        if drawn_art.is_color() {
            art::install(ui);
        }
        let support = support(ui, &cell_font, drawn_art);
        let recent = self.recent.as_deref().unwrap_or(&memory.recent).clone();
        let derived_id = id.with("lists");
        let mut derived: Derived = memory::recall_drawn(ui.ctx(), derived_id).unwrap_or_default();
        let lists = self.lists(&mut derived, &recent, &support);
        let tabs = &lists.tabs;
        let mut out = Outcome::default();

        let before = memory.query.clone();
        let search = Frame::new()
            .inner_margin(SEARCH_MARGIN)
            .show(ui, |ui| {
                SearchField::new(strings::SEARCH_EMOJI, &mut memory.query)
                    .placeholder(strings::SEARCH_EMOJI)
                    .id_salt(id.with("search"))
                    .width(ui.available_width())
                    .show(ui)
            })
            .inner;
        if self.auto_focus && !memory.focused_once {
            search.response.request_focus();
        }
        memory.focused_once = true;
        out.search_changed = memory.query != before;
        let searching = !memory.query.trim().is_empty();

        let footer_height = FOOTER_HEIGHT + 1.0;
        let body = Rect::from_min_max(
            ui.cursor().min,
            pos2(
                ui.max_rect().right(),
                (ui.max_rect().bottom() - footer_height).max(ui.cursor().min.y),
            ),
        );
        let (list_id, entries) = if searching {
            (
                "search".to_owned(),
                self.found(&mut derived, &memory.query, &lists),
            )
        } else {
            let selected = memory
                .tab
                .as_deref()
                .and_then(|tab| tabs.iter().find(|t| t.id == tab))
                .or_else(|| tabs.first());
            memory.tab = selected.map(|tab| tab.id.to_owned());
            (
                memory.tab.clone().unwrap_or_default(),
                selected.map(|tab| tab.entries.clone()).unwrap_or_default(),
            )
        };
        memory::keep_drawn(ui.ctx(), derived_id, derived);
        if memory.list != list_id {
            memory.list = list_id;
            memory.active = 0;
            memory.offset = 0.0;
        }
        memory.active = memory.active.min(entries.len().saturating_sub(1));
        if search.submitted.is_some() {
            out.chosen = entries.first().cloned();
        }
        let down = search.response.has_focus()
            && !entries.is_empty()
            && ui.input(|i| i.key_pressed(Key::ArrowDown));
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ui.set_min_size(body.size());
            if !searching && !tabs.is_empty() {
                self.tab_list(ui, id, theme, memory, tabs, &support);
            }
            if entries.is_empty() {
                message(
                    ui,
                    id,
                    theme,
                    if searching { strings::NO_RESULTS } else { "" },
                );
            } else {
                let name = strings::emoji_category(&memory.list).to_owned();
                let picked = self.grid(ui, id, theme, memory, &entries, &name, down);
                out.chosen = out.chosen.take().or(picked);
            }
        });
        self.footer(ui, id, theme, memory, &support);
        out
    }

    /// The search results for the query, ranked again only when the query or the lists change;
    /// the index under them is built once per lists.
    fn found(
        &self,
        derived: &mut Derived,
        query: &str,
        lists: &Arc<Lists>,
    ) -> Arc<Vec<EmojiEntry>> {
        if let Some(found) = &derived.found
            && Arc::ptr_eq(&found.lists, lists)
            && found.query == query
        {
            return found.entries.clone();
        }
        let index = lists.index.get_or_init(|| {
            let entries: Vec<EmojiEntry> = lists
                .offered
                .iter()
                .map(|emoji| EmojiEntry::Native(emoji.clone()))
                .chain(
                    self.custom
                        .iter()
                        .map(|emoji| EmojiEntry::Custom(emoji.clone())),
                )
                .collect();
            Arc::new(index_emoji(&entries))
        });
        let entries = Arc::new(search_emoji_index(index, query, EMOJI_SEARCH_LIMIT));
        derived.found = Some(Arc::new(Found {
            lists: lists.clone(),
            query: query.to_owned(),
            entries: entries.clone(),
        }));
        entries
    }

    /// The category tabs: an icon each, named by the category, sharing the row's width.
    fn tab_list(
        &self,
        ui: &mut Ui,
        id: Id,
        theme: &Theme,
        memory: &mut PickerMemory,
        tabs: &[PickerTab],
        support: &Support,
    ) {
        let width = ui.available_width();
        let (list, group) = ui.allocate_exact_size(vec2(width, TAB_HEIGHT), Sense::hover());
        widget_info(&group, &|| {
            WidgetInfo::labeled(Role::TabList, true, strings::EMOJI_CATEGORIES)
        });
        ui.painter().hline(
            list.x_range(),
            list.max.y - 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let inner = list.shrink2(vec2(TAB_LIST_PADDING, 0.0));
        let tab_width = inner.width() / tabs.len() as f32;
        let mut selected = tabs
            .iter()
            .position(|tab| Some(tab.id) == memory.tab.as_deref())
            .unwrap_or(0);
        let icon_font = self.font(theme.tokens.font_size_lg);
        let mut pick = None;
        // The keys are read before the tabs are drawn: only the selected tab takes focus, so the
        // next one must be it in the pass that focuses it.
        let count = tabs.len();
        let tab_at = |index: usize| id.with(("tab", tabs.get(index).map_or("", |tab| tab.id)));
        if let Some(index) = (0..count).find(|index| ui.memory(|m| m.has_focus(tab_at(*index)))) {
            let step = ui.input(|i| {
                if i.key_pressed(Key::ArrowRight) {
                    Some(1)
                } else if i.key_pressed(Key::ArrowLeft) {
                    Some(count - 1)
                } else if i.key_pressed(Key::Home) {
                    Some(count - index)
                } else if i.key_pressed(Key::End) {
                    Some(count - 1 - index)
                } else {
                    None
                }
            });
            if let Some(step) = step {
                selected = (index + step) % count;
                pick = Some(selected);
                ui.memory_mut(|m| m.request_focus(tab_at(selected)));
            }
        }
        for (index, tab) in tabs.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(inner.min.x + index as f32 * tab_width, inner.min.y),
                vec2(tab_width, TAB_HEIGHT),
            );
            let tab_id = tab_at(index);
            let sense = if index == selected {
                Sense::click()
            } else {
                Sense::CLICK
            };
            let response = ui.interact(rect, tab_id, sense);
            let name = strings::emoji_category(tab.id);
            widget_info(&response, &|| WidgetInfo::labeled(Role::Tab, true, name));
            accesskit_node(ui.ctx(), tab_id, &mut |node| {
                node.set_selected(index == selected);
            });
            if response.clicked() {
                pick = Some(index);
            }
            if response.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        tab_id,
                        EventFilter {
                            horizontal_arrows: true,
                            ..EventFilter::default()
                        },
                    );
                });
            }
            let painter = ui.painter();
            if response.hovered() {
                painter.rect_filled(rect, CornerRadius::ZERO, theme.hover());
            }
            let icon = Self::icon_for(ui, &icon_font, tab, support);
            match icon {
                TabIcon::Glyph(text) => {
                    art::paint_glyph(
                        ui,
                        rect.center(),
                        &text,
                        &icon_font,
                        theme.text(),
                        support.art,
                    );
                }
                TabIcon::Image(src) => {
                    egui::Image::new(src)
                        .paint_at(ui, Rect::from_center_size(rect.center(), vec2(18.0, 18.0)));
                }
            }
            if index == selected {
                let bar = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 2.0), rect.max);
                ui.painter()
                    .rect_filled(bar, CornerRadius::ZERO, theme.accent());
            }
            if focus_visible(&response) {
                paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, theme);
            }
            let _ = crate::tooltip::tooltip(response, name.to_owned());
        }
        if let Some(tab) = pick.and_then(|index| tabs.get(index)) {
            memory.tab = Some(tab.id.to_owned());
            memory.preview = None;
        }
    }

    /// The tab's icon: its own emoji when the font draws it, else its first emoji.
    fn icon_for(ui: &Ui, font: &FontId, tab: &PickerTab, support: &Support) -> TabIcon {
        let own = tab_icon(tab.id);
        let drawn = if support.art.is_color() {
            art::draws_image(own, support.art)
        } else {
            ui.fonts_mut(|fonts| fonts.has_glyphs(font, own))
        };
        if drawn {
            return TabIcon::Glyph(own.to_owned());
        }
        match tab.entries.first() {
            Some(EmojiEntry::Native(emoji)) if support.drawable.contains(&emoji.unicode) => {
                TabIcon::Glyph(emoji.unicode.clone())
            }
            Some(EmojiEntry::Custom(emoji)) => TabIcon::Image(emoji.src.clone()),
            _ => TabIcon::Glyph(String::new()),
        }
    }

    /// The labelled grid of `entries`: one tab stop, its rows drawn only while in view; returns
    /// the emoji a click or Enter chose (RC-EMOJI-PICKER-1.3, RC-EMOJI-PICKER-1.6).
    #[expect(
        clippy::too_many_arguments,
        reason = "the grid draws from the shared frame state"
    )]
    fn grid(
        &self,
        ui: &mut Ui,
        id: Id,
        theme: &Theme,
        memory: &mut PickerMemory,
        entries: &[EmojiEntry],
        name: &str,
        focus_first: bool,
    ) -> Option<EmojiEntry> {
        let section = Rect::from_min_max(ui.cursor().min, ui.max_rect().max);
        let inner = Rect::from_min_max(
            section.min
                + vec2(
                    f32::from(SECTION_PADDING.left),
                    f32::from(SECTION_PADDING.top),
                ),
            section.max
                - vec2(
                    f32::from(SECTION_PADDING.right),
                    f32::from(SECTION_PADDING.bottom),
                ),
        );
        // The visible label: `.ui-emoji-picker__label`, sm, strong and muted.
        let label_font = theme.font(theme.tokens.font_size_sm, Weight::Strong);
        let label = ui
            .painter()
            .layout_no_wrap(name.to_owned(), label_font, theme.muted());
        let label_height = label.size().y + 2.0 * LABEL_PADDING;
        ui.painter().galley(
            pos2(inner.min.x, inner.min.y + LABEL_PADDING),
            label,
            theme.muted(),
        );
        let grid_rect =
            Rect::from_min_max(pos2(inner.min.x, inner.min.y + label_height), inner.max);
        let cell = ((grid_rect.width() - CELL_GAP * (COLUMNS as f32 - 1.0)) / COLUMNS as f32)
            .min(MAX_CELL)
            .floor()
            // A panel dragged closed still needs rows of some height.
            .max(1.0);
        let row_height = cell + CELL_GAP;
        let rows = entries.len().div_ceil(COLUMNS);

        // The grid itself is the one focus stop; its cells are its active descendants.
        let grid_id = id.with("grid");
        let grid = ui.interact(grid_rect, grid_id, Sense::focusable_noninteractive());
        if focus_first {
            // Down belongs to the picker: egui's own arrow navigation must not take focus on.
            ui.memory_mut(|m| {
                m.request_focus(grid_id);
                m.move_focus(egui::FocusDirection::None);
            });
            memory.active = 0;
            memory.keyboard = true;
            memory.reveal = true;
            memory.preview = entries.first().cloned();
        }
        if grid.gained_focus() {
            // Asked first: it also scrolls the views around to the grid.
            memory.keyboard = focus_visible(&grid) || memory.keyboard;
            memory.preview = entries.get(memory.active).cloned();
        }
        let mut chosen = None;
        // The Down that moved focus here is not also a move within the grid.
        if grid.has_focus() && !focus_first {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    grid_id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..EventFilter::default()
                    },
                );
            });
            if let Some(next) = key_target(ui, memory, entries) {
                memory.active = next;
                memory.keyboard = true;
                memory.reveal = true;
                memory.preview = entries.get(next).cloned();
            }
            if ui.input(|input| crate::common::press::down(input, Key::Enter)) {
                chosen = entries.get(memory.active).cloned();
            }
        }
        // Scroll the active row into view, from where the grid was scrolled last frame.
        let mut offset = None;
        let revealing = memory.reveal;
        if memory.reveal && memory.viewport > 0.0 {
            let top = (memory.active / COLUMNS) as f32 * row_height;
            if top < memory.offset {
                offset = Some(top);
            } else if top + cell > memory.offset + memory.viewport {
                offset = Some(top + cell - memory.viewport);
            }
            memory.reveal = false;
            offset = offset.map(|offset| offset.clamp(0.0, memory.max_offset));
        }
        let tone = memory.tone;
        let cell_font = self.font(theme.tokens.font_size_xl);
        let mut active_node = None;
        let mut active_rect = None;
        let mut hovered = None;
        let mut scroll = ScrollArea::vertical()
            .id_salt(id.with(("scroll", &memory.list)))
            .auto_shrink([false, false])
            .animated(false);
        if let Some(offset) = offset {
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let output = ui
            .scope_builder(UiBuilder::new().max_rect(grid_rect), |ui| {
                scroll.show_rows(ui, cell, rows, |ui, range| {
                    ui.spacing_mut().item_spacing.y = CELL_GAP;
                    for row in range {
                        let (area, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), cell), Sense::hover());
                        for column in 0..COLUMNS {
                            let index = row * COLUMNS + column;
                            let Some(entry) = entries.get(index) else {
                                break;
                            };
                            let rect = Rect::from_min_size(
                                pos2(area.min.x + column as f32 * (cell + CELL_GAP), area.min.y),
                                vec2(cell, cell),
                            );
                            let response = ui.interact(rect, grid_id.with(index), Sense::CLICK);
                            let active = index == memory.active;
                            if active {
                                active_node = Some(response.id);
                                active_rect = Some(rect);
                            }
                            if paint_cell(
                                ui,
                                theme,
                                &response,
                                entry,
                                tone,
                                &cell_font,
                                CellLook {
                                    art: self.drawn_art(),
                                    ring: active && grid.has_focus() && memory.keyboard,
                                },
                            ) {
                                memory.active = index;
                                memory.keyboard = false;
                                ui.memory_mut(|m| m.request_focus(grid_id));
                                chosen = Some(entry.clone());
                            }
                            if response.hovered() {
                                hovered = Some(index);
                                if memory.hovered != Some(index) {
                                    memory.preview = Some(entry.clone());
                                }
                            }
                        }
                    }
                })
            })
            .inner;
        memory.hovered = hovered;
        memory.offset = output.state.clamped_offset().y;
        memory.viewport = output.inner_rect.height();
        if revealing
            && grid.has_focus()
            && let Some(cell) = active_rect
        {
            // The grid's own scroll area keeps this to itself, so the views around are asked here.
            ui.scroll_to_rect(cell.intersect(output.inner_rect), None);
        }
        memory.max_offset = (output.content_size.y - memory.viewport).max(0.0);
        let label_text = name.to_owned();
        accesskit_node(ui.ctx(), grid_id, &mut |node| {
            node.set_role(Role::Grid);
            node.set_label(label_text.as_str());
            if let Some(active) = active_node {
                node.set_active_descendant(active.accesskit_id());
            }
        });
        ui.allocate_rect(section, Sense::hover());
        chosen
    }

    /// The footer: the preview of the active emoji and the skin tones (RC-EMOJI-PICKER-1.5,
    /// RC-EMOJI-PICKER-2.4).
    fn footer(
        &self,
        ui: &mut Ui,
        id: Id,
        theme: &Theme,
        memory: &mut PickerMemory,
        support: &Support,
    ) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, FOOTER_HEIGHT + 1.0), Sense::hover());
        ui.painter().hline(
            rect.x_range(),
            rect.top() + 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let body = Rect::from_min_max(
            pos2(rect.left() + FOOTER_PADDING, rect.top() + 1.0),
            pos2(rect.right() - FOOTER_PADDING, rect.bottom()),
        );
        let show_tones = support.tones && !self.hide_skin_tones;
        let tones_width = if show_tones {
            SkinTone::ALL.len() as f32 * (TONE_SIZE + TONE_GAP) - TONE_GAP
        } else {
            0.0
        };
        let preview_right = if show_tones {
            body.right() - tones_width - FOOTER_GAP
        } else {
            body.right()
        };
        if let Some(entry) = &memory.preview {
            let preview = Rect::from_min_max(body.min, pos2(preview_right, body.bottom()));
            self.preview(ui, theme, entry, memory.tone, preview, self.drawn_art());
        }
        if show_tones {
            let tones = Rect::from_min_size(
                pos2(
                    body.right() - tones_width,
                    body.center().y - TONE_SIZE / 2.0,
                ),
                vec2(tones_width, TONE_SIZE),
            );
            self.skin_tones(ui, id, theme, memory, tones);
        }
    }

    fn preview(
        &self,
        ui: &Ui,
        theme: &Theme,
        entry: &EmojiEntry,
        tone: SkinTone,
        rect: Rect,
        art: EmojiArt,
    ) {
        let painter = ui.painter();
        let glyph_font = self.font(theme.tokens.font_size_xl);
        let glyph_width = match entry {
            EmojiEntry::Native(emoji) if art.is_color() => {
                let side = glyph_font.size;
                art::paint_glyph(
                    ui,
                    pos2(rect.left() + side / 2.0, rect.center().y),
                    catalog::apply_skin_tone(emoji, tone),
                    &glyph_font,
                    theme.text(),
                    art,
                );
                side
            }
            EmojiEntry::Native(emoji) => {
                let text = art::font_text(catalog::apply_skin_tone(emoji, tone));
                let galley = painter.layout_no_wrap(text, glyph_font, theme.text());
                let width = galley.size().x;
                painter.galley(
                    pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                    galley,
                    theme.text(),
                );
                width
            }
            EmojiEntry::Custom(emoji) => {
                egui::Image::new(emoji.src.clone()).paint_at(
                    ui,
                    Rect::from_min_size(
                        pos2(rect.left(), rect.center().y - IMAGE_SIZE / 2.0),
                        vec2(IMAGE_SIZE, IMAGE_SIZE),
                    ),
                );
                IMAGE_SIZE
            }
        };
        let left = rect.left() + glyph_width + PREVIEW_GAP;
        let mut job = egui::text::LayoutJob::simple_singleline(
            entry.label(),
            theme.font(theme.tokens.font_size_sm, Weight::Regular),
            theme.text(),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - left).max(0.0));
        let name = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let top = rect.center().y - name.size().y / 2.0;
        ui.painter().galley(pos2(left, top), name, theme.text());
    }

    /// The skin tone radio group: a raised hand in each tone.
    fn skin_tones(&self, ui: &Ui, id: Id, theme: &Theme, memory: &mut PickerMemory, rect: Rect) {
        let drawn_art = self.drawn_art();
        let group = ui.interact(rect, id.with("tones"), Sense::hover());
        widget_info(&group, &|| {
            WidgetInfo::labeled(Role::RadioGroup, true, strings::SKIN_TONE)
        });
        let font = self.font(theme.tokens.font_size_lg);
        let current = memory.tone;
        let count = SkinTone::ALL.len();
        let mut pick = None;
        for (index, tone) in SkinTone::ALL.into_iter().enumerate() {
            let cell = Rect::from_min_size(
                pos2(
                    rect.left() + index as f32 * (TONE_SIZE + TONE_GAP),
                    rect.top(),
                ),
                vec2(TONE_SIZE, TONE_SIZE),
            );
            let tone_id = id.with(("tone", index));
            let sense = if tone == current {
                Sense::click()
            } else {
                Sense::CLICK
            };
            let response = ui.interact(cell, tone_id, sense);
            let name = strings::skin_tone_name(tone.id());
            widget_info(&response, &|| {
                WidgetInfo::selected(Role::RadioButton, true, tone == current, name)
            });
            if response.clicked() {
                pick = Some(tone);
            }
            if response.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        tone_id,
                        EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            ..EventFilter::default()
                        },
                    );
                });
                let step = ui.input(|i| {
                    if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowDown) {
                        Some(1)
                    } else if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp) {
                        Some(count - 1)
                    } else {
                        None
                    }
                });
                if let Some(step) = step {
                    let next = (index + step) % count;
                    pick = SkinTone::ALL.get(next).copied();
                    ui.memory_mut(|m| m.request_focus(id.with(("tone", next))));
                }
            }
            let corner = CornerRadius::from(theme.tokens.radius_sm);
            let painter = ui.painter();
            if tone == current {
                // `background: var(--ref-selected)`.
                painter.rect_filled(cell, corner, theme.selected());
            } else if response.hovered() {
                painter.rect_filled(cell, corner, theme.hover());
            }
            let hand = match tone.modifier() {
                Some(modifier) => format!("{TONE_HAND}{modifier}"),
                None => TONE_HAND.to_owned(),
            };
            art::paint_glyph(ui, cell.center(), &hand, &font, theme.text(), drawn_art);
            if focus_visible(&response) {
                paint_focus_inset(painter, cell, corner, theme);
            }
        }
        if let Some(tone) = pick {
            memory.tone = tone;
        }
    }
}

/// What the picker's parts report to [`EmojiPicker::show`].
#[derive(Default)]
struct Outcome {
    chosen: Option<EmojiEntry>,
    search_changed: bool,
}

/// How a cell draws: its art, and with the focus ring.
#[derive(Clone, Copy)]
struct CellLook {
    art: EmojiArt,
    ring: bool,
}

enum TabIcon {
    Glyph(String),
    Image(String),
}

/// One cell: its ground, focus ring (`ring`, on the active cell under keyboard focus) and emoji,
/// and its name; whether a click chose it.
fn paint_cell(
    ui: &Ui,
    theme: &Theme,
    response: &Response,
    entry: &EmojiEntry,
    tone: SkinTone,
    font: &FontId,
    look: CellLook,
) -> bool {
    let CellLook { art, ring } = look;
    let label = entry.label();
    widget_info(response, &|| WidgetInfo::labeled(Role::Row, true, &label));
    let rect = response.rect;
    let corner = CornerRadius::from(theme.tokens.radius_sm);
    let painter = ui.painter();
    if response.is_pointer_button_down_on() {
        painter.rect_filled(rect, corner, theme.pressed());
    } else if response.hovered() {
        painter.rect_filled(rect, corner, theme.hover());
    }
    if ring {
        paint_focus_inset(painter, rect, corner, theme);
    }
    match entry {
        EmojiEntry::Native(emoji) => {
            art::paint_glyph(
                ui,
                rect.center(),
                catalog::apply_skin_tone(emoji, tone),
                font,
                theme.text(),
                art,
            );
        }
        EmojiEntry::Custom(emoji) => {
            let image = egui::Image::new(emoji.src.clone());
            let size = vec2(IMAGE_SIZE, IMAGE_SIZE);
            // A custom image that fails to load gives way to its `:shortcode:`.
            if image.load_for_size(ui.ctx(), size).is_err() {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    format!(":{}:", emoji.shortcode),
                    theme.font(theme.tokens.font_size_xs, Weight::Regular),
                    theme.muted(),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0);
                let text = ui.fonts_mut(|fonts| fonts.layout_job(job));
                let at = Align2::CENTER_CENTER
                    .anchor_size(rect.center(), text.size())
                    .min;
                painter.galley(at, text, theme.muted());
            } else {
                image.paint_at(ui, Rect::from_center_size(rect.center(), size));
            }
        }
    }
    response.clicked()
}

/// Where an arrow key, Home, End or typed letters move the active emoji.
fn key_target(ui: &Ui, memory: &mut PickerMemory, entries: &[EmojiEntry]) -> Option<usize> {
    let at = memory.active;
    let last = entries.len().checked_sub(1)?;
    let (left, right, up, down, home, end) = ui.input(|i| {
        (
            i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowRight),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::Home),
            i.key_pressed(Key::End),
        )
    });
    if left {
        return at.checked_sub(1);
    }
    if right {
        return (at < last).then_some(at + 1);
    }
    if up {
        return at.checked_sub(COLUMNS);
    }
    if down {
        // Down from a row above a shorter last row lands on its last emoji.
        let row = at / COLUMNS;
        return (row < last / COLUMNS).then(|| (at + COLUMNS).min(last));
    }
    if home {
        return Some(0);
    }
    if end {
        return Some(last);
    }
    // Labels are built only on a pass with typed text.
    if !ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_)))) {
        return None;
    }
    let labels: Vec<String> = entries.iter().map(EmojiEntry::label).collect();
    memory
        .typeahead
        .step(
            ui,
            TYPEAHEAD_PAUSE,
            TypeaheadFold::Lowercase,
            at,
            labels.len(),
            |index| labels.get(index).map(String::as_str),
        )
        .filter(|&index| index != at)
}

/// The message that stands for the grid: no results for a search (RC-EMOJI-PICKER-2.1).
fn message(ui: &mut Ui, id: Id, theme: &Theme, text: &str) {
    let rect = Rect::from_min_max(ui.cursor().min, ui.max_rect().max);
    let response = ui.interact(rect, id.with("message"), Sense::hover());
    crate::common::live_region(ui, response.id, Role::Status, accesskit::Live::Polite);
    let text = text.to_owned();
    accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_label(text.clone());
    });
    let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
    let galley = ui.painter().layout_no_wrap(text, font, theme.muted());
    let at = Align2::CENTER_CENTER
        .anchor_size(rect.shrink(MESSAGE_PADDING).center(), galley.size())
        .min;
    ui.painter().galley(at, galley, theme.muted());
    ui.allocate_rect(rect, Sense::hover());
}

fn load_memory(ui: &Ui, id: Id) -> PickerMemory {
    let mut state: PickerMemory = memory::recall_settled(ui.ctx(), id).unwrap_or_default();
    let pass = ui.ctx().cumulative_pass_nr();
    if state.pass + 1 < pass {
        // It was away: a new picker, but for what the reader chose (RC-EMOJI-PICKER-3.2).
        state = PickerMemory {
            recent: state.recent,
            tone: state.tone,
            ..PickerMemory::default()
        };
    }
    state.pass = pass;
    if state.recent.is_empty()
        && let Some(recent) = memory::load_kept(ui.ctx(), id.with("recent"))
    {
        state.recent = recent;
    }
    state
}

fn store_memory(ui: &Ui, id: Id, state: PickerMemory, persist: bool) {
    if persist {
        memory::store_kept(ui.ctx(), id.with("recent"), state.recent.clone(), true);
    }
    // Anything else starts anew once the picker was away.
    let settled = state.recent.is_empty() && state.tone == SkinTone::default();
    memory::keep_settled(ui.ctx(), id, state, settled);
}
