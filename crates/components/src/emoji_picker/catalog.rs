//! The emoji catalog: the bundled standard emoji, custom emoji, skin tones, recent keys and the
//! filters that choose what a picker offers (ui-components `emoji-catalog.ts`,
//! `emoji-filter.ts`; RC-EMOJI-PICKER-2, RC-EMOJI-PICKER-4, RC-EMOJI-PICKER-5).

use crate::common::sort::OrderOnce as _;

use std::sync::{Arc, OnceLock};

/// The standard emoji categories, in browsing order (`EmojiCategory`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmojiCategory {
    /// Smileys & Emotion.
    Smileys,
    /// People & Body.
    People,
    /// Animals & Nature.
    Nature,
    /// Food & Drink.
    Food,
    /// Travel & Places.
    Travel,
    /// Activities.
    Activities,
    /// Objects.
    Objects,
    /// Symbols.
    Symbols,
    /// Flags.
    Flags,
}

impl EmojiCategory {
    /// Every category, in browsing order.
    pub const ALL: [Self; 9] = [
        Self::Smileys,
        Self::People,
        Self::Nature,
        Self::Food,
        Self::Travel,
        Self::Activities,
        Self::Objects,
        Self::Symbols,
        Self::Flags,
    ];

    /// The id the data and ui-components use (`smileys`).
    pub fn id(self) -> &'static str {
        match self {
            Self::Smileys => "smileys",
            Self::People => "people",
            Self::Nature => "nature",
            Self::Food => "food",
            Self::Travel => "travel",
            Self::Activities => "activities",
            Self::Objects => "objects",
            Self::Symbols => "symbols",
            Self::Flags => "flags",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.id() == id)
    }
}

/// A skin tone: `Default` draws the emoji without a tone modifier (`SkinTone`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SkinTone {
    /// No modifier.
    #[default]
    Default,
    /// Light.
    Light,
    /// Medium-light.
    MediumLight,
    /// Medium.
    Medium,
    /// Medium-dark.
    MediumDark,
    /// Dark.
    Dark,
}

impl SkinTone {
    /// The tones in order (`skinTones`).
    pub const ALL: [Self; 6] = [
        Self::Default,
        Self::Light,
        Self::MediumLight,
        Self::Medium,
        Self::MediumDark,
        Self::Dark,
    ];

    /// The tone's modifier, none for `Default`.
    pub fn modifier(self) -> Option<char> {
        match self {
            Self::Default => None,
            Self::Light => Some('\u{1F3FB}'),
            Self::MediumLight => Some('\u{1F3FC}'),
            Self::Medium => Some('\u{1F3FD}'),
            Self::MediumDark => Some('\u{1F3FE}'),
            Self::Dark => Some('\u{1F3FF}'),
        }
    }

    /// The id ui-components uses (`medium-light`).
    pub fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Light => "light",
            Self::MediumLight => "medium-light",
            Self::Medium => "medium",
            Self::MediumDark => "medium-dark",
            Self::Dark => "dark",
        }
    }

    fn index(self) -> Option<usize> {
        Self::ALL
            .iter()
            .position(|tone| *tone == self)?
            .checked_sub(1)
    }
}

/// One standard emoji (`NativeEmoji`).
#[derive(Clone, Debug, PartialEq)]
pub struct NativeEmoji {
    /// The glyph without a skin tone.
    pub unicode: String,
    /// The glyph's code points in upper-case hex, joined by `-`, without variation selectors.
    pub hexcode: String,
    /// The accessible name, such as `grinning face`.
    pub label: String,
    /// The category it is browsed under.
    pub category: EmojiCategory,
    /// Short names without colons (`thumbsup`).
    pub shortcodes: Vec<String>,
    /// Further words the search matches.
    pub keywords: Vec<String>,
    /// The glyph in each skin tone from light to dark, for an emoji that takes one.
    pub skins: Option<[String; 5]>,
    /// The Emoji version that introduced it (`15.1`).
    pub version: Option<f32>,
}

