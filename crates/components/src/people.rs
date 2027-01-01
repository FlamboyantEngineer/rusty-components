//! Avatars, avatar groups and user identities: people drawn as pictures or initials
//! (`specs/PEOPLE.md`).

use egui::{
    Color32, CornerRadius, ImageSource, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, Widget, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::common::part::slice_part;
use crate::{
    Glyph,
    common::{galley, row_scope, setters},
};

/// The initials an avatar shows for `name`, as ui-components' `getInitials`: the first letter or
/// digit (as `leading_letter` reads it) of the first and last words of a name of two or more words, else the
/// first two characters of the name without punctuation, spaces and invisible marks, upper-cased;
/// `?` for a blank name. A word without a letter or a digit (an emoji, a dash) counts only in a
/// name that has no other. A character is what a reader sees as one, so a flag or a letter with
/// its accent stays whole (RC-AVATAR-1.2).
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let named: Vec<&str> = words
        .iter()
        .copied()
        .filter(|word| leading_letter(word).is_some())
        .collect();
    match if named.is_empty() { words } else { named }.as_slice() {
        [] => "?".to_owned(),
        [word] => take_two(word),
        [first, .., last] => to_initial(first) + &to_initial(last),
    }
}

/// The first two characters of `word` that are not punctuation, spaces or invisible marks (of
/// all of its characters when it holds nothing else), upper-cased.
fn take_two(word: &str) -> String {
    let characters: Vec<&str> = word.graphemes(true).collect();
    let written: Vec<&str> = characters
        .iter()
        .copied()
        .filter(|character| !character.chars().next().is_some_and(is_unwritten))
        .collect();
    let chosen = if written.is_empty() {
        characters
    } else {
        written
    };
    chosen
        .into_iter()
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

/// A word's first letter or digit, else its first character upper-cased.
fn to_initial(word: &str) -> String {
    leading_letter(word).unwrap_or_else(|| {
        word.graphemes(true)
            .next()
            .unwrap_or_default()
            .to_uppercase()
    })
}

/// Whether `character` is punctuation, a separator or an invisible mark (`\p{P}\p{Z}\p{C}`).
fn is_unwritten(character: char) -> bool {
    use unicode_general_category::GeneralCategory as Category;
    matches!(
        unicode_general_category::get_general_category(character),
        Category::ConnectorPunctuation
            | Category::DashPunctuation
            | Category::OpenPunctuation
            | Category::ClosePunctuation
            | Category::InitialPunctuation
            | Category::FinalPunctuation
            | Category::OtherPunctuation
            | Category::SpaceSeparator
            | Category::LineSeparator
            | Category::ParagraphSeparator
            | Category::Control
            | Category::Format
            | Category::Surrogate
            | Category::PrivateUse
            | Category::Unassigned
    )
}

/// Whether `character` is a letter or a digit of any script (`\p{L}\p{N}`).
fn is_letter_or_digit(character: char) -> bool {
    use unicode_general_category::GeneralCategory as Category;
    matches!(
        unicode_general_category::get_general_category(character),
        Category::UppercaseLetter
            | Category::LowercaseLetter
            | Category::TitlecaseLetter
            | Category::ModifierLetter
            | Category::OtherLetter
            | Category::DecimalNumber
            | Category::LetterNumber
            | Category::OtherNumber
    )
}

/// The first letter or digit of `name` with its accents and signs, as ui-components'
/// `getLeadingLetter`: its capital, or itself where the capital is two letters ("ß").
pub(crate) fn leading_letter(name: &str) -> Option<String> {
    let letter = name
        .graphemes(true)
        .find(|letter| letter.chars().next().is_some_and(is_letter_or_digit))?;
    let capital = letter.to_uppercase();
    Some(if capital.graphemes(true).nth(1).is_none() {
        capital
    } else {
        letter.to_owned()
    })
}

/// A stable color slot for `key` from 0 to `count - 1`: the key's trimmed unsigned 32-bit rolling
/// hash (`hash * 31 + UTF-16 code unit`) modulo `count`, the same as ui-components'
/// `getColorIndex`; 0 for a count of 0 (RC-AVATAR-1.3).
pub fn color_index(key: &str, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let hash = key.trim().encode_utf16().fold(0_u32, |hash, unit| {
        hash.wrapping_mul(31).wrapping_add(u32::from(unit))
    });
    hash as usize % count
}

/// The category fill of color slot `slot` (`--ref-category-<n>-fill`).
fn slot_color(theme: &Theme, slot: usize) -> Color32 {
    let tokens = theme.tokens;
    match slot % 12 {
        0 => tokens.category_0_fill.color(),
        1 => tokens.category_1_fill.color(),
        2 => tokens.category_2_fill.color(),
        3 => tokens.category_3_fill.color(),
        4 => tokens.category_4_fill.color(),
        5 => tokens.category_5_fill.color(),
        6 => tokens.category_6_fill.color(),
        7 => tokens.category_7_fill.color(),
        8 => tokens.category_8_fill.color(),
        9 => tokens.category_9_fill.color(),
        10 => tokens.category_10_fill.color(),
        _ => tokens.category_11_fill.color(),
    }
}

/// Whether a person is here (`data-status`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PresenceStatus {
    /// Active: a success dot.
    Active,
    /// Away: a warning dot.
    Away,
    /// Busy: a danger dot.
    Busy,
    /// Idle: a hollow dot.
    Idle,
}

