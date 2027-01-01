//! The picker vocabulary comboboxes and select fields share, and the list of options they draw in
//! their popups (`specs/COMBOBOX.md`, RC-COMBOBOX-2.1).

pub(crate) mod chips;
pub(crate) mod list;
pub mod tree;
pub(crate) mod values;
pub(crate) mod window;

use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, Galley, Id, Rect, Response, Sense, Ui, Vec2, WidgetInfo,
    accesskit::Role, layers::ShapeIdx, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};
use unicode_normalization::UnicodeNormalization as _;

use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::{
    Glyph, Placement, TextMatch, TextMatchQuery,
    common::{focus_visible, galley, setters},
    field::{FrameState, set_control_frame},
    overlay::Float,
    strings,
    text_match::fold_base,
};

/// One choice in a picker: an id the value holds, the label it shows and optional parts
/// (`PickerOption`, RC-COMBOBOX-2.1).
#[derive(Clone, Debug, PartialEq)]
pub struct PickerOption {
    /// What the value holds.
    pub id: String,
    /// What the option shows and the typed text matches.
    pub label: String,
    /// Secondary text under the label.
    pub description: Option<String>,
    /// A glyph before the label.
    pub icon: Option<Glyph>,
    /// A color before the label (RC-COMBOBOX-2.8).
    pub swatch: Option<Color32>,
    /// The option cannot be picked.
    pub disabled: bool,
    /// A person's avatar before the label, on the row and on a chip (a people picker).
    pub(crate) avatar: Option<PickerAvatar>,
    /// Muted text after the label that its name includes, such as `(you)`.
    pub(crate) suffix: Option<String>,
}

/// The avatar a people picker's option draws: a person's initials on their color slot, or a
/// group's glyph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PickerAvatar {
    pub name: String,
    pub initials: Option<String>,
    pub color_key: Option<String>,
    pub group: bool,
}

impl PickerAvatar {
    /// The decorative avatar of `size`.
    pub fn avatar(&self, size: Size) -> crate::Avatar {
        let avatar = crate::Avatar::of(&self.name, self.initials.as_ref(), self.color_key.as_ref())
            .size(size)
            .decorative(true);
        if self.group {
            avatar.kind(crate::AvatarKind::Group)
        } else {
            avatar
        }
    }
}

impl PickerOption {
    /// An option `id` labelled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            icon: None,
            swatch: None,
            disabled: false,
            avatar: None,
            suffix: None,
        }
    }

    setters! {
        /// Secondary text under the label.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// A glyph before the label.
        #[must_use]
        icon(icon: Glyph) = Some(icon);
        /// A color before the label (RC-COMBOBOX-2.8).
        #[must_use]
        swatch(color: Color32) = Some(color);
        /// Whether the option cannot be picked.
        #[must_use]
        disabled(disabled: bool) = disabled;
    }

    /// The description its row draws and its name holds: none when blank (`isEmptyNode`).
    pub(crate) fn described(&self) -> Option<&str> {
        self.description
            .as_deref()
            .filter(|text| !text.trim().is_empty())
    }
}

/// A group of options under an optional heading (`PickerSection`, RC-COMBOBOX-2.1).
#[derive(Clone, Debug, PartialEq)]
pub struct PickerSection {
    /// Identifies the section.
    pub id: String,
    /// The heading.
    pub label: Option<String>,
    /// The options.
    pub options: Vec<PickerOption>,
}

impl PickerSection {
    /// A section `id` of `options`, without a heading.
    pub fn new(id: impl Into<String>, options: impl IntoIterator<Item = PickerOption>) -> Self {
        Self {
            id: id.into(),
            label: None,
            options: options.into_iter().collect(),
        }
    }