/// An emoji the caller supplies as an image (`CustomEmoji`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CustomEmoji {
    /// Unique short name without colons, shown as `:shortcode:`.
    pub shortcode: String,
    /// The image's URI, loaded by egui's image loaders.
    pub src: String,
    /// The accessible name; `:shortcode:` when `None` or blank.
    pub label: Option<String>,
    /// Further words the search matches.
    pub keywords: Vec<String>,
}

impl CustomEmoji {
    /// A custom emoji named `:shortcode:`, drawn from the image at `src`.
    pub fn new(shortcode: impl Into<String>, src: impl Into<String>) -> Self {
        Self {
            shortcode: shortcode.into(),
            src: src.into(),
            label: None,
            keywords: Vec::new(),
        }
    }

    /// Its accessible name.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Further words the search matches.
    #[must_use]
    pub fn keywords(mut self, keywords: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }
}

/// Either kind of emoji, as a picker lists it (`EmojiEntry`).
#[derive(Clone, Debug, PartialEq)]
pub enum EmojiEntry {
    /// A standard emoji.
    Native(Arc<NativeEmoji>),
    /// A custom image emoji.
    Custom(Arc<CustomEmoji>),
}

impl EmojiEntry {
    /// Its accessible name: the label, or `:shortcode:` for a custom emoji without one
    /// (`getEmojiLabel`).
    pub fn label(&self) -> String {
        match self {
            Self::Native(emoji) => emoji.label.clone(),
            Self::Custom(emoji) => match emoji.label.as_deref().map(str::trim) {
                Some(label) if !label.is_empty() => label.to_owned(),
                _ => format!(":{}:", emoji.shortcode),
            },
        }
    }

    /// The key a recent list stores for it: the plain glyph, or `:shortcode:` (`getEmojiKey`).
    pub fn key(&self) -> String {
        match self {
            Self::Native(emoji) => emoji.unicode.clone(),
            Self::Custom(emoji) => format!(":{}:", emoji.shortcode),
        }
    }
}

/// What choosing an emoji reports (`EmojiSelection`).
#[derive(Clone, Debug, PartialEq)]
pub enum EmojiSelection {
    /// A standard emoji in a skin tone.
    Native {
        /// Its record.
        emoji: Arc<NativeEmoji>,
        /// The glyph in the tone applied.
        unicode: String,
        /// That glyph's hexcode.
        hexcode: String,
        /// The tone actually applied: `Default` for an emoji that takes none.
        skin_tone: SkinTone,
    },
    /// A custom emoji.
    Custom(Arc<CustomEmoji>),
}

impl EmojiSelection {
    /// The text to insert: the glyph, or `:shortcode:` for a custom emoji.
    pub fn text(&self) -> String {
        match self {
            Self::Native { unicode, .. } => unicode.clone(),
            Self::Custom(emoji) => format!(":{}:", emoji.shortcode),
        }
    }
}

const VARIATION_SELECTOR: char = '\u{FE0F}';

fn is_tone_modifier(c: char) -> bool {
    ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
}

fn tone_skins(unicode: &str, rule: &str) -> Option<[String; 5]> {
    if rule != "1" && rule != "2" {
        return None;
    }
    let mut chars = unicode.chars();
    let first = chars.next().unwrap_or_default();
    let rest: String = chars.collect();
    let tail = rest.strip_prefix(VARIATION_SELECTOR).unwrap_or(&rest);
    let toned = [
        SkinTone::Light,
        SkinTone::MediumLight,
        SkinTone::Medium,
        SkinTone::MediumDark,
        SkinTone::Dark,
    ];
    Some(toned.map(|tone| {
        let modifier = tone.modifier().unwrap_or_default();
        if rule == "1" {
            format!("{first}{modifier}{tail}")
        } else {
            format!("{first}{modifier}{tail}{modifier}")
        }
    }))
}