impl PresenceStatus {
    /// Every status.
    pub const ALL: [Self; 4] = [Self::Active, Self::Away, Self::Busy, Self::Idle];

    /// The status in words.
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Away => "Away",
            Self::Busy => "Busy",
            Self::Idle => "Idle",
        }
    }

    /// Paints the status dot `side` pixels across with its bottom-right corner at `corner`.
    fn paint(self, ui: &Ui, corner: egui::Pos2, side: f32) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (fill, ring) = match self {
            Self::Active => (tokens.success.color(), theme.canvas()),
            Self::Away => (tokens.warning_fill.color(), theme.canvas()),
            Self::Busy => (tokens.danger.color(), theme.canvas()),
            Self::Idle => (theme.canvas(), theme.muted()),
        };
        let center = corner - Vec2::splat(side / 2.0);
        // border: 2px (1.5px at xs).
        let ring_width = if side < 9.0 { 1.5 } else { 2.0 };
        let painter = ui.painter();
        painter.circle_filled(center, side / 2.0, ring);
        painter.circle_filled(center, side / 2.0 - ring_width, fill);
    }
}

/// How an avatar draws its initials (`data-variant`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AvatarVariant {
    /// Initials on the color slot. The default.
    #[default]
    Filled,
    /// A ring in the color slot around initials on the container's ground.
    Outlined,
}

/// An avatar's outline (`data-shape`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AvatarShape {
    /// A circle, for people. The default.
    #[default]
    Circle,
    /// Corners rounded by a quarter of the side, for bots and organisations.
    Rounded,
    /// Square corners.
    Square,
}

/// Who an avatar stands for (`data-kind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AvatarKind {
    /// A person: their picture or initials. The default.
    #[default]
    Person,
    /// A group: the users glyph.
    Group,
}

/// The side of an avatar of `size`: 20, 24, 32 or 40 pixels (RC-AVATAR-2.1).
pub(crate) fn avatar_side(size: Size) -> f32 {
    match size {
        Size::Xs => 20.0,
        Size::Sm => 24.0,
        Size::Md => 32.0,
        Size::Lg => 40.0,
    }
}

/// The status dot's side for an avatar of `size`.
fn status_side(size: Size) -> f32 {
    match size {
        Size::Xs => 8.0,
        Size::Sm | Size::Md => 10.0,
        Size::Lg => 12.0,
    }
}

