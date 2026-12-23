//! The collapsible parts of a property panel: sections and cards (`PropertySection`,
//! `PropertyCard`).

use std::fmt;

use egui::{
    Align, Id, Layout, Rect, Response, RichText, Sense, Shape, Stroke, Ui, UiBuilder, WidgetInfo,
    pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::{
    Actions, Columns, DynOnce, Level, Part, Sections, Tally, after_section, panel_info, report,
    space_before,
};
use crate::common::access::{accesskit_node, widget_info};
use crate::{
    Badge, BadgeVariant, Glyph, TextMatch,
    common::{focus_visible, paint_focus_inset},
    heading, strings,
};

/// What a section or a card reports.
#[derive(Debug)]
pub struct PropertyDisclosureResponse<R> {
    /// What the content returned.
    pub inner: R,
    /// The trigger; empty while the part is hidden.
    pub trigger: Response,
    /// Whether it shows its content after this frame.
    pub expanded: bool,
    /// The reader toggled it this frame (`onExpandedChange`).
    pub changed: bool,
}

impl PropertyDisclosureResponse<()> {
    /// The same response carrying what the content returned.
    fn with_inner<R>(self, inner: R) -> PropertyDisclosureResponse<R> {
        PropertyDisclosureResponse {
            inner,
            trigger: self.trigger,
            expanded: self.expanded,
            changed: self.changed,
        }
    }
}

/// What a trigger row shows.
struct Header<'h> {
    id: Id,
    title: &'h str,
    open: bool,
    enabled: bool,
    level: Option<usize>,
    overridden: bool,
    count: Option<(usize, BadgeVariant)>,
    meta: Option<&'h str>,
    summary: Option<&'h str>,
    card: bool,
    actions: Option<Actions<'h>>,
}