fn parse_line(line: &str, category: EmojiCategory) -> NativeEmoji {
    let mut fields = line.split('|');
    let mut next = || fields.next().unwrap_or_default();
    let (unicode, rule, label, codes, keywords, version) =
        (next(), next(), next(), next(), next(), next());
    let list = |text: &str| -> Vec<String> {
        if text.is_empty() {
            Vec::new()
        } else {
            text.split(',').map(str::to_owned).collect()
        }
    };
    NativeEmoji {
        unicode: unicode.to_owned(),
        hexcode: to_hexcode(unicode),
        label: label.to_owned(),
        category,
        shortcodes: list(codes),
        keywords: list(keywords),
        skins: tone_skins(unicode, rule),
        version: version.parse().ok(),
    }
}

/// Reads the compact emoji text that ui-components generates: a category id on its own line,
/// then one `glyph|tone rule|label|shortcodes|keywords|version` line per emoji
/// (`parseEmojiData`). Other lines are skipped.
pub fn parse_emoji_data(text: &str) -> Vec<NativeEmoji> {
    let mut emoji = Vec::new();
    let mut category = EmojiCategory::Smileys;
    for line in text.lines() {
        if line.contains('|') {
            emoji.push(parse_line(line, category));
        } else if let Some(next) = EmojiCategory::from_id(line) {
            category = next;
        }
    }
    emoji
}

/// The bundled standard emoji, in category order, read once (RC-EMOJI-PICKER-4.1).
pub fn bundled_emoji() -> &'static [Arc<NativeEmoji>] {
    static EMOJI: OnceLock<Vec<Arc<NativeEmoji>>> = OnceLock::new();
    EMOJI.get_or_init(|| {
        parse_emoji_data(include_str!("generated.txt"))
            .into_iter()
            .map(Arc::new)
            .collect()
    })
}

/// A glyph without skin tone modifiers or variation selectors (`plainGlyph`).
pub fn plain_glyph(key: &str) -> String {
    key.chars()
        .filter(|&c| c != VARIATION_SELECTOR && !is_tone_modifier(c))
        .collect()
}

fn normalize_recent_key(key: &str) -> String {
    if key.starts_with(':') {
        key.to_owned()
    } else {
        plain_glyph(key)
    }
}

/// The code points of a glyph in upper-case hex, joined by `-`, without variation selectors
/// (`toHexcode`).
pub fn to_hexcode(unicode: &str) -> String {
    unicode
        .chars()
        .filter(|&c| c != VARIATION_SELECTOR)
        .map(|c| format!("{:X}", u32::from(c)))
        .collect::<Vec<_>>()
        .join("-")
}

/// The glyph in a skin tone, or the plain glyph when the emoji takes none (`applySkinTone`).
pub fn apply_skin_tone(emoji: &NativeEmoji, tone: SkinTone) -> &str {
    match (tone.index(), &emoji.skins) {
        (Some(index), Some(skins)) => skins.get(index).unwrap_or(&emoji.unicode),
        _ => &emoji.unicode,
    }
}

/// What choosing `entry` in `tone` reports (`toEmojiSelection`, RC-EMOJI-PICKER-4.3).
pub fn to_emoji_selection(entry: &EmojiEntry, tone: SkinTone) -> EmojiSelection {
    match entry {
        EmojiEntry::Custom(emoji) => EmojiSelection::Custom(emoji.clone()),
        EmojiEntry::Native(emoji) => {
            let unicode = apply_skin_tone(emoji, tone).to_owned();
            let skin_tone = if unicode == emoji.unicode {
                SkinTone::Default
            } else {
                tone
            };
            EmojiSelection::Native {
                hexcode: to_hexcode(&unicode),
                emoji: emoji.clone(),
                unicode,
                skin_tone,
            }
        }
    }
}