/// A person drawn as their picture, or as their initials on a stable color slot; a group as the
/// users glyph. A named image unless decorative (RC-AVATAR-1 to RC-AVATAR-3).
#[must_use = "add it with `ui.add(avatar)`"]
#[derive(Clone, Debug)]
pub struct Avatar {
    name: String,
    label: Option<String>,
    initials: Option<String>,
    image: Option<ImageSource<'static>>,
    color_key: Option<String>,
    color_slot: Option<usize>,
    color_count: usize,
    size: Size,
    variant: AvatarVariant,
    shape: AvatarShape,
    kind: AvatarKind,
    status: Option<PresenceStatus>,
    decorative: bool,
    ring: bool,
}

impl Avatar {
    /// The avatar of the person called `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: None,
            initials: None,
            image: None,
            color_key: None,
            color_slot: None,
            color_count: 8,
            size: Size::Md,
            variant: AvatarVariant::Filled,
            shape: AvatarShape::Circle,
            kind: AvatarKind::Person,
            status: None,
            decorative: false,
            ring: false,
        }
    }

    /// The avatar of `name`, with the initials and the color key its owner may give.
    pub(crate) fn of(name: &str, initials: Option<&String>, color_key: Option<&String>) -> Self {
        Self {
            initials: initials.cloned(),
            color_key: color_key.cloned(),
            ..Self::new(name)
        }
    }

    setters! {
        /// Its accessible name, in place of the person's name.
        label(label: impl Into<String>) = Some(label.into());
        /// Initials in place of those derived from the name.
        initials(initials: impl Into<String>) = Some(initials.into());
        /// A picture, such as `egui::include_image!` or a URL an installed image loader reads; the
        /// initials show until it loads and when it fails (RC-AVATAR-1.1).
        image(image: impl Into<ImageSource<'static>>) = Some(image.into());
        /// The key whose hash picks the color slot, such as an id; the name by default.
        color_key(key: impl Into<String>) = Some(key.into());
        /// An explicit color slot, wrapped into the palette.
        color_slot(slot: usize) = Some(slot);
        /// How many color slots the hash spreads over; 8 by default, at most 12.
        color_count(count: usize) = count.clamp(1, 12);
        /// `Xs` 20, `Sm` 24, `Md` 32 (the default) or `Lg` 40 pixels.
        size(size: Size) = size;
        /// Filled or outlined.
        variant(variant: AvatarVariant) = variant;
        /// A circle, rounded or square.
        shape(shape: AvatarShape) = shape;
        /// A person or a group.
        kind(kind: AvatarKind) = kind;
        /// A presence dot on the bottom-end corner, named with the status (RC-AVATAR-11.2).
        status(status: PresenceStatus) = Some(status);
        /// Hidden from assistive technology, where visible text beside it names the person.
        decorative(decorative: bool) = decorative;
    }

    /// The person's name, as given.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// The accessible name: the label, else the name, else "Unnamed"; with the status after a
    /// comma.
    pub fn accessible_name(&self) -> String {
        let name = self
            .label
            .as_deref()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .or_else(|| Some(self.name.trim()).filter(|name| !name.is_empty()))
            .unwrap_or("Unnamed");
        match self.status {
            Some(status) => format!("{name}, {}", status.label()),
            None => name.to_owned(),
        }
    }

    fn slot(&self) -> usize {
        self.color_slot.map_or_else(
            || {
                let key = self
                    .color_key
                    .as_deref()
                    .filter(|key| !key.trim().is_empty())
                    .unwrap_or(&self.name);
                color_index(key, self.color_count)
            },
            |slot| slot % self.color_count,
        )
    }

    fn corner(&self, side: f32) -> CornerRadius {
        match self.shape {
            AvatarShape::Circle => CornerRadius::from(side / 2.0),
            AvatarShape::Rounded => CornerRadius::from(side / 4.0),
            AvatarShape::Square => CornerRadius::ZERO,
        }
    }

    /// Paints the avatar into the square `rect`.
    pub(crate) fn paint(&self, ui: &Ui, rect: Rect) {
        self.paint_sized(ui, rect, None);
    }

    /// Paints the avatar into the square `rect`, its initials at `font_size` when given.
    pub(crate) fn paint_sized(&self, ui: &Ui, rect: Rect, font_size: Option<f32>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let side = rect.width();
        let corner = self.corner(side);
        let color = slot_color(&theme, self.slot());
        let painter = ui.painter();
        if self.ring {
            // box-shadow: 0 0 0 2px canvas, in groups.
            painter.rect_filled(rect.expand(2.0), self.corner(side + 4.0), theme.canvas());
        }
        if self.kind == AvatarKind::Group {
            painter.rect(
                rect,
                corner,
                theme.surface(),
                Stroke::new(1.0, theme.border()),
                StrokeKind::Inside,
            );
            Glyph::Users.paint(
                painter,
                Rect::from_center_size(rect.center(), Vec2::splat(side * 0.6)),
                color,
            );
            return;
        }
        let picture = self.image.as_ref().is_some_and(|image| {
            let image = egui::Image::new(image.clone()).corner_radius(corner);
            match image.load_for_size(ui.ctx(), rect.size()) {
                Ok(egui::load::TexturePoll::Ready { .. }) => {
                    image.paint_at(ui, rect);
                    true
                }
                Ok(egui::load::TexturePoll::Pending { .. }) => {
                    painter.rect_filled(rect, corner, theme.border());
                    true
                }
                Err(_) => false,
            }
        });
        if picture {
            return;
        }
        let ink = match self.variant {
            AvatarVariant::Filled => {
                painter.rect_filled(rect, corner, color);
                theme.on_fill()
            }
            AvatarVariant::Outlined => {
                painter.rect_stroke(rect, corner, Stroke::new(2.0, color), StrokeKind::Inside);
                theme.text()
            }
        };
        let font_size = font_size.unwrap_or(match self.size {
            Size::Xs | Size::Sm => tokens.font_size_2xs,
            Size::Md => tokens.font_size_md,
            Size::Lg => tokens.font_size_lg,
        });
        let text = self
            .initials
            .as_deref()
            .map(str::trim)
            .filter(|initials| !initials.is_empty())
            .map_or_else(|| initials(&self.name), str::to_owned);
        let text = galley(ui, text, theme.font(font_size, Weight::Strong));
        painter.galley(rect.center() - text.size() / 2.0, text, ink);
    }
}

