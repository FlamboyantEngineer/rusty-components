//! The completion list (ui-components `CompletionList`, `labs/reference/completion-list.css`): a
//! floating listbox of completions for an editor that keeps focus and owns the caret, with the
//! active option's documentation, an empty state and a footer. It draws options only: the editor
//! moves the active option, names it as its active descendant and inserts it. The matching rules
//! (RC-COMPLETION-LIST-2.1) live here too.

use std::sync::Arc;

use egui::{
    Color32, Context, FontId, Galley, Id, Order, Rect, Response, Sense, Stroke, Ui, WidgetInfo,
    accesskit::Role, epaint::text::FontsView, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::access::Describe as _;
use crate::common::access::accesskit_node;
use crate::common::part::slice_part;
use crate::common::sort::OrderOnce as _;
use crate::text_match::fold_letters;
use crate::{
    Placement, PlacementAlign,
    common::{memory, press::pressed_within, setters},
    list_view::AUTO_VIRTUALIZE_ROWS,
    overlay::{Float, height_left},
    picker::{popup_frame, window::RowWindow},
    strings,
};

/// The listbox's `max-height: 240px`.
const MAX_HEIGHT: f32 = 240.0;
/// A group heading's `padding: 4px 6px 2px`, above and below its text.
const HEADING_PADDING: f32 = 6.0;
/// The room above the heading of a later group.
const GROUP_GAP: f32 = 4.0;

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

    setters! {
        /// A short explanation beside the label.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// What the completion is, shown as a tag tinted by it.
        #[must_use]
        kind(kind: impl Into<String>) = Some(kind.into());
        /// Documentation shown while the completion is active.
        #[must_use]
        documentation(documentation: impl Into<String>) = Some(documentation.into());
        /// The text inserted instead of the label.
        #[must_use]
        insert_text(text: impl Into<String>) = Some(text.into());
        /// The group the completion shows under.
        #[must_use]
        group(group: impl Into<String>) = Some(group.into());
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
    for character in slice_part(query, 1..) {
        let found = at
            + slice_part(lower, at..)
                .iter()
                .position(|c| c == character)?;
        if found > at {
            gaps += 1;
        }
        at = found + 1;
    }
    Some(gaps)
}

/// How well `label` matches `query`, ignoring case, composition and accents
/// (RC-COMPLETION-LIST-2.1): 0 when it starts with it, 1 when a word in it does, more for a
/// scattered match whose characters start at a word; `None` for no match.
pub fn score_completion(label: &str, query: &str) -> Option<usize> {
    score_folded(label, &folded_query(query))
}

/// `query` as labels are matched.
fn folded_query(query: &str) -> Vec<char> {
    fold_letters(query).into_iter().map(|(c, _)| c).collect()
}

/// [`score_completion`] of a query already folded.
fn score_folded(label: &str, needle: &[char]) -> Option<usize> {
    let folded = fold_letters(label);
    let lower: Vec<char> = folded.iter().map(|&(c, _)| c).collect();
    if lower.starts_with(needle) {
        return Some(0);
    }
    // A word starts in the label as written, where each folded character came from.
    let original: Vec<char> = label.chars().collect();
    let first = *needle.first()?;
    folded
        .iter()
        .enumerate()
        .filter(|&(_, &(character, from))| character == first && is_word_start(&original, from))
        .filter_map(|(index, _)| gaps_from(&lower, needle, index))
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
    let needle = folded_query(query);
    let mut scored: Vec<(usize, &Completion)> = completions
        .iter()
        .filter(|completion| completion.label != query)
        .filter_map(|completion| {
            score_folded(&completion.label, &needle).map(|score| (score, completion))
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
    /// Takes the open list's keys out of this frame's input; keys an input method owns and keys
    /// pressed with a modifier are left alone.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's keys: only the named ones act here, and egui adds more"
    )]
    pub(crate) fn take(ui: &Ui) -> Self {
        use egui::{Event, Key};
        let mut keys = Self::default();
        ui.input_mut(|input| {
            let composing = input
                .events
                .iter()
                .any(|event| matches!(event, Event::Ime(_)));
            if composing {
                return;
            }
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if !modifiers.is_none() {
                    return true;
                }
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
                    _ => return true,
                }
                false
            });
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

    setters! {
        /// The active option, drawn on the selected fill.
        active(active: Option<usize>) = active;
        /// Names the listbox; "Suggestions" by default.
        label(label: &'a str) = Some(label);
        /// `false` keeps the list below the anchor even when there is more room above it.
        flip(flip: bool) = flip;
        /// What shows instead of the options while there are none; without it the list stays closed.
        empty_state(text: &'a str) = Some(text);
        /// A line after the options, such as a match count and key hints.
        footer(text: &'a str) = Some(text);
        /// Scrolls the active option into view within the list, as after an arrow key.
        scroll_to_active(scroll: bool) = scroll;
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
        let look = if self.items.len() > AUTO_VIRTUALIZE_ROWS {
            Look::kept(ctx, &theme, self.id.with("widths"), self.items)
        } else {
            Look::of(ctx, &theme, self.items)
        };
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
                    crate::common::rich(
                        theme,
                        text,
                        theme.font(theme.tokens.font_size_md, Weight::Regular),
                    )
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
        let members = crate::common::access::Members::of(ui);
        let scroll = egui::ScrollArea::vertical()
            .id_salt(self.id.with("scroll"))
            .max_height(height_left(ui).min(MAX_HEIGHT))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::same(3))
                    .show(ui, |ui| {
                        let mut option = |ui: &mut Ui, index: usize| {
                            let response = self.option(ui, theme, look, index)?;
                            let active = self.active == Some(index);
                            if response.hovered() && moved && !active {
                                hovered = Some(index);
                            }
                            if response.clicked() {
                                action = Some(index);
                            }
                            Some(response)
                        };
                        let entries = self.entries();
                        let mut entry = |ui: &mut Ui, index: usize| match entries.get(index)? {
                            Entry::Heading { text, spaced } => {
                                group_heading(ui, theme, text, *spaced);
                                None
                            }
                            Entry::Option(index) => option(ui, *index),
                        };
                        if self.items.len() > AUTO_VIRTUALIZE_ROWS {
                            self.near_entries(ui, theme, look, &entries, &mut entry);
                            return;
                        }
                        for index in 0..entries.len() {
                            let response = entry(ui, index);
                            let at = entries.get(index).and_then(Entry::option);
                            if let Some(response) = response
                                && self.scroll_to_active
                                && self.active == at
                            {
                                ui.scroll_to_rect(response.rect, None);
                            }
                        }
                    });
            });
        let label = self.label.unwrap_or(strings::SUGGESTIONS).to_owned();
        let listbox = ui.interact(scroll.inner_rect, self.id, Sense::hover());
        accesskit_node(ui.ctx(), self.id, &mut |node| {
            node.set_role(Role::ListBox);
            node.set_size_of_set(self.items.len());
            node.set_label(label.as_str());
        });
        members.join(&listbox);
        (hovered, action)
    }

    /// The options in order, each group's under its heading (RC-COMPLETION-LIST-1.6).
    fn entries(&self) -> Vec<Entry<'a>> {
        let mut entries = Vec::with_capacity(self.items.len());
        let mut group: Option<&str> = None;
        for (index, item) in self.items.iter().enumerate() {
            if item.group.as_deref() != group {
                group = item.group.as_deref();
                let spaced = index > 0;
                entries.extend(group.map(|text| Entry::Heading { text, spaced }));
            }
            entries.push(Entry::Option(index));
        }
        entries
    }

    /// Draws the entries near the view and the active option (RC-COMPLETION-LIST-1.7).
    fn near_entries(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        look: &Look,
        entries: &[Entry<'_>],
        draw: &mut dyn FnMut(&mut Ui, usize) -> Option<Response>,
    ) {
        let at = self
            .active
            .and_then(|active| (entries.iter()).position(|entry| entry.option() == Some(active)));
        let window = RowWindow {
            id: self.id.with("heights"),
            key: egui::util::hash((look.key, ui.available_width().to_bits())),
            gap: 0.0,
            reach: MAX_HEIGHT,
            at,
            scroll: self.scroll_to_active,
        };
        let guess = |ui: &Ui| {
            let heading = theme.font(theme.tokens.font_size_xs, Weight::Strong);
            let heading = ui.fonts_mut(|fonts| fonts.row_height(&heading)) + HEADING_PADDING;
            let height = |entry: &Entry<'_>| match entry {
                Entry::Heading { spaced, .. } => heading + if *spaced { GROUP_GAP } else { 0.0 },
                Entry::Option(_) => theme.tokens.control_height_xs,
            };
            entries.iter().map(height).collect()
        };
        window.show(ui, &guess, draw);
    }

    /// Draws option `index`, named by its label and description.
    fn option(&self, ui: &mut Ui, theme: &Theme, look: &Look, index: usize) -> Option<Response> {
        let item = self.items.get(index)?;
        let active = self.active == Some(index);
        let rect = option_row(ui, theme, look, item, active);
        let response = ui.interact(rect, completion_option_id(self.id, index), Sense::CLICK);
        let name = match &item.description {
            Some(description) => format!("{} {description}", item.label),
            None => item.label.clone(),
        };
        response.describe(&|| WidgetInfo::labeled(Role::ListBoxOption, true, &name));
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_selected(active);
            node.set_position_in_set(index);
        });
        Some(response)
    }
}

