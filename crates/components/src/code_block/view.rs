//! A code block that scrolls in a box: only the lines in view are laid out, and their text can be
//! selected, copied and searched (RC-CODE-BLOCK-4).

use std::{ops::Range, sync::Arc};

use egui::{
    CornerRadius, CursorIcon, Event, FontId, Galley, Id, Key, Modifiers, Pos2, Rect, Response,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2,
    style::ScrollAnimation, text::CCursor, vec2,
};
use rusty_theme::Theme;

use super::{CodeBlock, Line, Metrics};
use crate::code_editor::search::{SearchMemory, first_from};
use crate::common::access::{Describe as _, accesskit_node};
use crate::common::keys::take_exact;
use crate::common::memory::{self, recall, remember};
use crate::common::part::{slice_part, str_part};
use crate::common::{drag, focus_visible, paint_focus_inset};
use crate::find_bar::FindFocus;
use crate::{CodeToken, FindBar, MenuItem, TextMatchQuery, strings};

/// A line of more bytes is laid out only where it is in view, its characters taken to be equally
/// wide.
const LONG_LINE: usize = 4096;
/// The characters laid out past either edge of the box in such a line.
const MARGIN: usize = 8;
/// How far Left and Right scroll, as in any block (RC-CODE-BLOCK-1.3).
const SIDEWAYS: f32 = 40.0;

/// The lines of a text, found once while the block keeps showing it.
pub(super) struct Index {
    code: String,
    lines: Vec<Line>,
    /// The line that looks widest, and its width in columns.
    widest: (usize, usize),
    /// Changes when the text does, unless it only grew at its end.
    edition: u64,
}

impl Index {
    pub(super) fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// The line that holds byte `at`.
    fn line_of(&self, at: usize) -> usize {
        self.lines
            .partition_point(|line| line.range.start <= at)
            .saturating_sub(1)
    }
}

/// The index of `block`'s code. Code that grew at its end, as a log does, is read on from its last
/// line.
pub(super) fn index(ui: &Ui, id: Id, block: &CodeBlock<'_>) -> Arc<Index> {
    let id = id.with("lines");
    let look = egui::util::hash((
        block.variant == super::CodeBlockVariant::Terminal,
        &block.prompt,
    ));
    let kept = recall::<Arc<Index>>(ui.ctx(), id, look);
    let (known, mut widest, edition) = match kept {
        Some(kept) if kept.code == block.code => return kept,
        Some(kept) if block.code.starts_with(&kept.code) => {
            (kept.lines.clone(), kept.widest, kept.edition)
        }
        _ => (Vec::new(), (0, 0), ui.ctx().cumulative_pass_nr()),
    };
    let first = known.len().saturating_sub(1);
    let lines = block.lines_after(known);
    for (at, line) in lines.iter().enumerate().skip(first) {
        let width = columns(str_part(block.code, line.range.clone()));
        if width > widest.1 {
            widest = (at, width);
        }
    }
    let index = Arc::new(Index {
        code: block.code.to_owned(),
        lines,
        widest,
        edition,
    });
    remember(ui.ctx(), id, look, Arc::clone(&index));
    index
}

/// About how many columns `text` takes: egui draws a tab as wide as four spaces, and East Asian
/// wide and fullwidth letters and emoji are about two columns wide. Punctuation, arrows, box
/// drawing and other letters past U+1100 take one.
fn columns(text: &str) -> usize {
    if text.is_ascii() {
        return text.len() + 3 * text.bytes().filter(|&byte| byte == b'\t').count();
    }
    text.chars()
        .map(|c| match c {
            '\t' => 4,
            c if is_wide(c) => 2,
            _ => 1,
        })
        .sum()
}

/// Whether `c` is an East Asian wide or fullwidth character, or an emoji, as a terminal draws it.
fn is_wide(c: char) -> bool {
    matches!(
        c,
        '\u{1100}'..='\u{115F}'
            | '\u{2E80}'..='\u{303E}'
            | '\u{3041}'..='\u{A4CF}'
            | '\u{AC00}'..='\u{D7A3}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF00}'..='\u{FF60}'
            | '\u{FFE0}'..='\u{FFE6}'
            | '\u{1F300}'..='\u{1F64F}'
            | '\u{1F900}'..='\u{1FAFF}'
            | '\u{20000}'..='\u{3FFFD}'
    )
}