impl Widget for Avatar {
    fn ui(self, ui: &mut Ui) -> Response {
        let side = avatar_side(self.size);
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
        if self.decorative {
            crate::common::access::accesskit_node(
                ui.ctx(),
                response.id,
                &mut egui::accesskit::Node::set_hidden,
            );
        } else {
            let name = self.accessible_name();
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::labeled(Role::Image, true, &name)
            });
        }
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect);
            if let Some(status) = self.status {
                // inset-block-end and inset-inline-end: -1px.
                status.paint(ui, rect.max + Vec2::splat(1.0), status_side(self.size));
            }
        }
        response
    }
}

/// A person in an [`AvatarGroup`] or a [`UserIdentity`]: a name and the avatar fields.
pub type Person = Avatar;

/// The avatars of a set of people overlapping one another, with a `+N` count past a maximum; a
/// group named by everyone's names (RC-AVATAR-GROUP-1, RC-AVATAR-GROUP-2).
#[must_use = "add it with `ui.add(avatar_group)`"]
#[derive(Clone, Debug)]
pub struct AvatarGroup {
    people: Vec<Avatar>,
    max_visible: Option<usize>,
    size: Size,
    label: Option<String>,
    strip: bool,
    /// Drawn only, kept from assistive technology, as a row's decoration.
    pub(crate) decorative: bool,
}