    /// The heading.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// An option or a section of options.
#[derive(Clone, Debug, PartialEq)]
pub enum PickerEntry {
    /// One option.
    Option(PickerOption),
    /// A section of options.
    Section(PickerSection),
}

impl From<PickerOption> for PickerEntry {
    fn from(option: PickerOption) -> Self {
        Self::Option(option)
    }
}

impl From<PickerSection> for PickerEntry {
    fn from(section: PickerSection) -> Self {
        Self::Section(section)
    }
}

/// What a picker holds: one picked id or none, or several in the order picked
/// (`selectionMode`). [`crate::SelectValue`] and [`crate::ComboboxValue`] name it.
#[derive(Debug)]
pub enum PickValue<'a> {
    /// One option or none.
    Single(&'a mut Option<String>),
    /// Several options, in the order picked (`selectionMode="multiple"`).
    Multiple(&'a mut Vec<String>),
}

impl PickValue<'_> {
    /// The picked ids, each once.
    pub(crate) fn ids(&self) -> Vec<String> {
        match self {
            Self::Single(value) => value.iter().cloned().collect(),
            Self::Multiple(values) => {
                let mut seen: Vec<String> = Vec::new();
                for id in values.iter() {
                    if !seen.contains(id) {
                        seen.push(id.clone());
                    }
                }
                seen
            }
        }
    }

    pub(crate) fn is_multiple(&self) -> bool {
        matches!(self, Self::Multiple(_))
    }

    /// Takes every pick out.
    pub(crate) fn clear(&mut self) {
        match self {
            Self::Single(value) => **value = None,
            Self::Multiple(values) => values.clear(),
        }
    }
}

/// Takes `picked` out of `values`, or adds it at the end; every id is held once afterwards.
pub(crate) fn toggle_id(values: &mut Vec<String>, picked: &str) {
    let mut seen = std::collections::HashSet::new();
    values.retain(|id| seen.insert(id.clone()));
    if seen.contains(picked) {
        values.retain(|id| id != picked);
    } else {
        values.push(picked.to_owned());
    }
}

/// Every option of `entries`, sections opened, in list order.
pub fn picker_options(entries: &[PickerEntry]) -> impl Iterator<Item = &PickerOption> {
    entries.iter().flat_map(|entry| match entry {
        PickerEntry::Option(option) => std::slice::from_ref(option).iter(),
        PickerEntry::Section(section) => section.options.iter(),
    })
}

/// The entries whose option labels contain `text`, ignoring case and accents; sections left empty
/// are dropped (RC-COMBOBOX-2.2).
pub fn filter_picker_entries(entries: &[PickerEntry], text: &str) -> Vec<PickerEntry> {
    filtered_entries(entries, text).into_owned()
}

/// [`filter_picker_entries`], borrowing the entries when `text` is empty.
pub(crate) fn filtered_entries<'e>(
    entries: &'e [PickerEntry],
    text: &str,
) -> std::borrow::Cow<'e, [PickerEntry]> {
    let needle = fold_base(text);
    if needle.is_empty() {
        return std::borrow::Cow::Borrowed(entries);
    }
    let keeps = |option: &PickerOption| fold_base(&option.label).contains(&needle);
    keep_entries(entries, keeps).into()
}

/// The entries whose options `keeps` holds; sections left empty are dropped.
pub(crate) fn keep_entries(
    entries: &[PickerEntry],
    keeps: impl Fn(&PickerOption) -> bool,
) -> Vec<PickerEntry> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            PickerEntry::Option(option) => keeps(option).then(|| entry.clone()),
            PickerEntry::Section(section) => {
                let options: Vec<_> = section
                    .options
                    .iter()
                    .filter(|option| keeps(option))
                    .cloned()
                    .collect();
                (!options.is_empty()).then(|| {
                    PickerEntry::Section(PickerSection {
                        options,
                        ..section.clone()
                    })
                })
            }
        })
        .collect()
}

/// `text` folded for comparing whole labels: case and composition ignored, accents, separators and
/// spaces kept (ui-components' `foldMatchCase`).
pub(crate) fn fold_case(text: &str) -> String {
    let lower = text.nfc().collect::<String>().to_lowercase();
    lower
        .nfc()
        .map(|c| if c == 'ς' { 'σ' } else { c })
        .collect()
}

