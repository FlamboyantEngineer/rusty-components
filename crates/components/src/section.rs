//! Section headers, sections and the expand toggle (`specs/SECTION.md`).

use egui::{
    Align, CursorIcon, Id, InnerResponse, Rect, Response, RichText, Role, Sense, Ui, UiBuilder,
    Vec2, Widget, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Glyph, Space, Stack, Variant,
    common::{
        focus_visible, galley, paint_focus_halo, remember_trail, remembered_trail, row_with_trail,
    },
    heading::{self, Heading},
};

/// The chevron button that expands and collapses a row or region (RC-EXPAND-TOGGLE-1): it
/// points to the end while collapsed and down while expanded, and is named "Expand" or
/// "Collapse".
#[must_use = "add it with `ui.add(expand_toggle)`"]
pub struct ExpandToggle<'a> {
    expanded: &'a mut bool,
    size: Size,
    label: Option<String>,
    expandable: bool,
    pending: bool,
    enabled: bool,
    glyph: Option<Glyph>,
}

impl<'a> ExpandToggle<'a> {
    /// A toggle that flips `expanded` when pressed.
    pub fn new(expanded: &'a mut bool) -> Self {
        Self {
            expanded,
            size: Size::Sm,
            label: None,
            expandable: true,
            pending: false,
            enabled: true,
            glyph: None,
        }
    }

    /// `Xs`, `Sm` (the default), `Md` or `Lg`.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// One constant name in place of "Expand" and "Collapse" (RC-EXPAND-TOGGLE-1.2).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// `false` draws an empty box of the toggle's size and no button, so rows that cannot expand
    /// keep their labels aligned (RC-EXPAND-TOGGLE-1.5).
    pub fn expandable(mut self, expandable: bool) -> Self {
        self.expandable = expandable;
        self
    }

    /// Shows the spinner in place of the chevron while children load, and refuses presses
    /// (RC-EXPAND-TOGGLE-1.8).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Whether it can be pressed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// A glyph in place of the chevron in both states (RC-EXPAND-TOGGLE-1.9).
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }
}

impl Widget for ExpandToggle<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        if !self.expandable {
            let side = self.size.control_height(theme.tokens);
            let (_, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
            crate::common::access::accesskit_node(
                ui.ctx(),
                response.id,
                &mut egui::accesskit::Node::set_hidden,
            );
            return response;
        }
        let name = self
            .label
            .clone()
            .unwrap_or_else(|| if *self.expanded { "Collapse" } else { "Expand" }.to_owned());
        let glyph = self.glyph.unwrap_or(if *self.expanded {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronRight
        });
        let response = ui.add(
            Button::icon(glyph, name.as_str())
                .variant(Variant::Ghost)
                .size(self.size)
                .pending(self.pending)
                .enabled(self.enabled),
        );
        if response.clicked() {
            *self.expanded = !*self.expanded;
        }
        let expanded = *self.expanded;
        crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_expanded(expanded);
            if self.pending {
                node.set_label(format!("{name} Loading"));
            }
        });
        response
    }
}

/// What a section header holds besides its title.
#[derive(Clone, Debug, Default)]
struct HeaderParts {
    title: String,
    description: String,
    heading_level: Option<u8>,
}

/// Titles a section: a heading, a muted description and trailing actions that wrap below in a
/// narrow container (RC-SECTION-HEADER-1).
#[must_use = "show it with `section_header.show(ui, ..)`"]
#[derive(Clone, Debug)]
pub struct SectionHeader {
    parts: HeaderParts,
}

impl SectionHeader {
    /// A header titled `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            parts: HeaderParts {
                title: title.into(),
                ..HeaderParts::default()
            },
        }
    }

    /// The supporting text under the title; empty draws none.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.parts.description = description.into();
        self
    }

    /// The heading level, 1 to 6; one below the enclosing section's by default.
    pub fn heading_level(mut self, level: u8) -> Self {
        self.parts.heading_level = Some(level.clamp(1, 6));
        self
    }

    /// Shows the header, with `actions` (buttons, a status) after the text.
    pub fn show(self, ui: &mut Ui, actions: impl FnOnce(&mut Ui)) -> Response {
        let level = self
            .parts
            .heading_level
            .unwrap_or_else(|| heading::next_level(ui));
        // By its place: two of one title keep apart, and a title may change.
        let id = ui.next_auto_id().with("section-header");
        header(ui, id, &self.parts, level, None, actions)
    }
}

/// The trigger of a collapsible section: a chevron and the title.
struct Trigger<'a> {
    expanded: &'a mut bool,
}

/// Lays out a header: the title (or the trigger), the description, then the actions; the actions
/// drop below when the text would have less than 12rem (`flex: 1 1 12rem`).
fn header(
    ui: &mut Ui,
    id: Id,
    parts: &HeaderParts,
    level: u8,
    trigger: Option<Trigger<'_>>,
    actions: impl FnOnce(&mut Ui),
) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let narrow = ui.available_width() - remembered_trail(ui, id) - 16.0 < 192.0;
    let text = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let font = theme.font(tokens.font_size_lg, Weight::Strong);
        match trigger {
            Some(trigger) => {
                let builder = UiBuilder::new()
                    .accessibility_role(Role::Heading)
                    .accessibility_label(parts.title.clone());
                ui.scope_builder(builder, |ui| {
                    let level = usize::from(level);
                    crate::common::access::accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                        node.set_level(level);
                    });
                    trigger_button(ui, &parts.title, trigger.expanded);
                });
            }
            None => {
                ui.add(Heading::new(parts.title.as_str(), level).font(font));
            }
        }
        if !parts.description.is_empty() {
            ui.label(
                RichText::new(&parts.description)
                    .font(theme.font(tokens.font_size_md, Weight::Regular))
                    .color(theme.muted()),
            );
        }
    };
    let actions = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        actions(ui);
    };
    if narrow {
        ui.scope_builder(UiBuilder::new(), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.scope_builder(UiBuilder::new(), text);
            ui.horizontal_wrapped(|ui| {
                let top = ui.cursor().min.y;
                actions(ui);
                // A row that wrapped is narrower than the actions side by side.
                if ui.cursor().min.y <= top + 0.5 {
                    remember_trail(ui, id, ui.min_rect().width());
                }
            });
        })
        .response
    } else {
        let row = row_with_trail(ui, id, Align::Min, 0.0, 16.0, text, actions);
        ui.interact(row, id.with("header"), Sense::hover())
    }
}

