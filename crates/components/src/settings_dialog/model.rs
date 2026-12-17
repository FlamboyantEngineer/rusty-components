//! The settings tree as data: sections, their settings, and what a query finds in them
//! (RC-SETTINGS-DIALOG-1, 2).

use std::collections::BTreeSet;

use crate::{Glyph, MatchOptions, split_match_terms, text_matches_terms};

/// One setting: the label and description of its row, the words it is found by, and the id the
/// host's control callback tells it apart by (`SettingsItem`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsItem {
    /// The id, unique in the tree.
    pub id: String,
    /// The row's label.
    pub label: String,
    /// Muted text under the label.
    pub description: Option<String>,
    /// More words a search finds the setting by.
    pub keywords: Vec<String>,
    /// The name of the group the setting sits in on its page.
    pub group: Option<String>,
    /// The control takes the row's whole width, under the label (RC-SETTINGS-DIALOG-1.3).
    pub wide: bool,
}

impl SettingsItem {
    /// A setting `id` labelled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    /// Muted text under the label.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// More words a search finds the setting by.
    #[must_use]
    pub fn keywords(mut self, keywords: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    /// The group the setting sits in on its page.
    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Puts the control under the label, across the row.
    #[must_use]
    pub fn wide(mut self, wide: bool) -> Self {
        self.wide = wide;
        self
    }

    /// The words besides the label and path that a search matches: description and keywords.
    pub(crate) fn words(&self) -> impl Iterator<Item = &str> {
        self.description
            .iter()
            .map(String::as_str)
            .chain(self.keywords.iter().map(String::as_str))
            .filter(|word| !word.is_empty())
    }
}

/// One section of the tree: a row with an optional icon, and the page of its settings
/// (`SettingsSection`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsSection {
    /// The id, unique in the tree.
    pub id: String,
    /// The tree row's label and the page's title.
    pub label: String,
    /// A glyph before the label in the tree.
    pub icon: Option<Glyph>,
    /// A top-level section's category heading in the tree.
    pub category: Option<String>,
    /// Muted text under the page's title.
    pub description: Option<String>,
    /// The settings of the page.
    pub settings: Vec<SettingsItem>,
    /// Nested sections.
    pub children: Vec<SettingsSection>,
    /// The host draws the page itself (RC-SETTINGS-DIALOG-1.4).
    pub custom_page: bool,
}

impl SettingsSection {
    /// A section `id` labelled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }

    /// A glyph before the label in the tree.
    #[must_use]
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The category heading a top-level section sits under in the tree.
    #[must_use]
    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    /// Muted text under the page's title.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The settings of the page.
    #[must_use]
    pub fn settings(mut self, settings: Vec<SettingsItem>) -> Self {
        self.settings = settings;
        self
    }

    /// Nested sections.
    #[must_use]
    pub fn children(mut self, children: Vec<SettingsSection>) -> Self {
        self.children = children;
        self
    }

    /// Lets the host draw the page through `SettingsView::show_with_pages`.
    #[must_use]
    pub fn custom_page(mut self, custom: bool) -> Self {
        self.custom_page = custom;
        self
    }

    /// Whether the section shows a page of its own.
    pub fn has_page(&self) -> bool {
        self.custom_page || !self.settings.is_empty()
    }

    /// The section itself when it has a page, else its first descendant that has one.
    pub(crate) fn page_section(&self) -> Option<&Self> {
        if self.has_page() {
            return Some(self);
        }
        self.children.iter().find_map(Self::page_section)
    }
}

/// The first section with a page, in tree order.
pub(crate) fn first_page_section(sections: &[SettingsSection]) -> Option<&SettingsSection> {
    sections.iter().find_map(SettingsSection::page_section)
}

/// The sections from the top level down to the one with `id`, or an empty list.
pub(crate) fn section_path<'s>(
    sections: &'s [SettingsSection],
    id: &str,
) -> Vec<&'s SettingsSection> {
    for section in sections {
        if section.id == id {
            return vec![section];
        }
        let below = section_path(&section.children, id);
        if !below.is_empty() {
            let mut path = vec![section];
            path.extend(below);
            return path;
        }
    }
    Vec::new()
}

/// The ids of every section that has children.
pub(crate) fn branch_ids(sections: &[SettingsSection]) -> Vec<String> {
    let mut ids = Vec::new();
    for section in sections {
        if !section.children.is_empty() {
            ids.push(section.id.clone());
            ids.extend(branch_ids(&section.children));
        }
    }
    ids
}

/// The tree cut down to the sections in `keep` and the branches above them.
pub(crate) fn prune_sections(
    sections: &[SettingsSection],
    keep: &BTreeSet<String>,
) -> Vec<SettingsSection> {
    sections
        .iter()
        .filter_map(|section| {
            let children = prune_sections(&section.children, keep);
            (keep.contains(&section.id) || !children.is_empty()).then(|| SettingsSection {
                children,
                ..section.clone()
            })
        })
        .collect()
}

/// A page's settings by group: the ungrouped ones first, then each group in first-seen order.
pub(crate) fn group_page_settings(
    settings: &[SettingsItem],
) -> Vec<(Option<&str>, Vec<&SettingsItem>)> {
    let mut groups: Vec<(Option<&str>, Vec<&SettingsItem>)> = vec![(None, Vec::new())];
    for setting in settings {
        let name = setting.group.as_deref();
        match groups.iter_mut().find(|(group, _)| *group == name) {
            Some((_, list)) => list.push(setting),
            None => groups.push((name, vec![setting])),
        }
    }
    groups.retain(|(_, list)| !list.is_empty());
    groups
}