/// The space above and below an option's text: `padding: 2px 8px`.
const ROW_PADDING: f32 = 4.0;
/// The space above and below a heading: `padding: 4px 8px 2px`.
const HEADER_PADDING: f32 = 6.0;

/// A row of a picker's list.
#[derive(Clone, Debug)]
pub(crate) enum Row<'e> {
    /// A section heading.
    Header(&'e str),
    /// An option.
    Option(&'e PickerOption),
    /// The action row that adds the typed text as an option.
    Create(String),
    /// A status line: the empty state, loading, type to search.
    Message(String),
}

/// What a navigable row is, so the highlight survives the list changing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowKey {
    /// An option, by id.
    Option(String),
    /// The add row.
    Create,
}

impl Row<'_> {
    /// Whether it is an option or the add row, which count in the list's places.
    pub(crate) fn is_choice(&self) -> bool {
        matches!(self, Row::Option(_) | Row::Create(_))
    }

    /// The key of a row the highlight can rest on: an enabled option or the add row.
    pub(crate) fn key(&self) -> Option<RowKey> {
        match self {
            Row::Option(option) if !option.disabled => Some(RowKey::Option(option.id.clone())),
            Row::Create(_) => Some(RowKey::Create),
            Row::Header(_) | Row::Option(_) | Row::Message(_) => None,
        }
    }

    /// Whether `key` is this row's [`Self::key`].
    pub(crate) fn is_at(&self, key: &RowKey) -> bool {
        match (self, key) {
            (Row::Option(option), RowKey::Option(id)) => !option.disabled && option.id == *id,
            (Row::Create(_), RowKey::Create) => true,
            (Row::Header(_) | Row::Option(_) | Row::Create(_) | Row::Message(_), _) => false,
        }
    }
}

/// Whether `rows` hold an option or the add row, disabled options too: a list without one says it
/// is empty.
pub(crate) fn lists_options(rows: &[Row<'_>]) -> bool {
    rows.iter()
        .any(|row| matches!(row, Row::Option(_) | Row::Create(_)))
}

/// The rows of `entries`: section headings and options in order.
pub(crate) fn entry_rows(entries: &[PickerEntry]) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    for entry in entries {
        match entry {
            PickerEntry::Option(option) => rows.push(Row::Option(option)),
            PickerEntry::Section(section) => {
                if let Some(label) = &section.label {
                    rows.push(Row::Header(label));
                }
                rows.extend(section.options.iter().map(Row::Option));
            }
        }
    }
    rows
}

/// The key `step` navigable rows away from `from` (or the first or last one), not wrapping.
pub(crate) fn step_key(rows: &[Row<'_>], from: Option<&RowKey>, step: isize) -> Option<RowKey> {
    let keys: Vec<RowKey> = rows.iter().filter_map(Row::key).collect();
    if keys.is_empty() {
        return None;
    }
    let at = from.and_then(|key| keys.iter().position(|candidate| candidate == key));
    let next = match at {
        None if step > 0 => 0,
        None => keys.len() - 1,
        Some(at) => at.saturating_add_signed(step).min(keys.len() - 1),
    };
    keys.get(next).cloned()
}

/// How a list row draws.
pub(crate) struct RowLook<'q> {
    pub size: Size,
    pub highlighted: bool,
    pub selected: bool,
    /// A check before the label: the select field's multiple list.
    pub checkbox: Option<bool>,
    /// Marks the typed terms in labels.
    pub query: Option<&'q TextMatchQuery>,
    /// Indents the row and draws its expand button: a tree select's row.
    pub tree: Option<tree::TreeLook>,
    /// Shown disabled although the option is not: a multiple select at its cap.
    pub blocked: bool,
    /// The row is an option of a cascader's level.
    pub level: Option<LevelLook>,
}