/// The header: the trigger (chevron, title, summary, override mark, count, meta), then the
/// actions, which never toggle the part (`.ui-property-section__header`,
/// `.ui-property-card__header`).
fn header(ui: &mut Ui, header: Header<'_>) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let width = ui.available_width();
    let origin = ui.cursor().min;
    let actions_id = header.id.with("actions-width");
    let height_id = header.id.with("trigger-height");
    let actions_width: f32 = ui.data(|data| data.get_temp(actions_id)).unwrap_or(0.0);
    let body = theme.font(tokens.font_size, Weight::Regular);
    let content_height: f32 = ui
        .data(|data| data.get_temp(height_id))
        .unwrap_or_else(|| ui.fonts_mut(|fonts| fonts.row_height(&body)));
    // Section: `padding: 10px`, a header `padding-inline-end: 6px`; card: `padding: 6px 8px`,
    // `padding-inline-end: 4px`, `border-radius: var(--ref-radius-lg)`. `gap: 4px` before the
    // actions.
    let (padding, end, corner) = if header.card {
        (vec2(8.0, 6.0), 4.0, rusty_theme::radius(tokens.radius_lg))
    } else {
        (vec2(10.0, 10.0), 6.0, egui::CornerRadius::ZERO)
    };
    let actions_room = if header.actions.is_some() && actions_width > 0.0 {
        actions_width + 4.0 + end
    } else {
        0.0
    };
    let height = content_height + padding.y * 2.0;
    let rect = Rect::from_min_size(origin, vec2((width - actions_room).max(0.0), height));
    let sense = if header.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = crate::common::press::once(ui.interact(rect, header.id.with("trigger"), sense));
    if header.enabled && (response.hovered() || response.is_pointer_button_down_on()) {
        ui.painter().rect_filled(rect, corner, theme.hover());
    }
    if focus_visible(&response) {
        // `outline: var(--ref-focus-ring); outline-offset: -2px`.
        paint_focus_inset(ui.painter(), rect, corner, &theme);
    }
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(header.id.with("parts"))
            .max_rect(rect.shrink2(padding))
            .layout(Layout::left_to_right(Align::Center)),
    );
    if !header.enabled {
        child.multiply_opacity(tokens.disabled_opacity);
    }
    // `gap: 6px`.
    child.spacing_mut().item_spacing.x = 6.0;
    let mut name = vec![header.title.to_owned()];
    // `.ui-property-section__chevron { width: 12px; height: 12px }`.
    let (chevron, _) = child.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    let glyph = if header.open {
        Glyph::ChevronDown
    } else {
        Glyph::ChevronRight
    };
    glyph.paint(child.painter(), chevron, theme.text());
    child.add(
        TextMatch::new(header.title)
            .font(theme.font(tokens.font_size, Weight::Strong))
            .color(theme.text()),
    );
    if let Some(summary) = header.summary {
        child.label(
            RichText::new(summary)
                .font(theme.font(tokens.font_size_sm, Weight::Regular))
                .color(theme.muted()),
        );
        name.push(summary.to_owned());
    }
    if header.overridden {
        // `.ui-property-section__override { width: 6px; height: 6px; background: accent-ink }`.
        let (mark, response) = child.allocate_exact_size(vec2(6.0, 6.0), Sense::hover());
        child
            .painter()
            .circle_filled(mark.center(), 3.0, theme.accent_ink());
        widget_info(&response, &|| {
            WidgetInfo::labeled(egui::Role::Image, true, strings::CONTAINS_OVERRIDES)
        });
        name.push(strings::CONTAINS_OVERRIDES.to_owned());
    }
    if let Some((count, variant)) = header.count {
        child.add(
            Badge::new(count.to_string())
                .variant(variant)
                .size(Size::Sm),
        );
        name.push(count.to_string());
    }
    if let Some(meta) = header.meta {
        child.label(RichText::new(meta).font(body).color(theme.muted()));
        name.push(meta.to_owned());
    }
    let used = child.min_rect().height();
    crate::common::keep_size(ui, height_id, content_height, used, "a section's header");
    let name = name.join(" ");
    let enabled = header.enabled;
    widget_info(&response, &|| {
        WidgetInfo::labeled(egui::Role::Button, enabled, &name)
    });
    let open = header.open;
    let level = header.level;
    accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_expanded(open);
        if let Some(level) = level {
            node.set_level(level);
        }
    });
    if let Some(actions) = header.actions {
        let start = rect.max.x + 4.0;
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(header.id.with("actions"))
                .max_rect(Rect::from_min_max(
                    pos2(start, rect.min.y),
                    pos2(origin.x + width - end, rect.max.y),
                ))
                .layout(Layout::left_to_right(Align::Center)),
        );
        // `.ui-property-section__actions { gap: 2px }`.
        child.spacing_mut().item_spacing.x = 2.0;
        actions(&mut child);
        let used = child.min_rect().width();
        crate::common::keep_size(ui, actions_id, actions_width, used, "a section's actions");
    }
    ui.allocate_rect(
        Rect::from_min_size(origin, vec2(width, height)),
        Sense::hover(),
    );
    response
}

/// Whether a section the panel manages is open, recording its start once (`SectionStart`).
fn managed_open(ui: &Ui, sections: Sections, key: &str, default: bool) -> bool {
    if let Some(seen) = sections.seen {
        let first = ui.data_mut(|data| {
            let seen = data.get_temp_mut_or_default::<Vec<String>>(seen);
            let first = !seen.iter().any(|each| each == key);
            if first {
                seen.push(key.to_owned());
            }
            first
        });
        if first && default {
            ui.data_mut(|data| {
                let keys = data.get_temp_mut_or_default::<Vec<String>>(sections.keys);
                // In an accordion only the first section that starts open opens.
                if !sections.accordion || keys.is_empty() {
                    keys.push(key.to_owned());
                }
            });
        }
    }
    ui.data(|data| data.get_temp::<Vec<String>>(sections.keys))
        .is_some_and(|keys| keys.iter().any(|each| each == key))
}

/// Opens or closes `key` among a managed panel's sections.
fn toggle_managed(ui: &Ui, sections: Sections, key: &str, open: bool) {
    ui.data_mut(|data| {
        data.insert_temp(sections.keys.with("toggled"), true);
        let keys = data.get_temp_mut_or_default::<Vec<String>>(sections.keys);
        keys.retain(|each| each != key);
        if open {
            if sections.accordion {
                keys.clear();
            }
            keys.push(key.to_owned());
        }
    });
}