/// What a view keeps between frames.
#[derive(Clone, Default)]
struct Reading {
    edition: u64,
    /// Where the selection began and where the pointer is: a place, a word or a line each.
    selection: Option<(Range<usize>, Range<usize>)>,
    search: SearchMemory,
}

impl Reading {
    /// The selected bytes, while there are any.
    fn selected(&self) -> Option<Range<usize>> {
        let (from, to) = self.selection.as_ref()?;
        let range = from.start.min(to.start)..from.end.max(to.end);
        (!range.is_empty()).then_some(range)
    }

    fn select(&mut self, range: Range<usize>) {
        self.selection = Some((range.clone(), range));
    }
}

/// The part of a line that is laid out: all of it unless it is long.
struct Piece {
    range: Range<usize>,
    /// Where it starts, from the start of the line.
    left: f32,
    galley: Arc<Galley>,
}

impl Piece {
    /// Where byte `at` of the code stands, from the start of the line; the nearest edge for one
    /// outside the piece.
    fn x_of(&self, code: &str, at: usize) -> f32 {
        let at = at.clamp(self.range.start, self.range.end);
        let chars = str_part(code, self.range.start..at).chars().count();
        self.left + self.galley.pos_from_cursor(CCursor::new(chars)).left()
    }

    /// The byte of the code nearest to `x`, from the start of the line.
    fn byte_at(&self, code: &str, x: f32) -> usize {
        let cursor = self.galley.cursor_from_pos(vec2(x - self.left, 0.0));
        let text = str_part(code, self.range.clone());
        let into = text.char_indices().nth(cursor.index.0);
        self.range.start + into.map_or(text.len(), |(at, _)| at)
    }
}

/// The lines in view: what [`CodeBlock::view_height`] draws.
pub(super) struct View<'v> {
    block: &'v CodeBlock<'v>,
    id: Id,
    index: &'v Index,
    tokens: Option<&'v [CodeToken]>,
    query: Option<&'v TextMatchQuery>,
    theme: Theme,
    sizes: Metrics,
    /// The height of every line.
    row: f32,
    /// The width of a character.
    column: f32,
}

/// The box and what it shows of the text.
#[derive(Clone, Copy)]
struct Window {
    rect: Rect,
    /// How far the text is scrolled.
    offset: Vec2,
}

impl<'v> View<'v> {
    pub(super) fn new(
        block: &'v CodeBlock<'v>,
        ui: &Ui,
        id: Id,
        index: &'v Index,
        tokens: Option<&'v [CodeToken]>,
        query: Option<&'v TextMatchQuery>,
    ) -> Self {
        let theme = Theme::of(ui);
        let sizes = block.metrics(ui, &theme, index.lines.len());
        // Measured as the lines are, whose letters stand on whole pixels.
        let sample = "0".repeat(16);
        let format = egui::text::TextFormat {
            line_height: Some(sizes.line_height),
            ..egui::text::TextFormat::simple(sizes.font.clone(), theme.text())
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(&sample, 0.0, format);
        let size = ui.fonts_mut(|fonts| fonts.layout_job(job)).size();
        Self {
            block,
            id,
            index,
            tokens,
            query,
            theme,
            row: size.y.max(sizes.line_height),
            column: size.x / 16.0,
            sizes,
        }
    }

    fn code(&self) -> &'v str {
        self.block.code
    }

    fn line(&self, at: usize) -> Range<usize> {
        self.index
            .lines
            .get(at)
            .map_or(0..0, |line| line.range.clone())
    }

    /// Where line `at` starts in the box. A line far down is placed from the box, not from the
    /// first line: that one is too far off for a coordinate to be exact.
    fn top(&self, window: Window, at: usize) -> f32 {
        let down = at as f64 * f64::from(self.row) + f64::from(self.sizes.pad_y);
        window.rect.top() + (down - f64::from(window.offset.y)) as f32
    }

