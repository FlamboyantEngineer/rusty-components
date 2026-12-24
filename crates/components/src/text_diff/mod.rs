//! Text diff: two texts compared line by line, unified or split, with word changes, folded
//! unchanged runs, line widgets and a header that counts and moves between changes
//! (`specs/TEXT-DIFF.md`, after ui-components' `TextDiff`); and the inline diff of one value.

mod inline;
mod rows;

use std::{collections::BTreeSet, hash::Hash, sync::Arc};

use egui::{
    Align, Color32, CornerRadius, FontId, Id, IdSalt, Key, Layout, Margin, Modifiers, Rect,
    Response, Sense, Shape, Stroke, Ui, UiBuilder, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use inline::{
    InlineSegmentKind, InlineTextDiff, InlineTextDiffSegment, InlineTextDiffView, TextDiffParts,
    inline_text_diff_excerpt, inline_word_diff, split_text_diff,
};
pub use rows::{TextDiffChange, TextDiffCounts, TextDiffLine};

use crate::common::reveal::RevealingScroll as _;
use crate::{
    Button, Glyph, Variant,
    common::{focus_visible, memory::memo, paint_focus_inset},
    sideways_scroll::{keep_focus, scroll_sideways},
    strings,
};
use rows::{DiffBlock, DiffLine, Fold, Row, count_changes, diff_blocks, diff_rows};

/// How a text diff lays its lines out (`layout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDiffLayout {
    /// One column, each change's removed lines before its added ones.
    #[default]
    Unified,
    /// The old text beside the new one.
    Split,
}

/// Draws a widget under a line (`renderLineWidget`); drawing nothing leaves no row.
pub type LineWidget<'w> = &'w mut dyn FnMut(&mut Ui, &TextDiffLine);

/// What [`TextDiff::show`] reports.
#[derive(Debug)]
pub struct TextDiffResponse {
    /// The diff.
    pub response: Response,
    /// The change moved to last, numbered from 0; `None` before any move.
    pub current: Option<usize>,
    /// The lines added and removed, and the changes.
    pub counts: TextDiffCounts,
}

/// Two texts compared line by line, as ui-components' `TextDiff` (RC-TEXT-DIFF-1).
#[must_use = "show it with `.show(ui)`"]
pub struct TextDiff<'a> {
    old_text: &'a str,
    new_text: &'a str,
    layout: TextDiffLayout,
    context: usize,
    id_salt: IdSalt,
    label: Option<String>,
    max_height: f32,
    line_widget: Option<LineWidget<'a>>,
}

/// What a diff keeps between frames, in temp memory.
#[derive(Clone, Default)]
struct State {
    /// Names the pair of texts the rest belongs to.
    key: u64,
    expanded: BTreeSet<usize>,
    current: Option<usize>,
    /// A line to focus once drawn: its id and whether it sits in the new pane.
    focus: Option<(String, bool)>,
    /// The widest content of each pane, for scrolling sideways.
    widths: [f32; 2],
    /// Where the diff and its line widgets were drawn last frame, for its keys.
    rect: Option<Rect>,
    widgets: Vec<Rect>,
    /// The fold whose button has focus, by its block.
    fold_focus: Option<usize>,
    /// The navigation's width last frame, to lay it out from the right.
    navigation: f32,
}

/// The diff of the two texts, kept in the shared memo while they stay the same.
struct Diffed {
    blocks: Vec<DiffBlock>,
    /// The largest line number in `blocks`, which sizes the number columns.
    last_number: usize,
}

/// A pane's columns, in screen points.
struct Pane {
    rect: Rect,
    /// The pane's index: 0 for the old (or only) pane, 1 for the new one.
    index: usize,
    /// Number columns: old then new in the unified layout, one in the split one.
    numbers: Vec<(bool, f32)>,
    marker: f32,
    content: f32,
    offset: f32,
}

impl Pane {
    /// The pane's part of a fold row at `row`: `padding: 0 8px`.
    fn fold_area(&self, row: Rect) -> Rect {
        Rect::from_x_y_ranges(
            self.rect.left() + 8.0..=self.rect.right() - 8.0,
            row.y_range(),
        )
    }
}

