//! Redline compare: the block-level redline of two rich documents, inline or side by side, with
//! steps between changes and accept and reject buttons (`specs/REDLINE-COMPARE.md`, after
//! ui-components' `RedlineCompare`).

mod text;

use std::{collections::BTreeMap, hash::Hash, sync::Arc};

use egui::{
    Align, CornerRadius, Id, IdSalt, Layout, Rect, Response, RichText, Sense, Shape, Stroke, Ui,
    UiBuilder,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::memory;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{access::accesskit_node, setters};
use crate::{
    Button, Glyph, Variant,
    common::{focus_visible, memory::memo, paint_focus_inset},
    compare_blocks::{
        BlockChange, BlockChangeCounts, BlockComparison, BlockMove, ComparedBlockRow,
        DocumentBlock, DocumentBlockType, DocumentMarkType, compare_blocks,
    },
    comparison::{Step, change_navigation, header_strip, paint_filler, step_keys},
    inline_links::{InlineLink, interact_links},
    safe_url::{DEFAULT_URL_SCHEMES, is_openable_url},
    strings,
};
use text::{RedlineSide, RedlineWords, WordChange, redline_words, side_block};

/// How a redline compare lays its rows out (`layout`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RedlineCompareLayout {
    /// Both documents in one column.
    #[default]
    Inline,
    /// The old document beside the new one.
    Split,
}

/// A decision on one change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RedlineDecision {
    /// The change is accepted.
    Accepted,
    /// The change is rejected.
    Rejected,
}

/// Decisions on changes, by the change row's key.
pub type RedlineDecisions = BTreeMap<String, RedlineDecision>;

/// A decision the reader took on one change, with the row it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct RedlineResolution {
    /// The decision taken.
    pub decision: RedlineDecision,
    /// The change: its key, its kind, both blocks where it has them and their indices.
    pub row: ComparedBlockRow,
}

/// What [`RedlineCompare::show`] reports.
#[derive(Debug)]
pub struct RedlineCompareResponse {
    /// The compare.
    pub response: Response,
    /// The counts of changed blocks.
    pub counts: BlockChangeCounts,
    /// The key of the change stepped to last; `None` before any step.
    pub current: Option<String>,
    /// The decision the reader took this frame.
    pub resolved: Option<RedlineResolution>,
}

/// Two rich documents compared block by block, as ui-components' `RedlineCompare`
/// (RC-REDLINE-COMPARE-2 to 4).
#[must_use = "show it with `.show(ui)`"]
pub struct RedlineCompare<'a> {
    old_blocks: &'a [DocumentBlock],
    new_blocks: &'a [DocumentBlock],
    layout: RedlineCompareLayout,
    old_label: Option<String>,
    new_label: Option<String>,
    label: Option<String>,
    id_salt: IdSalt,
    max_height: f32,
    decisions: Option<&'a mut RedlineDecisions>,
}

/// What a compare keeps between frames, in temp memory.
#[derive(Clone, Default)]
struct State {
    /// Names the pair of documents the rest belongs to.
    key: u64,
    current: Option<String>,
    /// A row to focus once drawn, by key.
    focus: Option<String>,
    /// The row that holds the focus, itself or in one of its buttons, by key.
    focused_row: Option<String>,
    /// Each row's height last frame, to stand in for rows out of view.
    heights: Vec<f32>,
    /// The width and layout `heights` were measured in.
    measured: Option<(f32, RedlineCompareLayout)>,
    /// The width last frame.
    width: f32,
    /// The navigation's width last frame.
    navigation: f32,
    /// Where the compare was drawn last frame, for its keys.
    rect: Option<Rect>,
}

/// Whether two widths are the same but for rounding.
fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

/// `--ref-redline-compare-marker: 28px`.
const MARKER: f32 = 28.0;
/// `.ui-redline-compare__row { padding: 6px 12px 6px 0 }`.
const ROW_PADDING: f32 = 6.0;
const ROW_END: f32 = 12.0;
/// A comparison of more rows than this draws only the rows in view (RC-REDLINE-COMPARE-2.5).
const DRAW_ALL_ROWS: usize = 100;

