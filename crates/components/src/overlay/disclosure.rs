//! Disclosure and accordion (`specs/DISCLOSURE.md`).

use crate::common::access::{accesskit_node, info_labeled};
use egui::{
    Id, Key, Modifiers, Rect, Response, Sense, Stroke, Ui, UiBuilder, WidgetText, accesskit::Role,
    vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    Glyph,
    common::{focus_visible, galley, paint_focus_inset},
};

/// Controls drawn beside a trigger.
type Actions<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// Where a disclosure's indicator glyph sits (`indicatorPosition` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IndicatorPosition {
    /// Before the title, pointing to the end while collapsed and down while expanded: the default.
    #[default]
    Start,
    /// After the title, pointing down while collapsed and up while expanded.
    End,
}

/// What a disclosure reports.
#[derive(Debug)]
pub struct DisclosureResponse<R> {
    /// The trigger button.
    pub trigger: Response,
    /// Whether the panel shows after this pass.
    pub expanded: bool,
    /// Whether the reader toggled it this pass, or a form opened it for a field that blocks its
    /// submit (`onExpandedChange`).
    pub changed: bool,
    /// What the panel's content returned, while it was drawn.
    pub inner: Option<R>,
}

/// A collapsible section: a heading whose trigger shows or hides a panel (RC-DISCLOSURE-1).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct Disclosure<'a> {
    id: Id,
    title: WidgetText,
    expanded: Option<&'a mut bool>,
    default_expanded: bool,
    indicator: IndicatorPosition,
    enabled: bool,
    heading_level: usize,
    actions: Option<Actions<'a>>,
}

impl<'a> Disclosure<'a> {
    /// A disclosure titled `title`, keyed by `id_salt` within its parent, collapsed at first.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        title: impl Into<WidgetText>,
    ) -> Self {
        Self {
            id: Id::unique(id_salt),
            title: title.into(),
            expanded: None,
            default_expanded: false,
            indicator: IndicatorPosition::Start,
            enabled: true,
            heading_level: 3,
            actions: None,
        }
    }

    /// Starts expanded (`defaultExpanded`), when uncontrolled.
    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    /// Controls the state (`isExpanded`): the trigger toggles `expanded` (RC-DISCLOSURE-1.3).
    pub fn expanded(mut self, expanded: &'a mut bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// Where the indicator sits (RC-DISCLOSURE-1.4).
    pub fn indicator_position(mut self, position: IndicatorPosition) -> Self {
        self.indicator = position;
        self
    }

    /// Disables the trigger: it neither toggles nor takes focus; the panel keeps its state
    /// (RC-DISCLOSURE-1.6).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The heading level, 1 to 6 (3 by default), published to assistive technology.
    pub fn heading_level(mut self, level: usize) -> Self {
        self.heading_level = level.clamp(1, 6);
        self
    }

    /// Controls beside the trigger (`DisclosureHeader`): they never toggle the disclosure and are
    /// not part of the trigger's name (RC-DISCLOSURE-2.2).
    pub fn actions(mut self, actions: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.actions = Some(Box::new(actions));
        self
    }

    /// Draws the disclosure, its panel holding `content` while expanded or animating.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> DisclosureResponse<R> {
        crate::common::upright(ui, |ui| self.show_upright(ui, content))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> DisclosureResponse<R> {
        let id = ui.make_persistent_id(self.id);
        let state_id = id.with("expanded");
        let mut expanded = match &self.expanded {
            Some(expanded) => **expanded,
            None => ui
                .data(|data| data.get_temp::<bool>(state_id))
                .unwrap_or(self.default_expanded),
        };
        let trigger = trigger(
            ui,
            id,
            &self.title,
            expanded,
            self.indicator,
            self.enabled,
            self.heading_level,
            self.actions,
        );
        let mut changed = trigger.clicked();
        if changed {
            expanded = !expanded;
        }
        let inner = if !expanded && crate::form::collapsed(ui) {
            // A submit looks into the panel, and opens it for the first field that blocks
            // (RC-DISCLOSURE-1.7).
            let mut content = Some(content);
            let mut inner = None;
            let builder = panel_builder(ui, id, self.indicator);
            if crate::form::unseen(ui, builder, &mut |ui| {
                inner = content.take().map(|content| content(ui));
            }) {
                expanded = true;
                changed = true;
            }
            inner
        } else {
            panel(ui, id, expanded, self.indicator, content)
        };
        if let Some(target) = self.expanded {
            *target = expanded;
        } else {
            crate::common::memory::store_if_changed(ui.ctx(), state_id, expanded);
        }
        DisclosureResponse {
            trigger,
            expanded,
            changed,
            inner,
        }
    }
}