/// What an option of a cascader's level adds (`.ui-cascader-field__option`): it holds the focus
/// itself, fills when selected, and its description stays out of its name.
#[derive(Clone, Copy)]
pub(crate) struct LevelLook {
    /// The option opens a deeper level, which a glyph at the row's end shows.
    pub branch: bool,
    /// Tab reaches the row.
    pub tab_stop: bool,
}

/// What a press on an option row reached.
pub(crate) struct RowParts {
    /// The row.
    pub row: Response,
    /// A tree branch's expand button.
    pub expand: Option<Response>,
    /// A tree row's checkbox.
    pub check: Option<Response>,
}

/// `.ui-combobox__option`: at least a control tall, `padding: 2px 8px`, 8 px between icon and
/// label, the description on its own line under the label.
///
/// An option row with the parts a tree row adds: `.ui-tree__item` indents by 20 px a level
/// (`--ref-indent`) and leads with a 20 px expand button or spacer, 4 px before the rest.
pub(crate) fn option_row(
    ui: &mut Ui,
    id: Id,
    option: &PickerOption,
    look: &RowLook<'_>,
) -> RowParts {
    let disabled = option.disabled || look.blocked;
    let width = ui.available_width();
    // A row scrolled out of the list keeps the height it last had and its accessibility node,
    // but lays out no text (RC-SELECT-FIELD-3.1, RC-COMBOBOX-2.1).
    let kept_id = id.with("height");
    let kept_key = row_height_key(option, look, width);
    if let Some((key, height)) = memory::load::<(u64, f32)>(ui.ctx(), kept_id)
        && key == kept_key
    {
        let rect = Rect::from_min_size(ui.cursor().min, vec2(width, height));
        if !ui.is_rect_visible(rect) {
            ui.allocate_exact_size(rect.size(), Sense::hover());
            let response = ui.interact(rect, id, row_sense(look, disabled));
            describe_row(ui, &response, option, look, disabled);
            return RowParts {
                row: response,
                expand: None,
                check: None,
            };
        }
    }
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let min_height = look.size.control_height(tokens);
    let font = theme.control_font(look.size, Weight::Regular);
    let icon = look.size.icon_size(tokens);
    // A tree row starts 4 px earlier than an option's 8 px padding, then indents and leads with
    // the 20 px expand button and its 4 px gap.
    let tree_lead = look
        .tree
        .map_or(0.0, |tree| tree.depth as f32 * 20.0 + 20.0);
    // A person's identity: `.ui-user-identity { gap: 8px }`, the avatar a size below the row's.
    let avatar_size = crate::field_value::smaller(look.size);
    let person_side = crate::people::avatar_side(avatar_size);
    let lead = option.icon.map_or(0.0, |_| icon + 8.0)
        + option.swatch.map_or(0.0, |_| icon + 8.0)
        + option.avatar.as_ref().map_or(0.0, |_| person_side + 8.0)
        + look.checkbox.map_or(0.0, |_| 16.0 + 8.0)
        + tree_lead;
    // `.ui-cascader-field__branch-icon { width: 16px }`, 8 px after the label.
    let branch = look.level.is_some_and(|level| level.branch);
    let trail = if branch { 16.0 + 8.0 } else { 0.0 };
    let text_width = (width - 16.0 - lead - trail).max(20.0);
    let label_color = if look.selected && look.checkbox.is_none() && look.level.is_none() {
        tokens.accent_ink.color()
    } else {
        theme.text()
    };
    let fade = |color| theme.faded(color, !disabled);
    let label = {
        let mut job = egui::text::LayoutJob::default();
        // A group's name is set in italics (`.ui-people-picker__person[data-kind='group']`).
        let italics = option.avatar.as_ref().is_some_and(|avatar| avatar.group);
        job.append(
            &option.label,
            0.0,
            egui::TextFormat {
                italics,
                ..egui::TextFormat::simple(font.clone(), fade(label_color))
            },
        );
        if let Some(suffix) = &option.suffix {
            job.append(
                &format!(" {suffix}"),
                0.0,
                egui::TextFormat::simple(font.clone(), fade(theme.muted())),
            );
        }
        job.wrap.max_width = text_width;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let description = option.described().map(|text| {
        let mut job = egui::text::LayoutJob::simple(
            text.to_owned(),
            theme.font(tokens.font_size_sm, Weight::Regular),
            fade(if look.highlighted && look.level.is_none() {
                theme.text()
            } else {
                theme.muted()
            }),
            text_width,
        );
        job.wrap.max_width = text_width;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    });
    let content_height =
        label.size().y + description.as_ref().map_or(0.0, |galley| galley.size().y);
    let height = (content_height + ROW_PADDING).max(min_height);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    memory::store(ui.ctx(), kept_id, (kept_key, height));
    let response = ui.interact(rect, id, row_sense(look, disabled));
    describe_row(ui, &response, option, look, disabled);
    let top = rect.center().y - content_height / 2.0;
    let first_line = top + label.size().y / 2.0;
    let mut x = rect.left() + 8.0;
    let mut expand = None;
    let mut check = None;
    if let Some(tree) = look.tree {
        x = rect.left() + 4.0 + tree.depth as f32 * 20.0;
        if tree.branch.is_some() {
            let button = Rect::from_min_size(pos2(x, first_line - 10.0), Vec2::splat(20.0));
            // Pressing the expand button never chooses, so it is no tab stop of its own.
            let mut button = ui.interact(button, id.with("expand"), Sense::CLICK);
            if crate::common::access::asked_open(ui.ctx(), id)
                .is_some_and(|open| Some(open) != tree.branch)
            {
                button
                    .flags
                    .insert(egui::response::Flags::FAKE_PRIMARY_CLICKED);
            }
            expand = Some(button);
        }
        x += 20.0 + 4.0;
    }
    if look.tree.is_some() && look.checkbox.is_some() && !disabled {
        let box_rect = Rect::from_min_size(pos2(x, first_line - 10.0), vec2(16.0, 20.0));
        check = Some(ui.interact(box_rect, id.with("check"), Sense::CLICK));
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        let corner = rusty_theme::radius(tokens.radius_sm);
        if look.level.is_some() && look.selected {
            painter.rect_filled(rect, corner, theme.selected());
        } else if look.highlighted || (look.level.is_some() && response.hovered() && !disabled) {
            painter.rect_filled(rect, corner, theme.hover());
        }
        if look.level.is_some() && focus_visible(&response) {
            crate::common::paint_focus_inset(&painter, rect, corner, &theme);
        }
        if branch {
            let glyph_rect =
                Rect::from_center_size(pos2(rect.right() - 16.0, first_line), Vec2::splat(16.0));
            Glyph::ChevronRight.paint(&painter, glyph_rect, fade(theme.muted()));
        }
        if let (Some(tree), Some(button)) = (look.tree, &expand) {
            if button.hovered() {
                painter.rect_filled(
                    button.rect,
                    rusty_theme::radius(tokens.radius_sm),
                    theme.hover(),
                );
            }
            let glyph = Glyph::disclosure(tree.branch == Some(true));
            glyph.paint(
                &painter,
                Rect::from_center_size(button.rect.center(), Vec2::splat(16.0)),
                theme.muted(),
            );
        }
        if let Some(checked) = look.checkbox {
            let box_rect = Rect::from_center_size(
                pos2(x + 8.0, top + label.size().y / 2.0),
                Vec2::splat(14.0),
            );
            crate::choice::paint_checkbox_mark(
                ui,
                box_rect,
                crate::choice::CheckMark {
                    checked,
                    indeterminate: look.tree.is_some_and(|tree| tree.partial),
                    hovered: look.highlighted,
                    enabled: !disabled,
                    ..crate::choice::CheckMark::default()
                },
                &theme,
            );
            x += 24.0;
        }
        if let Some(glyph) = option.icon {
            let glyph_rect = Align2::LEFT_CENTER
                .anchor_size(pos2(x, top + label.size().y / 2.0), Vec2::splat(icon));
            let color = if look.level.is_some() {
                theme.text()
            } else {
                theme.muted()
            };
            glyph.paint(&painter, glyph_rect, fade(color));
            x += icon + 8.0;
        }
        if let Some(color) = option.swatch {
            let center = pos2(x + icon / 2.0, top + label.size().y / 2.0);
            paint_swatch(
                &painter,
                Rect::from_center_size(center, Vec2::splat(icon)),
                color,
                &theme,
            );
            x += icon + 8.0;
        }
        if let Some(avatar) = &option.avatar {
            let avatar_rect = Rect::from_min_size(
                pos2(x, rect.center().y - person_side / 2.0),
                Vec2::splat(person_side),
            );
            avatar.avatar(avatar_size).paint(ui, avatar_rect);
            x += person_side + 8.0;
        }
        let label_pos = pos2(x, top);
        if let Some(query) = look.query.filter(|query| !query.terms().is_empty()) {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                label_pos,
                vec2(text_width, label.size().y),
            )));
            child.add(
                TextMatch::new(option.label.as_str())
                    .query(query)
                    .font(font)
                    .color(fade(label_color)),
            );
        } else {
            painter.galley(label_pos, label.clone(), fade(label_color));
        }
        if let Some(description) = description {
            painter.galley(
                pos2(x, top + label.size().y),
                description,
                Color32::PLACEHOLDER,
            );
        }
    }
    RowParts {
        row: response,
        expand,
        check,
    }
}

