//! A grid for choosing a character, such as a symbol to insert into text: a search, headed
//! sections with the recently chosen characters first, and a preview (ui-components
//! `CharacterGrid`; specs/CHARACTER-GRID.md).

use std::borrow::Cow;

use egui::{
    Align2, Color32, CornerRadius, EventFilter, FontFamily, FontId, Frame, Id, IdSalt, Key, Margin,
    Rect, Response, ScrollArea, Sense, Stroke, Ui, WidgetInfo,
    accesskit::{self, Role},
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::{focus_visible, paint_focus_inset};
use crate::text_match::{MatchOptions, split_match_terms, text_matches_terms};
use crate::{SearchField, strings};

/// A character a grid offers (`CharacterGridCharacter`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GridCharacter {
    /// The character, or a short sequence, chosen from its cell. Unique within its category.
    pub char: String,
    /// Its name: the cell's accessible name and the text a search matches.
    pub name: String,
}

impl GridCharacter {
    /// A character and its name.
    pub fn new(char: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            char: char.into(),
            name: name.into(),
        }
    }
}

/// A titled set of characters, shown as one section of the grid (`CharacterGridCategory`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CharacterCategory {
    /// Unique among the categories.
    pub id: String,
    /// The section's heading.
    pub label: String,
    /// The characters, in order.
    pub characters: Vec<GridCharacter>,
}

impl CharacterCategory {
    /// A category of `characters` headed `label`.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        characters: impl IntoIterator<Item = GridCharacter>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            characters: characters.into_iter().collect(),
        }
    }
}

/// How many characters a search shows at most (RC-CHARACTER-GRID-2.1).
pub const CHARACTER_SEARCH_LIMIT: usize = 60;
/// How many recent characters a grid keeps (RC-CHARACTER-GRID-2.2).
pub const RECENT_CHARACTER_LIMIT: usize = 16;

/// The code points of `char` in Unicode notation, such as `U+00A9`, separated by spaces.
pub fn format_code_points(char: &str) -> String {
    char.chars()
        .map(|point| format!("U+{:04X}", u32::from(point)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// How the character is typed or written as a code: `Alt+0169` for one code point up to U+00FF,
/// else its code points in Unicode notation (RC-CHARACTER-GRID-1.6).
pub fn format_character_code(char: &str) -> String {
    let mut points = char.chars();
    match (points.next(), points.next()) {
        (Some(point), None) if u32::from(point) <= 0xff => {
            format!("Alt+0{:03}", u32::from(point))
        }
        _ => format_code_points(char),
    }
}

/// The code point a query names (`U+00B0`, `u+b0`, `ub0`), if it names one.
fn query_code_point(query: &str) -> Option<u32> {
    let rest = query.strip_prefix(['u', 'U'])?;
    let hex = rest.strip_prefix('+').unwrap_or(rest);
    if hex.is_empty() || hex.len() > 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// The categories holding the characters that match `query`, each with only its matches;
/// categories without a match are left out, and a blank query keeps every category whole. A
/// character matches when its name holds every word of the query (ignoring case and accents),
/// when the query is the character itself, or when it is its code point (RC-CHARACTER-GRID-2.1).
pub fn filter_character_categories(
    categories: &[CharacterCategory],
    query: &str,
) -> Vec<CharacterCategory> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return categories.to_vec();
    }
    let options = MatchOptions {
        ignore_accents: true,
        ..MatchOptions::default()
    };
    let code_point = query_code_point(trimmed);
    let terms = split_match_terms(trimmed, options);
    let matches = |character: &GridCharacter| {
        if character.char == trimmed {
            return true;
        }
        let mut points = character.char.chars();
        if let (Some(point), None, Some(code)) = (points.next(), points.next(), code_point)
            && u32::from(point) == code
        {
            return true;
        }
        !terms.is_empty() && text_matches_terms(&character.name, &terms, options)
    };
    categories
        .iter()
        .filter_map(|category| {
            let characters: Vec<GridCharacter> = category
                .characters
                .iter()
                .filter(|c| matches(c))
                .cloned()
                .collect();
            (!characters.is_empty()).then(|| CharacterCategory {
                characters,
                ..category.clone()
            })
        })
        .collect()
}

/// The recent list after choosing `char`: it first, then the earlier ones the categories still
/// offer, without duplicates, at most [`RECENT_CHARACTER_LIMIT`].
pub fn record_recent_character(
    recent: &[String],
    char: &str,
    categories: &[CharacterCategory],
) -> Vec<String> {
    let mut next = vec![char.to_owned()];
    for stored in recent {
        if next.len() == RECENT_CHARACTER_LIMIT {
            break;
        }
        if !next.contains(stored) && find_character(categories, stored).is_some() {
            next.push(stored.clone());
        }
    }
    next
}

fn find_character<'c>(
    categories: &'c [CharacterCategory],
    char: &str,
) -> Option<&'c GridCharacter> {
    categories
        .iter()
        .flat_map(|category| &category.characters)
        .find(|character| character.char == char)
}

