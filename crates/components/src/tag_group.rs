//! Tag group: a focusable collection of tags (`specs/TAG-GROUP.md`, after ui-components'
//! `TagGroup` and `labs/reference/tag-group.css`).

use std::collections::BTreeSet;

use egui::{
    Color32, CornerRadius, Event, FontId, Id, IdSalt, Key, Modifiers, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, accesskit, pos2, vec2,
};
use rusty_theme::{Flavor, Theme, Weight};

use crate::common::access::accesskit_node;
use crate::common::keys::removal_pressed;
use crate::common::memory;
use crate::common::rove::Group;
use crate::common::text_edit::{BareText, select_all};
use crate::common::{access::Describe as _, setters};
use crate::{
    Glyph, SelectionMode, Tone,
    common::focus_visible,
    fit::{Arrows, Seat, Step, one_line, step_pressed},
    strings,
};

/// The scale of a tag group's tags (`size`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TagGroupSize {
    /// 18 pixels high.
    Sm,
    /// 22 pixels high. The default.
    #[default]
    Md,
    /// 26 pixels high.
    Lg,
}

/// One tag of a [`TagGroup`] (`Tag`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Tag {
    key: String,
    text: String,
    tone: Option<Tone>,
    disabled: bool,
}

impl Tag {
    /// A tag keyed `key` in its group, reading `text`.
    pub fn new(key: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            text: text.into(),
            tone: None,
            disabled: false,
        }
    }

    setters! {
        /// The tag's tone; the group's by default.
        tone(tone: Tone) = Some(tone);
        /// Leaves the tag out of the keyboard path, of selection and of removal.
        disabled(disabled: bool) = disabled;
    }

    /// The tag's key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The tag's text.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// A focusable collection of tags, as ui-components' `TagGroup` (RC-TAG-GROUP-1): one tab stop,
/// the arrow keys move between tags and wrap, and a removable group offers a remove button on
/// each enabled tag and removes the focused tag with Delete or Backspace.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut tags = vec![rusty_components::Tag::new("a", "Alpha")];
/// # let mut selection = std::collections::BTreeSet::new();
/// use rusty_components::TagGroup;
/// let group = TagGroup::new("Labels").removable(true).show(ui, &tags, &mut selection);
/// tags.retain(|tag| !group.removed.contains(&tag.key().to_owned()));
/// # });
/// ```
#[must_use = "show it with `.show(ui, ..)`"]
pub struct TagGroup {
    label: String,
    size: TagGroupSize,
    tone: Tone,
    removable: bool,
    selection_mode: SelectionMode,
    empty_state: Option<String>,
    enabled: bool,
    read_only: bool,
    id_salt: Option<IdSalt>,
}

/// What [`TagGroup::show`] reports.
#[derive(Debug)]
pub struct TagGroupResponse {
    /// The whole group.
    pub response: Response,
    /// The keys of the tags to remove (`onRemove`): the focused tag, every selected tag when it
    /// is selected, or the tag whose remove button was pressed.
    pub removed: Vec<String>,
    /// The selection changed (`onSelectionChange`).
    pub selection_changed: bool,
}

