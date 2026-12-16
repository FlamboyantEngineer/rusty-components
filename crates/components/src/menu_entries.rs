//! Menus given as data, as ui-components' `Menu` takes them through `items`: rows with an id,
//! separators, sections and submenus. Breadcrumbs, action rows and zoom presets list them.

use crate::{Glyph, Menu, MenuItem, Tone};

/// One entry of a menu given as data.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    /// A row the reader chooses.
    Item(MenuEntryItem),
    /// A line between groups.
    Separator,
    /// A header over the rows after it.
    Section(String),
    /// A row that opens more entries to its side.
    Submenu {
        /// The row's label.
        label: String,
        /// A glyph before the label.
        glyph: Option<Glyph>,
        /// The entries it opens.
        entries: Vec<MenuEntry>,
    },
}

impl MenuEntry {
    /// A row with `id` reading `label`.
    pub fn item(id: impl Into<String>, label: impl Into<String>) -> MenuEntryItem {
        MenuEntryItem {
            id: id.into(),
            label: label.into(),
            glyph: None,
            description: None,
            shortcut: None,
            tone: Tone::Neutral,
            enabled: true,
            url: None,
        }
    }

    /// A submenu row reading `label`.
    pub fn submenu(label: impl Into<String>, entries: Vec<MenuEntry>) -> Self {
        Self::Submenu {
            label: label.into(),
            glyph: None,
            entries,
        }
    }
}

/// A row of a menu given as data.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuEntryItem {
    /// What choosing it reports.
    pub id: String,
    /// What it reads.
    pub label: String,
    /// A glyph before the label.
    pub glyph: Option<Glyph>,
    /// A second, muted line.
    pub description: Option<String>,
    /// A keyboard shortcut at the end.
    pub shortcut: Option<String>,
    /// Its tone; danger for destructive commands.
    pub tone: Tone,
    /// Whether it can be chosen.
    pub enabled: bool,
    /// A link it opens when chosen.
    pub url: Option<String>,
}

impl MenuEntryItem {
    /// A glyph before the label.
    #[must_use]
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A second, muted line.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A keyboard shortcut at the end.
    #[must_use]
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Its tone.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Whether it can be chosen.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// A link it opens when chosen.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
}

impl From<MenuEntryItem> for MenuEntry {
    fn from(item: MenuEntryItem) -> Self {
        Self::Item(item)
    }
}

/// Draws `entries` into `menu`; returns the id of the row chosen this frame, after opening its
/// link.
pub(crate) fn show_entries(menu: &mut Menu<'_>, entries: &[MenuEntry]) -> Option<String> {
    show_entries_with_focus(menu, entries, false)
}

/// When a context menu opens, put keyboard focus on the first available command.
pub(crate) fn show_entries_with_focus(
    menu: &mut Menu<'_>,
    entries: &[MenuEntry],
    mut focus_first: bool,
) -> Option<String> {
    let mut chosen = None;
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => {
                let mut row = MenuItem::new(item.label.as_str())
                    .tone(item.tone)
                    .enabled(item.enabled);
                if let Some(glyph) = item.glyph {
                    row = row.glyph(glyph);
                }
                if let Some(description) = &item.description {
                    row = row.description(description.as_str());
                }
                if let Some(shortcut) = &item.shortcut {
                    row = row.shortcut(shortcut.as_str());
                }
                let response = menu.add(row);
                if focus_first && item.enabled {
                    response.request_focus();
                    focus_first = false;
                }
                if response.clicked() {
                    if let Some(url) = &item.url {
                        menu.ui().ctx().open_url(egui::OpenUrl::same_tab(url));
                    }
                    chosen = Some(item.id.clone());
                }
            }
            MenuEntry::Separator => menu.separator(),
            MenuEntry::Section(title) => menu.section(title.as_str()),
            MenuEntry::Submenu {
                label,
                glyph,
                entries,
            } => {
                let mut row = MenuItem::new(label.as_str());
                if let Some(glyph) = glyph {
                    row = row.glyph(*glyph);
                }
                let (response, inner) = menu.submenu(row, |menu| show_entries(menu, entries));
                if focus_first {
                    response.request_focus();
                    focus_first = false;
                }
                if let Some(Some(id)) = inner {
                    chosen = Some(id);
                }
            }
        }
    }
    chosen
}