/// The entries stored keys name, skipping keys that match no emoji and keys naming an emoji
/// already listed; tone modifiers are ignored (`resolveEmojiKeys`, RC-EMOJI-PICKER-2.2).
pub fn resolve_emoji_keys(
    keys: &[String],
    emoji: &[Arc<NativeEmoji>],
    custom: &[Arc<CustomEmoji>],
) -> Vec<EmojiEntry> {
    let mut listed: Vec<String> = Vec::new();
    let mut entries = Vec::new();
    for key in keys {
        let key = normalize_recent_key(key);
        if listed.contains(&key) {
            continue;
        }
        let entry = if let Some(shortcode) = key.strip_prefix(':').and_then(|k| k.strip_suffix(':'))
        {
            custom
                .iter()
                .rev()
                .find(|item| item.shortcode == shortcode)
                .map(|item| EmojiEntry::Custom(item.clone()))
        } else {
            emoji
                .iter()
                .rev()
                .find(|item| plain_glyph(&item.unicode) == key)
                .map(|item| EmojiEntry::Native(item.clone()))
        };
        if let Some(entry) = entry {
            listed.push(key);
            entries.push(entry);
        }
    }
    entries
}

/// How many recent emoji a picker keeps (RC-EMOJI-PICKER-1.4).
pub const RECENT_EMOJI_LIMIT: usize = 24;

/// `recent` with `key` moved to the front and at most `limit` long, one key per emoji: other
/// tones of the same emoji and repeated keys are dropped (`addRecentEmoji`).
pub fn add_recent_emoji(recent: &[String], key: &str, limit: usize) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut next = Vec::new();
    for item in std::iter::once(key).chain(recent.iter().map(String::as_str)) {
        let normalized = normalize_recent_key(item);
        if seen.contains(&normalized) {
            continue;
        }
        seen.push(normalized);
        next.push(item.to_owned());
        if next.len() == limit {
            break;
        }
    }
    next
}

/// Whether a glyph is a country flag: a pair of regional indicator letters (`isCountryFlag`).
pub fn is_country_flag(unicode: &str) -> bool {
    let regional = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
    let mut chars = unicode.chars();
    matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(a), Some(b), None) if regional(a) && regional(b)
    )
}

/// A caller's test of which standard emoji to keep (`filterEmoji`).
pub type EmojiKeep = Arc<dyn Fn(&NativeEmoji) -> bool + Send + Sync>;

/// Which standard emoji a picker offers (`EmojiFilterOptions`, RC-EMOJI-PICKER-5).
#[derive(Clone, Default)]
pub struct EmojiFilter {
    /// The categories to offer, in order; every one in browsing order when `None`.
    pub categories: Option<Vec<EmojiCategory>>,
    /// The newest Emoji version to offer; emoji without a version always stay.
    pub max_version: Option<f32>,
    /// Leaves out country flags.
    pub hide_country_flags: bool,
    /// Keeps the emoji for which it returns `true`.
    pub keep: Option<EmojiKeep>,
}

impl std::fmt::Debug for EmojiFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmojiFilter")
            .field("categories", &self.categories)
            .field("max_version", &self.max_version)
            .field("hide_country_flags", &self.hide_country_flags)
            .field("keep", &self.keep.is_some())
            .finish()
    }
}

impl EmojiFilter {
    fn offers(&self, emoji: &NativeEmoji) -> bool {
        if let (Some(max), Some(version)) = (self.max_version, emoji.version)
            && version > max
        {
            return false;
        }
        if self.hide_country_flags && is_country_flag(&emoji.unicode) {
            return false;
        }
        self.keep.as_ref().is_none_or(|keep| keep(emoji))
    }
}

/// The emoji a picker offers, in the order of `filter.categories` when given
/// (`filterNativeEmoji`).
pub fn filter_native_emoji(
    emoji: &[Arc<NativeEmoji>],
    filter: &EmojiFilter,
) -> Vec<Arc<NativeEmoji>> {
    let rank = |category: EmojiCategory| {
        filter
            .categories
            .as_ref()
            .and_then(|categories| categories.iter().position(|c| *c == category))
    };
    let mut offered: Vec<Arc<NativeEmoji>> = emoji
        .iter()
        .filter(|item| {
            (filter.categories.is_none() || rank(item.category).is_some()) && filter.offers(item)
        })
        .cloned()
        .collect();
    if filter.categories.is_some() {
        offered.order_by_key(|item| rank(item.category));
    }
    offered
}