/// Fonts and sizes shared by the rows.
struct Metrics {
    font: FontId,
    char_width: f32,
    number_width: f32,
}

/// `.ui-text-diff__line > td { height: 20px }`.
const ROW_HEIGHT: f32 = 20.0;
/// `.ui-text-diff__fold > td { height: 28px }`.
const FOLD_HEIGHT: f32 = 28.0;

impl<'a> TextDiff<'a> {
    /// Compares `old_text` with `new_text`.
    pub fn new(old_text: &'a str, new_text: &'a str) -> Self {
        Self {
            old_text,
            new_text,
            layout: TextDiffLayout::Unified,
            context: 3,
            id_salt: IdSalt::new("rusty-text-diff"),
            label: None,
            max_height: 360.0,
            line_widget: None,
        }
    }

    /// Unified (the default) or split (RC-TEXT-DIFF-1.3, 1.4).
    pub fn layout(mut self, layout: TextDiffLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Unchanged lines kept beside each change; 3 by default (RC-TEXT-DIFF-1.6).
    pub fn context(mut self, context: usize) -> Self {
        self.context = context;
        self
    }

    /// Tells diffs of the same texts apart.
    pub fn id_salt(mut self, id_salt: impl Hash + std::fmt::Debug) -> Self {
        self.id_salt = IdSalt::new(id_salt);
        self
    }

    /// Names the diff's group (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The panes' greatest height before they scroll; 360 by default (`max-height: 360px`).
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = height;
        self
    }

    /// Draws widgets under lines (RC-TEXT-DIFF-1.7).
    pub fn line_widget(mut self, widget: LineWidget<'a>) -> Self {
        self.line_widget = Some(widget);
        self
    }