impl<'a> RedlineCompare<'a> {
    /// Compares `old_blocks` with `new_blocks`; `id_salt` tells compares apart.
    pub fn new(
        id_salt: impl Hash + std::fmt::Debug,
        old_blocks: &'a [DocumentBlock],
        new_blocks: &'a [DocumentBlock],
    ) -> Self {
        Self {
            old_blocks,
            new_blocks,
            layout: RedlineCompareLayout::Inline,
            old_label: None,
            new_label: None,
            label: None,
            id_salt: IdSalt::new(id_salt),
            max_height: f32::INFINITY,
            decisions: None,
        }
    }

    /// One column, or the two documents side by side.
    pub fn layout(mut self, layout: RedlineCompareLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The labels over the old and new columns of a split compare; by default "Before" and
    /// "After".
    pub fn column_labels(mut self, old: impl Into<String>, new: impl Into<String>) -> Self {
        self.old_label = Some(old.into());
        self.new_label = Some(new.into());
        self
    }

    setters! {
        /// Names the compare; by default "Document comparison".
        label(label: impl Into<String>) = Some(label.into());
        /// The decisions taken so far, which the accept and reject buttons change; without them no
        /// buttons draw (RC-REDLINE-COMPARE-3.2).
        decisions(decisions: &'a mut RedlineDecisions) = Some(decisions);
    }

    /// Scrolls the rows past this height.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = crate::layout::bound(height).unwrap_or(self.max_height);
        self
    }

    /// Draws the compare.
    pub fn show(self, ui: &mut Ui) -> RedlineCompareResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> RedlineCompareResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("rusty-redline-compare", &self.id_salt));
        let mut state = self.load(ui, id);
        let comparison = memo(ui.ctx(), id.with("comparison"), &state.key, || {
            Arc::new(compare_blocks(self.old_blocks, self.new_blocks))
        });
        let changes: Vec<&str> = comparison
            .rows
            .iter()
            .filter(|row| row.is_change())
            .map(|row| row.key.as_str())
            .collect();
        let mut step = step_keys(ui, state.rect, &[]);
        let mut resolved = None;
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::REDLINE_COMPARISON.to_owned());
        let root = egui::Frame::new()
            .fill(theme.canvas())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .show(ui, |ui| {
                // RC-REDLINE-COMPARE-4.1: the root is a group holding its parts.
                accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                    node.set_role(Role::Group);
                    node.set_label(label.clone());
                });
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.set_width(ui.available_width());
                let index = state
                    .current
                    .as_deref()
                    .and_then(|current| changes.iter().position(|key| *key == current));
                let can_move = [
                    index.is_some_and(|index| index > 0),
                    index.map_or(!changes.is_empty(), |index| index + 1 < changes.len()),
                ];
                if let Some(pressed) = Self::header(
                    ui,
                    &theme,
                    &comparison.counts,
                    can_move,
                    &mut state.navigation,
                ) {
                    step = Some(pressed);
                }
                if let Some(step) = step {
                    let target = match (step, index) {
                        (Step::Next, None) => changes.first(),
                        (Step::Next, Some(index)) => changes.get(index + 1),
                        (Step::Previous, Some(index)) if index > 0 => changes.get(index - 1),
                        (Step::Previous, _) => None,
                    };
                    if let Some(target) = target {
                        state.current = Some((*target).to_owned());
                        state.focus = Some((*target).to_owned());
                    }
                }
                if self.layout == RedlineCompareLayout::Split {
                    self.columns(ui, &theme);
                }
                egui::ScrollArea::vertical()
                    .id_salt(id.with("scroll"))
                    .max_height(self.max_height)
                    .auto_shrink([false, true])
                    .show_revealing(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        self.rows(
                            ui,
                            &theme,
                            id,
                            &comparison,
                            &changes,
                            &mut state,
                            &mut resolved,
                        );
                    });
            });
        let response = root.response;
        state.rect = Some(response.rect);
        let current = state.current.clone();
        memory::store(ui.ctx(), id, state);
        RedlineCompareResponse {
            response,
            counts: comparison.counts,
            current,
            resolved,
        }
    }

    /// The state for these documents: the last frame's, or a fresh one when either changed, so
    /// the current change resets (RC-REDLINE-COMPARE-3.1).
    fn load(&self, ui: &Ui, id: Id) -> State {
        let key = egui::util::hash((self.old_blocks, self.new_blocks));
        let state: Option<State> = memory::load(ui.ctx(), id);
        match state {
            Some(state) if state.key == key && state.navigation > 0.0 => state,
            _ => State {
                key,
                navigation: 64.0,
                ..State::default()
            },
        }
    }

    /// `.ui-redline-compare__header`: the summary and the change navigation
    /// (RC-REDLINE-COMPARE-3.1).
    fn header(
        ui: &mut Ui,
        theme: &Theme,
        counts: &BlockChangeCounts,
        can_move: [bool; 2],
        navigation: &mut f32,
    ) -> Option<Step> {
        let tokens = theme.tokens;
        let mut step = None;
        header_strip(ui, theme, |ui| {
            ui.set_min_height(Size::Sm.control_height(tokens));
            ui.spacing_mut().item_spacing.x = 8.0;
            let summary = strings::redline_summary(
                counts.added,
                counts.removed,
                counts.changed,
                counts.moved,
            );
            ui.add(
                egui::Label::new(
                    RichText::new(summary)
                        .font(theme.font(tokens.font_size_md, Weight::Strong))
                        .color(theme.text()),
                )
                .selectable(false),
            );
            let labels = [
                strings::REDLINE_PREVIOUS_CHANGE,
                strings::REDLINE_NEXT_CHANGE,
            ];
            step = change_navigation(ui, labels, can_move, navigation, 0.0, true);
        });
        step
    }

    /// `.ui-redline-compare__columns`: the column labels of a split compare, painted only, since
    /// the words already say which side they belong to (RC-REDLINE-COMPARE-2.2).
    fn columns(&self, ui: &mut Ui, theme: &Theme) {
        let tokens = theme.tokens;
        let font = theme.font(tokens.font_size_xs, Weight::Strong);
        let height = font.size * 1.5 + 8.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let [old, new] = cell_ranges(rect.left(), rect.width(), true);
        let labels = [
            self.old_label.as_deref().unwrap_or(strings::VALUE_BEFORE),
            self.new_label.as_deref().unwrap_or(strings::VALUE_AFTER),
        ];
        for (x, label) in [old.0, new.0].into_iter().zip(labels) {
            ui.painter().text(
                pos2(x, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label.to_uppercase(),
                font.clone(),
                theme.muted(),
            );
        }
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0, theme.border()),
        );
    }

    /// `.ui-redline-compare__rows`: every row of a short comparison, and the rows in view of a
    /// long one, the others standing in by last frame's height (RC-REDLINE-COMPARE-2.5).
    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn rows(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        id: Id,
        comparison: &BlockComparison,
        changes: &[&str],
        state: &mut State,
        resolved: &mut Option<RedlineResolution>,
    ) {
        let width = ui.available_width();
        let left = ui.max_rect().left();
        let count = comparison.rows.len();
        // Another width or layout makes other heights: every row is measured again, once a width
        // that changes from frame to frame, as under a splitter, came to rest.
        let settled = same(width, state.width);
        state.width = width;
        let fits = state.measured.is_some_and(|(measured, layout)| {
            layout == self.layout && (same(measured, width) || !settled)
        });
        if !fits {
            state.heights.clear();
            state.measured = Some((width, self.layout));
        } else if !settled {
            ui.ctx().request_repaint();
        }
        state.heights.resize(count, 0.0);
        let drawn = (count > DRAW_ALL_ROWS).then(|| self.drawn_rows(ui, comparison, state));
        state.focused_row = None;
        for (index, row) in comparison.rows.iter().enumerate() {
            let top = ui.cursor().min.y;
            let row_id = id.with(("row", &row.key));
            let cached = state.heights.get(index).copied().unwrap_or_default();
            let target = state.focus.as_deref() == Some(row.key.as_str());
            let focused = ui.memory(|memory| memory.has_focus(row_id));
            if drawn
                .as_ref()
                .is_some_and(|drawn| drawn.get(index) == Some(&false))
            {
                ui.allocate_exact_size(vec2(width, cached), Sense::hover());
                continue;
            }
            let last = index + 1 == count;
            let context = RowContext {
                theme,
                row_id,
                target,
                current: state.current.as_deref() == Some(row.key.as_str()),
                last,
            };
            let outcome = self.row(ui, &context, row, left, width);
            if let Some(height) = state.heights.get_mut(index) {
                *height = outcome.height;
            }
            let rect = Rect::from_min_size(pos2(left, top), vec2(width, outcome.height));
            if drawn.is_some() && crate::focus::focused_in(ui, rect).is_some() {
                state.focused_row = Some(row.key.clone());
            }
            if target {
                if focused {
                    state.focus = None;
                } else {
                    ui.ctx().request_repaint();
                }
            }
            if let Some(key) = outcome.jump {
                if changes.contains(&key.as_str()) {
                    state.current = Some(key.clone());
                }
                state.focus = Some(key);
                ui.ctx().request_repaint();
            }
            if let Some(decision) = outcome.decision {
                *resolved = Some(RedlineResolution {
                    decision,
                    row: row.clone(),
                });
            }
        }
    }

    /// Which rows of a long comparison draw: those in view or not measured yet, the current one,
    /// the one to focus and the one that holds the focus. So that Tab finds every button in turn,
    /// also the nearest rows with buttons around the view and around the focus, and the first and
    /// the last (RC-REDLINE-COMPARE-2.5).
    fn drawn_rows(&self, ui: &Ui, comparison: &BlockComparison, state: &State) -> Vec<bool> {
        let rows = &comparison.rows;
        let view = ui.clip_rect().y_range();
        let mut bottom = ui.cursor().min.y;
        // How many rows end above the view, and how many begin before its end.
        let (mut above, mut before_end) = (0, 0);
        let mut drawn = Vec::with_capacity(rows.len());
        for height in &state.heights {
            let top = bottom;
            bottom += height;
            above += usize::from(bottom < view.min);
            before_end += usize::from(top <= view.max);
            drawn.push(*height <= 0.0 || bottom >= view.min && top <= view.max);
        }
        let place = |key: &Option<String>| {
            let key = key.as_ref()?;
            rows.iter().position(|row| row.key == *key)
        };
        let up = |end: usize| rows.iter().take(end).rposition(|row| self.has_buttons(row));
        let down = |start: usize| {
            let mut rest = rows.iter().enumerate().skip(start);
            rest.find(|(_, row)| self.has_buttons(row))
                .map(|(at, _)| at)
        };
        let focused = place(&state.focused_row);
        let kept = [
            place(&state.current),
            place(&state.focus),
            focused,
            focused.and_then(up),
            focused.and_then(|at| down(at + 1)),
            up(above),
            down(before_end),
            down(0),
            up(rows.len()),
        ];
        for at in kept.into_iter().flatten() {
            if let Some(drawn) = drawn.get_mut(at) {
                *drawn = true;
            }
        }
        drawn
    }

    /// Whether `row` has something Tab stops at: decisions, a jump or a link.
    fn has_buttons(&self, row: &ComparedBlockRow) -> bool {
        let blocks = [&row.old_block, &row.new_block];
        self.decisions.is_some() && row.is_change()
            || row.moved.is_some()
            || blocks.into_iter().flatten().any(|block| {
                let mut marks = block.marks.iter();
                marks.any(|mark| mark.kind == DocumentMarkType::Link)
            })
    }

    /// `.ui-redline-compare__row`: the marker, one cell or two, the notes and the decision
    /// buttons, in a list item named by its change (RC-REDLINE-COMPARE-2, 3.2).
    fn row(
        &mut self,
        ui: &mut Ui,
        context: &RowContext<'_>,
        row: &ComparedBlockRow,
        left: f32,
        width: f32,
    ) -> RowOutcome {
        let theme = context.theme;
        let tokens = theme.tokens;
        let top = ui.cursor().min.y;
        let background = ui.painter().add(Shape::Noop);
        let label = row_label(row);
        let focused = ui.memory(|memory| memory.has_focus(context.row_id));
        // RC-REDLINE-COMPARE-4.1: rows take focus only from the navigation and jump buttons.
        let sense = if context.target || focused {
            Sense::FOCUSABLE
        } else {
            Sense::hover()
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .scope_id(context.row_id)
                .max_rect(Rect::from_min_size(pos2(left, top), vec2(width, 100_000.0)))
                .layout(Layout::top_down(Align::Min))
                .sense(sense)
                .accessibility_role(Role::ListItem)
                .accessibility_label(label),
        );
        let value = row.block().text.clone();
        accesskit_node(child.ctx(), context.row_id, &mut |node| {
            node.set_value(value.as_str());
        });
        let split = self.layout == RedlineCompareLayout::Split;
        let content_width = width - MARKER - ROW_END;
        let mut bottom = top + ROW_PADDING + theme.tokens.font_size * 1.5;
        let mut empty = Vec::new();
        let sides: &[RedlineSide] = if split {
            &[RedlineSide::Old, RedlineSide::New]
        } else {
            &[RedlineSide::Both]
        };
        let ranges = cell_ranges(left, width, split);
        for (index, (side, &(x0, x1))) in sides.iter().zip(&ranges).enumerate() {
            match side_block(row, *side) {
                Some(block) => {
                    let words = redline_words(row, *side);
                    let link_id = context.row_id.with(("cell", index));
                    let height = paint_block(
                        &mut child,
                        theme,
                        block,
                        &words,
                        (x0, x1),
                        top + ROW_PADDING,
                        link_id,
                    );
                    bottom = bottom.max(top + ROW_PADDING + height);
                }
                None => empty.push((x0, x1)),
            }
        }
        let cells_bottom = bottom;
        let content_left = left + MARKER;
        let mut outcome = RowOutcome::default();
        let control = Size::Sm.control_height(tokens);
        let line = |child: &mut Ui, at: f32| {
            child.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_size(
                        pos2(content_left, at),
                        vec2(content_width, control),
                    ))
                    .layout(Layout::left_to_right(Align::Center).with_main_wrap(true)),
            )
        };
        // `.ui-redline-compare__notes { margin-top: 4px; gap: 4px 12px }`.
        let notes = row_notes(row);
        if !notes.is_empty() || row.moved.is_some() {
            let mut notes_ui = line(&mut child, bottom + 4.0);
            notes_ui.spacing_mut().item_spacing = vec2(12.0, 4.0);
            notes_ui.spacing_mut().interact_size.y = control;
            for note in notes {
                notes_ui.add(
                    egui::Label::new(
                        RichText::new(format!("\u{2022} {note}"))
                            .size(tokens.font_size_sm)
                            .color(theme.muted()),
                    )
                    .selectable(false),
                );
            }
            if let Some(moved) = row.moved {
                let text = match moved {
                    BlockMove::From => strings::REDLINE_GO_TO_NEW_POSITION,
                    BlockMove::To => strings::REDLINE_GO_TO_OLD_POSITION,
                };
                let jump = Button::new(text).variant(Variant::Link).size(Size::Sm);
                if notes_ui.add(jump).clicked() {
                    outcome.jump.clone_from(&row.counterpart_key);
                }
            }
            bottom = notes_ui.min_rect().bottom();
        }
        if let Some(decisions) = self.decisions.as_deref_mut().filter(|_| row.is_change()) {
            let decision = decisions.get(&row.key).copied();
            let mut actions = line(&mut child, bottom + 4.0);
            actions.spacing_mut().item_spacing = vec2(4.0, 4.0);
            actions.spacing_mut().interact_size.y = control;
            let tint = actions.painter().add(Shape::Noop);
            for (choice, text) in [
                (RedlineDecision::Accepted, strings::REDLINE_ACCEPT),
                (RedlineDecision::Rejected, strings::REDLINE_REJECT),
            ] {
                let button = Button::new(text)
                    .variant(Variant::Secondary)
                    .size(Size::Sm)
                    .selected(decision == Some(choice));
                if actions.add(button).clicked() && decision != Some(choice) {
                    decisions.insert(row.key.clone(), choice);
                    outcome.decision = Some(choice);
                }
            }
            let shown = decision.or(outcome.decision);
            if let Some(shown) = shown {
                let tone = match shown {
                    RedlineDecision::Accepted => tokens.success.color(),
                    RedlineDecision::Rejected => tokens.danger.color(),
                };
                actions.painter().set(
                    tint,
                    Shape::rect_filled(
                        actions.min_rect(),
                        rusty_theme::radius(tokens.radius_sm),
                        theme.tint(tone, tokens.tint),
                    ),
                );
            }
            bottom = actions.min_rect().bottom();
        }
        bottom += ROW_PADDING;
        let rect = Rect::from_min_max(pos2(left, top), pos2(left + width, bottom));
        child.expand_to_include_rect(rect);
        let response = child.response();
        crate::common::access::placed(&response);
        drop(child);
        ui.allocate_exact_size(rect.size(), Sense::hover());
        // Background: the change's tint, the current change's highlight.
        let tone = match row.change {
            BlockChange::Added => Some(tokens.success.color()),
            BlockChange::Removed => Some(tokens.danger.color()),
            BlockChange::Moved => Some(tokens.info.color()),
            BlockChange::Unchanged | BlockChange::Changed => None,
        };
        let mut shapes = Vec::new();
        if let Some(tone) = tone {
            shapes.push(Shape::rect_filled(
                rect,
                CornerRadius::ZERO,
                theme.tint(tone, tokens.tint_subtle),
            ));
        }
        if context.current {
            shapes.push(Shape::rect_filled(
                rect,
                CornerRadius::ZERO,
                theme.selected(),
            ));
        }
        ui.painter().set(background, Shape::Vec(shapes));
        let cell_rect =
            |(x0, x1): (f32, f32)| Rect::from_x_y_ranges(x0..=x1, top + ROW_PADDING..=cells_bottom);
        for range in empty {
            paint_filler(ui, theme, cell_rect(range));
        }
        if split {
            let x = ranges[1].0 - 12.0;
            ui.painter().vline(
                x,
                top + ROW_PADDING..=cells_bottom,
                Stroke::new(1.0, theme.border()),
            );
        }
        paint_marker(ui, theme, row.change, pos2(left, top + ROW_PADDING + 3.0));
        if !context.last {
            ui.painter().hline(
                rect.x_range(),
                rect.bottom() - 0.5,
                Stroke::new(1.0, theme.border()),
            );
        }
        if context.target && !response.has_focus() {
            response.request_focus();
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        if focus_visible(&response) {
            paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, theme);
        }
        outcome.height = rect.height();
        outcome
    }
}