/// The recent characters the categories offer, each once at its first place, at most
/// [`RECENT_CHARACTER_LIMIT`].
fn recent_characters(recent: &[String], categories: &[CharacterCategory]) -> Vec<GridCharacter> {
    let mut shown: Vec<GridCharacter> = Vec::new();
    for char in recent {
        if shown.len() == RECENT_CHARACTER_LIMIT {
            break;
        }
        if shown.iter().any(|c| &c.char == char) {
            continue;
        }
        if let Some(character) = find_character(categories, char) {
            shown.push(character.clone());
        }
    }
    shown
}

/// A headed run of the grid: borrowed from the caller's categories where it can be.
type Section<'c> = (Cow<'c, str>, Cow<'c, [GridCharacter]>);

/// What a grid keeps between frames.
#[derive(Clone, Debug, Default)]
struct GridMemory {
    query: String,
    /// The character last hovered or focused.
    preview: Option<String>,
    /// The grid's own recent list, when the owner holds none.
    recent: Vec<String>,
    /// Typed letters that move focus to a name, and when the last one came.
    typed: String,
    typed_at: f64,
    /// A cell that focus moved to by key, to scroll into view when drawn.
    reveal: Option<Id>,
    focused_once: bool,
}

/// A cell's place in the grid: its section and index, and its visual row and column.
#[derive(Clone, Copy, Debug)]
struct Place {
    section: usize,
    index: usize,
    row: usize,
    column: usize,
}

/// What [`CharacterGrid::show`] reports.
#[derive(Debug)]
pub struct CharacterGridResponse {
    /// The whole grid.
    pub response: Response,
    /// The character chosen this frame (`onSelect`), by a click, Enter on a cell or Enter in the
    /// search.
    pub chosen: Option<GridCharacter>,
}

/// `--ref-character-grid-cell: 34px`
const CELL_HEIGHT: f32 = 34.0;
/// `--ref-character-grid-heading: 24px`
const HEADING_HEIGHT: f32 = 24.0;
/// `.ui-character-grid__section { gap: 2px }`
const CELL_GAP: f32 = 2.0;
/// `.ui-character-grid__section { margin-bottom: 6px }`
const SECTION_GAP: f32 = 6.0;
/// `.ui-character-grid { width: 300px }`
const GRID_WIDTH: f32 = 300.0;
/// `.ui-character-grid { padding: 8px; gap: 6px }`
const GRID_PADDING: i8 = 8;
const PART_GAP: f32 = 6.0;
/// `.ui-character-grid__preview { grid-template-columns: 32px 1fr; column-gap: 8px;
/// min-height: 36px; padding-top: 6px }`
const PREVIEW_CHAR_WIDTH: f32 = 32.0;
const PREVIEW_GAP: f32 = 8.0;
const PREVIEW_HEIGHT: f32 = 36.0;
const PREVIEW_PADDING_TOP: f32 = 6.0;
/// `.ui-character-grid__message { padding: 16px }`
const MESSAGE_PADDING: f32 = 16.0;
/// `grid-template-columns: repeat(8, minmax(0, 1fr))`
const DEFAULT_COLUMNS: usize = 8;
/// React Aria's typeahead forgets typed letters after a second.
const TYPEAHEAD_TIMEOUT: f64 = 1.0;

/// Chooses a character from the caller's categories: a search field, one grid of headed
/// sections with the recently chosen characters first, and a preview naming the character under
/// the pointer or focus (`CharacterGrid`; RC-CHARACTER-GRID-1, RC-CHARACTER-GRID-2).
#[must_use = "show it with `grid.show(ui)`"]
pub struct CharacterGrid<'a> {
    id_salt: IdSalt,
    categories: &'a [CharacterCategory],
    label: Option<String>,
    recent: Option<&'a mut Vec<String>>,
    persist: bool,
    columns: usize,
    font_family: Option<FontFamily>,
    color: Option<Color32>,
    framed: bool,
    auto_focus: bool,
}