    /// Draws the diff.
    pub fn show(self, ui: &mut Ui) -> TextDiffResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> TextDiffResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("rusty-text-diff", &self.id_salt));
        let mut state = self.load(ui, id);
        let diffed = self.diffed(ui, id, state.key);
        let counts = count_changes(&diffed.blocks);
        let mut target = Self::navigation_keys(ui, &state, counts.changes);
        let root = egui::Frame::new()
            .fill(theme.canvas())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.set_width(ui.available_width());
                Self::header(ui, &theme, &mut state, counts, &mut target);
                if let Some(change) = target {
                    state.current = Some(change);
                    state.focus = first_line_of(&diffed.blocks, change, self.layout);
                }
                let max_height = self.max_height;
                egui::ScrollArea::vertical()
                    .id_salt(id.with("scroll"))
                    .max_height(max_height)
                    .auto_shrink([false, true])
                    .show_revealing(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        self.body(ui, &theme, id, &diffed, &mut state);
                    });
            });
        let response = root.response;
        // RC-TEXT-DIFF-3.2: the root is a group with the caller's name.
        let group = ui.interact(response.rect, id.with("group"), Sense::hover());
        let label = self.label.clone().unwrap_or_default();
        group.widget_info(|| WidgetInfo::labeled(Role::Group, true, &label));
        state.rect = Some(response.rect);
        let current = state.current;
        ui.data_mut(|data| data.insert_temp(id, state));
        TextDiffResponse {
            response,
            current,
            counts,
        }
    }

    /// The state for these texts: the last frame's, or a fresh one when either text changed, so
    /// opened folds and the current change reset (RC-TEXT-DIFF-1.6, 2.2).
    fn load(&self, ui: &Ui, id: Id) -> State {
        let key = egui::util::hash((self.old_text, self.new_text));
        let state: Option<State> = ui.data(|data| data.get_temp(id));
        match state {
            Some(state) if state.key == key && state.navigation > 0.0 => state,
            _ => State {
                key,
                navigation: 64.0,
                ..State::default()
            },
        }
    }

    /// The diff of the texts `key` names, from the shared memo.
    fn diffed(&self, ui: &Ui, id: Id, key: u64) -> Arc<Diffed> {
        memo(ui.ctx(), id.with("diff"), &key, || {
            let blocks = diff_blocks(self.old_text, self.new_text);
            let last_number = blocks.iter().flat_map(block_lines).fold(0, |most, line| {
                most.max(line.line.old_number.unwrap_or(0))
                    .max(line.line.new_number.unwrap_or(0))
            });
            Arc::new(Diffed {
                blocks,
                last_number,
            })
        })
    }

    /// `n` and `p` while focus is inside the diff, outside its line widgets and text inputs
    /// (RC-TEXT-DIFF-2.3).
    fn navigation_keys(ui: &Ui, state: &State, changes: usize) -> Option<usize> {
        match step_keys(ui, state.rect, &state.widgets)? {
            Step::Next => next_change(state.current, changes),
            Step::Previous => previous_change(state.current),
        }
    }

    /// `.ui-text-diff__header`: the counts and the change navigation (RC-TEXT-DIFF-2.1, 2.2).
    fn header(
        ui: &mut Ui,
        theme: &Theme,
        state: &mut State,
        counts: TextDiffCounts,
        target: &mut Option<usize>,
    ) {
        let tokens = theme.tokens;
        // `padding: 2px 4px 2px 12px`, `border-bottom`, surface.
        let header = egui::Frame::new()
            .fill(theme.surface())
            .inner_margin(Margin {
                left: 12,
                right: 4,
                top: 2,
                bottom: 2,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let font = theme.font(tokens.font_size_md, Weight::Strong);
                    let added = ui.painter().layout_no_wrap(
                        format!("+{}", counts.added),
                        font.clone(),
                        tokens.success.color(),
                    );
                    let removed = ui.painter().layout_no_wrap(
                        format!("\u{2212}{}", counts.removed),
                        font,
                        tokens.danger.color(),
                    );
                    let size = vec2(
                        added.size().x + 8.0 + removed.size().x,
                        added.size().y.max(removed.size().y),
                    );
                    let height = Size::Sm.control_height(tokens);
                    let (rect, summary) =
                        ui.allocate_exact_size(vec2(size.x, height), Sense::hover());
                    let top = rect.center().y - size.y / 2.0;
                    let added_width = added.size().x;
                    ui.painter()
                        .galley(pos2(rect.left(), top), added, theme.text());
                    ui.painter().galley(
                        pos2(rect.left() + added_width + 8.0, top),
                        removed,
                        theme.text(),
                    );
                    let text = strings::text_diff_summary(counts.added, counts.removed);
                    summary.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
                    let enabled = [
                        state.current.is_some_and(|current| current > 0),
                        next_change(state.current, counts.changes).is_some(),
                    ];
                    let labels = [
                        strings::TEXT_DIFF_PREVIOUS_CHANGE,
                        strings::TEXT_DIFF_NEXT_CHANGE,
                    ];
                    match change_navigation(ui, labels, enabled, &mut state.navigation, 0.0, true) {
                        Some(Step::Previous) => *target = previous_change(state.current),
                        Some(Step::Next) => *target = next_change(state.current, counts.changes),
                        None => {}
                    }
                });
            });
        let rect = header.response.rect;
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0, theme.border()),
        );
    }

    /// The panes of the lines in `area`, one or two side by side, each scrolled by its keys.
    fn panes(
        &self,
        ui: &Ui,
        id: Id,
        area: Rect,
        metrics: &Metrics,
        widths: &[f32],
    ) -> (Vec<Pane>, Vec<Response>) {
        let split = self.layout == TextDiffLayout::Split;
        let (left, width) = (area.left(), area.width());
        let pane_rects: Vec<Rect> = if split {
            let half = (width / 2.0).floor();
            vec![
                Rect::from_x_y_ranges(left..=left + half, area.y_range()),
                Rect::from_x_y_ranges(left + half + 1.0..=left + width, area.y_range()),
            ]
        } else {
            vec![Rect::from_x_y_ranges(left..=left + width, area.y_range())]
        };
        let names = if split {
            [strings::VALUE_BEFORE, strings::VALUE_AFTER]
        } else {
            [strings::TEXT_DIFF_LINES, strings::TEXT_DIFF_LINES]
        };
        let mut panes = Vec::new();
        let mut pane_responses = Vec::new();
        for (index, (rect, name)) in pane_rects.iter().zip(names).enumerate() {
            let numbers = if split {
                vec![(index == 1, metrics.number_width)]
            } else {
                vec![(false, metrics.number_width), (true, metrics.number_width)]
            };
            let numbers_width: f32 = numbers.iter().map(|(_, width)| width).sum();
            // `.ui-text-diff__marker { padding: 0 4px }`, content `padding: 0 12px 0 4px`.
            let marker = rect.left() + numbers_width;
            let content = marker + metrics.char_width + 8.0 + 4.0;
            // RC-TEXT-DIFF-3.2: each pane is a focusable group, scrolling with the keys.
            let pane_id = id.with(("pane", index));
            let response = ui.interact(*rect, pane_id, Sense::FOCUSABLE);
            response.widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
            let view = rect.right() - content;
            let drawn = widths.get(index).copied().unwrap_or_default();
            let max_offset = (drawn + 12.0 - view).max(0.0);
            let offset = scroll_sideways(ui, &response, pane_id.with("x"), max_offset);
            if response.has_focus() {
                let step = scroll_step(ui, area.height());
                if step != 0.0 {
                    keep_focus(ui);
                    ui.scroll_with_delta(vec2(0.0, step));
                }
            }
            panes.push(Pane {
                rect: *rect,
                index,
                numbers,
                marker,
                content,
                offset,
            });
            pane_responses.push(response);
        }
        (panes, pane_responses)
    }

    /// The rows inside the scrolling body: the panes' groups, lines, folds and widgets.
    fn body(&mut self, ui: &mut Ui, theme: &Theme, id: Id, diffed: &Diffed, state: &mut State) {
        let blocks = diffed.blocks.as_slice();
        let tokens = theme.tokens;
        let split = self.layout == TextDiffLayout::Split;
        let font = theme.mono(tokens.font_size_sm);
        let char_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        // `.ui-text-diff__number { min-width: 3ch; padding: 0 8px }`.
        let digits = diffed.last_number.to_string().len().max(3);
        let metrics = Metrics {
            number_width: digits as f32 * char_width + 16.0,
            font,
            char_width,
        };
        let width = ui.available_width();
        let top = ui.cursor().min.y;
        let visible = ui.clip_rect();
        let left = ui.max_rect().left();
        let area = Rect::from_x_y_ranges(left..=left + width, visible.y_range());
        let (panes, pane_responses) = self.panes(ui, id, area, &metrics, &state.widths);
        let expanded = state.expanded.clone();
        let rows = diff_rows(blocks, split, self.context, &expanded);
        let mut widths = [0.0_f32; 2];
        state.widgets.clear();
        // Without line widgets every line row has the same height, so a run of rows out of view
        // takes one allocation of its height instead of one per row; the line to focus and the
        // focused line are always drawn (RC-TEXT-DIFF-1.7).
        let skip_hidden = self.line_widget.is_none();
        let focused = ui.memory(egui::Memory::focused);
        let mut hidden = 0.0_f32;
        // The folds' buttons in view, the one with focus and the next one on each side of the view
        // are Tab stops, in the rows' order.
        let focused_fold = state.fold_focus.take();
        let mut above: Option<(Rect, &Fold)> = None;
        let mut below = false;
        for row in &rows {
            let row_height = match row {
                Row::Fold(_) => FOLD_HEIGHT,
                Row::Line { .. } => ROW_HEIGHT,
            };
            if ui.cursor().min.y + hidden + row_height > visible.top()
                && let Some((rect, fold)) = above.take()
            {
                Self::fold_button(ui, id, &panes, rect, fold, split, state);
            }
            if skip_hidden && let Row::Line { old, new, .. } = row {
                let top = ui.cursor().min.y + hidden;
                let rect = Rect::from_min_size(pos2(left, top), vec2(width, ROW_HEIGHT));
                let kept = [*old, *new].into_iter().flatten().any(|line| {
                    state
                        .focus
                        .as_ref()
                        .is_some_and(|(focus, _)| *focus == line.line.id)
                        || focused.is_some_and(|focused| {
                            (0..2).any(|pane| focused == id.with(("line", pane, &line.line.id)))
                        })
                });
                if !ui.is_rect_visible(rect) && !kept {
                    hidden += ROW_HEIGHT;
                    continue;
                }
            }
            if hidden > 0.0 {
                ui.allocate_exact_size(vec2(width, hidden), Sense::hover());
                hidden = 0.0;
            }
            match row {
                Row::Fold(fold) => {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(width, FOLD_HEIGHT), Sense::hover());
                    Self::paint_fold(ui, theme, &panes, rect, fold.count);
                    let shown = ui.is_rect_visible(rect) || focused_fold == Some(fold.block);
                    if !shown && rect.top() < visible.top() {
                        above = Some((rect, fold));
                    } else if shown || !below {
                        if let Some((rect, fold)) = above.take() {
                            Self::fold_button(ui, id, &panes, rect, fold, split, state);
                        }
                        Self::fold_button(ui, id, &panes, rect, fold, split, state);
                        below |= !shown;
                    }
                }
                Row::Line { old, new, change } => {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::hover());
                    let current = change.is_some() && *change == state.current;
                    let sides: Vec<(&Pane, Option<&DiffLine>)> = if split {
                        panes.iter().zip([*old, *new]).collect()
                    } else {
                        panes.iter().zip([old.or(*new)]).collect()
                    };
                    for (pane, line) in &sides {
                        let cell = Rect::from_x_y_ranges(pane.rect.x_range(), rect.y_range());
                        let drawn = self
                            .line_cell(ui, theme, &metrics, id, pane, cell, *line, current, state);
                        if let Some(width) = widths.get_mut(pane.index) {
                            *width = width.max(drawn);
                        }
                    }
                    self.widgets(ui, theme, &sides, state);
                }
            }
        }
        if let Some((rect, fold)) = above {
            Self::fold_button(ui, id, &panes, rect, fold, split, state);
        }
        if hidden > 0.0 {
            ui.allocate_exact_size(vec2(width, hidden), Sense::hover());
        }
        for (known, width) in state.widths.iter_mut().zip(widths) {
            *known = known.max(width);
        }
        let bottom = ui.cursor().min.y;
        if split && let Some(after) = panes.get(1) {
            let x = after.rect.left() - 0.5;
            ui.painter()
                .vline(x, top..=bottom, Stroke::new(1.0, theme.border()));
        }
        for (pane, response) in panes.iter().zip(&pane_responses) {
            if focus_visible(response) {
                let rect = pane
                    .rect
                    .intersect(Rect::from_x_y_ranges(pane.rect.x_range(), top..=bottom));
                paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, theme);
            }
        }
    }

    /// `.ui-text-diff__fold`: its fill and, in the old of two panes, the count of folded lines.
    fn paint_fold(ui: &Ui, theme: &Theme, panes: &[Pane], rect: Rect, count: usize) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let tokens = theme.tokens;
        let fill = Theme::mix(theme.canvas(), tokens.info.color(), tokens.tint_subtle);
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
        if let [old, _] = panes {
            let area = old.fold_area(rect);
            let galley = ui.painter().layout_no_wrap(
                strings::text_diff_show_lines(count),
                theme.font(tokens.font_size_sm, Weight::Regular),
                theme.muted(),
            );
            let y = area.center().y - galley.size().y / 2.0;
            ui.painter()
                .with_clip_rect(area)
                .galley(pos2(area.left(), y), galley, theme.muted());
        }
    }

    /// The button of a fold drawn at `rect`, in the new (or only) pane: it shows the folded lines
    /// and focuses the first (RC-TEXT-DIFF-1.6).
    fn fold_button(
        ui: &mut Ui,
        id: Id,
        panes: &[Pane],
        rect: Rect,
        fold: &Fold,
        split: bool,
        state: &mut State,
    ) {
        let Some(pane) = panes.last() else {
            return;
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .scope_id(id.with(("fold", fold.block)))
                .max_rect(pane.fold_area(rect))
                .layout(Layout::left_to_right(Align::Center)),
        );
        // `.ui-text-diff__expand { min-height: 24px }`.
        let button = child.add(
            Button::new(strings::text_diff_show_lines(fold.count))
                .variant(Variant::Ghost)
                .size(Size::Sm),
        );
        if button.has_focus() {
            state.fold_focus = Some(fold.block);
        }
        if button.clicked() {
            state.expanded.insert(fold.block);
            state.focus = Some((fold.first_id.clone(), split));
        }
    }

    /// One pane's cell of a line row: its tint, numbers, marker, text and its node; a filler
    /// when the pane has no line. Answers the text's width.
    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn line_cell(
        &self,
        ui: &Ui,
        theme: &Theme,
        metrics: &Metrics,
        id: Id,
        pane: &Pane,
        cell: Rect,
        line: Option<&DiffLine>,
        current: bool,
        state: &mut State,
    ) -> f32 {
        let tokens = theme.tokens;
        let split = self.layout == TextDiffLayout::Split;
        let Some(line) = line else {
            if ui.is_rect_visible(cell) {
                paint_filler(ui, theme, cell);
            }
            return 0.0;
        };
        let new_pane = !split || pane.index == 1;
        let target = state.focus.as_ref().is_some_and(|(focus, in_new)| {
            *focus == line.line.id && (!split || *in_new == new_pane)
        });
        let node_id = id.with(("line", pane.index, &line.line.id));
        let focused = ui.memory(|memory| memory.has_focus(node_id));
        if !ui.is_rect_visible(cell) && !target && !focused {
            return 0.0;
        }
        let tone = match line.line.change {
            TextDiffChange::Added => Some(tokens.success.color()),
            TextDiffChange::Removed => Some(tokens.danger.color()),
            TextDiffChange::Unchanged => None,
        };
        let painter = ui.painter();
        if let Some(tone) = tone {
            painter.rect_filled(
                cell,
                CornerRadius::ZERO,
                theme.tint(tone, tokens.tint_subtle),
            );
        }
        if current {
            painter.rect_filled(cell, CornerRadius::ZERO, theme.selected());
        }
        let top = cell.top() + (ROW_HEIGHT - metrics.font.size * 1.25) / 2.0;
        let mut x = pane.rect.left();
        for (new_side, width) in &pane.numbers {
            let number = if *new_side {
                line.line.new_number
            } else {
                line.line.old_number
            };
            if let Some(number) = number {
                let galley =
                    painter.layout_no_wrap(number.to_string(), metrics.font.clone(), theme.muted());
                painter.galley(
                    pos2(x + width - 8.0 - galley.size().x, top),
                    galley,
                    theme.muted(),
                );
            }
            x += width;
        }
        let marker = match line.line.change {
            TextDiffChange::Added => "+",
            TextDiffChange::Removed => "\u{2212}",
            TextDiffChange::Unchanged => "",
        };
        let galley = painter.layout_no_wrap(marker.to_owned(), metrics.font.clone(), theme.muted());
        let marker_x = pane.marker + (metrics.char_width + 8.0 - galley.size().x) / 2.0;
        painter.galley(pos2(marker_x, top), galley, theme.muted());
        let job = line_job(theme, &metrics.font, line, tone);
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let text_width = galley.size().x;
        let view = Rect::from_x_y_ranges(pane.content..=pane.rect.right(), cell.y_range());
        ui.painter()
            .with_clip_rect(view.intersect(ui.clip_rect()))
            .galley(pos2(pane.content - pane.offset, top), galley, theme.text());
        // RC-TEXT-DIFF-3.1: the row reads its change and numbers; it takes focus only from the
        // navigation and fold buttons.
        let sense = if target || focused {
            Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        let response = ui.interact(cell, node_id, sense);
        let change = match line.line.change {
            TextDiffChange::Added => "added",
            TextDiffChange::Removed => "removed",
            TextDiffChange::Unchanged => "unchanged",
        };
        let label = strings::text_diff_line(
            change,
            line.line.old_number.filter(|_| !split || pane.index == 0),
            line.line.new_number.filter(|_| !split || pane.index == 1),
        );
        let text = line.line.text.clone();
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Row, true, &label);
            info.current_text_value = Some(text.clone());
            info
        });
        if target {
            if focused {
                state.focus = None;
            } else {
                response.request_focus();
                ui.scroll_to_rect(cell, Some(Align::Center));
                ui.ctx().request_repaint();
            }
        }
        if focus_visible(&response) {
            paint_focus_inset(ui.painter(), cell, CornerRadius::ZERO, theme);
        }
        text_width
    }

    /// `.ui-text-diff__widget`: what the caller draws under the row's lines, in the new pane
    /// for a line it has, else the old (RC-TEXT-DIFF-1.7).
    fn widgets(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        sides: &[(&Pane, Option<&DiffLine>)],
        state: &mut State,
    ) {
        let Some(draw) = self.line_widget.as_mut() else {
            return;
        };
        let split = sides.len() == 2;
        let top = ui.cursor().min.y;
        let mut height = 0.0_f32;
        for (pane, line) in sides {
            let Some(line) = line else { continue };
            if split && pane.index == 0 && line.line.new_number.is_some() {
                continue;
            }
            let background = ui.painter().add(Shape::Noop);
            // `padding: 8px 12px`.
            let area = Rect::from_min_max(
                pos2(pane.rect.left() + 12.0, top + 8.0),
                pos2(pane.rect.right() - 12.0, top + 8.0 + 4096.0),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(("widget", pane.index, &line.line.id))
                    .max_rect(area)
                    .layout(Layout::top_down(Align::Min)),
            );
            draw(&mut child, &line.line);
            let used = child.min_rect();
            if used.height() <= 0.0 {
                continue;
            }
            let band = Rect::from_x_y_ranges(pane.rect.x_range(), top..=used.bottom() + 8.0);
            ui.painter().set(
                background,
                Shape::rect_filled(band, CornerRadius::ZERO, theme.surface()),
            );
            let stroke = Stroke::new(1.0, theme.border());
            ui.painter().hline(band.x_range(), band.top(), stroke);
            ui.painter().hline(band.x_range(), band.bottom(), stroke);
            state.widgets.push(band);
            height = height.max(band.height());
        }
        if height > 0.0 {
            let width = ui.available_width();
            ui.allocate_exact_size(vec2(width, height), Sense::hover());
        }
    }
}