impl AvatarGroup {
    /// A stack of `people`.
    pub fn new(people: impl IntoIterator<Item = Avatar>) -> Self {
        Self {
            people: people.into_iter().collect(),
            max_visible: None,
            size: Size::Md,
            label: None,
            strip: false,
            decorative: false,
        }
    }

    setters! {
        /// Shows at most `count` people; a `+N` count stands for the rest.
        max_visible(count: usize) = Some(count);
        /// The size of every avatar.
        size(size: Size) = size;
        /// The group's name, in place of everyone's names.
        label(label: impl Into<String>) = Some(label.into());
        /// Spaced avatars, 4 pixels apart, instead of the overlapping stack.
        strip(strip: bool) = strip;
    }
}

impl Widget for AvatarGroup {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let visible = self
            .max_visible
            .unwrap_or(self.people.len())
            .min(self.people.len());
        let names: Vec<String> = self
            .people
            .iter()
            .map(|person| {
                let name = person.name.trim();
                if name.is_empty() { "Unnamed" } else { name }.to_owned()
            })
            .collect();
        let label = self
            .label
            .clone()
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| names.join(", "));
        let side = avatar_side(self.size);
        // margin-inline-start: -6px (xs, sm), -10px (md), -12px (lg); strip gap: 4px.
        let overlap = match self.size {
            Size::Xs | Size::Sm => 6.0,
            Size::Md => 10.0,
            Size::Lg => 12.0,
        };
        let spacing = if self.strip { 4.0 } else { -overlap };
        let builder = if self.decorative {
            UiBuilder::new()
        } else {
            UiBuilder::new()
                .accessibility_role(Role::Group)
                .accessibility_label(label)
        };
        row_scope(ui, builder, (side, egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            for person in self.people.iter().take(visible) {
                let mut avatar = person.clone().size(self.size);
                if self.decorative {
                    avatar = avatar.decorative(true);
                }
                avatar.ring = !self.strip;
                ui.add(avatar);
            }
            let hidden = slice_part(&names, visible..);
            if !hidden.is_empty() {
                let count = galley(
                    ui,
                    format!("+{}", hidden.len()),
                    theme.font(
                        match self.size {
                            Size::Xs | Size::Sm => tokens.font_size_2xs,
                            Size::Md => tokens.font_size_sm,
                            Size::Lg => tokens.font_size_md,
                        },
                        Weight::Strong,
                    ),
                );
                // min-width: the avatar's side; padding: 0 4px.
                let width = side.max(count.size().x + 8.0);
                let (rect, response) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
                let people = if hidden.len() == 1 {
                    "person"
                } else {
                    "people"
                };
                let name = format!("{} more {people}: {}", hidden.len(), hidden.join(", "));
                if !self.decorative {
                    crate::common::access::widget_info(&response, &|| {
                        WidgetInfo::labeled(Role::Image, true, &name)
                    });
                }
                let painter = ui.painter();
                let corner = CornerRadius::from(side / 2.0);
                if !self.strip {
                    painter.rect_filled(
                        rect.expand(2.0),
                        CornerRadius::from(side / 2.0 + 2.0),
                        theme.canvas(),
                    );
                }
                painter.rect_filled(rect, corner, theme.surface());
                painter.galley(rect.center() - count.size() / 2.0, count, theme.text());
            }
        })
        .response
    }
}

/// The row that names a person: a decorative avatar, the name, an optional muted secondary line
/// and an optional presence dot on the avatar's corner (RC-USER-IDENTITY-1).
#[must_use = "add it with `ui.add(user_identity)`"]
#[derive(Clone, Debug)]
pub struct UserIdentity {
    avatar: Avatar,
    description: String,
    size: Size,
    status: Option<PresenceStatus>,
}

impl UserIdentity {
    /// The row of `avatar`'s person; the avatar's name is the visible name.
    pub fn new(avatar: Avatar) -> Self {
        Self {
            avatar,
            description: String::new(),
            size: Size::Md,
            status: None,
        }
    }