/// One line of the list.
enum Entry<'a> {
    /// A group's heading, `spaced` from the options before it.
    Heading { text: &'a str, spaced: bool },
    /// The option of this index.
    Option(usize),
}

impl Entry<'_> {
    fn option(&self) -> Option<usize> {
        match self {
            Self::Option(index) => Some(*index),
            Self::Heading { .. } => None,
        }
    }
}

/// The widths the kind, label and description columns of a list take.
#[derive(Clone, Copy)]
struct Look {
    /// Tells the items and the type they were measured in from others, in a list kept by
    /// [`Look::kept`].
    key: u64,
    kind_width: f32,
    label_width: f32,
    description_width: f32,
    width: f32,
}

/// The laid-out columns of an item: its kind tag, label and description.
struct RowLook {
    kind: Option<(Arc<Galley>, Color32)>,
    label: Arc<Galley>,
    description: Option<Arc<Galley>>,
}

/// The fonts of the kind, label and description columns.
struct ColumnFonts {
    tag: FontId,
    label: FontId,
    small: FontId,
    /// `.ui-completion-list__description { max-width: 12em }`.
    description_max: f32,
}

impl ColumnFonts {
    fn of(theme: &Theme) -> Self {
        let tokens = &theme.tokens;
        Self {
            tag: theme.font(tokens.font_size_2xs, Weight::Medium),
            label: theme.font(tokens.font_size_md, Weight::Regular),
            small: theme.font(tokens.font_size_sm, Weight::Regular),
            description_max: 12.0 * tokens.font_size_sm,
        }
    }