    /// Lays line `at` out, or what the box shows of a long one.
    fn piece(&self, ui: &Ui, at: usize, window: Window) -> Piece {
        let Some(line) = self.index.lines.get(at) else {
            return Piece {
                range: 0..0,
                left: 0.0,
                galley: crate::common::galley(ui, "", self.sizes.font.clone()),
            };
        };
        let mut part = line.clone();
        let mut skipped = 0;
        if line.range.len() > LONG_LINE {
            let text = str_part(self.code(), line.range.clone());
            let first = (window.offset.x / self.column) as usize;
            skipped = first.saturating_sub(MARGIN);
            let count = (window.rect.width() / self.column) as usize + 2 * MARGIN;
            let cut = if text.is_ascii() {
                skipped.min(text.len())..(skipped + count).min(text.len())
            } else {
                let mut ends = text.char_indices().map(|(at, _)| at);
                let from = ends.nth(skipped).unwrap_or(text.len());
                from..ends.nth(count).unwrap_or(text.len())
            };
            part.range = line.range.start + cut.start..line.range.start + cut.end;
            part.prompted &= skipped == 0;
        }
        let job = self.block.line_job(
            &self.theme,
            &self.sizes.font,
            self.sizes.line_height,
            &part,
            self.tokens,
            self.query,
            f32::INFINITY,
        );
        Piece {
            range: part.range,
            left: skipped as f32 * self.column,
            galley: ui.fonts_mut(|fonts| fonts.layout_job(job)),
        }
    }

    /// The line and the byte nearest to `at` on the screen.
    fn hit(&self, ui: &Ui, window: Window, at: Pos2) -> (usize, usize) {
        let down = at.y - self.top(window, 0);
        let line = (down / self.row).max(0.0) as usize;
        let line = line.min(self.index.lines.len().saturating_sub(1));
        let piece = self.piece(ui, line, window);
        let x = at.x - window.rect.left() + window.offset.x;
        (line, piece.byte_at(self.code(), x))
    }

    /// Draws the box and reads the reader's hand. Answers the selected bytes.
    pub(super) fn show(self, ui: &mut Ui, height: f32) -> Option<Range<usize>> {
        let key = self.id.with("view");
        let text_id = self.id.with("text");
        let mut reading: Reading = memory::load(ui.ctx(), key).unwrap_or_default();
        if reading.edition != self.index.edition {
            // Another text: its places are not the old one's.
            reading.edition = self.index.edition;
            reading.selection = None;
            reading.search.current = None;
        }
        let top = ui.cursor().top();
        let mut reveal = self.find(ui, text_id, &mut reading);
        let height = (height - (ui.cursor().top() - top)).max(0.0);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let frame = ui.painter_at(area);
        let text = Rect::from_min_max(pos2(area.left() + self.sizes.gutter, area.top()), area.max);
        let mut inner = ui.new_child(UiBuilder::new().id_salt(key).max_rect(text));
        ScrollArea::both()
            .id_salt(key)
            .auto_shrink(false)
            .show_viewport(&mut inner, |ui, seen| {
                let window = Window {
                    rect: Rect::from_min_size(text.min, seen.size()),
                    offset: seen.min.to_vec2(),
                };
                let (widest, wide) = self.index.widest;
                let width = if self.line(widest).len() > LONG_LINE {
                    wide as f32 * self.column
                } else {
                    self.piece(ui, widest, window).galley.size().x
                };
                let count = self.index.lines.len();
                let size = vec2(
                    width + self.sizes.pad_x,
                    (count as f64 * f64::from(self.row)) as f32 + 2.0 * self.sizes.pad_y,
                );
                ui.set_width(size.x.max(window.rect.width()));
                ui.set_height(size.y.max(window.rect.height()));
                let sense = Sense::click_and_drag() | Sense::FOCUSABLE;
                let response = drag::primary(ui.interact(window.rect, text_id, sense));
                let response = response.on_hover_cursor(CursorIcon::Text);
                self.point(ui, &response, window, &mut reading);
                self.keys(ui, &response, window, size, &mut reading);
                self.menu(&response, &mut reading);
                if let Some(at) = reveal.take() {
                    self.reveal(ui, window, at);
                }
                let first = ((window.offset.y - self.sizes.pad_y) / self.row).max(0.0) as usize;
                let rows = first..count.min(first + (window.rect.height() / self.row) as usize + 2);
                self.describe(&response, &rows);
                self.paint(ui, &frame, area, window, rows, &reading);
                if focus_visible(&response) {
                    paint_focus_inset(&frame, area, CornerRadius::ZERO, &self.theme);
                }
            });
        let selected = reading.selected();
        memory::store(ui.ctx(), key, reading);
        selected
    }