/// The button that toggles a collapsible section: a 16 pixel chevron, then the title.
fn trigger_button(ui: &mut Ui, title: &str, expanded: &mut bool) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let text = galley(ui, title, theme.font(tokens.font_size_lg, Weight::Strong));
    // padding: 2px 4px; gap: 4px; margin-inline-start: -4px.
    let size = vec2(4.0 + 16.0 + 4.0 + text.size().x + 4.0, text.size().y + 4.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = crate::common::press::once(response);
    let rect = rect.translate(vec2(-4.0, 0.0));
    if response.clicked() {
        *expanded = !*expanded;
    }
    let state = *expanded;
    crate::common::access::widget_info(&response, &|| {
        WidgetInfo::labeled(Role::Button, true, title)
    });
    crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_expanded(state);
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let corner = rusty_theme::radius(tokens.radius_sm);
        if response.hovered() {
            painter.rect_filled(rect, corner, theme.hover());
        }
        if focus_visible(&response) {
            paint_focus_halo(painter, rect.shrink(1.0), corner, &theme);
        }
        let chevron = if state {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronRight
        };
        chevron.paint(
            painter,
            Rect::from_center_size(
                pos2(rect.min.x + 4.0 + 8.0, rect.center().y),
                Vec2::splat(16.0),
            ),
            theme.text(),
        );
        painter.galley(
            pos2(rect.min.x + 24.0, rect.center().y - text.size().y / 2.0),
            text,
            theme.text(),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// What [`Section::show`] reports.
#[derive(Debug)]
pub struct SectionResponse<R> {
    /// The whole section.
    pub response: Response,
    /// What the content returned; `None` while a collapsible section is collapsed.
    pub inner: Option<R>,
    /// Whether a collapsible section is expanded (always `true` otherwise).
    pub expanded: bool,
}

/// A region named by its header's title, followed by its content in a stack; headings inside it
/// take the next level, and a collapsible section's title toggles its content
/// (RC-SECTION-HEADER-1.3, RC-SECTION-HEADER-2).
#[must_use = "show it with `section.show(ui, ..)`"]
#[derive(Clone, Debug)]
pub struct Section {
    parts: HeaderParts,
    space: Space,
    collapsible: bool,
    default_expanded: bool,
}

impl Section {
    /// A section titled `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            parts: HeaderParts {
                title: title.into(),
                ..HeaderParts::default()
            },
            space: Space::Xxl,
            collapsible: false,
            default_expanded: true,
        }
    }

    /// The supporting text under the title.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.parts.description = description.into();
        self
    }

    /// The heading level, 1 to 6; one below the enclosing section's by default.
    pub fn heading_level(mut self, level: u8) -> Self {
        self.parts.heading_level = Some(level.clamp(1, 6));
        self
    }

    /// The space between the header and the content and between content items; `Xxl` by
    /// default.
    pub fn space(mut self, space: Space) -> Self {
        self.space = space;
        self
    }

    /// Makes the title a trigger that shows and hides the content.
    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = collapsible;
        self
    }

    /// Whether a collapsible section starts expanded; `true` by default.
    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    /// Shows the section with `actions` in its header and `content` under it.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        actions: impl FnOnce(&mut Ui),
        content: impl FnOnce(&mut Ui) -> R,
    ) -> SectionResponse<R> {
        let level = self
            .parts
            .heading_level
            .unwrap_or_else(|| heading::next_level(ui));
        // By its place: two of one title keep apart, and a title may change.
        let id = ui.next_auto_id().with("section");
        let state_id = id.with("expanded");
        let mut expanded = !self.collapsible
            || ui
                .data(|data| data.get_temp::<bool>(state_id))
                .unwrap_or(self.default_expanded);
        let builder = UiBuilder::new()
            .accessibility_role(Role::Region)
            .accessibility_label(self.parts.title.clone());
        let InnerResponse { inner, response } = ui.scope_builder(builder, |ui| {
            Stack::new()
                .space(self.space)
                .show(ui, |ui| {
                    let trigger = self.collapsible.then_some(Trigger {
                        expanded: &mut expanded,
                    });
                    header(ui, id.with("header"), &self.parts, level, trigger, actions);
                    let mut content = Some(content);
                    let mut inner = None;
                    let mut draw = |ui: &mut Ui| {
                        heading::with_section_level(ui, level, |ui| {
                            inner = content.take().map(|content| {
                                Stack::new().space(self.space).show(ui, content).inner
                            });
                        });
                    };
                    let body = UiBuilder::new().id_salt("content");
                    if expanded {
                        ui.scope_builder(body, draw);
                    } else if crate::form::collapsed(ui) {
                        // A submit looks into the section (RC-SECTION-HEADER-2.9).
                        expanded = crate::form::unseen(ui, body, &mut draw);
                    }
                    inner
                })
                .inner
        });
        if self.collapsible {
            ui.data_mut(|data| data.insert_temp(state_id, expanded));
        }
        SectionResponse {
            response,
            inner,
            expanded,
        }
    }
}