    fn row(&self, fonts: &mut FontsView<'_>, theme: &Theme, item: &Completion) -> RowLook {
        RowLook {
            kind: item.kind.as_ref().map(|kind| {
                let tag = fonts.layout_no_wrap(kind.clone(), self.tag.clone(), theme.text());
                (tag, kind_color(theme, kind))
            }),
            label: fonts.layout_no_wrap(item.label.clone(), self.label.clone(), theme.text()),
            description: item.description.as_ref().map(|text| {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    text.clone(),
                    self.small.clone(),
                    theme.muted(),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(self.description_max);
                fonts.layout_job(job)
            }),
        }
    }
}

impl Look {
    fn of(ctx: &Context, theme: &Theme, items: &[&Completion]) -> Self {
        let columns = ColumnFonts::of(theme);
        let (mut kind_width, mut label_width, mut description_width) = (0.0_f32, 0.0_f32, 0.0_f32);
        ctx.fonts_mut(|fonts| {
            for item in items {
                let row = columns.row(fonts, theme, item);
                label_width = label_width.max(row.label.size().x);
                // `.ui-completion-list__option[data-kind]::before { padding: 0 4px;
                // margin-inline-end: 6px }`.
                if let Some((tag, _)) = &row.kind {
                    kind_width = kind_width.max(tag.size().x + 8.0 + 6.0);
                }
                // `.ui-completion-list__description { margin-inline-start: 12px }`.
                if let Some(description) = &row.description {
                    description_width = description_width.max(description.size().x + 12.0);
                }
            }
        });
        // The listbox's `padding: 3px` and the option's `padding: 2px 6px` on both sides.
        let width = kind_width + label_width + description_width + 2.0 * (3.0 + 6.0) + 2.0;
        Self {
            key: 0,
            kind_width,
            label_width,
            description_width,
            width,
        }
    }