    setters! {
        /// The secondary line, such as a role or an email address; empty draws none.
        description(description: impl Into<String>) = description.into();
        /// The avatar's size; the gap is 6 (xs), 8 or 12 (lg) pixels.
        size(size: Size) = size;
        /// A presence dot on the avatar's corner, read after the name (RC-USER-IDENTITY-1.7).
        status(status: PresenceStatus) = Some(status);
    }
}

/// The height of a line drawn in `font`.
pub(crate) fn row_height(ui: &Ui, font: &egui::FontId) -> f32 {
    ui.fonts_mut(|fonts| fonts.row_height(font))
}

/// In a row, a square picture `side` wide and the block of text `gap` after it, their middles on
/// one line (`align-items: center`). `expected` is the height the text comes to, which places a
/// text shorter than the picture; `picture` draws in its square once the text has its height.
pub(crate) fn beside_picture<R>(
    ui: &mut Ui,
    (side, gap, expected): (f32, f32, f32),
    text: impl FnOnce(&mut Ui),
    picture: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.spacing_mut().item_spacing.x = gap;
    let (place, _) = ui.allocate_exact_size(vec2(side, side.max(expected)), Sense::hover());
    let top = place.center().y - expected / 2.0;
    let room = Rect::from_min_max(
        pos2(place.right() + gap, top),
        pos2(ui.max_rect().right().max(place.right() + gap), top),
    );
    let down = egui::Layout::top_down(egui::Align::Min);
    let mut block = ui.new_child(UiBuilder::new().max_rect(room).layout(down));
    text(&mut block);
    let used = block.min_rect();
    ui.advance_cursor_after_rect(used);
    let middle = if used.height() > place.height() {
        used.center().y
    } else {
        place.center().y
    };
    let square = Rect::from_center_size(pos2(place.center().x, middle), Vec2::splat(side));
    let centred = egui::Layout::left_to_right(egui::Align::Center);
    picture(&mut ui.new_child(UiBuilder::new().max_rect(square).layout(centred)))
}

impl Widget for UserIdentity {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let gap = match self.size {
            Size::Xs => 6.0,
            Size::Sm | Size::Md => 8.0,
            Size::Lg => 12.0,
        };
        let (name_size, description_size) = if self.size == Size::Xs {
            (tokens.font_size_sm, tokens.font_size_xs)
        } else {
            (tokens.font_size_md, tokens.font_size_sm)
        };
        let name = self.avatar.name.trim().to_owned();
        let status = self.status;
        let size = self.size;
        let described = !self.description.trim().is_empty();
        let mut expected = row_height(ui, &theme.font(name_size, Weight::Strong));
        if described {
            expected += row_height(ui, &theme.font(description_size, Weight::Regular));
        }
        let row = (avatar_side(size).max(expected), egui::Align::Center);
        row_scope(ui, UiBuilder::new(), row, |ui| {
            let text = |ui: &mut Ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(
                    crate::Label::new(name)
                        .font_size(name_size)
                        .weight(Weight::Strong)
                        .truncate(true),
                );
                if described {
                    ui.add(
                        crate::Label::new(self.description.trim())
                            .font_size(description_size)
                            .color(theme.muted())
                            .truncate(true),
                    );
                }
            };
            let avatar = beside_picture(ui, (avatar_side(size), gap, expected), text, |ui| {
                ui.add(self.avatar.size(size).decorative(true))
            });
            if let Some(status) = status {
                let dot = status_side(size);
                status.paint(ui, avatar.rect.max + Vec2::splat(1.0), dot);
                // The status, read after the name and the secondary line.
                let id = avatar.id.with("status");
                let response = ui.interact(
                    Rect::from_min_size(
                        pos2(avatar.rect.max.x - dot, avatar.rect.max.y - dot),
                        Vec2::splat(dot),
                    ),
                    id,
                    Sense::hover(),
                );
                crate::common::access::widget_info(&response, &|| {
                    WidgetInfo::labeled(Role::Image, true, status.label())
                });
            }
        })
        .response
    }
}
