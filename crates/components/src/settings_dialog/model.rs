//! The settings tree as data: sections, their settings, and what a query finds in them
//! (RC-SETTINGS-DIALOG-1, 2).

use std::{
    collections::BTreeSet,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    sync::Arc,
};

use crate::{Glyph, MatchOptions, common::setters, split_match_terms, text_match::term_marker};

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

    setters! {
        /// The group the setting sits in on its page.
        #[must_use]
        group(group: impl Into<String>) = Some(group.into());
        /// Puts the control under the label, across the row.
        #[must_use]
        wide(wide: bool) = wide;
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

    setters! {
        /// A glyph before the label in the tree.
        #[must_use]
        icon(icon: Glyph) = Some(icon);
        /// The category heading a top-level section sits under in the tree.
        #[must_use]
        category(category: impl Into<String>) = Some(category.into());
        /// Muted text under the page's title.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// The settings of the page.
        #[must_use]
        settings(settings: Vec<SettingsItem>) = settings;
        /// Nested sections.
        #[must_use]
        children(children: Vec<SettingsSection>) = children;
        /// Lets the host draw the page through `SettingsView::show_with_pages`.
        #[must_use]
        custom_page(custom: bool) = custom;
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
    gather(sections, &setting_hits(sections, query))
}

/// Whether each setting answers a query, in tree order and each page in the order of its groups.
type Hits = Arc<[bool]>;

/// The answer to the last search, with a hash of the query and of the texts it read.
#[derive(Clone, Debug, Default)]
pub(super) struct LastSearch(Option<(u64, Hits)>);

impl LastSearch {
    /// [`search_settings`], reading the settings again only when the query or a text changed.
    pub(super) fn search<'s>(
        &mut self,
        sections: &'s [SettingsSection],
        query: &str,
    ) -> SettingsSearch<'s> {
        if query.trim().is_empty() {
            return SettingsSearch::default();
        }
        gather(sections, &self.hits(sections, query))
    }

    fn hits(&mut self, sections: &[SettingsSection], query: &str) -> Hits {
        let mut hasher = DefaultHasher::new();
        query.hash(&mut hasher);
        hash_texts(sections, &mut hasher);
        let key = hasher.finish();
        match &self.0 {
            Some((of, hits)) if *of == key => Arc::clone(hits),
            _ => {
                let hits = setting_hits(sections, query);
                self.0 = Some((key, Arc::clone(&hits)));
                hits
            }
        }
    }
}

/// Hashes everything a search reads.
fn hash_texts(sections: &[SettingsSection], hasher: &mut DefaultHasher) {
    sections.len().hash(hasher);
    for section in sections {
        section.label.hash(hasher);
        section.settings.len().hash(hasher);
        for setting in &section.settings {
            setting.label.hash(hasher);
            setting.description.hash(hasher);
            setting.keywords.hash(hasher);
            setting.group.hash(hasher);
        }
        hash_texts(&section.children, hasher);
    }
}

/// Which settings hold every term of `query`. A term holds no space, so it stands within one of a
/// setting's texts, and the texts are read one by one: a heading once for all settings under it.
fn setting_hits(sections: &[SettingsSection], query: &str) -> Hits {
    let terms = split_match_terms(query, MatchOptions::default());
    let mut hits = Vec::new();
    if !terms.is_empty() {
        let mark = term_marker(&terms, MatchOptions::default());
        mark_sections(sections, &vec![false; terms.len()], &mark, &mut hits);
    }
    hits.into()
}

/// Adds the answers of `sections`, whose path holds the terms `above`.
fn mark_sections(
    sections: &[SettingsSection],
    above: &[bool],
    mark: &dyn Fn(&str, &mut [bool]),
    hits: &mut Vec<bool>,
) {
    for section in sections {
        let mut path = above.to_vec();
        mark(&section.label, &mut path);
        for (name, settings) in group_page_settings(&section.settings) {
            let mut heading = path.clone();
            if let Some(name) = name {
                mark(name, &mut heading);
            }
            for setting in settings {
                let mut held = heading.clone();
                for text in std::iter::once(setting.label.as_str()).chain(setting.words()) {
                    mark(text, &mut held);
                }
                hits.push(held.iter().all(|held| *held));
            }
        }
        mark_sections(&section.children, &path, mark, hits);
    }
}

/// The groups of the settings that `hits` answers for.
fn gather<'s>(sections: &'s [SettingsSection], hits: &[bool]) -> SettingsSearch<'s> {
    let mut search = SettingsSearch::default();
    if hits.contains(&true) {
        gather_sections(sections, &[], &mut hits.iter().copied(), &mut search.groups);
    }
    search.section_ids = search
        .groups
        .iter()
        .map(|group| group.section.id.clone())
        .collect();
    search
}

fn gather_sections<'s>(
    sections: &'s [SettingsSection],
    parents: &[&'s str],
    hits: &mut dyn Iterator<Item = bool>,
    found: &mut Vec<SettingsResultGroup<'s>>,
) {
    for section in sections {
        let mut path = parents.to_vec();
        path.push(&section.label);
        for (name, mut settings) in group_page_settings(&section.settings) {
            settings.retain(|_| hits.next() == Some(true));
            if !settings.is_empty() {
                let heading = path.iter().copied().chain(name).map(str::to_owned);
                found.push(SettingsResultGroup {
                    section,
                    heading: heading.collect(),
                    settings,
                });
            }
        }
        gather_sections(&section.children, &path, hits, found);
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

    // RC-SETTINGS-DIALOG-2.1: a search that stands reads the settings once, until the query or a
    // text changes.
    #[test]
    fn a_standing_search_reads_the_settings_once() {
        let mut sections = tree();
        let mut last = LastSearch::default();
        let first = last.hits(&sections, "device fewer");
        assert_eq!(*first, [false, false, true]);
        assert!(Arc::ptr_eq(&first, &last.hits(&sections, "device fewer")));
        assert_eq!(*last.hits(&sections, "radios"), [false, true, false]);
        sections[0].label = "Radios".to_owned();
        assert_eq!(*last.hits(&sections, "radios"), [true, true, false]);
        assert_eq!(last.search(&sections, "wireless").groups.len(), 1);
        assert_eq!(last.search(&sections, " ").groups.len(), 0);
    }
}