/// A line's text with its changed words marked (`.ui-text-diff__word`, RC-TEXT-DIFF-1.2).
fn line_job(theme: &Theme, font: &FontId, line: &DiffLine, tone: Option<Color32>) -> LayoutJob {
    let tokens = theme.tokens;
    let plain = TextFormat::simple(font.clone(), theme.text());
    let mut job = LayoutJob::default();
    match (&line.words, tone) {
        (Some(parts), Some(tone)) => {
            for part in parts {
                let format = if part.changed {
                    TextFormat {
                        background: theme.tint(tone, tokens.tint_strong),
                        ..plain.clone()
                    }
                } else {
                    plain.clone()
                };
                job.append(&part.text, 0.0, format);
            }
        }
        _ => job.append(&line.line.text, 0.0, plain),
    }
    job
}

/// `.ui-text-diff__filler`: a hatch of thin lines at -45 degrees, every 5 points.
pub(crate) fn paint_filler(ui: &Ui, theme: &Theme, cell: Rect) {
    let tokens = theme.tokens;
    let color = theme.tint(theme.border(), tokens.tint_border);
    let painter = ui.painter().with_clip_rect(cell.intersect(ui.clip_rect()));
    let stroke = Stroke::new(1.0, color);
    let mut x = cell.left() - cell.height();
    while x < cell.right() {
        painter.line_segment(
            [pos2(x, cell.bottom()), pos2(x + cell.height(), cell.top())],
            stroke,
        );
        x += 5.0;
    }
}