/// A collapsible category of a property panel, as ui-components' `PropertySection`: a heading
/// whose trigger shows the title, an override mark and the count, trailing actions, and the
/// content. A query opens it while it holds a match and hides it otherwise
/// (RC-PROPERTY-PANEL-2).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertySection<'a> {
    title: String,
    key: Option<String>,
    default_expanded: bool,
    expanded: Option<&'a mut bool>,
    count: Option<usize>,
    count_variant: BadgeVariant,
    meta: Option<String>,
    description: Option<String>,
    hidden: bool,
    enabled: bool,
    heading_level: Option<u8>,
    actions: Option<Actions<'a>>,
}

impl fmt::Debug for PropertySection<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PropertySection")
            .field("title", &self.title)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl<'a> PropertySection<'a> {
    /// A section titled `title`, open at first.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            key: None,
            default_expanded: true,
            expanded: None,
            count: None,
            count_variant: BadgeVariant::Subtle,
            meta: None,
            description: None,
            hidden: false,
            enabled: true,
            heading_level: None,
            actions: None,
        }
    }

    /// The section's key among the panel's expanded keys; its title by default.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Whether it starts open; open by default.
    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    /// Whether it is open, held by the caller, unless the panel opens its sections.
    pub fn expanded(mut self, expanded: &'a mut bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// The count to show, zero included; the number of properties inside, when any, by default
    /// (RC-PROPERTY-PANEL-2.2).
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// The count badge's variant; subtle by default.
    pub fn count_variant(mut self, variant: BadgeVariant) -> Self {
        self.count_variant = variant;
        self
    }

    /// Passive text after the count, inside the trigger.
    pub fn meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// Supporting text at the top of the open section.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Removes the section from layout and navigation, keeping its rows' state; its rows then
    /// match no query (RC-PROPERTY-PANEL-2.5).
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    /// Enables or disables the trigger.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The trigger's heading level; one below the enclosing section's, or 3 outside any, by
    /// default.
    pub fn heading_level(mut self, level: u8) -> Self {
        self.heading_level = Some(level.clamp(1, 6));
        self
    }

    /// Buttons after the trigger; pressing them does not toggle the section
    /// (RC-PROPERTY-PANEL-2.3).
    pub fn actions(mut self, actions: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.actions = Some(Box::new(actions));
        self
    }

    /// Draws the section; `content` draws its groups, cards and rows.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> PropertyDisclosureResponse<R> {
        let mut content = DynOnce::new(content);
        let response = self.show_dyn(ui, &mut |ui| content.call(ui));
        response.with_inner(content.into_inner())
    }

    /// The body of [`Self::show`], compiled once.
    fn show_dyn(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui),
    ) -> PropertyDisclosureResponse<()> {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, content))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui),
    ) -> PropertyDisclosureResponse<()> {
        let theme = Theme::of(ui);
        let panel = panel_info(ui);
        let key = self.key.clone().unwrap_or_else(|| self.title.clone());
        let id = ui.make_persistent_id(("property-section", &key));
        // `.ui-property-section__content { padding: 0 10px 12px }`.
        let level = Level::begin(
            ui,
            id,
            Some(&self.title),
            Columns::Own(ui.available_width() - 20.0),
        );
        let filtering = level.filtering();
        let hidden = self.hidden || level.no_match();
        let sections = panel.and_then(|panel| panel.sections);
        let own_id = id.with("open");
        let open = match (sections, &self.expanded) {
            (Some(sections), _) => managed_open(ui, sections, &key, self.default_expanded),
            (None, Some(expanded)) => **expanded,
            (None, None) => ui
                .data(|data| data.get_temp(own_id))
                .unwrap_or(self.default_expanded),
        };
        // A query opens every section it keeps (RC-PROPERTY-PANEL-5.1).
        let shown = filtering || open;
        let heading_level = self
            .heading_level
            .unwrap_or_else(|| heading::next_level(ui));
        let mut changed = false;
        let mut trigger = None;
        let description = self.description.clone();
        if hidden {
            level.draw(ui, id.with("content"), false, &mut |ui| {
                heading::with_section_level(ui, heading_level, |ui| content(ui));
            });
        } else {
            // `.ui-property-section:not([hidden]) ~ .ui-property-section { border-top }`.
            if after_section(ui, level.parent.as_ref()) {
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    ui.cursor().min.y + 0.5,
                    Stroke::new(1.0, theme.border()),
                );
            }
            let _ = space_before(ui, level.parent.as_ref(), Part::Section);
            let last = level.last.unwrap_or_default();
            // Nothing is counted yet in the pass that measures a new section: a stand-in keeps the
            // badge's room in the header's height.
            let counted = level
                .last
                .map_or(Some(0), |last| (last.count > 0).then_some(last.count));
            let count = self.count.or(counted);
            let response = header(
                ui,
                Header {
                    id,
                    title: &self.title,
                    open: shown,
                    enabled: self.enabled,
                    level: Some(usize::from(heading_level)),
                    overridden: last.overridden,
                    count: count.map(|count| (count, self.count_variant)),
                    meta: self.meta.as_deref(),
                    summary: None,
                    card: false,
                    actions: self.actions,
                },
            );
            changed = response.clicked() && self.enabled && !filtering;
            trigger = Some(response);
            let mut draw = |ui: &mut Ui, framed: bool| {
                let mut body = |ui: &mut Ui| {
                    if let Some(description) = &description {
                        // `.ui-property-section__description { margin-bottom: 8px }`.
                        ui.label(
                            RichText::new(description)
                                .font(theme.font(theme.tokens.font_size_sm, Weight::Regular))
                                .color(theme.muted()),
                        );
                        ui.add_space(8.0);
                    }
                    heading::with_section_level(ui, heading_level, |ui| content(ui));
                };
                if framed {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 10,
                            right: 10,
                            top: 0,
                            bottom: 12,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            body(ui);
                        });
                } else {
                    body(ui);
                }
            };
            if shown {
                level.draw(ui, id.with("content"), true, &mut |ui| draw(ui, true));
            } else {
                changed |= level.draw_collapsed(ui, id.with("content"), &mut draw);
            }
        }
        let now_open = open != changed;
        if changed {
            match (sections, self.expanded) {
                (Some(sections), _) => toggle_managed(ui, sections, &key, now_open),
                (None, Some(expanded)) => *expanded = now_open,
                (None, None) => ui.data_mut(|data| {
                    data.insert_temp(own_id, now_open);
                }),
            }
        }
        let parent = level.parent.clone();
        let tally = level.finish(ui);
        if let Some(parent) = parent {
            report(
                ui,
                parent.tally,
                Tally {
                    matches: if self.hidden { 0 } else { tally.matches },
                    ..tally
                },
            );
        }
        PropertyDisclosureResponse {
            inner: (),
            trigger: trigger
                .unwrap_or_else(|| ui.interact(Rect::NOTHING, id.with("trigger"), Sense::hover())),
            expanded: filtering || now_open,
            changed,
        }
    }
}

