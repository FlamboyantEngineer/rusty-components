//! The completion list (ui-components `CompletionList`, `labs/reference/completion-list.css`): a
//! floating listbox of completions for an editor that keeps focus and owns the caret, with the
//! active option's documentation, an empty state and a footer. It draws options only: the editor
//! moves the active option, names it as its active descendant and inserts it. The matching rules
//! (RC-COMPLETION-LIST-2.1) live here too.

use std::sync::Arc;

use egui::{
    Color32, Context, Galley, Id, Order, Rect, Sense, Stroke, Ui, WidgetInfo, accesskit::Role,
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::sort::OrderOnce as _;
use crate::{
    Placement, PlacementAlign,
    common::press::pressed_within,
    overlay::{Float, height_left},
    picker::popup_frame,
    strings,
};

/// A completion a text control or an editor offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    /// The text shown and matched, and inserted unless `insert_text` says otherwise.
    pub label: String,
    /// A short explanation shown beside the label.
    pub description: Option<String>,
    /// What the completion is (`keyword`, `function`, `field`, …), shown as a tag.
    pub kind: Option<String>,
    /// Longer documentation shown under the list while the completion is active.
    pub documentation: Option<String>,
    /// The text inserted in place of the label; in a code editor, a snippet with `${…}` fields.
    pub insert_text: Option<String>,
    /// The group whose heading the completion shows under, with its neighbours of that group.
    pub group: Option<String>,
}

impl Completion {
    /// A completion that shows and inserts `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// A short explanation beside the label.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// What the completion is, shown as a tag tinted by it.
    #[must_use]
    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    /// Documentation shown while the completion is active.
    #[must_use]
    pub fn documentation(mut self, documentation: impl Into<String>) -> Self {
        self.documentation = Some(documentation.into());
        self
    }

    /// The text inserted instead of the label.
    #[must_use]
    pub fn insert_text(mut self, text: impl Into<String>) -> Self {
        self.insert_text = Some(text.into());
        self
    }

    /// The group the completion shows under.
    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// What the completion inserts: its `insert_text`, or else its label.
    pub fn inserted(&self) -> &str {
        self.insert_text.as_deref().unwrap_or(&self.label)
    }
}

/// Whether `index` of `label` starts a word: the label's start, after a space, `.`, `_`, `-`, `/`
/// or `:`, or at a lowercase-to-uppercase change.
fn is_word_start(label: &[char], index: usize) -> bool {
    let Some(&previous) = index.checked_sub(1).and_then(|at| label.get(at)) else {
        return true;
    };
    let Some(&character) = label.get(index) else {
        return false;
    };
    previous.is_whitespace()
        || matches!(previous, '.' | '_' | '-' | '/' | ':')
        || (character.is_uppercase() && !previous.is_uppercase())
}

/// How many characters `query` skips in `lower` as a subsequence from `first`.
fn gaps_from(lower: &[char], query: &[char], first: usize) -> Option<usize> {
    let mut gaps = 0;
    let mut at = first + 1;
    for character in query.get(1..).unwrap_or_default() {
        let found = at
            + lower
                .get(at..)
                .unwrap_or_default()
                .iter()
                .position(|c| c == character)?;
        if found > at {
            gaps += 1;
        }
        at = found + 1;
    }
    Some(gaps)
}

/// How well `label` matches `query`, ignoring case (RC-COMPLETION-LIST-2.1): 0 when it starts
/// with it, 1 when a word in it does, more for a scattered match whose characters start at a
/// word; `None` for no match.
pub fn score_completion(label: &str, query: &str) -> Option<usize> {
    let lower_label = label.to_lowercase();
    let lower_query = query.to_lowercase();
    if lower_label.starts_with(&lower_query) {
        return Some(0);
    }
    let original: Vec<char> = label.chars().collect();
    let lower: Vec<char> = label
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    let needle: Vec<char> = query
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    let first = *needle.first()?;
    lower
        .iter()
        .enumerate()
        .filter(|&(index, &character)| character == first && is_word_start(&original, index))
        .map(|(index, _)| index)
        .filter_map(|index| gaps_from(&lower, &needle, index))
        .min()
        .map(|gaps| 1 + gaps)
}