/// The lines of a block, in order.
fn block_lines(block: &DiffBlock) -> Box<dyn Iterator<Item = &DiffLine> + '_> {
    match block {
        DiffBlock::Unchanged { lines, .. } => Box::new(lines.iter()),
        DiffBlock::Change { removed, added, .. } => Box::new(removed.iter().chain(added)),
    }
}

/// The line a change focuses: its first added line (in the new pane when split), else its
/// first removed one (RC-TEXT-DIFF-2.2).
fn first_line_of(
    blocks: &[DiffBlock],
    change: usize,
    layout: TextDiffLayout,
) -> Option<(String, bool)> {
    blocks.iter().find_map(|block| match block {
        DiffBlock::Change {
            change: number,
            removed,
            added,
            ..
        } if *number == change => {
            let split = layout == TextDiffLayout::Split;
            added
                .first()
                .map(|line| (line.line.id.clone(), split))
                .or_else(|| removed.first().map(|line| (line.line.id.clone(), false)))
        }
        DiffBlock::Unchanged { .. } | DiffBlock::Change { .. } => None,
    })
}

/// The change Next moves to: the first before any move, none past the last.
fn next_change(current: Option<usize>, changes: usize) -> Option<usize> {
    let next = current.map_or(0, |current| current + 1);
    (next < changes).then_some(next)
}