/// What a row needs to know besides its data.
struct RowContext<'t> {
    theme: &'t Theme,
    row_id: Id,
    target: bool,
    current: bool,
    last: bool,
}

/// What happened in a row this frame.
#[derive(Default)]
struct RowOutcome {
    height: f32,
    /// The key of the row a jump button moves to.
    jump: Option<String>,
    decision: Option<RedlineDecision>,
}

/// The x ranges of a row's cells: one inline, the old and new side by side when split, the new
/// one after `padding-inline-start: 12px` and a border.
fn cell_ranges(left: f32, width: f32, split: bool) -> [(f32, f32); 2] {
    let start = left + MARKER;
    let end = left + width - ROW_END;
    if !split {
        return [(start, end), (start, end)];
    }
    let half = ((end - start) / 2.0).floor();
    [(start, start + half), (start + half + 12.0, end)]
}

/// The name of a block's kind, with its level where the kind has one.
fn block_type_name(block: &DocumentBlock) -> String {
    let kind = match block.kind {
        DocumentBlockType::Paragraph => "paragraph",
        DocumentBlockType::Heading => "heading",
        DocumentBlockType::ListItem => "listItem",
        DocumentBlockType::Quote => "quote",
        DocumentBlockType::Code => "code",
    };
    strings::redline_block_type(kind, block.level)
}