/// The completions matching `query`, best first and otherwise in their order: labels that start
/// with it, then labels whose words hold its characters in order (RC-COMPLETION-LIST-2.1). A
/// label equal to the query is left out; an empty query keeps them all.
pub fn match_completions<'c>(completions: &'c [Completion], query: &str) -> Vec<&'c Completion> {
    if query.is_empty() {
        return completions.iter().collect();
    }
    let mut scored: Vec<(usize, &Completion)> = completions
        .iter()
        .filter(|completion| completion.label != query)
        .filter_map(|completion| {
            score_completion(&completion.label, query).map(|score| (score, completion))
        })
        .collect();
    scored.order_by_key(|(score, _)| *score);
    scored
        .into_iter()
        .map(|(_, completion)| completion)
        .collect()
}

/// The accessibility id of option `index` of the list `list`, which an editor names as its
/// active descendant.
pub fn completion_option_id(list: Id, index: usize) -> Id {
    list.with(("option", index))
}

/// The keys an open list took this frame.
#[cfg(any(feature = "code", feature = "conversation", feature = "rich-text"))]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ListKeys {
    /// Up (-1) or Down (1).
    pub step: isize,
    /// Enter or Tab: pick the active option.
    pub choose: bool,
    /// The choosing key is Enter, which breaks the line when no option is there to pick.
    #[cfg(feature = "conversation")]
    pub enter: bool,
    /// Escape: close the list at this text and caret.
    pub dismiss: bool,
}

#[cfg(any(feature = "code", feature = "rich-text"))]
impl ListKeys {
    /// Takes the open list's keys out of this frame's input; keys an input method owns are left
    /// alone.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's keys: only the named ones act here, and egui adds more"
    )]
    pub(crate) fn take(ui: &Ui) -> Self {
        use egui::{Event, Key, Modifiers};
        let mut keys = Self::default();
        ui.input_mut(|input| {
            let composing = input
                .events
                .iter()
                .any(|event| matches!(event, Event::Ime(_)));
            if composing {
                return;
            }
            for event in &input.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                    && modifiers.is_none()
                {
                    match key {
                        Key::ArrowDown => keys.step += 1,
                        Key::ArrowUp => keys.step -= 1,
                        Key::Enter | Key::Tab => {
                            keys.choose = true;
                            #[cfg(feature = "conversation")]
                            {
                                keys.enter = *key == Key::Enter;
                            }
                        }
                        Key::Escape => keys.dismiss = true,
                        _ => {}
                    }
                }
            }
            for key in [
                Key::ArrowDown,
                Key::ArrowUp,
                Key::Enter,
                Key::Tab,
                Key::Escape,
            ] {
                while input.consume_key(Modifiers::NONE, key) {}
            }
        });
        keys
    }

    /// The option of `count` that is active after the arrows, from `active`, wrapping.
    pub(crate) fn step_from(self, active: usize, count: usize) -> usize {
        let count = count.max(1).cast_signed();
        (active.cast_signed() + self.step)
            .rem_euclid(count)
            .cast_unsigned()
    }
}

/// A list of completions against an anchor (RC-COMPLETION-LIST-1).
#[must_use = "show it with `.show(ctx)`"]
pub struct CompletionList<'a> {
    id: Id,
    anchor: Rect,
    items: &'a [&'a Completion],
    active: Option<usize>,
    label: Option<&'a str>,
    flip: bool,
    empty_state: Option<&'a str>,
    footer: Option<&'a str>,
    scroll_to_active: bool,
}