/// The trigger row: indicator, title and the caller's actions (RC-DISCLOSURE-1.1).
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn trigger(
    ui: &mut Ui,
    id: Id,
    title: &WidgetText,
    expanded: bool,
    indicator: IndicatorPosition,
    enabled: bool,
    level: usize,
    actions: Option<Actions<'_>>,
) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let enabled = enabled && ui.is_enabled();
    // `.ui-disclosure__trigger`: padding 8px 6px, a 16 px indicator and a 6 px gap.
    let padding = vec2(6.0, 8.0);
    let glyph_size = 16.0;
    let gap = 6.0;
    let title_galley = galley(
        ui,
        title.clone(),
        theme.font(tokens.font_size, Weight::Strong),
    );
    let height = title_galley.size().y.max(glyph_size) + padding.y * 2.0;
    let mut trigger_response = None;
    ui.horizontal(|ui| {
        // `.ui-disclosure__header`: a 4 px gap before the actions.
        ui.spacing_mut().item_spacing.x = 4.0;
        // The trigger takes the room the actions left at the last pass; they follow it, in
        // order, at the row's end.
        let actions_id = id.with("actions-width");
        let actions_last = ui
            .data(|data| data.get_temp::<f32>(actions_id))
            .unwrap_or(0.0);
        let actions_width = if actions.is_some() {
            actions_last + 4.0
        } else {
            0.0
        };
        let width = (ui.available_width() - actions_width).max(glyph_size + padding.x * 2.0);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (_, rect) = ui.allocate_space(vec2(width, height));
        let response = crate::common::press::once(ui.interact(rect, id.with("trigger"), sense));
        let painter = ui.painter_at(rect);
        let corner = rusty_theme::radius(tokens.radius_sm);
        if enabled && response.is_pointer_button_down_on() {
            painter.rect_filled(rect, corner, theme.pressed());
        } else if enabled && response.hovered() {
            painter.rect_filled(rect, corner, theme.hover());
        }
        if focus_visible(&response) {
            paint_focus_inset(ui.painter(), rect, corner, &theme);
        }
        let color = if enabled { theme.text() } else { theme.muted() };
        let glyph = match (indicator, expanded) {
            (IndicatorPosition::Start, false) => Glyph::ChevronRight,
            (IndicatorPosition::Start, true) | (IndicatorPosition::End, false) => {
                Glyph::ChevronDown
            }
            (IndicatorPosition::End, true) => Glyph::ChevronUp,
        };
        let inner = rect.shrink2(padding);
        let (glyph_rect, title_pos) = match indicator {
            IndicatorPosition::Start => (
                Rect::from_min_size(
                    egui::pos2(inner.left(), inner.center().y - glyph_size / 2.0),
                    egui::Vec2::splat(glyph_size),
                ),
                egui::pos2(
                    inner.left() + glyph_size + gap,
                    inner.center().y - title_galley.size().y / 2.0,
                ),
            ),
            IndicatorPosition::End => (
                Rect::from_min_size(
                    egui::pos2(
                        inner.right() - glyph_size,
                        inner.center().y - glyph_size / 2.0,
                    ),
                    egui::Vec2::splat(glyph_size),
                ),
                egui::pos2(inner.left(), inner.center().y - title_galley.size().y / 2.0),
            ),
        };
        glyph.paint(&painter, glyph_rect, color);
        painter.galley(title_pos, title_galley.clone(), color);
        let name = title.text().to_owned();
        info_labeled(&response, Role::Button, enabled, &name);
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_expanded(expanded);
            node.set_level(level);
        });
        if let Some(actions) = actions {
            let start = ui.cursor().min.x;
            let row = ui.available_rect_before_wrap();
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(row.min, vec2(row.width(), height)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            actions(&mut child);
            let used = child.min_rect();
            let taken = used.right() - start;
            // Measured anew, the row is laid out again before it shows (RC-DISCLOSURE-2.3).
            if (taken - actions_last).abs() > 0.5 {
                ui.data_mut(|data| data.insert_temp(actions_id, taken));
                ui.ctx().request_discard("disclosure actions measured");
            }
            ui.allocate_rect(used, Sense::hover());
        }
        trigger_response = Some(response);
    });
    trigger_response.unwrap_or_else(|| ui.label(""))
}