/// A row's spoken description: how its block changed, and its kind (RC-REDLINE-COMPARE-2.4).
fn row_label(row: &ComparedBlockRow) -> String {
    let change = match (row.moved, row.change) {
        (Some(BlockMove::From), _) => "movedFrom",
        (None, BlockChange::Unchanged) => "unchanged",
        (None, BlockChange::Changed) => "changed",
        (None, BlockChange::Added) => "added",
        (None, BlockChange::Removed) => "removed",
        (Some(BlockMove::To), _) | (None, BlockChange::Moved) => "movedTo",
    };
    strings::redline_row(change, &block_type_name(row.block()))
}

/// The notes under a row: a changed kind and changed formatting (RC-REDLINE-COMPARE-2.4).
fn row_notes(row: &ComparedBlockRow) -> Vec<String> {
    let mut notes = Vec::new();
    if let (true, Some(old), Some(new)) = (row.is_type_changed, &row.old_block, &row.new_block) {
        notes.push(strings::redline_type_change(
            &block_type_name(old),
            &block_type_name(new),
        ));
    }
    if row.is_format_changed {
        notes.push(strings::REDLINE_FORMAT_CHANGE.to_owned());
    }
    notes
}

/// `.ui-redline-compare__marker`: the change's glyph, centred in the marker column.
fn paint_marker(ui: &Ui, theme: &Theme, change: BlockChange, at: egui::Pos2) {
    let tokens = theme.tokens;
    let (glyph, color) = match change {
        BlockChange::Unchanged => return,
        BlockChange::Changed => (Glyph::PencilSquare, theme.muted()),
        BlockChange::Added => (Glyph::Plus, tokens.success.color()),
        BlockChange::Removed => (Glyph::Minus, tokens.danger.color()),
        BlockChange::Moved => (Glyph::ArrowsUpDown, tokens.info.color()),
    };
    let size = tokens.icon_size_lg;
    let rect = Rect::from_min_size(pos2(at.x + (MARKER - size) / 2.0, at.y), vec2(size, size));
    glyph.paint(ui.painter(), rect, color);
}