/// The matches of one section and group, under a heading of the section's path and the group.
#[derive(Clone, Debug)]
pub struct SettingsResultGroup<'s> {
    /// The section the settings belong to.
    pub section: &'s SettingsSection,
    /// The labels from the top-level section down, then the group's name when it has one.
    pub heading: Vec<String>,
    /// The matching settings, in page order.
    pub settings: Vec<&'s SettingsItem>,
}

/// What a query found: the groups in tree order and the ids of the sections that hold them.
#[derive(Clone, Debug, Default)]
pub struct SettingsSearch<'s> {
    /// The groups of matches, in tree order.
    pub groups: Vec<SettingsResultGroup<'s>>,
    /// The ids of the sections holding a match.
    pub section_ids: BTreeSet<String>,
}

/// Finds the settings whose section path, group, label, description and keywords hold every
/// term of `query`; a blank query finds nothing (RC-SETTINGS-DIALOG-2.1).
pub fn search_settings<'s>(sections: &'s [SettingsSection], query: &str) -> SettingsSearch<'s> {
    let terms = split_match_terms(query, MatchOptions::default());
    let mut search = SettingsSearch::default();
    if !terms.is_empty() {
        for section in sections {
            search_section(section, &[], &terms, &mut search.groups);
        }
    }
    search.section_ids = search
        .groups
        .iter()
        .map(|group| group.section.id.clone())
        .collect();
    search
}

fn search_section<'s>(
    section: &'s SettingsSection,
    parents: &[String],
    terms: &[String],
    found: &mut Vec<SettingsResultGroup<'s>>,
) {
    let mut path = parents.to_vec();
    path.push(section.label.clone());
    for (name, settings) in group_page_settings(&section.settings) {
        let mut heading = path.clone();
        heading.extend(name.map(str::to_owned));
        let matches: Vec<&SettingsItem> = settings
            .into_iter()
            .filter(|setting| {
                let text = heading
                    .iter()
                    .map(String::as_str)
                    .chain([setting.label.as_str()])
                    .chain(setting.words())
                    .collect::<Vec<_>>()
                    .join(" ");
                text_matches_terms(&text, terms, MatchOptions::default())
            })
            .collect();
        if !matches.is_empty() {
            found.push(SettingsResultGroup {
                section,
                heading,
                settings: matches,
            });
        }
    }
    for child in &section.children {
        search_section(child, &path, terms, found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Vec<SettingsSection> {
        vec![
            SettingsSection::new("network", "Network").settings(vec![
                SettingsItem::new("wifi", "Wi-Fi").keywords(["wireless"]),
                SettingsItem::new("bluetooth", "Bluetooth").group("Radios"),
            ]),
            SettingsSection::new("device", "Device").children(vec![
                SettingsSection::new("display", "Display").settings(vec![
                    SettingsItem::new("motion", "Reduce motion").description("Fewer animations"),
                ]),
            ]),
        ]
    }

    // RC-SETTINGS-DIALOG-2.1: every term must appear in the path, group, label, description or
    // keywords; a blank query finds nothing.
    #[test]
    fn search_matches_every_term_across_the_path_and_words() {
        let sections = tree();
        assert_eq!(search_settings(&sections, "  ").groups.len(), 0);
        let found = search_settings(&sections, "device animations");
        assert_eq!(found.groups.len(), 1);
        assert_eq!(found.groups[0].heading, ["Device", "Display"]);
        assert_eq!(found.groups[0].settings[0].id, "motion");
        let radios = search_settings(&sections, "radios");
        assert_eq!(radios.groups[0].heading, ["Network", "Radios"]);
        assert_eq!(
            search_settings(&sections, "wireless").groups[0].settings[0].id,
            "wifi"
        );
        assert!(
            search_settings(&sections, "wireless display")
                .groups
                .is_empty()
        );
    }

    // RC-SETTINGS-DIALOG-1.2, 2.2: a section without a page stands for its first descendant;
    // pruning keeps the branches above the matches.
    #[test]
    fn pages_and_pruning_follow_the_tree() {
        let sections = tree();
        assert_eq!(
            sections[1].page_section().map(|s| s.id.as_str()),
            Some("display")
        );
        assert_eq!(
            first_page_section(&sections).map(|s| s.id.as_str()),
            Some("network")
        );
        let keep = BTreeSet::from(["display".to_owned()]);
        let pruned = prune_sections(&sections, &keep);
        assert_eq!(pruned.len(), 1);
        assert_eq!(pruned[0].children[0].id, "display");
        assert_eq!(branch_ids(&sections), ["device"]);
        let path: Vec<_> = section_path(&sections, "display")
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(path, ["device", "display"]);
    }

    // RC-SETTINGS-DIALOG-1.3: ungrouped settings first, then groups in first-seen order.
    #[test]
    fn groups_keep_first_seen_order() {
        let settings = vec![
            SettingsItem::new("a", "A").group("Two"),
            SettingsItem::new("b", "B"),
            SettingsItem::new("c", "C").group("One"),
            SettingsItem::new("d", "D").group("Two"),
        ];
        let groups = group_page_settings(&settings);
        let names: Vec<_> = groups.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, [None, Some("Two"), Some("One")]);
        assert_eq!(groups[1].1.len(), 2);
    }
}