/// Paints an option's color in `rect`, as a color swatch of its size does.
pub(crate) fn paint_swatch(painter: &egui::Painter, rect: Rect, color: Color32, theme: &Theme) {
    // `.ui-color-swatch[data-size='xs'] { --checker: 4px }`.
    let look = (theme.tokens.radius_sm, 4.0);
    crate::color_swatch::paint_swatch(painter, rect, Some(color), look, theme, true);
}

/// Whether the closed list of the control `id` can open in this pass: it is pressed, a key goes to
/// it, or assistive technology asks for it. An owner that builds its options only then has them
/// ready as the list opens (RC-SELECT-FIELD-11.3).
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's input events: this reads only the ones it names, and egui adds more"
)]
pub(crate) fn may_open(ctx: &egui::Context, id: Id) -> bool {
    let Some(response) = ctx.read_response(id) else {
        return false;
    };
    let focused = ctx.memory(|memory| memory.has_focus(id));
    let target = id.accesskit_id();
    ctx.input(|input| {
        let pressed = input.pointer.any_pressed() || input.pointer.any_released();
        pressed && response.contains_pointer()
            || input.events.iter().any(|event| match event {
                egui::Event::Key { pressed: true, .. }
                | egui::Event::Text(_)
                | egui::Event::Paste(_)
                | egui::Event::Ime(_) => focused,
                // Moving the focus opens nothing by itself.
                egui::Event::AccessKitActionRequest(request) => {
                    request.target_node == target
                        && request.action != egui::accesskit::Action::Focus
                }
                _ => false,
            })
    })
}