/// A collapsible group of related properties inside a section, as ui-components' `PropertyCard`,
/// counted as one property of its section. A query keeps it while its title or a row inside
/// matches, and opens it (RC-PROPERTY-PANEL-3.2).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct PropertyCard<'a> {
    title: String,
    summary: Option<String>,
    overridden: bool,
    default_expanded: bool,
    expanded: Option<&'a mut bool>,
    actions: Option<Actions<'a>>,
}

impl fmt::Debug for PropertyCard<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PropertyCard")
            .field("title", &self.title)
            .field("summary", &self.summary)
            .finish_non_exhaustive()
    }
}

impl<'a> PropertyCard<'a> {
    /// A card titled `title`, closed at first.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            summary: None,
            overridden: false,
            default_expanded: false,
            expanded: None,
            actions: None,
        }
    }

    /// A short summary of the values inside, after the title.
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// A value inside overrides an inherited one; the rows inside also report it.
    pub fn overridden(mut self, overridden: bool) -> Self {
        self.overridden = overridden;
        self
    }

    /// Whether it starts open; closed by default.
    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    /// Whether it is open, held by the caller.
    pub fn expanded(mut self, expanded: &'a mut bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// Buttons after the trigger; pressing them does not toggle the card.
    pub fn actions(mut self, actions: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.actions = Some(Box::new(actions));
        self
    }

    /// Draws the card; `content` draws its rows.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> PropertyDisclosureResponse<R> {
        let mut content = DynOnce::new(content);
        let response = self.show_dyn(ui, &mut |ui| content.call(ui));
        response.with_inner(content.into_inner())
    }

    /// The body of [`Self::show`], compiled once.
    fn show_dyn(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui),
    ) -> PropertyDisclosureResponse<()> {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, content))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui),
    ) -> PropertyDisclosureResponse<()> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("property-card", &self.title));
        // `.ui-property-card__body { padding: 6px 8px 8px }` inside a 1px border.
        let level = Level::begin(
            ui,
            id,
            Some(&self.title),
            Columns::Own(ui.available_width() - 18.0),
        );
        let filtering = level.filtering();
        let title_matches = level
            .parent
            .as_ref()
            .is_none_or(|parent| parent.matches(&[&self.title]));
        // Until the rows inside have reported, the card stays shown rather than hide a match.
        let is_match = title_matches || level.last.is_none_or(|last| last.matches > 0);
        let overridden = self.overridden || level.last.is_some_and(|last| last.overridden);
        let own_id = id.with("open");
        let open = match &self.expanded {
            Some(expanded) => **expanded,
            None => ui
                .data(|data| data.get_temp(own_id))
                .unwrap_or(self.default_expanded),
        };
        let shown = if filtering { is_match } else { open };
        let mut changed = false;
        let mut trigger = None;
        if is_match {
            ui.add_space(space_before(ui, level.parent.as_ref(), Part::Card));
            let frame = ui.painter().add(Shape::Noop);
            let top = ui.cursor().min;
            let response = header(
                ui,
                Header {
                    id,
                    title: &self.title,
                    open: shown,
                    enabled: true,
                    level: None,
                    overridden,
                    count: None,
                    meta: None,
                    summary: self.summary.as_deref(),
                    card: true,
                    actions: self.actions,
                },
            );
            changed = response.clicked() && !filtering;
            let header_bottom = response.rect.max.y;
            trigger = Some(response);
            let width = ui.available_width();
            let mut draw = |ui: &mut Ui, framed: bool| {
                if framed {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 8,
                            right: 8,
                            top: 6,
                            bottom: 8,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            content(ui);
                        });
                } else {
                    content(ui);
                }
            };
            if shown {
                level.draw(ui, id.with("body"), true, &mut |ui| draw(ui, true));
            } else {
                changed |= level.draw_collapsed(ui, id.with("body"), &mut draw);
            }
            let rect = Rect::from_min_max(top, pos2(top.x + width, ui.cursor().min.y));
            let stroke = Stroke::new(1.0, theme.border());
            let mut shapes = vec![Shape::rect_stroke(
                rect,
                rusty_theme::radius(tokens.radius_lg),
                stroke,
                egui::StrokeKind::Inside,
            )];
            if shown {
                // `.ui-property-card[data-expanded] > .ui-property-card__header { border-bottom }`.
                shapes.push(Shape::hline(rect.x_range(), header_bottom - 0.5, stroke));
            }
            ui.painter().set(frame, Shape::Vec(shapes));
        } else {
            level.draw(ui, id.with("body"), false, content);
        }
        let now_open = open != changed;
        if changed {
            match self.expanded {
                Some(expanded) => *expanded = now_open,
                None => ui.data_mut(|data| {
                    data.insert_temp(own_id, now_open);
                }),
            }
        }
        let parent = level.parent.clone();
        let tally = level.finish(ui);
        if let Some(parent) = parent {
            report(
                ui,
                parent.tally,
                Tally {
                    count: 1,
                    matches: usize::from(title_matches || tally.matches > 0),
                    overridden: self.overridden || tally.overridden,
                },
            );
        }
        PropertyDisclosureResponse {
            inner: (),
            trigger: trigger
                .unwrap_or_else(|| ui.interact(Rect::NOTHING, id.with("trigger"), Sense::hover())),
            expanded: if filtering { is_match } else { now_open },
            changed,
        }
    }
}