/// What a completion list reports.
#[derive(Clone, Debug)]
pub struct CompletionListResponse {
    /// Where the list was drawn.
    pub rect: Rect,
    /// The option the pointer moved onto, which the editor makes active.
    pub hovered: Option<usize>,
    /// The option pressed, which the editor inserts.
    pub action: Option<usize>,
    /// A press landed on the list: the editor keeps (or takes back) focus.
    pub pressed_inside: bool,
}

impl<'a> CompletionList<'a> {
    /// A list of `items` under `id`, against `anchor` on the screen (an editor's caret, or its
    /// frame).
    pub fn new(id: Id, anchor: Rect, items: &'a [&'a Completion]) -> Self {
        Self {
            id,
            anchor,
            items,
            active: None,
            label: None,
            flip: true,
            empty_state: None,
            footer: None,
            scroll_to_active: false,
        }
    }

    /// The active option, drawn on the selected fill.
    pub fn active(mut self, active: Option<usize>) -> Self {
        self.active = active;
        self
    }

    /// Names the listbox; "Suggestions" by default.
    pub fn label(mut self, label: &'a str) -> Self {
        self.label = Some(label);
        self
    }

    /// `false` keeps the list below the anchor even when there is more room above it.
    pub fn flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    /// What shows instead of the options while there are none; without it the list stays closed.
    pub fn empty_state(mut self, text: &'a str) -> Self {
        self.empty_state = Some(text);
        self
    }

    /// A line after the options, such as a match count and key hints.
    pub fn footer(mut self, text: &'a str) -> Self {
        self.footer = Some(text);
        self
    }

    /// Scrolls the active option into view within the list, as after an arrow key.
    pub fn scroll_to_active(mut self, scroll: bool) -> Self {
        self.scroll_to_active = scroll;
        self
    }

    /// Draws the list for the text `text_id`, which keeps focus and has option `active` as its
    /// active descendant. The option the pointer moved onto becomes the active one.
    #[cfg(any(feature = "code", feature = "rich-text"))]
    pub(crate) fn show_for(
        self,
        ui: &Ui,
        text_id: Id,
        active: &mut usize,
    ) -> Option<CompletionListResponse> {
        let list_id = self.id;
        let row = completion_option_id(list_id, *active);
        let shown = self.active(Some(*active)).show(ui.ctx());
        accesskit_node(ui.ctx(), text_id, &mut |node| {
            node.set_active_descendant(row.accesskit_id());
            node.push_controlled(list_id.accesskit_id());
        });
        let shown = shown?;
        if let Some(index) = shown.hovered {
            *active = index;
        }
        if shown.pressed_inside {
            ui.memory_mut(|memory| memory.request_focus(text_id));
        }
        Some(shown)
    }

    /// Draws the list on the dropdown layer; `None` while it has nothing to show.
    pub fn show(self, ctx: &Context) -> Option<CompletionListResponse> {
        if self.items.is_empty() && self.empty_state.is_none() {
            return None;
        }
        let theme = Theme::of_ctx(ctx);
        let look = Look::of(ctx, &theme, self.items);
        // `width: max-content; min-width: 120px; max-width: min(420px, 100vw - 16px)`.
        let room = ctx.content_rect().width() - 16.0;
        // The documentation and footer lines count towards the content's width:
        // `.ui-completion-list__documentation { max-width: 320px; padding: 4px 9px }`.
        let documentation = self
            .active
            .and_then(|index| self.items.get(index))
            .and_then(|item| item.documentation.as_deref());
        let note_font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        let note_width = |text: &str, max: f32| {
            ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(text.to_owned(), note_font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
            .min(max)
                + 18.0
        };
        let content = documentation
            .map(|text| note_width(text, 320.0))
            .into_iter()
            .chain(self.footer.map(|text| note_width(text, f32::INFINITY)))
            .fold(look.width, f32::max);
        let width = content.clamp(120.0, 420.0_f32.min(room.max(120.0)));
        let float = Float {
            anchor: Some(self.anchor),
            placement: Placement::BOTTOM.align(PlacementAlign::Start),
            // `DEFAULT_DROPDOWN_OFFSET`.
            offset: 4.0,
            cross_offset: 0.0,
            flip: self.flip,
            arrow: false,
            max_width: width,
            min_width: width,
            frame: popup_frame(&theme).inner_margin(0),
        };
        let mut hovered = None;
        let mut action = None;
        let ((), rect, _, _) = float.show(ctx, self.id.with("popup"), Order::Foreground, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            if self.items.is_empty() {
                self.empty(ui, &theme);
                return;
            }
            let (pointed, pressed) = self.listbox(ui, &theme, &look);
            hovered = pointed;
            action = pressed;
            // The panel's inside, between its 1px border.
            let left = ui.max_rect().left();
            let across = left..=left + width - 2.0;
            if let Some(text) = documentation {
                note(ui, &theme, text, 320.0, across.clone());
            }
            if let Some(text) = self.footer {
                note(ui, &theme, text, f32::INFINITY, across);
            }
        });
        let pressed_inside = pressed_within(ctx, rect);
        Some(CompletionListResponse {
            rect,
            hovered,
            action,
            pressed_inside,
        })
    }

    /// The empty state: `padding: 6px 9px`, muted, a status that takes the list's id.
    fn empty(&self, ui: &mut Ui, theme: &Theme) {
        let text = self.empty_state.unwrap_or_default();
        let response = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(9, 6))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(text)
                        .font(theme.font(theme.tokens.font_size_md, Weight::Regular))
                        .color(theme.muted()),
                );
            })
            .response;
        let status = ui.interact(response.rect, self.id, Sense::hover());
        status.describe(&|| WidgetInfo::labeled(Role::Status, true, text));
    }

    /// The listbox (`max-height: 240px; padding: 3px`). Answers the option the pointer moved
    /// onto and the one pressed.
    fn listbox(&self, ui: &mut Ui, theme: &Theme, look: &Look) -> (Option<usize>, Option<usize>) {
        let mut hovered = None;
        let mut action = None;
        let moved = ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO);
        let scroll = egui::ScrollArea::vertical()
            .id_salt(self.id.with("scroll"))
            .max_height(height_left(ui).min(240.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::same(3))
                    .show(ui, |ui| {
                        let mut group: Option<&str> = None;
                        for (index, item) in self.items.iter().enumerate() {
                            if item.group.as_deref() != group {
                                group = item.group.as_deref();
                                if let Some(heading) = group {
                                    group_heading(ui, theme, heading, index > 0);
                                }
                            }
                            let active = self.active == Some(index);
                            let response = option_row(ui, theme, look, item, index, active);
                            let response = ui.interact(
                                response,
                                completion_option_id(self.id, index),
                                Sense::CLICK,
                            );
                            let name = match &item.description {
                                Some(description) => format!("{} {description}", item.label),
                                None => item.label.clone(),
                            };
                            response.describe(&|| {
                                WidgetInfo::labeled(Role::ListBoxOption, true, &name)
                            });
                            accesskit_node(ui.ctx(), response.id, &mut |node| {
                                node.set_selected(active);
                            });
                            if response.hovered() && moved && !active {
                                hovered = Some(index);
                            }
                            if response.clicked() {
                                action = Some(index);
                            }
                            if active && self.scroll_to_active {
                                ui.scroll_to_rect(response.rect, None);
                            }
                        }
                    });
            });
        let label = self.label.unwrap_or(strings::SUGGESTIONS).to_owned();
        accesskit_node(ui.ctx(), self.id, &mut |node| {
            node.set_role(Role::ListBox);
            node.set_label(label.as_str());
        });
        ui.interact(scroll.inner_rect, self.id, Sense::hover());
        (hovered, action)
    }
}