/// Asks for another pass where a list opened `without` its options, by something [`may_open`] did
/// not tell of, such as focus moving in.
pub(crate) fn ask_for_options(ctx: &egui::Context, without: bool) {
    if without {
        ctx.request_discard("the options of a picker");
        ctx.request_repaint();
    }
}

/// The sense of an option row.
fn row_sense(look: &RowLook<'_>, disabled: bool) -> Sense {
    if disabled {
        Sense::hover()
    } else {
        crate::common::stop_sense(look.level.is_some_and(|level| level.tab_stop))
    }
}

/// What a row's kept height was measured for: the option's texts and the list's width.
fn row_height_key(option: &PickerOption, look: &RowLook<'_>, width: f32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    option.label.hash(&mut hasher);
    option.suffix.hash(&mut hasher);
    option.description.hash(&mut hasher);
    option.icon.is_some().hash(&mut hasher);
    option.swatch.is_some().hash(&mut hasher);
    option.avatar.is_some().hash(&mut hasher);
    look.size.hash(&mut hasher);
    look.checkbox.is_some().hash(&mut hasher);
    look.tree.map(|tree| tree.depth).hash(&mut hasher);
    look.level.map(|level| level.branch).hash(&mut hasher);
    width.to_bits().hash(&mut hasher);
    hasher.finish()
}