/// The change Previous moves to: none before any move or at the first.
fn previous_change(current: Option<usize>) -> Option<usize> {
    current.and_then(|current| current.checked_sub(1))
}

/// A step between changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Previous,
    Next,
}

/// `n` and `p` (either case) while focus is inside `inside`, outside `excluded` and outside text
/// inputs, without Alt, Control or Command.
pub(crate) fn step_keys(ui: &Ui, inside: Option<Rect>, excluded: &[Rect]) -> Option<Step> {
    let ctx = ui.ctx();
    let focused = ctx.memory(egui::Memory::focused)?;
    let rect = ctx.read_response(focused)?.rect;
    if !inside.is_some_and(|inside| inside.contains_rect(rect))
        || excluded.iter().any(|widget| widget.intersects(rect))
        || ctx.text_edit_focused()
    {
        return None;
    }
    let modifiers = ui.input(|input| input.modifiers);
    if modifiers.alt || modifiers.ctrl || modifiers.command || modifiers.mac_cmd {
        return None;
    }
    let pressed = |key: Key| {
        ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, key) || input.consume_key(Modifiers::SHIFT, key)
        })
    };
    if pressed(Key::N) {
        return Some(Step::Next);
    }
    if pressed(Key::P) {
        return Some(Step::Previous);
    }
    None
}