    /// Selects by the pointer (RC-CODE-BLOCK-4.3): a drag from place to place, a word by a double
    /// click and a line by a triple one, on to the pointer with Shift.
    fn point(&self, ui: &Ui, response: &Response, window: Window, reading: &mut Reading) {
        if ui.input(egui::InputState::any_touches) {
            // A finger scrolls the text.
            crate::finger::drag(ui, response, [false, false]);
            return;
        }
        let Some(at) = response.interact_pointer_pos() else {
            return;
        };
        let pressed = response.is_pointer_button_down_on()
            && ui.input(|input| input.pointer.primary_pressed());
        if pressed || response.dragged() {
            let (_, byte) = self.hit(ui, window, at);
            let from = match reading.selection.take() {
                Some((from, _)) if !pressed || ui.input(|input| input.modifiers.shift) => from,
                _ => byte..byte,
            };
            reading.selection = Some((from, byte..byte));
        }
        if pressed {
            response.request_focus();
        } else if response.dragged() {
            // Past an edge the text scrolls on, faster further out.
            let past = |at: f32, low: f32, high: f32| (at - low).min(0.0) + (at - high).max(0.0);
            let rect = window.rect;
            let past = vec2(
                past(at.x, rect.left(), rect.right()),
                past(at.y, rect.top(), rect.bottom()),
            );
            if past != Vec2::ZERO {
                scroll(ui, past);
                ui.ctx().request_repaint();
            }
        } else if response.triple_clicked() {
            let (line, _) = self.hit(ui, window, at);
            let end = match self.index.lines.get(line + 1) {
                Some(next) => next.range.start,
                None => self.code().len(),
            };
            reading.select(self.line(line).start..end);
        } else if response.double_clicked() {
            let (line, byte) = self.hit(ui, window, at);
            reading.select(word_at(self.code(), &self.line(line), byte));
        }
    }

    /// The keys of the focused text (RC-CODE-BLOCK-4.2, 4.3).
    fn keys(
        &self,
        ui: &Ui,
        response: &Response,
        window: Window,
        size: Vec2,
        reading: &mut Reading,
    ) {
        if !response.has_focus() {
            return;
        }
        crate::fit::hold_arrows(ui, response);
        let page = (window.rect.height() - self.row).max(self.row);
        let moves = [
            (Key::ArrowUp, vec2(0.0, -self.row)),
            (Key::ArrowDown, vec2(0.0, self.row)),
            (Key::ArrowLeft, vec2(-SIDEWAYS, 0.0)),
            (Key::ArrowRight, vec2(SIDEWAYS, 0.0)),
            (Key::PageUp, vec2(0.0, -page)),
            (Key::PageDown, vec2(0.0, page)),
            (Key::Home, vec2(-size.x, -size.y)),
            (Key::End, vec2(-size.x, size.y)),
        ];
        let selected = reading.selected();
        let (travel, all, copies) = ui.input_mut(|input| {
            let pressed = moves
                .into_iter()
                .filter(|(key, _)| take_exact(input, Modifiers::NONE, *key));
            let travel = pressed.fold(Vec2::ZERO, |sum, (_, by)| sum + by);
            let all = take_exact(input, Modifiers::COMMAND, Key::A);
            let before = input.events.len();
            if selected.is_some() {
                input.events.retain(|event| !matches!(event, Event::Copy));
            }
            (travel, all, input.events.len() < before)
        });
        if travel != Vec2::ZERO {
            scroll(ui, travel);
        }
        if copies && let Some(selected) = selected {
            self.copy(ui.ctx(), selected);
        }
        if all {
            reading.select(0..self.code().len());
        }
    }