impl TagGroup {
    /// A group named `label` (`aria-label`).
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            size: TagGroupSize::Md,
            tone: Tone::Neutral,
            removable: false,
            selection_mode: SelectionMode::None,
            empty_state: None,
            enabled: true,
            read_only: false,
            id_salt: None,
        }
    }

    setters! {
        /// The scale; `Md` by default.
        size(size: TagGroupSize) = size;
        /// The tone of every tag that sets none; neutral by default.
        tone(tone: Tone) = tone;
        /// Lets the tags be removed (`onRemove`): a remove button on each enabled tag, and Delete or
        /// Backspace on the focused one (RC-TAG-GROUP-1.3).
        removable(removable: bool) = removable;
        /// How many tags the reader may select; none by default (RC-TAG-GROUP-1.4).
        selection_mode(mode: SelectionMode) = mode;
        /// Shown in place of the tags while there are none.
        empty_state(text: impl Into<String>) = Some(text.into());
        /// Disables every tag.
        enabled(enabled: bool) = enabled;
        /// Shows the tags, and which are selected, without letting the reader remove or select one;
        /// they still take focus (RC-TAG-GROUP-1.6).
        read_only(read_only: bool) = read_only;
    }

    /// Names the kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Shows `tags`, selecting into `selection` by key.
    pub fn show(
        self,
        ui: &mut Ui,
        tags: &[Tag],
        selection: &mut BTreeSet<String>,
    ) -> TagGroupResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui, tags, selection))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(
        self,
        ui: &mut Ui,
        tags: &[Tag],
        selection: &mut BTreeSet<String>,
    ) -> TagGroupResponse {
        let theme = Theme::of(ui);
        let id = ui
            .make_persistent_id(self.id_salt.unwrap_or_else(|| {
                crate::common::memory::own_salt(ui, ("tag-group", &self.label))
            }));
        let look = TagLook::of_size(&theme, self.size);
        let enabled = self.enabled && ui.is_enabled();
        let read_only = self.read_only || crate::form::read_only(ui);
        let width = ui.available_width();
        let top_left = ui.cursor().min;
        if tags.is_empty() {
            let response = match &self.empty_state {
                Some(text) => {
                    // `.ui-tag-group__empty { color: muted; font-size: sm; font-style: italic }`.
                    ui.label(
                        crate::common::rich(
                            &theme,
                            text,
                            theme.font(theme.tokens.font_size_sm, Weight::Regular),
                        )
                        .italics()
                        .color(theme.muted()),
                    )
                }
                None => ui.allocate_exact_size(vec2(0.0, 0.0), Sense::hover()).1,
            };
            set_group_node(ui, response.id, &self.label);
            return TagGroupResponse {
                response,
                removed: Vec::new(),
                selection_changed: false,
            };
        }
        let mut layout = TagsLayout {
            id,
            tags,
            look: &look,
            tone: self.tone,
            removable: self.removable && enabled && !read_only,
            read_only,
            selection_mode: self.selection_mode,
            enabled,
            wrap_ends: true,
            editing: None,
            editable: false,
            focus_after_remove: None,
        };
        let members = crate::common::access::Members::of(ui);
        let widths = layout.widths(ui, width);
        let places = flow(top_left, width, &widths, look.height, GAP);
        let outcome = layout.show(ui, &places, selection);
        let bottom = places
            .iter()
            .map(|rect| rect.max.y)
            .fold(top_left.y, f32::max);
        let used = Rect::from_min_max(top_left, pos2(top_left.x + width, bottom));
        ui.allocate_rect(used, Sense::hover());
        let response = ui.interact(used, id, Sense::hover());
        members.join(&response);
        set_group_node(ui, id, &self.label);
        TagGroupResponse {
            response,
            removed: outcome.removed,
            selection_changed: outcome.selection_changed,
        }
    }
}

/// `.ui-tag-group__list { gap: 4px }`.
pub(crate) const GAP: f32 = 4.0;

fn set_group_node(ui: &Ui, id: Id, label: &str) {
    let label = label.to_owned();
    accesskit_node(ui.ctx(), id, &mut |node| {
        node.set_role(accesskit::Role::Grid);
        node.set_label(label.as_str());
    });
}

/// How a group's tags are sized and set.
pub(crate) struct TagLook {
    pub height: f32,
    pub pad: f32,
    pub font: FontId,
}

impl TagLook {
    /// `.ui-tag-group__tag { height: 22px; padding: 0 8px; font-size: sm }`, 18/6/2xs at `sm`,
    /// 26/10/font-size at `lg`.
    pub fn of_size(theme: &Theme, size: TagGroupSize) -> Self {
        let tokens = theme.tokens;
        let (height, pad, font) = match size {
            TagGroupSize::Sm => (18.0, 6.0, tokens.font_size_2xs),
            TagGroupSize::Md => (22.0, 8.0, tokens.font_size_sm),
            TagGroupSize::Lg => (26.0, 10.0, tokens.font_size),
        };
        Self {
            height,
            pad,
            font: theme.font(font, Weight::Regular),
        }
    }
}