/// The laid-out columns of a list: each item's kind tag, label and description, and the widths
/// the columns take.
struct Look {
    rows: Vec<RowLook>,
    kind_width: f32,
    label_width: f32,
    description_width: f32,
    width: f32,
}

struct RowLook {
    kind: Option<(Arc<Galley>, Color32)>,
    label: Arc<Galley>,
    description: Option<Arc<Galley>>,
}

impl Look {
    fn of(ctx: &Context, theme: &Theme, items: &[&Completion]) -> Self {
        let tokens = &theme.tokens;
        let label_font = theme.font(tokens.font_size_md, Weight::Regular);
        let small = theme.font(tokens.font_size_sm, Weight::Regular);
        let tag = theme.font(tokens.font_size_2xs, Weight::Medium);
        // `.ui-completion-list__description { max-width: 12em }`.
        let description_max = 12.0 * tokens.font_size_sm;
        let rows: Vec<RowLook> = ctx.fonts_mut(|fonts| {
            items
                .iter()
                .map(|item| RowLook {
                    kind: item.kind.as_ref().map(|kind| {
                        let color = kind_color(theme, kind);
                        (
                            fonts.layout_no_wrap(kind.clone(), tag.clone(), color),
                            color,
                        )
                    }),
                    label: fonts.layout_no_wrap(
                        item.label.clone(),
                        label_font.clone(),
                        theme.text(),
                    ),
                    description: item.description.as_ref().map(|text| {
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            text.clone(),
                            small.clone(),
                            theme.muted(),
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(description_max);
                        fonts.layout_job(job)
                    }),
                })
                .collect()
        });
        // `.ui-completion-list__option[data-kind]::before { padding: 0 4px; margin-inline-end:
        // 6px }`; `.ui-completion-list__description { margin-inline-start: 12px }`.
        let kind_width = rows
            .iter()
            .filter_map(|row| {
                row.kind
                    .as_ref()
                    .map(|(galley, _)| galley.size().x + 8.0 + 6.0)
            })
            .fold(0.0, f32::max);
        let label_width = rows
            .iter()
            .map(|row| row.label.size().x)
            .fold(0.0, f32::max);
        let description_width = rows
            .iter()
            .filter_map(|row| {
                row.description
                    .as_ref()
                    .map(|galley| galley.size().x + 12.0)
            })
            .fold(0.0, f32::max);
        // The listbox's `padding: 3px` and the option's `padding: 2px 6px` on both sides.
        let width = kind_width + label_width + description_width + 2.0 * (3.0 + 6.0) + 2.0;
        Self {
            rows,
            kind_width,
            label_width,
            description_width,
            width,
        }
    }
}