/// The panel's ui: `.ui-disclosure__panel`: padding-inline 28px 6px (6px 6px with an end
/// indicator) and 4 px spacers above and below.
fn panel_builder(ui: &Ui, id: Id, indicator: IndicatorPosition) -> UiBuilder {
    let start = match indicator {
        IndicatorPosition::Start => 28.0,
        IndicatorPosition::End => 6.0,
    };
    let top = ui.cursor().min;
    let max = Rect::from_min_size(
        egui::pos2(top.x + start, top.y + 4.0),
        vec2((ui.available_width() - start - 6.0).max(0.0), f32::INFINITY),
    );
    UiBuilder::new()
        .id_salt(id.with("panel"))
        .max_rect(max)
        .layout(egui::Layout::top_down(egui::Align::Min))
}

/// The panel: clipped to its animated height while it opens or closes (RC-DISCLOSURE-1.2).
fn panel<R>(
    ui: &mut Ui,
    id: Id,
    expanded: bool,
    indicator: IndicatorPosition,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let theme = Theme::of(ui);
    // `.ui-disclosure__panel { transition: height var(--ref-duration) ease }`.
    let openness = crate::motion::toggle(
        ui.ctx(),
        id.with("openness"),
        expanded,
        theme.tokens.duration,
        crate::motion::Ease::Smooth,
    );
    // The pass that opens it draws the content too, still clipped to nothing: focus a form moved
    // into it stays.
    if openness <= 0.0 && !expanded {
        return None;
    }
    let height_id = id.with("height");
    let full = ui.data(|data| data.get_temp::<f32>(height_id));
    let top = ui.cursor().min;
    let width = ui.available_width();
    // A panel not measured yet shows nothing while it opens: this pass measures it.
    let clip_height = match full {
        _ if openness >= 1.0 => f32::INFINITY,
        Some(full) => full * openness,
        None => 0.0,
    };
    let builder = panel_builder(ui, id, indicator);
    let mut child = ui.new_child(builder);
    let clip = Rect::from_min_size(top, vec2(width, clip_height)).intersect(ui.clip_rect());
    child.set_clip_rect(clip);
    let inner = content(&mut child);
    let measured = child.min_rect().height() + 8.0;
    if full.is_none_or(|full| (full - measured).abs() > 0.5) {
        ui.data_mut(|data| data.insert_temp(height_id, measured));
    }
    let shown = if openness < 1.0 {
        measured * openness
    } else {
        measured
    };
    ui.allocate_rect(Rect::from_min_size(top, vec2(width, shown)), Sense::hover());
    Some(inner)
}

/// A group of disclosures that expand together: one at a time by default, or several
/// (RC-DISCLOSURE-3).
#[must_use = "show it with `.show(ui, |group| …)`"]
pub struct Accordion<'a> {
    id: Id,
    multiple: bool,
    enabled: bool,
    expanded: Option<&'a mut Vec<String>>,
    default_expanded: Vec<String>,
}