/// Lays out boxes of `widths` from `top_left`, wrapping into rows of `height` within `width`.
pub(crate) fn flow(
    top_left: egui::Pos2,
    width: f32,
    widths: &[f32],
    height: f32,
    gap: f32,
) -> Vec<Rect> {
    let mut x = top_left.x;
    let mut y = top_left.y;
    let mut places = Vec::with_capacity(widths.len());
    for &item in widths {
        if x > top_left.x && x + item > top_left.x + width {
            x = top_left.x;
            y += height + gap;
        }
        let item = item.min(width);
        places.push(Rect::from_min_size(pos2(x, y), vec2(item, height)));
        x += item + gap;
    }
    places
}

/// A tag being edited in place: its index, the draft and whether the field refused it.
pub(crate) struct TagEditing<'e> {
    pub index: usize,
    pub draft: &'e mut String,
    pub invalid: bool,
    /// The editor takes focus this frame, with its text selected.
    pub focus: bool,
}

/// What a frame of tags reported.
#[derive(Default)]
pub(crate) struct TagsOutcome {
    pub removed: Vec<String>,
    pub selection_changed: bool,
    /// Enter, F2 or a double click asked to edit the tag at this index.
    pub open_edit: Option<usize>,
    /// The arrow toward the input was pressed on the last tag.
    pub leave_end: bool,
    /// The editor's response, while a tag is edited.
    pub editor: Option<Response>,
    /// A tag holds focus.
    pub focused: bool,
}

/// The tags of a group or a tags input, laid out by [`flow`].
pub(crate) struct TagsLayout<'t, 'e> {
    pub id: Id,
    pub tags: &'t [Tag],
    pub look: &'t TagLook,
    pub tone: Tone,
    pub removable: bool,
    /// A press selects nothing.
    pub read_only: bool,
    pub selection_mode: SelectionMode,
    pub enabled: bool,
    /// The arrows wrap from the last tag to the first; in a tags input the last tag's arrow
    /// returns to the input instead.
    pub wrap_ends: bool,
    pub editing: Option<TagEditing<'e>>,
    /// Enter, F2 and a double click ask to edit a tag.
    pub editable: bool,
    /// Where focus goes once a tag is removed; the neighbouring tag by default.
    pub focus_after_remove: Option<Id>,
}

/// `.ui-tag-group__remove { width: 16px; height: 16px }`, `gap: 4px`, and the tag's end padding
/// of 3px beside it.
pub(crate) const REMOVE: f32 = 16.0;
pub(crate) const REMOVE_END: f32 = 3.0;

impl TagsLayout<'_, '_> {
    pub fn tag_id(&self, index: usize) -> Id {
        match self.tags.get(index) {
            Some(tag) => self.id.with(("tag", &tag.key)),
            None => self.id.with(("tag", index)),
        }
    }

    fn usable(&self, index: usize) -> bool {
        self.enabled && self.tags.get(index).is_some_and(|tag| !tag.disabled)
    }

    fn shows_remove(&self, index: usize) -> bool {
        self.removable && self.usable(index) && !self.is_edited(index)
    }