    /// [`Look::of`] measured once for the same items in the same type while the list is open.
    fn kept(ctx: &Context, theme: &Theme, id: Id, items: &[&Completion]) -> Self {
        let columns = ColumnFonts::of(theme);
        let texts = |item: &&Completion| {
            egui::util::hash((&item.label, &item.kind, &item.description, &item.group))
        };
        let key = egui::util::hash((
            [&columns.tag, &columns.label, &columns.small],
            ctx.pixels_per_point().to_bits(),
            items.iter().map(texts).collect::<Vec<u64>>(),
        ));
        let kept = memory::recall_drawn(ctx, id).filter(|kept: &Self| kept.key == key);
        let look = kept.unwrap_or_else(|| Self {
            key,
            ..Self::of(ctx, theme, items)
        });
        memory::keep_drawn(ctx, id, look);
        look
    }
}

/// The color a kind's tag is tinted with, under a word in the text color: keywords, functions,
/// fields, values and people each in their own category color, others muted.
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
fn option_row(ui: &mut Ui, theme: &Theme, look: &Look, item: &Completion, active: bool) -> Rect {
    let tokens = &theme.tokens;
    let row = ui.fonts_mut(|fonts| ColumnFonts::of(theme).row(fonts, theme, item));
    let width = ui.available_width();
    let label_room = (width - 12.0 - look.kind_width - look.description_width)
        .max(look.label_width.min(8.0 * tokens.font_size_md));
    let label = if row.label.size().x > label_room {
        let job = egui::text::LayoutJob::simple(
            item.label.clone(),
            theme.font(tokens.font_size_md, Weight::Regular),
            theme.text(),
            label_room,
        );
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
        painter.galley(
            tag_rect.center() - tag.size() / 2.0,
            tag.clone(),
            theme.text(),
        );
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
        ui.add_space(GROUP_GAP);
    }
    let font = theme.font(theme.tokens.font_size_xs, Weight::Strong);
    let galley = ui.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font, theme.muted()));
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + HEADING_PADDING),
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

    // RC-COMPLETION-LIST-2.1: case, composition and accents fold away on both sides, and a word
    // start is read in the label as written.
    #[test]
    fn accents_and_composition_fold_away() {
        let completions: Vec<Completion> = ["José", "Cafe\u{301}", "Ñandú", "Crème brûlée"]
            .into_iter()
            .map(Completion::new)
            .collect();
        assert_eq!(labels(&completions, "jose"), ["José"]);
        assert_eq!(labels(&completions, "Caf\u{e9}"), ["Cafe\u{301}"]);
        assert_eq!(labels(&completions, "cafe"), ["Cafe\u{301}"]);
        assert_eq!(labels(&completions, "NANDU"), ["Ñandú"]);
        assert_eq!(score_completion("Crème brûlée", "brule"), Some(1));
        assert_eq!(score_completion("Crème brûlée", "cb"), Some(2));
    }
}