    fn copy(&self, ctx: &egui::Context, range: Range<usize>) {
        ctx.copy_text(str_part(self.code(), range).to_owned());
    }

    /// Copy and Select all (RC-CODE-BLOCK-4.3).
    fn menu(&self, response: &Response, reading: &mut Reading) {
        crate::context_menu(response, |menu| {
            let selected = reading.selected();
            let copy = MenuItem::new(strings::COPY).enabled(selected.is_some());
            if menu.add(copy).clicked()
                && let Some(selected) = selected
            {
                self.copy(&response.ctx, selected);
            }
            if menu.add(MenuItem::new(strings::SELECT_ALL)).clicked() {
                reading.select(0..self.code().len());
            }
        });
    }

    /// The find bar over the text (RC-CODE-BLOCK-4.5). Answers the match to scroll to.
    fn find(&self, ui: &mut Ui, text_id: Id, reading: &mut Reading) -> Option<usize> {
        if !self.block.searchable {
            return None;
        }
        let focused = ui.memory(|memory| memory.has_focus(text_id));
        if focused && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::F)) {
            let selected = reading.selected().unwrap_or_default();
            let selected = str_part(self.code(), selected);
            if !selected.is_empty() && !selected.contains('\n') {
                selected.clone_into(&mut reading.search.query);
            }
            reading.search.open = true;
            reading.search.focus = Some(FindFocus::Query);
            reading.search.current = None;
        }
        if !reading.search.open {
            return None;
        }
        let from = reading.selected().map_or(0, |selected| selected.start);
        let search = &mut reading.search;
        let mut matches = search.matches(self.code());
        if search.current.is_none() {
            search.current = first_from(&matches, from);
        }
        let takes_focus = search.focus.take() == Some(FindFocus::Query);
        let bar = FindBar::new(&mut search.query)
            .id_salt(text_id.with("find"))
            .matches(Some(matches.len()), search.current)
            .closable(true)
            .focus_query(takes_focus)
            .show(ui);
        let mut found = None;
        if bar.query_changed {
            matches = search.matches(self.code());
            search.current = first_from(&matches, from);
            found = search.current.and_then(|at| matches.get(at).cloned());
        }
        if bar.next || bar.previous {
            found = search.step(bar.next, &matches).or(found);
        }
        if bar.close {
            search.open = false;
            search.found = None;
            ui.memory_mut(|memory| memory.request_focus(text_id));
        }
        let found = found?;
        reading.select(found.clone());
        Some(found.start)
    }

    /// Scrolls byte `at` into the box, to its middle when it was out of it.
    fn reveal(&self, ui: &Ui, window: Window, at: usize) {
        let line = self.index.line_of(at);
        let start = self.line(line).start;
        let x = if self.line(line).len() > LONG_LINE {
            str_part(self.code(), start..at).chars().count() as f32 * self.column
        } else {
            self.piece(ui, line, window).x_of(self.code(), at)
        };
        let Vec2 { x: wide, y: high } = window.rect.size();
        let top = self.top(window, line) - window.rect.top();
        let left = x - window.offset.x;
        let mut travel = Vec2::ZERO;
        if top < 0.0 || top + self.row > high {
            travel.y = top - (high - self.row) / 2.0;
        }
        if left < 0.0 || left + MARGIN as f32 * self.column > wide {
            travel.x = left - wide / 2.0;
        }
        scroll(ui, travel);
    }

    /// A document named by the block's title, whose text is the lines in view: a screen reader
    /// takes a whole log for a wall of text, and an update of the tree would carry all of it.
    fn describe(&self, response: &Response, rows: &Range<usize>) {
        let (first, last) = (self.line(rows.start), self.line(rows.end.saturating_sub(1)));
        let title = self.block.shown_title();
        response.describe(&|| WidgetInfo::labeled(Role::Document, true, &title));
        accesskit_node(&response.ctx, response.id, &mut |node| {
            let end = last.end.min(first.start + LONG_LINE * 4);
            let end = (0..=end).rev().find(|&at| self.code().is_char_boundary(at));
            node.set_value(str_part(
                self.code(),
                first.start..end.unwrap_or(first.start),
            ));
            node.set_read_only();
        });
    }

    /// The lines of `rows`: tint, matches, selection, text and number.
    fn paint(
        &self,
        ui: &Ui,
        frame: &egui::Painter,
        area: Rect,
        window: Window,
        rows: Range<usize>,
        reading: &Reading,
    ) {
        let code = frame.with_clip_rect(window.rect.intersect(frame.clip_rect()));
        let selected = reading.selected();
        let mut search = reading.search.clone();
        let matches = if search.open {
            search.matches(self.code())
        } else {
            Arc::default()
        };
        let left = window.rect.left() - window.offset.x;
        for at in rows {
            let top = self.top(window, at);
            let across =
                |from: f32, to: f32| Rect::from_min_max(pos2(from, top), pos2(to, top + self.row));
            let whole = across(area.left(), area.right());
            self.block.paint_mark(frame, &self.theme, at, whole);
            let line = self.line(at);
            let piece = self.piece(ui, at, window);
            let part = |range: &Range<usize>| {
                let [from, to] = [range.start.max(line.start), range.end.min(line.end)]
                    .map(|byte| left + piece.x_of(self.code(), byte));
                across(from, to)
            };
            let first = matches.partition_point(|found| found.end <= line.start);
            let shown = slice_part(&matches, first..);
            for (nth, found) in shown.iter().take_while(|f| f.start < line.end).enumerate() {
                self.paint_match(&code, part(found), search.current == Some(first + nth));
            }
            if let Some(selected) = &selected
                && selected.start <= line.end
                && selected.end > line.start
            {
                let mut rect = part(selected);
                if selected.end > line.end {
                    // The line break is selected too.
                    rect.max.x += self.column / 2.0;
                }
                let color = ui.visuals().selection.bg_fill;
                code.rect_filled(rect, CornerRadius::ZERO, color);
            }
            let corner = pos2(left + piece.left, top);
            code.galley(corner, piece.galley, self.theme.text());
            let font: &FontId = &self.sizes.font;
            let end = (area.left() + self.sizes.gutter, top);
            self.block.paint_number(frame, &self.theme, font, at, end);
        }
    }

    /// A match of the find bar, as the code editor marks it (`.ui-code-editor__match`).
    fn paint_match(&self, painter: &egui::Painter, rect: Rect, current: bool) {
        let tokens = self.theme.tokens;
        let (fill, edge) = if current {
            let edge = Stroke::new(1.0, tokens.warning.color());
            (tokens.highlight_current.color(), edge)
        } else {
            (tokens.highlight.color(), Stroke::NONE)
        };
        let corner = rusty_theme::radius(tokens.radius_xs);
        painter.rect(rect, corner, fill, edge, StrokeKind::Inside);
    }
}

/// Moves the text of the scroll area `ui` stands in by `travel` toward its end.
fn scroll(ui: &Ui, travel: Vec2) {
    ui.scroll_with_delta_animation(-travel, ScrollAnimation::none());
}

/// The word around byte `at` of the `line`: letters, digits and `_`, or the one other character
/// there.
fn word_at(code: &str, line: &Range<usize>, at: usize) -> Range<usize> {
    let of_word = |c: &char| c.is_alphanumeric() || *c == '_';
    let length = |chars: &mut dyn Iterator<Item = char>| -> usize {
        chars.take_while(of_word).map(char::len_utf8).sum()
    };
    let before = length(&mut str_part(code, line.start..at).chars().rev());
    let after = length(&mut str_part(code, at..line.end).chars());
    if before + after > 0 {
        return at - before..at + after;
    }
    let next = str_part(code, at..line.end).chars().next();
    at..at + next.map_or(0, char::len_utf8)
}