/// Names an option row and reports its choice, drawn or not.
fn describe_row(
    ui: &Ui,
    response: &Response,
    option: &PickerOption,
    look: &RowLook<'_>,
    disabled: bool,
) {
    if let Some(level) = look.level {
        // A branch is described as opening more options, outside its name.
        crate::common::access::info_chosen(
            response,
            Role::ListBoxOption,
            !disabled,
            look.selected,
            &option.label,
        );
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            let opens = level.branch.then_some(strings::CASCADER_OPENS_LEVEL);
            let described: Vec<&str> = option.described().into_iter().chain(opens).collect();
            if !described.is_empty() {
                node.set_description(described.join(". "));
            }
        });
        return;
    }
    response.describe(&|| {
        let mut name = option.label.clone();
        if let Some(suffix) = &option.suffix {
            name.push(' ');
            name.push_str(suffix);
        }
        if let Some(description) = option.described() {
            name.push(' ');
            name.push_str(description);
        }
        let role = if look.tree.is_some() {
            Role::TreeItem
        } else {
            Role::ListBoxOption
        };
        WidgetInfo::selected(role, !disabled, look.selected, name)
    });
    // A list option reports its choice as `aria-selected`, which egui leaves out.
    let tree = look.tree;
    accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_selected(look.selected);
        if let Some(tree) = tree {
            crate::common::access::set_level(node, tree.depth + 1);
            if let Some(expanded) = tree.branch {
                node.set_expanded(expanded);
            }
        }
    });
}

/// `.ui-combobox__section-header`: `padding: 4px 8px 2px`, xs strong muted.
pub(crate) fn section_header(ui: &mut Ui, text: &str) {
    let theme = Theme::of(ui);
    let font = theme.font(theme.tokens.font_size_xs, Weight::Strong);
    let text_galley = galley(ui, text, font);
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), text_galley.size().y + HEADER_PADDING),
        Sense::hover(),
    );
    response.describe(&|| WidgetInfo::labeled(Role::Heading, true, text));
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.top() + 4.0),
        text_galley,
        theme.muted(),
    );
}

/// `.ui-combobox__empty`, `.ui-combobox__create`, `.ui-combobox__load-more`: a control-tall row
/// with `padding: 2px 8px`, muted or in the accent ink.
pub(crate) fn text_row(
    ui: &mut Ui,
    id: Id,
    text: &str,
    size: Size,
    action: Option<bool>,
) -> Response {
    let role = match action {
        Some(_) => Role::ListBoxOption,
        None => Role::Label,
    };
    let min_height = size.control_height(Theme::of(ui).tokens);
    line_row(
        ui,
        (id, role, text),
        (size, ROW_PADDING / 2.0, min_height),
        action,
    )
}

/// A cascader level's loading, failure or empty message
/// (`.ui-cascader-field__status { padding: 8px }`).
pub(crate) fn status_row(ui: &mut Ui, id: Id, text: &str) -> Response {
    line_row(ui, (id, Role::Status, text), (Size::Md, 8.0, 0.0), None)
}