/// A block's look: its font size and weight, indent and decorations
/// (`.ui-redline-compare__block[data-type]`).
struct BlockStyle {
    size: f32,
    strong: bool,
    italic: bool,
    mono: bool,
    /// Room before the text: a list item's indent, a quote's border and padding, a code block's
    /// padding.
    indent: f32,
}

fn block_style(theme: &Theme, block: &DocumentBlock) -> BlockStyle {
    let tokens = theme.tokens;
    let level = block.level.unwrap_or(1).max(1);
    let mut style = BlockStyle {
        size: tokens.font_size,
        strong: false,
        italic: false,
        mono: false,
        indent: 0.0,
    };
    match block.kind {
        DocumentBlockType::Paragraph => {}
        DocumentBlockType::Heading => {
            style.strong = true;
            style.size = match level {
                1 => tokens.font_size_xl,
                2 => tokens.font_size_lg,
                _ => tokens.font_size,
            };
        }
        // `margin-inline-start: 20px` a level.
        DocumentBlockType::ListItem => style.indent = 20.0 * level.min(3) as f32,
        // `padding-inline-start: 10px; border-inline-start: 3px`.
        DocumentBlockType::Quote => {
            style.italic = true;
            style.indent = 13.0;
        }
        // `padding: 2px 6px; font: var(--ref-font-size-md) var(--ref-mono)`.
        DocumentBlockType::Code => {
            style.mono = true;
            style.size = tokens.font_size_md;
            style.indent = 6.0;
        }
    }
    style
}