impl<'a> CharacterGrid<'a> {
    /// A grid of `categories`, its state kept under `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        categories: &'a [CharacterCategory],
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            categories,
            label: None,
            recent: None,
            persist: false,
            columns: DEFAULT_COLUMNS,
            font_family: None,
            color: None,
            framed: true,
            auto_focus: false,
        }
    }

    /// Names the grid instead of "Special characters" (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The owner's recent characters, most recent first (`recentCharacters`); a choice updates
    /// it. Without it the grid keeps its own list.
    pub fn recent(mut self, recent: &'a mut Vec<String>) -> Self {
        self.recent = Some(recent);
        self
    }

    /// Keeps the grid's own recent list across runs in egui's persisted memory (`persistKey`;
    /// needs the `persistence` feature, else the list lasts as long as the app).
    pub fn persist(mut self, persist: bool) -> Self {
        self.persist = persist;
        self
    }

    /// Cells to a row; 8 by default (`columns`).
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns.max(1);
        self
    }

    /// The family the cells and the preview show the characters in (`fontFamily`,
    /// `fontWeight`), so they look as they will at the caret.
    pub fn font_family(mut self, family: FontFamily) -> Self {
        self.font_family = Some(family);
        self
    }

    /// The characters' color (`color`).
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// Draws no border, padding or ground, for a grid inside a popover or menu panel.
    pub fn framed(mut self, framed: bool) -> Self {
        self.framed = framed;
        self
    }

    /// Focuses the search field when the grid first shows (`autoFocus`).
    pub fn auto_focus(mut self, auto_focus: bool) -> Self {
        self.auto_focus = auto_focus;
        self
    }

    /// Draws the grid.
    pub fn show(mut self, ui: &mut Ui) -> CharacterGridResponse {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory = load_memory(ui, id);
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::CHARACTER_GRID.to_owned());
        let frame = if self.framed {
            // `border: 1px solid var(--ref-border); border-radius: var(--ref-radius);
            // background: var(--ref-raised)`.
            Frame::new()
                .inner_margin(Margin::same(GRID_PADDING))
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(theme.tokens.radius)
                .fill(theme.raised())
        } else {
            Frame::new()
        };
        let width = if self.framed {
            GRID_WIDTH - 2.0 * f32::from(GRID_PADDING) - 2.0
        } else {
            GRID_WIDTH
        }
        .min(ui.available_width());
        let mut chosen = None;
        let inner = frame.show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = PART_GAP;
            chosen = self.contents(ui, id, &theme, &mut memory, &label);
        });
        let response = inner.response;
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Group);
            node.set_label(label.clone());
        });
        if let Some(character) = &chosen {
            let recent = self.recent.as_deref().unwrap_or(&memory.recent);
            let next = record_recent_character(recent, &character.char, self.categories);
            match self.recent.as_deref_mut() {
                Some(owned) => *owned = next,
                None => memory.recent = next,
            }
        }
        store_memory(ui, id, memory, self.persist);
        let mut response = response;
        if chosen.is_some() {
            response.mark_changed();
        }
        CharacterGridResponse { response, chosen }
    }

    /// The search, the grid or its message, and the preview; returns the chosen character.
    fn contents(
        &self,
        ui: &mut Ui,
        id: Id,
        theme: &Theme,
        memory: &mut GridMemory,
        label: &str,
    ) -> Option<GridCharacter> {
        let before = memory.query.clone();
        let search = SearchField::new(strings::SEARCH_CHARACTERS, &mut memory.query)
            .id_salt(id.with("search"))
            .width(ui.available_width())
            .show(ui);
        if self.auto_focus && !memory.focused_once {
            search.response.request_focus();
        }
        memory.focused_once = true;
        if memory.query != before {
            memory.preview = None;
        }
        let searching = !memory.query.trim().is_empty();
        let sections = self.sections(memory, searching);
        let first = sections
            .iter()
            .find_map(|(_, chars)| chars.first().cloned());
        let mut chosen = None;
        if search.submitted.is_some() {
            chosen.clone_from(&first);
        }
        let down = search.response.has_focus() && ui.input(|i| i.key_pressed(Key::ArrowDown));
        if sections.is_empty() {
            Self::message(ui, id);
        } else {
            let picked = self.grid(ui, id, theme, memory, label, &sections, down);
            chosen = chosen.or(picked);
        }
        let previewed = memory
            .preview
            .as_ref()
            .and_then(|char| {
                sections
                    .iter()
                    .flat_map(|(_, chars)| chars.iter())
                    .find(|c| &c.char == char)
                    .cloned()
            })
            .or(first);
        if let Some(character) = previewed {
            self.preview(ui, theme, &character);
        }
        chosen
    }

    /// The sections shown: the recent characters, then every category, or a search's matches.
    fn sections(&self, memory: &GridMemory, searching: bool) -> Vec<Section<'a>> {
        if searching {
            let mut left = CHARACTER_SEARCH_LIMIT;
            return filter_character_categories(self.categories, &memory.query)
                .into_iter()
                .filter_map(|category| {
                    let take = category.characters.len().min(left);
                    left -= take;
                    (take > 0).then(|| {
                        let mut characters = category.characters;
                        characters.truncate(take);
                        (Cow::Owned(category.label), Cow::Owned(characters))
                    })
                })
                .collect();
        }
        let recent = recent_characters(
            self.recent.as_deref().unwrap_or(&memory.recent),
            self.categories,
        );
        let mut sections = Vec::with_capacity(self.categories.len() + 1);
        if !recent.is_empty() {
            sections.push((
                Cow::Borrowed(strings::RECENT_CHARACTERS),
                Cow::Owned(recent),
            ));
        }
        sections.extend(
            self.categories
                .iter()
                .filter(|category| !category.characters.is_empty())
                .map(|category| {
                    (
                        Cow::Borrowed(category.label.as_str()),
                        Cow::Borrowed(category.characters.as_slice()),
                    )
                }),
        );
        sections
    }

    /// The message that stands for the grid when a search matches nothing.
    fn message(ui: &mut Ui, id: Id) {
        let theme = Theme::of(ui);
        let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
        let galley =
            ui.painter()
                .layout_no_wrap(strings::NO_RESULTS.to_owned(), font, theme.muted());
        let height = galley.size().y + 2.0 * MESSAGE_PADDING;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let message = ui.interact(rect, id.with("message"), Sense::hover());
        crate::common::live_region(ui, message.id, Role::Status, accesskit::Live::Polite);
        ui.ctx()
            .accesskit_node_builder(message.id, |node| node.set_label(strings::NO_RESULTS));
        let at = Align2::CENTER_CENTER
            .anchor_size(rect.center(), galley.size())
            .min;
        ui.painter().galley(at, galley, theme.muted());
    }

    /// The scrolling grid of headed sections; returns the character a click or Enter chose.
    #[allow(clippy::too_many_arguments)] // the grid draws from the shared frame state
    fn grid(
        &self,
        ui: &mut Ui,
        id: Id,
        theme: &Theme,
        memory: &mut GridMemory,
        label: &str,
        sections: &[Section<'_>],
        focus_first: bool,
    ) -> Option<GridCharacter> {
        let columns = self.columns;
        let cell_id = |section: usize, index: usize| id.with(("cell", section, index));
        let mut places = Vec::new();
        let mut row = 0;
        for (section, (_, chars)) in sections.iter().enumerate() {
            for index in 0..chars.len() {
                places.push(Place {
                    section,
                    index,
                    row: row + index / columns,
                    column: index % columns,
                });
            }
            row += chars.len().div_ceil(columns);
        }
        let focus = ui.memory(egui::Memory::focused);
        let focused = places
            .iter()
            .position(|p| focus == Some(cell_id(p.section, p.index)));
        // One tab stop: the focused cell, else the first.
        let stop = focused.unwrap_or(0);
        if focus_first && let Some(place) = places.first() {
            let target = cell_id(place.section, place.index);
            ui.memory_mut(|m| m.request_focus(target));
            memory.reveal = Some(target);
        }
        let mut chosen = None;
        let mut move_to = None;
        if let Some(at) = focused {
            move_to = Self::key_target(ui, memory, &places, sections, at);
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                let place = places[at];
                chosen = Some(sections[place.section].1[place.index].clone());
            }
        }
        // `max-height: calc(heading + 6 × (cell + 2px))`.
        let max_height = HEADING_HEIGHT + 6.0 * (CELL_HEIGHT + CELL_GAP);
        let width = ui.available_width();
        let grid_id = id.with("grid");
        let output = ScrollArea::vertical()
            .id_salt(grid_id)
            .max_height(max_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                let cell_width =
                    (ui.available_width() - CELL_GAP * (columns as f32 - 1.0)) / columns as f32;
                let mut flat = 0;
                for (section, (heading, chars)) in sections.iter().enumerate() {
                    Self::heading(ui, id.with(("heading", section)), theme, heading);
                    let rows = chars.len().div_ceil(columns);
                    let height = rows as f32 * (CELL_HEIGHT + CELL_GAP) - CELL_GAP;
                    let (area, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
                    for (index, character) in chars.iter().enumerate() {
                        let cell = Rect::from_min_size(
                            pos2(
                                area.min.x + (index % columns) as f32 * (cell_width + CELL_GAP),
                                area.min.y + (index / columns) as f32 * (CELL_HEIGHT + CELL_GAP),
                            ),
                            vec2(cell_width, CELL_HEIGHT),
                        );
                        let this = cell_id(section, index);
                        let sense = if flat == stop {
                            Sense::click()
                        } else {
                            Sense::CLICK
                        };
                        let response = ui.interact(cell, this, sense);
                        if self.cell(ui, theme, &response, character, memory) {
                            chosen = Some(character.clone());
                        }
                        if memory.reveal == Some(this) {
                            ui.scroll_to_rect(cell, None);
                            memory.reveal = None;
                        }
                        flat += 1;
                    }
                    ui.add_space(SECTION_GAP);
                }
            });
        let grid = ui.interact(output.inner_rect, grid_id, Sense::hover());
        let name = label.to_owned();
        ui.ctx().accesskit_node_builder(grid.id, |node| {
            node.set_role(Role::Grid);
            node.set_label(name);
        });
        if let Some(target) = move_to {
            let place = places[target];
            let next = cell_id(place.section, place.index);
            ui.memory_mut(|m| m.request_focus(next));
            memory.reveal = Some(next);
            memory.preview = Some(sections[place.section].1[place.index].char.clone());
        }
        chosen
    }

    /// Where an arrow key, Home, End or typed letters move focus from cell `at`.
    fn key_target(
        ui: &Ui,
        memory: &mut GridMemory,
        places: &[Place],
        sections: &[Section<'_>],
        at: usize,
    ) -> Option<usize> {
        let place = places[at];
        let (left, right, up, down, home, end, now, typed) = ui.input(|i| {
            let typed: String = i
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::End),
                i.time,
                typed,
            )
        });
        let row_target = |row: usize| {
            let in_row: Vec<usize> = (0..places.len())
                .filter(|&p| places[p].row == row)
                .collect();
            in_row
                .iter()
                .copied()
                .find(|&p| places[p].column == place.column)
                .or_else(|| in_row.last().copied())
        };
        if left {
            return at.checked_sub(1);
        }
        if right {
            return (at + 1 < places.len()).then_some(at + 1);
        }
        if up {
            return place.row.checked_sub(1).and_then(row_target);
        }
        if down {
            return row_target(place.row + 1);
        }
        if home {
            return Some(0);
        }
        if end {
            return places.len().checked_sub(1);
        }
        if typed.trim().is_empty() {
            return None;
        }
        if now - memory.typed_at > TYPEAHEAD_TIMEOUT {
            memory.typed.clear();
        }
        memory.typed.push_str(&typed.to_lowercase());
        memory.typed_at = now;
        let starts = |p: usize| {
            let place = places[p];
            sections[place.section].1[place.index]
                .name
                .to_lowercase()
                .starts_with(&memory.typed)
        };
        // From the focused cell on, wrapping, so the same letter steps through the names.
        let from = if memory.typed.chars().count() == 1 {
            at + 1
        } else {
            at
        };
        (from..places.len())
            .chain(0..from)
            .find(|&p| starts(p))
            .filter(|&p| p != at)
    }

    /// A section's heading row: sm, strong and muted (`.ui-character-grid__heading`).
    fn heading(ui: &mut Ui, id: Id, theme: &Theme, heading: &str) {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), HEADING_HEIGHT), Sense::hover());
        let response = ui.interact(rect, id, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::RowHeader, true, heading));
        // `padding: 4px 0 2px`.
        let font = theme.font(theme.tokens.font_size_sm, Weight::Strong);
        let text_rect = Rect::from_min_max(rect.min + vec2(0.0, 4.0), rect.max - vec2(0.0, 2.0));
        ui.painter().text(
            text_rect.left_center(),
            Align2::LEFT_CENTER,
            heading,
            font,
            theme.muted(),
        );
    }

    /// One cell: its ground, focus ring and character, its name and its tooltip; whether a
    /// click chose it.
    fn cell(
        &self,
        ui: &Ui,
        theme: &Theme,
        response: &Response,
        character: &GridCharacter,
        memory: &mut GridMemory,
    ) -> bool {
        response.widget_info(|| WidgetInfo::labeled(Role::Row, true, &character.name));
        if response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    response.id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..EventFilter::default()
                    },
                );
            });
        }
        if response.hovered() || response.gained_focus() {
            memory.preview = Some(character.char.clone());
        }
        let rect = response.rect;
        let corner = CornerRadius::from(theme.tokens.radius_sm);
        let painter = ui.painter();
        if response.is_pointer_button_down_on() {
            painter.rect_filled(rect, corner, theme.pressed());
        } else if response.hovered() {
            painter.rect_filled(rect, corner, theme.hover());
        }
        if focus_visible(response) {
            paint_focus_inset(painter, rect, corner, theme);
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            &character.char,
            self.character_font(theme, theme.tokens.font_size_xl),
            self.color.unwrap_or_else(|| theme.text()),
        );
        let tip = format!(
            "{} {}",
            character.char,
            format_character_code(&character.char)
        );
        let response = response.clone().on_hover_text(tip);
        if response.clicked() {
            ui.memory_mut(|m| m.request_focus(response.id));
            return true;
        }
        false
    }

    fn character_font(&self, theme: &Theme, size: f32) -> FontId {
        match &self.font_family {
            Some(family) => FontId::new(size, family.clone()),
            None => theme.font(size, Weight::Regular),
        }
    }

    /// The preview of the hovered or focused character, hidden from assistive technology.
    fn preview(&self, ui: &mut Ui, theme: &Theme, character: &GridCharacter) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(
            vec2(width, PREVIEW_HEIGHT + PREVIEW_PADDING_TOP),
            Sense::hover(),
        );
        let painter = ui.painter();
        // `border-top: 1px solid var(--ref-border)`.
        painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, theme.border()));
        let body = Rect::from_min_max(rect.min + vec2(0.0, PREVIEW_PADDING_TOP), rect.max);
        let char_rect = Rect::from_min_size(body.min, vec2(PREVIEW_CHAR_WIDTH, body.height()));
        painter.text(
            char_rect.center(),
            Align2::CENTER_CENTER,
            &character.char,
            self.character_font(theme, theme.tokens.font_size_2xl),
            self.color.unwrap_or_else(|| theme.text()),
        );
        let text_left = char_rect.right() + PREVIEW_GAP;
        let name_font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let mut job = egui::text::LayoutJob::simple_singleline(
            character.name.clone(),
            name_font,
            theme.text(),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(body.right() - text_left);
        let name = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let code = painter.layout_no_wrap(
            format_code_points(&character.char),
            theme.mono(theme.tokens.font_size_xs),
            theme.muted(),
        );
        let total = name.size().y + code.size().y;
        let top = body.center().y - total / 2.0;
        let name_height = name.size().y;
        painter.galley(pos2(text_left, top), name, theme.text());
        painter.galley(pos2(text_left, top + name_height), code, theme.muted());
    }
}

fn load_memory(ui: &Ui, id: Id) -> GridMemory {
    ui.ctx().memory_mut(|m| {
        let memory = m.data.get_temp::<GridMemory>(id).unwrap_or_default();
        #[cfg(feature = "persistence")]
        let memory = match m.data.get_persisted::<Vec<String>>(id.with("recent")) {
            Some(recent) if memory.recent.is_empty() => GridMemory { recent, ..memory },
            _ => memory,
        };
        memory
    })
}

fn store_memory(ui: &Ui, id: Id, memory: GridMemory, persist: bool) {
    ui.ctx().memory_mut(|m| {
        #[cfg(feature = "persistence")]
        if persist {
            m.data
                .insert_persisted(id.with("recent"), memory.recent.clone());
        }
        let _ = persist;
        m.data.insert_temp(id, memory);
    });
}