impl<'a> Accordion<'a> {
    /// An accordion keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt),
            multiple: false,
            enabled: true,
            expanded: None,
            default_expanded: Vec::new(),
        }
    }

    /// Lets several disclosures stay open (`allowsMultipleExpanded`).
    pub fn allows_multiple_expanded(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    /// Disables every disclosure in the group (RC-DISCLOSURE-3.3).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The keys open at first (`defaultExpandedKeys`); one at a time, only the first opens.
    pub fn default_expanded_keys<S: Into<String>>(
        mut self,
        keys: impl IntoIterator<Item = S>,
    ) -> Self {
        self.default_expanded = keys.into_iter().map(Into::into).collect();
        self
    }

    /// Controls which disclosures are open (`expandedKeys`), in the order they opened.
    pub fn expanded_keys(mut self, keys: &'a mut Vec<String>) -> Self {
        self.expanded = Some(keys);
        self
    }

    /// Draws the group; `content` adds its disclosures with [`AccordionUi::item`].
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut AccordionUi<'_>) -> R) -> R {
        crate::common::upright(ui, |ui| self.show_upright(ui, content))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright<R>(self, ui: &mut Ui, content: impl FnOnce(&mut AccordionUi<'_>) -> R) -> R {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id);
        let keys_id = id.with("keys");
        let mut keys = match &self.expanded {
            Some(keys) => (*keys).clone(),
            None => ui
                .data(|data| data.get_temp::<Vec<String>>(keys_id))
                .unwrap_or_else(|| self.default_expanded.clone()),
        };
        if !self.multiple {
            keys.truncate(1);
        }
        let top = ui.cursor().min.y;
        let left = ui.max_rect().left();
        let width = ui.available_width();
        let mut group = AccordionUi {
            ui,
            id,
            keys,
            multiple: self.multiple,
            enabled: self.enabled,
            triggers: Vec::new(),
            separators: Vec::new(),
        };
        let inner = content(&mut group);
        let AccordionUi {
            ui,
            keys,
            triggers,
            separators,
            ..
        } = group;
        // `.ui-disclosure-group`: borders above, below and between the disclosures.
        let bottom = ui.min_rect().bottom().max(top);
        let stroke = Stroke::new(1.0, theme.border());
        for y in std::iter::once(top)
            .chain(separators)
            .chain(std::iter::once(bottom))
        {
            ui.painter().hline(left..=left + width, y, stroke);
        }
        move_between_triggers(ui, &triggers);
        if let Some(target) = self.expanded {
            *target = keys;
        } else {
            ui.data_mut(|data| data.insert_temp(keys_id, keys));
        }
        inner
    }
}

/// `ArrowDown` and `ArrowUp` move between the group's enabled triggers, wrapping; Home and End go to
/// the first and last (RC-DISCLOSURE-4.2).
fn move_between_triggers(ui: &Ui, triggers: &[(Id, bool)]) {
    let enabled: Vec<Id> = triggers
        .iter()
        .filter(|(_, enabled)| *enabled)
        .map(|(id, _)| *id)
        .collect();
    let Some(focused) = ui.memory(egui::Memory::focused) else {
        return;
    };
    let Some(index) = enabled.iter().position(|id| *id == focused) else {
        return;
    };
    let count = enabled.len();
    let target = ui.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
            Some((index + 1) % count)
        } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            Some((index + count - 1) % count)
        } else if input.consume_key(Modifiers::NONE, Key::Home) {
            Some(0)
        } else if input.consume_key(Modifiers::NONE, Key::End) {
            Some(count - 1)
        } else {
            None
        }
    });
    if let Some(&target) = target.and_then(|target| enabled.get(target)) {
        ui.memory_mut(|memory| {
            memory.request_focus(target);
            // egui moves focus by arrow keys on its own too: the key is handled here.
            memory.move_focus(egui::FocusDirection::None);
        });
    }
}

/// Adds disclosures to an [`Accordion`].
pub struct AccordionUi<'u> {
    ui: &'u mut Ui,
    id: Id,
    keys: Vec<String>,
    multiple: bool,
    enabled: bool,
    triggers: Vec<(Id, bool)>,
    separators: Vec<f32>,
}

impl AccordionUi<'_> {
    /// Adds the disclosure `key`, titled `title` (`AccordionItem`); its panel holds `content`.
    pub fn item<R>(
        &mut self,
        key: impl Into<String>,
        title: impl Into<WidgetText>,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> DisclosureResponse<R> {
        self.item_with(key, title, |disclosure| disclosure, content)
    }

    /// [`Self::item`], with `change` setting the disclosure's own options (indicator, enabled,
    /// actions).
    pub fn item_with<'a, R>(
        &mut self,
        key: impl Into<String>,
        title: impl Into<WidgetText>,
        change: impl FnOnce(Disclosure<'a>) -> Disclosure<'a>,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> DisclosureResponse<R> {
        let key = key.into();
        if !self.triggers.is_empty() {
            self.separators.push(self.ui.cursor().min.y);
        }
        let mut expanded = self.keys.contains(&key);
        let disclosure = change(
            Disclosure::new(self.id.with(&key), title).indicator_position(IndicatorPosition::Start),
        );
        let enabled = disclosure.enabled && self.enabled;
        let response = disclosure
            .enabled(enabled)
            .expanded(&mut expanded)
            .show(self.ui, content);
        self.triggers.push((response.trigger.id, enabled));
        if response.changed {
            self.keys.retain(|open| *open != key);
            if expanded {
                if !self.multiple {
                    self.keys.clear();
                }
                self.keys.push(key);
            }
        }
        response
    }
}