/// Lays a block's words out: kept words plain, added words tinted and underlined, removed words
/// tinted and struck through, under their marks (RC-REDLINE-COMPARE-2.1, 2.3).
fn block_job(
    theme: &Theme,
    block: &DocumentBlock,
    words: &[RedlineWords],
    wrap: f32,
) -> (LayoutJob, Vec<InlineLink>) {
    let tokens = theme.tokens;
    let style = block_style(theme, block);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let mut links = Vec::new();
    let mut chars = 0;
    for word in words {
        for run in &word.runs {
            let has = |kind| run.marks.iter().any(|mark| mark.kind == kind);
            let link = run
                .marks
                .iter()
                .find(|mark| mark.kind == DocumentMarkType::Link);
            let size = if has(DocumentMarkType::Code) {
                style.size * 0.92
            } else {
                style.size
            };
            let font = if style.mono || has(DocumentMarkType::Code) {
                theme.mono(size)
            } else if style.strong || has(DocumentMarkType::Bold) {
                theme.font(size, Weight::Strong)
            } else {
                theme.font(size, Weight::Regular)
            };
            let mut format = TextFormat {
                font_id: font,
                color: theme.text(),
                italics: style.italic || has(DocumentMarkType::Italic),
                line_height: Some(style.size * 1.5),
                ..TextFormat::default()
            };
            if has(DocumentMarkType::Underline) || link.is_some() {
                format.underline = Stroke::new(1.0, theme.text());
            }
            if has(DocumentMarkType::Strike) {
                format.strikethrough = Stroke::new(1.0, theme.text());
            }
            // `.ui-redline-compare__mark[data-mark='link'] { color: var(--ref-accent-ink) }`,
            // except on a changed word's tint.
            if link.is_some() && word.change == WordChange::Equal {
                format.color = theme.accent_ink();
                format.underline = Stroke::new(1.0, theme.accent_ink());
            }
            match word.change {
                WordChange::Equal => {}
                WordChange::Added => {
                    format.background = theme.tint(tokens.success.color(), tokens.tint);
                    format.underline = Stroke::new(1.0, tokens.success.color());
                }
                WordChange::Removed => {
                    format.background = theme.tint(tokens.danger.color(), tokens.tint);
                    format.strikethrough = Stroke::new(1.0, tokens.danger.color());
                }
            }
            let count = run.text.chars().count();
            if let Some(href) = link.and_then(|mark| mark.href.as_ref()) {
                links.push(InlineLink {
                    chars: chars..chars + count,
                    href: href.clone(),
                    text: run.text.clone(),
                    title: None,
                    shows_address: true,
                });
            }
            chars += count;
            job.append(&run.text, 0.0, format);
        }
    }
    (job, links)
}