/// The tone of a kind's tag: keywords, functions, fields, values and people each in their own
/// category color, others muted.
fn kind_color(theme: &Theme, kind: &str) -> Color32 {
    let tokens = &theme.tokens;
    match kind {
        "keyword" | "operator" => tokens.category_0.color(),
        "function" | "method" | "snippet" => tokens.category_2.color(),
        "field" | "property" | "column" => tokens.category_5.color(),
        "value" | "variable" | "constant" => tokens.category_3.color(),
        "person" | "mention" => tokens.category_6.color(),
        _ => theme.muted(),
    }
}

/// One option: `min-height: var(--ref-control-height-xs); padding: 2px 6px`, the kind tag, the
/// label and the description on one line, the active one on the selected fill.
fn option_row(
    ui: &mut Ui,
    theme: &Theme,
    look: &Look,
    item: &Completion,
    index: usize,
    active: bool,
) -> Rect {
    let tokens = &theme.tokens;
    let Some(row) = look.rows.get(index) else {
        return Rect::NOTHING;
    };
    let width = ui.available_width();
    let label_room = (width - 12.0 - look.kind_width - look.description_width)
        .max(look.label_width.min(8.0 * tokens.font_size_md));
    let label = if row.label.size().x > label_room {
        let mut job = egui::text::LayoutJob::simple(
            item.label.clone(),
            theme.font(tokens.font_size_md, Weight::Regular),
            theme.text(),
            label_room,
        );
        job.wrap.break_anywhere = true;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    } else {
        row.label.clone()
    };
    let height = (label.size().y + 4.0).max(tokens.control_height_xs);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, rusty_theme::radius(tokens.radius), theme.selected());
    }
    let first_line = label
        .rows
        .first()
        .map_or(label.size().y, |placed| placed.height());
    let top = if label.rows.len() > 1 {
        rect.top() + 2.0
    } else {
        rect.center().y - first_line / 2.0
    };
    let mut x = rect.left() + 6.0;
    if let Some((tag, color)) = &row.kind {
        let tag_rect = Rect::from_min_size(
            pos2(x, top + (first_line - tag.size().y * 1.2) / 2.0),
            vec2(tag.size().x + 8.0, tag.size().y * 1.2),
        );
        painter.rect_filled(
            tag_rect,
            rusty_theme::radius(tokens.radius_xs),
            theme.tint(*color, tokens.tint),
        );
        painter.galley(tag_rect.center() - tag.size() / 2.0, tag.clone(), *color);
    }
    x += look.kind_width;
    painter.galley(pos2(x, top), label, theme.text());
    if let Some(description) = &row.description {
        let color = if active { theme.text() } else { theme.muted() };
        let right = rect.right() - 6.0;
        let at = pos2(
            right - description.size().x,
            top + (first_line - description.size().y) / 2.0,
        );
        painter
            .with_clip_rect(rect)
            .galley(at, description.clone(), color);
    }
    rect
}

