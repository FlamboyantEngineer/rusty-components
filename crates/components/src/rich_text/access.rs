//! What assistive technology reads of the document: its lines in view as text runs, and the caret
//! or selection among them (RC-RICH-TEXT-EDITOR-1.7).

use egui::{Id, Pos2, Rect, Ui, UiBuilder, accesskit, pos2};

use super::engine::{BlockId, Engine, Selection, TextLine, point};

/// Puts the lines between `top` and `bottom` (document coordinates) under the node `id`, the
/// document's top left corner at `origin`. Without a screen reader it does nothing.
pub(super) fn tell_text(
    ui: &mut Ui,
    id: Id,
    engine: &Engine,
    (top, bottom): (f32, f32),
    origin: Pos2,
) {
    // The lines hang on a `Ui` of their own, so what follows has the same ids with a screen reader.
    let nowhere = Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO);
    let mut ui = ui.new_child(
        UiBuilder::new()
            .scope_id(id.with("text-lines"))
            .max_rect(nowhere),
    );
    let ctx = &ui.ctx().clone();
    if ctx.accesskit_node_builder(id, |_| ()).is_none() {
        return;
    }
    let lines = engine.text_lines(top, bottom);
    let to_global = ctx
        .layer_transform_to_global(ui.layer_id())
        .unwrap_or_default();
    for (index, line) in lines.iter().enumerate() {
        let run = run_id(id, index);
        let _ = ui.new_child(
            UiBuilder::new()
                .scope_id(run)
                .max_rect(nowhere)
                .accessibility_parent(id)
                .accessibility_role(accesskit::Role::TextRun),
        );
        let on_screen = to_global * line.rect.translate(origin.to_vec2());
        ctx.accesskit_node_builder(run, |node| describe_line(node, line, on_screen));
    }
    let (anchor, head) = match engine.selection() {
        Selection::Text { anchor, head } => (anchor, head),
        Selection::Blocks { anchor, head } => (point(anchor, 0), point(head, u32::MAX)),
    };
    let place = |block, offset| place(engine, &lines, id, block, offset);
    if let (Some(anchor), Some(focus)) = (
        place(anchor.block, anchor.offset),
        place(head.block, head.offset),
    ) {
        ctx.accesskit_node_builder(id, |node| {
            node.set_text_selection(accesskit::TextSelection { anchor, focus });
        });
    }
}

fn run_id(id: Id, index: usize) -> Id {
    id.with(("text-line", index))
}

/// Writes one line on its node: its characters, how long each is and where it stands.
fn describe_line(node: &mut accesskit::Node, line: &TextLine, rect: Rect) {
    let left = line.rect.left();
    let mut text = line.text.clone();
    let mut lengths = Vec::new();
    let mut positions = Vec::new();
    let mut widths = Vec::new();
    let mut words = Vec::new();
    let mut in_word = false;
    for (index, (letter, (from, to))) in text
        .chars()
        .zip(line.edges.iter().zip(line.edges.iter().skip(1)))
        .enumerate()
    {
        // A character has at most four bytes.
        lengths.push(letter.len_utf8() as u8);
        positions.push(from.min(*to) - left);
        widths.push((to - from).abs());
        let of_word = letter.is_alphanumeric() || letter == '_';
        // AccessKit counts word starts in a byte.
        if of_word
            && !in_word
            && let Ok(start) = u8::try_from(index)
        {
            words.push(start);
        }
        in_word = of_word;
    }
    if line.ends_block {
        text.push('\n');
        lengths.push(1);
        positions.push(line.rect.width());
        widths.push(0.0);
    }
    node.set_role(accesskit::Role::TextRun);
    node.set_text_direction(accesskit::TextDirection::LeftToRight);
    node.set_bounds(accesskit::Rect {
        x0: rect.min.x.into(),
        y0: rect.min.y.into(),
        x1: rect.max.x.into(),
        y1: rect.max.y.into(),
    });
    node.set_value(text);
    node.set_character_lengths(lengths);
    node.set_character_positions(positions);
    node.set_character_widths(widths);
    node.set_word_starts(words);
}

/// Where byte `offset` of `block` stands among `lines`; one out of view at the nearer end of them.
fn place(
    engine: &Engine,
    lines: &[TextLine],
    id: Id,
    block: BlockId,
    offset: u32,
) -> Option<accesskit::TextPosition> {
    let at = |index: usize, character_index: usize| accesskit::TextPosition {
        node: run_id(id, index).accesskit_id(),
        character_index,
    };
    let holding = lines
        .iter()
        .enumerate()
        .rfind(|(_, line)| line.block == block && line.start <= offset);
    if let Some((index, line)) = holding {
        let inside = (offset - line.start) as usize;
        let before = line.text.char_indices().take_while(|(at, _)| *at < inside);
        return Some(at(index, before.count()));
    }
    let first = lines.first()?;
    if engine.block_order(block) <= engine.block_order(first.block) {
        return Some(at(0, 0));
    }
    let last = lines.last()?;
    Some(at(lines.len() - 1, last.text.chars().count()))
}

/// The line's rectangle from its first character's edges to its last's.
pub(super) fn line_rect(edges: &[f32], caret: Rect) -> Rect {
    let left = edges.iter().copied().fold(caret.center().x, f32::min);
    let right = edges.iter().copied().fold(caret.center().x, f32::max);
    Rect::from_min_max(pos2(left, caret.top()), pos2(right, caret.bottom()))
}