/// Paints a block in `x0..x1` from `top`, with its kind's decorations and clickable safe links.
/// Answers its height.
fn paint_block(
    ui: &mut Ui,
    theme: &Theme,
    block: &DocumentBlock,
    words: &[RedlineWords],
    (x0, x1): (f32, f32),
    top: f32,
    id: Id,
) -> f32 {
    let tokens = theme.tokens;
    let style = block_style(theme, block);
    let code = block.kind == DocumentBlockType::Code;
    let pad_y = if code { 2.0 } else { 0.0 };
    let text_left = x0 + style.indent;
    let wrap = (x1 - text_left - if code { 6.0 } else { 0.0 }).max(16.0);
    let (job, links) = block_job(theme, block, words, wrap);
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let line_height = style.size * 1.5;
    let height = galley.size().y.max(line_height) + 2.0 * pad_y;
    let painter = ui.painter().clone();
    let block_rect = Rect::from_x_y_ranges(x0..=x1, top..=top + height);
    match block.kind {
        DocumentBlockType::Code => {
            painter.rect_filled(
                block_rect,
                rusty_theme::radius(tokens.radius),
                theme.surface(),
            );
        }
        DocumentBlockType::Quote => {
            painter.rect_filled(
                Rect::from_x_y_ranges(x0..=x0 + 3.0, block_rect.y_range()),
                CornerRadius::ZERO,
                theme.border_strong(),
            );
        }
        DocumentBlockType::ListItem => {
            // `list-style: disc`, `circle`, `square` by level, in the indent before the text.
            let center = pos2(text_left - 10.0, top + line_height / 2.0);
            let color = theme.text();
            match block.level.unwrap_or(1) {
                0 | 1 => {
                    painter.circle_filled(center, 2.5, color);
                }
                2 => {
                    painter.circle_stroke(center, 2.5, Stroke::new(1.0, color));
                }
                _ => {
                    painter.rect_filled(
                        Rect::from_center_size(center, vec2(4.5, 4.5)),
                        CornerRadius::ZERO,
                        color,
                    );
                }
            }
        }
        DocumentBlockType::Paragraph | DocumentBlockType::Heading => {}
    }
    let origin = pos2(text_left, top + pad_y);
    let safe = |link: &InlineLink| is_openable_url(&link.href, &DEFAULT_URL_SCHEMES);
    if let Some(index) = interact_links(ui, theme, &galley, origin, &links, id, safe)
        && let Some(link) = links.get(index)
    {
        crate::common::press::open_link(ui.ctx(), &link.href, true);
    }
    painter.galley(origin, galley, theme.text());
    height
}