/// The previous and next icon buttons at the end of a horizontal row
/// (`.ui-text-diff__navigation`, and the merge view's and tree comparison's), laid out left to
/// right after a space of at least `gap` so Previous comes first in focus order; `width`
/// remembers their width from the last frame. Disabled buttons stay in the tab order when
/// `focusable_when_disabled`.
pub(crate) fn change_navigation(
    ui: &mut Ui,
    labels: [&str; 2],
    enabled: [bool; 2],
    width: &mut f32,
    gap: f32,
    focusable_when_disabled: bool,
) -> Option<Step> {
    let room = ui.max_rect().right() - ui.cursor().min.x - *width;
    ui.add_space(room.max(gap));
    let start = ui.cursor().min.x;
    ui.spacing_mut().item_spacing.x = 2.0;
    let mut step = None;
    for ((glyph, label), (enabled, kind)) in [
        (Glyph::ChevronUp, labels[0]),
        (Glyph::ChevronDown, labels[1]),
    ]
    .into_iter()
    .zip(enabled.into_iter().zip([Step::Previous, Step::Next]))
    {
        let button = Button::icon(glyph, label)
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .enabled(enabled)
            .focusable_when_disabled(focusable_when_disabled);
        if ui.add(button).clicked() {
            step = Some(kind);
        }
    }
    *width = ui.min_rect().right() - start;
    step
}

/// How far the arrow and page keys move a pane down its lines, `page` high.
fn scroll_step(ui: &Ui, page: f32) -> f32 {
    let keys = [
        (Key::ArrowDown, -ROW_HEIGHT * 2.0),
        (Key::ArrowUp, ROW_HEIGHT * 2.0),
        (Key::PageDown, -page),
        (Key::PageUp, page),
    ];
    ui.input_mut(|input| {
        keys.into_iter()
            .filter(|(key, _)| input.consume_key(Modifiers::NONE, *key))
            .map(|(_, step)| step)
            .sum()
    })
}