    fn is_edited(&self, index: usize) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|edit| edit.index == index)
    }

    /// Each tag's width, the edited one at the editor's (`width: 12ch`), each at most `max`.
    pub fn widths(&self, ui: &Ui, max: f32) -> Vec<f32> {
        (0..self.tags.len())
            .map(|index| {
                if self.is_edited(index) {
                    let ch = ui.fonts_mut(|fonts| fonts.glyph_width(&self.look.font, '0'));
                    return (ch * 12.0 + 2.0 * self.look.pad).min(max);
                }
                let text = self
                    .tags
                    .get(index)
                    .map_or(0.0, |tag| text_width(ui, &tag.text, &self.look.font));
                let end = if self.shows_remove(index) {
                    GAP + REMOVE + REMOVE_END
                } else {
                    self.look.pad
                };
                (self.look.pad + text + end).min(max)
            })
            .collect()
    }

    /// Draws the tags at `places` and handles their keys and presses (RC-TAG-GROUP-1).
    pub fn show(
        &mut self,
        ui: &mut Ui,
        places: &[Rect],
        selection: &mut BTreeSet<String>,
    ) -> TagsOutcome {
        let theme = Theme::of(ui);
        let count = self.tags.len();
        let memory_id = self.id.with("stop");
        let remembered: Option<String> = memory::load(ui.ctx(), memory_id);
        let seat_id = self.id.with("seat");
        let mut seat: Seat = memory::load(ui.ctx(), seat_id).unwrap_or_default();
        if let Some(heir) = seat.heir(ui, self.tags, Tag::key, |index| self.usable(index)) {
            ui.memory_mut(|memory| memory.request_focus(self.tag_id(heir)));
            ui.ctx().request_repaint();
        }
        let focused = (0..count).find(|index| ui.memory(|m| m.has_focus(self.tag_id(*index))));
        let stop = focused
            .or_else(|| {
                remembered
                    .as_ref()
                    .and_then(|key| self.tags.iter().take(count).position(|tag| &tag.key == key))
                    .filter(|index| self.usable(*index))
            })
            .or_else(|| (0..count).find(|index| self.usable(*index)));
        let mut out = TagsOutcome::default();
        let mut move_to = None;
        let mut remove_at: Option<Vec<usize>> = None;
        for (index, (&rect, tag)) in places.iter().zip(self.tags).enumerate().take(count) {
            let tag_id = self.tag_id(index);
            let usable = self.usable(index);
            let sense = if !usable {
                Sense::hover()
            } else if stop == Some(index) {
                Sense::click()
            } else {
                Sense::CLICK
            };
            let members = crate::common::access::Members::of(ui);
            let response = crate::common::press::once(ui.interact(rect, tag_id, sense));
            let is_selected = self.selection_mode.holds(selection, &tag.key);
            let shows_remove = self.shows_remove(index);
            let text = tag.text.clone();
            let ring = response.has_focus() && focus_visible(&response);
            let describe = shows_remove && ring;
            let selectable = self.selection_mode != SelectionMode::None;
            response.describe(&|| egui::WidgetInfo::labeled(egui::Role::Row, usable, &text));
            accesskit_node(ui.ctx(), tag_id, &mut |node| {
                if selectable {
                    node.set_selected(is_selected);
                }
                if !usable {
                    node.set_disabled();
                }
                if describe {
                    node.set_description(strings::REMOVE_TAG_DESCRIPTION);
                }
            });
            if usable
                && ui.input(|input| {
                    input.has_accesskit_action_request(tag_id, accesskit::Action::Focus)
                })
            {
                ui.memory_mut(|memory| memory.request_focus(tag_id));
            }
            let editing_this = self.is_edited(index);
            if usable && !editing_this && response.clicked() {
                ui.memory_mut(|memory| memory.request_focus(tag_id));
                if selectable && !self.read_only && self.selection_mode.toggle(selection, &tag.key)
                {
                    out.selection_changed = true;
                }
            }
            if usable && self.editable && response.double_clicked() {
                out.open_edit = Some(index);
            }
            if response.has_focus() {
                out.focused = true;
                memory::store(ui.ctx(), memory_id, tag.key.clone());
                crate::fit::hold_arrows_of(ui, tag_id);
                self.keys(ui, index, &mut out, &mut move_to, &mut remove_at, selection);
            }

            let painter = paint_tag(
                ui,
                &theme,
                rect,
                &TagState {
                    tone: tag.tone.unwrap_or(self.tone),
                    usable,
                    selected: is_selected,
                    hovered: selectable && !self.read_only && usable && response.hovered(),
                    ring,
                },
            );

            if editing_this {
                self.editor(ui, rect, &theme, &mut out);
                members.join_id(ui.ctx(), tag_id);
                continue;
            }
            let end = if shows_remove {
                GAP + REMOVE + REMOVE_END
            } else {
                self.look.pad
            };
            let text_rect = Rect::from_min_max(
                pos2(rect.min.x + self.look.pad, rect.min.y),
                pos2(rect.max.x - end, rect.max.y),
            );
            let (galley, _) = one_line(
                ui,
                &tag.text,
                self.look.font.clone(),
                theme.text(),
                text_rect.width(),
            );
            painter.galley(
                pos2(text_rect.min.x, rect.center().y - galley.size().y / 2.0),
                galley,
                theme.text(),
            );
            if shows_remove {
                let button = Rect::from_center_size(
                    pos2(rect.max.x - REMOVE_END - REMOVE / 2.0, rect.center().y),
                    vec2(REMOVE, REMOVE),
                );
                let remove_id = tag_id.with("remove");
                let remove = ui.interact(button, remove_id, Sense::CLICK);
                let name = format!("{} {}", strings::REMOVE, tag.text);
                remove.describe(&|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                paint_remove(&painter, &remove, &theme);
                if remove.clicked() {
                    remove_at = Some(vec![index]);
                }
            }
            members.join_id(ui.ctx(), tag_id);
        }
        let held =
            focused.and_then(|index| Some((self.tags.get(index)?.key(), self.tag_id(index))));
        seat.note(self.tags, Tag::key, held);
        memory::store(ui.ctx(), seat_id, seat);
        if let Some(indices) = remove_at {
            out.removed = indices
                .iter()
                .filter_map(|index| self.tags.get(*index))
                .map(|tag| tag.key.clone())
                .collect();
            let target = self.focus_after_remove.or_else(|| {
                let first = *indices.iter().min().unwrap_or(&0);
                let kept = |at: &usize| self.usable(*at) && !indices.contains(at);
                (first..count)
                    .find(kept)
                    .or_else(|| (0..first).rev().find(kept))
                    .map(|at| self.tag_id(at))
            });
            if let Some(target) = target {
                ui.memory_mut(|memory| memory.request_focus(target));
            }
        }
        if let Some(next) = move_to {
            ui.memory_mut(|memory| memory.request_focus(self.tag_id(next)));
        }
        out
    }

    /// The keys of the focused tag: arrows, Home and End move, Space and Enter select, Delete
    /// and Backspace remove, and Enter or F2 edit where tags are editable.
    fn keys(
        &self,
        ui: &Ui,
        index: usize,
        out: &mut TagsOutcome,
        move_to: &mut Option<usize>,
        remove_at: &mut Option<Vec<usize>>,
        selection: &BTreeSet<String>,
    ) {
        if self.is_edited(index) {
            return;
        }
        let count = self.tags.len();
        let usable = |at: usize| self.usable(at);
        let keys = Group {
            arrows: Arrows::Both,
            wraps: self.wrap_ends,
            ends: true,
        };
        let target = keys.target(ui, self.tag_id(index), index, count, usable);
        if target.is_some() {
            *move_to = target;
        } else if step_pressed(ui, Arrows::Both, false) == Some(Step::Next) {
            out.leave_end = !self.wrap_ends;
        }
        if self.editable
            && ui.input_mut(|input| {
                crate::common::press::take(input, Modifiers::NONE, Key::Enter)
                    || input.consume_key(Modifiers::NONE, Key::F2)
            })
        {
            out.open_edit = Some(index);
            return;
        }
        // In a tags input a held Backspace began in the text: it removes no tag
        // (RC-TAGS-INPUT-1.4).
        if self.focus_after_remove.is_some() {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    !matches!(
                        event,
                        Event::Key {
                            key: Key::Backspace,
                            repeat: true,
                            ..
                        }
                    )
                });
            });
        }
        if self.removable && removal_pressed(ui) {
            let indices = if self
                .tags
                .get(index)
                .is_some_and(|tag| self.selection_mode.holds(selection, &tag.key))
            {
                self.tags
                    .iter()
                    .enumerate()
                    .take(count)
                    .filter(|(at, tag)| {
                        self.selection_mode.holds(selection, &tag.key) && usable(*at)
                    })
                    .map(|(at, _)| at)
                    .collect()
            } else {
                vec![index]
            };
            *remove_at = Some(indices);
        }
    }

    /// The text box that takes an edited tag's place (`.ui-tags-input__editor`).
    fn editor(&mut self, ui: &mut Ui, rect: Rect, theme: &Theme, out: &mut TagsOutcome) {
        let Some(edit) = self.editing.as_mut() else {
            return;
        };
        let editor_id = self.id.with(("editor", edit.index));
        // `height: calc(var(--ref-control-height) - 10px); padding: 0 4px; border: 1px solid
        // focus; border-radius: sm; background: field-fill`, inside the tag's height less 4.
        let frame = Rect::from_center_size(
            rect.center(),
            vec2(rect.width(), (rect.height() - 4.0).max(12.0)),
        );
        let corner = rusty_theme::radius(theme.tokens.radius_sm);
        let border = if edit.invalid {
            theme.tokens.danger.color()
        } else {
            theme.focus()
        };
        ui.painter()
            .rect_filled(frame, corner, theme.tokens.field_fill.color());
        ui.painter()
            .rect_stroke(frame, corner, Stroke::new(1.0, border), StrokeKind::Inside);
        if edit.focus {
            ui.memory_mut(|memory| memory.request_focus(editor_id));
            select_all(ui, editor_id, edit.draft);
        }
        let inner = frame.shrink2(vec2(5.0, 1.0));
        let line = crate::common::edit_line(ui, &self.look.font);
        let text_rect = Rect::from_center_size(inner.center(), vec2(inner.width(), line));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
        let look = BareText {
            color: Some(theme.text()),
            enabled: ui.is_enabled(),
            frame: Some(frame),
            ..BareText::new(editor_id, &self.look.font, text_rect.width())
        };
        let response = look.show(&mut child, edit.draft).response.response;
        let tag = self
            .tags
            .get(edit.index)
            .map(|tag| tag.text.clone())
            .unwrap_or_default();
        let label = strings::edit_value(&tag);
        crate::text_field::describe_text(ui.ctx(), editor_id, Some(&label), edit.invalid, false);
        out.editor = Some(response);
    }
}

fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER)
            .size()
            .x
    })
    .ceil()
}

/// How one tag's body looks this frame.
pub(crate) struct TagState {
    pub tone: Tone,
    pub usable: bool,
    pub selected: bool,
    /// Hovered where a press selects it.
    pub hovered: bool,
    pub ring: bool,
}

/// Paints a tag's remove button: its hover and press, and the cross.
pub(crate) fn paint_remove(painter: &egui::Painter, button: &Response, theme: &Theme) {
    let centre = button.rect.center();
    if button.hovered() {
        painter.circle_filled(centre, REMOVE / 2.0, theme.hover());
    }
    if button.is_pointer_button_down_on() {
        painter.circle_filled(centre, REMOVE / 2.0, theme.pressed());
    }
    // `.ui-tag-group__remove .ui-icon { width: 12px; height: 12px }`.
    let icon = Rect::from_center_size(centre, vec2(12.0, 12.0));
    Glyph::XMark.paint(painter, icon, theme.muted());
}

/// Paints a tag's body and gives the painter for what it holds, faded when it is disabled.
pub(crate) fn paint_tag(ui: &Ui, theme: &Theme, rect: Rect, look: &TagState) -> egui::Painter {
    // `.ui-tag-group__tag[data-disabled] { opacity: var(--ref-disabled-opacity) }`.
    let mut painter = ui.painter().clone();
    if !look.usable {
        painter.multiply_opacity(theme.disabled_opacity());
    }
    let corner = CornerRadius::same(255);
    let (fill, border) = if look.tone == Tone::Neutral {
        (theme.surface(), theme.border())
    } else {
        let tone_fill = look.tone.fill(theme);
        (
            rusty_theme::Theme::mix(theme.canvas(), tone_fill, theme.tokens.tint_subtle),
            rusty_theme::Theme::mix(theme.canvas(), tone_fill, theme.tokens.tint_border),
        )
    };
    let fill = if look.selected {
        // In the dark shadcn look the accent is a grey, whose tint looks like the surface of the
        // other tags (RC-TAG-GROUP-1.4).
        let share = match theme.flavor {
            Flavor::Shadcn if theme.dark => theme.tokens.tint_strong,
            Flavor::Reference | Flavor::Shadcn => theme.tokens.tint,
        };
        theme.tint(theme.accent(), share)
    } else {
        fill
    };
    let border = if look.hovered {
        theme.border_strong()
    } else {
        border
    };
    painter.rect_filled(rect, corner, fill);
    painter.rect_stroke(rect, corner, Stroke::new(1.0, border), StrokeKind::Inside);
    if look.ring {
        // `outline: var(--ref-focus-ring); outline-offset: 1px`.
        ui.painter().rect_stroke(
            rect.expand(3.0),
            CornerRadius::same(corner.nw.saturating_add(3)),
            Stroke::new(2.0, theme.focus()),
            StrokeKind::Inside,
        );
    }
    painter
}