/// A row of text alone, `pad` above and below and 8 px beside it: an `action` when it says whether
/// it is highlighted, else muted.
fn line_row(
    ui: &mut Ui,
    (id, role, text): (Id, Role, &str),
    (size, pad, min_height): (Size, f32, f32),
    action: Option<bool>,
) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let font = theme.control_font(size, Weight::Regular);
    let width = ui.available_width();
    let mut job =
        egui::text::LayoutJob::simple(text.to_owned(), font, Color32::PLACEHOLDER, width - 16.0);
    job.wrap.max_width = width - 16.0;
    let text_galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let height = (text_galley.size().y + 2.0 * pad).max(min_height);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let sense = if action.is_some() {
        Sense::CLICK
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    response.describe(&|| WidgetInfo::labeled(role, true, text));
    if action == Some(true) {
        ui.painter()
            .rect_filled(rect, rusty_theme::radius(tokens.radius_sm), theme.hover());
    }
    let color = if action.is_some() {
        tokens.accent_ink.color()
    } else {
        theme.muted()
    };
    ui.painter().galley(
        pos2(
            rect.left() + 8.0,
            rect.center().y - text_galley.size().y / 2.0,
        ),
        text_galley,
        color,
    );
    response
}

/// The popup panel of a picker: `--ref-raised`, the border, `--ref-radius` and the shadow
/// (`.ui-combobox__popover`).
pub(crate) fn popup_frame(theme: &Theme) -> egui::Frame {
    crate::common::raised_frame(
        theme,
        rusty_theme::radius(theme.tokens.radius),
        egui::Margin::ZERO,
    )
}

/// The popup of a field, 4 px from its trigger `anchor`: as wide as its content, up to 640 px.
pub(crate) fn field_popup(theme: &Theme, anchor: Rect, placement: Placement) -> Float {
    Float {
        anchor: Some(anchor),
        placement,
        offset: 4.0,
        cross_offset: 0.0,
        flip: true,
        arrow: false,
        max_width: 640.0,
        min_width: 0.0,
        frame: popup_frame(theme),
    }
}

/// A field's trigger that opens its popup: pressed once however it is pressed, and read as `name`
/// with the text it shows.
pub(crate) fn trigger(
    ui: &Ui,
    (rect, id): (Rect, Id),
    pressable: bool,
    (role, enabled, name, shown): (Role, bool, &str, &str),
) -> Response {
    let sense = crate::common::click_sense(pressable);
    let trigger = crate::common::press::once(ui.interact(rect, id, sense));
    trigger.describe(&|| {
        let mut info = WidgetInfo::labeled(role, enabled, name);
        info.current_text_value = Some(shown.to_owned());
        info
    });
    trigger
}

/// Draws a field's trigger that holds a text: its frame, into the slot kept behind it, and
/// `text`, centred in its height, from 9 px in to `end`.
pub(crate) fn paint_trigger(
    ui: &Ui,
    slot: ShapeIdx,
    rect: Rect,
    state: FrameState,
    (text, color): (Arc<Galley>, Color32),
    end: f32,
) {
    let theme = Theme::of(ui);
    set_control_frame(ui, &theme, slot, rect, state);
    let start = rect.left() + 9.0;
    let clip = Rect::from_min_max(pos2(start, rect.top()), pos2(end, rect.bottom()));
    let at = pos2(start, rect.center().y - text.size().y / 2.0);
    ui.painter().with_clip_rect(clip).galley(at, text, color);
}

/// A small round of the trailing buttons' hover (`--ref-radius-sm`).
pub(crate) fn small_corner(theme: &Theme) -> CornerRadius {
    rusty_theme::radius(theme.tokens.radius_sm)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A list asks each row whether it holds the highlight instead of copying every row's key.
    #[test]
    fn a_row_is_at_its_own_key_and_no_other() {
        let pear = PickerOption::new("pear", "Pear");
        let plum = PickerOption::new("plum", "Plum").disabled(true);
        let rows = [
            Row::Header("Fruits"),
            Row::Option(&pear),
            Row::Option(&plum),
            Row::Create("Quince".to_owned()),
            Row::Message("No fruits".to_owned()),
        ];
        let option = |id: &str| RowKey::Option(id.to_owned());
        for key in [option("pear"), option("plum"), RowKey::Create] {
            for (index, row) in rows.iter().enumerate() {
                let same = row.key().as_ref() == Some(&key);
                assert_eq!(row.is_at(&key), same, "row {index} at {key:?}");
            }
        }
    }
}