/// A group's heading: `padding: 4px 6px 2px`, muted, extra-small strong type, a little room
/// after an earlier group.
fn group_heading(ui: &mut Ui, theme: &Theme, text: &str, after_group: bool) {
    if after_group {
        ui.add_space(4.0);
    }
    let font = theme.font(theme.tokens.font_size_xs, Weight::Strong);
    let galley = ui.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font, theme.muted()));
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + 6.0),
        Sense::hover(),
    );
    ui.painter().galley(
        pos2(rect.left() + 6.0, rect.top() + 4.0),
        galley,
        theme.muted(),
    );
    response.describe(&|| WidgetInfo::labeled(Role::Heading, true, text));
}

/// The documentation or footer line: `padding: 4px 9px`, a rule above, small muted type.
fn note(
    ui: &mut Ui,
    theme: &Theme,
    text: &str,
    max_width: f32,
    across: std::ops::RangeInclusive<f32>,
) {
    let y = ui.cursor().top();
    ui.painter()
        .hline(across, y, Stroke::new(1.0, theme.border()));
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.set_max_width(max_width);
            crate::common::muted_text(ui, text, theme.tokens.font_size_sm);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(completions: &[Completion], query: &str) -> Vec<String> {
        match_completions(completions, query)
            .into_iter()
            .map(|completion| completion.label.clone())
            .collect()
    }

    // RC-COMPLETION-LIST-2.1: prefixes first, then word starts, in their order; a label equal to
    // the query is left out and an empty query keeps them all.
    #[test]
    fn prefixes_come_before_word_starts() {
        let completions: Vec<Completion> = ["getItem", "itemCount", "item", "lastItem", "kite"]
            .into_iter()
            .map(Completion::new)
            .collect();
        assert_eq!(
            labels(&completions, "item"),
            ["itemCount", "getItem", "lastItem"]
        );
        assert_eq!(labels(&completions, "IC"), ["itemCount"]);
        assert_eq!(labels(&completions, "").len(), 5);
    }

    // RC-COMPLETION-LIST-2.1: 0 for a prefix, 1 for a word prefix, more when scattered.
    #[test]
    fn scores_rank_matches() {
        assert_eq!(score_completion("Lyon", "ly"), Some(0));
        assert_eq!(score_completion("new-york", "york"), Some(1));
        assert_eq!(score_completion("new-york", "nyk"), Some(3));
        assert_eq!(score_completion("kale", "x"), None);
        assert_eq!(score_completion("saturday", "ur"), None);
    }
}
