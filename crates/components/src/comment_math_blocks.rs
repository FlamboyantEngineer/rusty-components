//! Where the blocks of a Markdown text end, for inline math, which stays inside one block
//! (RC-COMMENT-THREAD-3.7, after ui-components' `findBlockEnds`).

/// The line without the up to three spaces a block may stand after, or none for a line indented
/// more, which starts no block.
fn block_text(line: &str) -> Option<&str> {
    let text = line.trim_start_matches([' ', '\t']);
    (line.len() - text.len() <= 3).then_some(text)
}

fn is_blank(line: &str) -> bool {
    line.trim_matches([' ', '\t']).is_empty()
}

fn is_fence(text: &str) -> bool {
    text.starts_with("~~~")
        || text.starts_with("```") && !text.trim_start_matches('`').contains('`')
}

fn is_heading(text: &str) -> bool {
    let rest = text.trim_start_matches('#');
    (1..=6).contains(&(text.len() - rest.len())) && (rest.is_empty() || starts_spaced(rest))
}

fn starts_spaced(text: &str) -> bool {
    text.starts_with([' ', '\t'])
}

/// `---`, `* * *`, `___`.
fn is_thematic_break(text: &str) -> bool {
    text.chars().next().is_some_and(|mark| {
        matches!(mark, '-' | '*' | '_')
            && text.chars().all(|c| c == mark || matches!(c, ' ' | '\t'))
            && text.matches(mark).count() >= 3
    })
}

/// The `===` or `---` that makes the line above it a heading.
fn is_setext_underline(text: &str) -> bool {
    let line = text.trim_end_matches([' ', '\t']);
    !line.is_empty() && (line.trim_matches('=').is_empty() || line.trim_matches('-').is_empty())
}

/// A list item's marker: whether the item could stand right under a paragraph's line, which an
/// empty one, or a number other than one, does not.
fn list_marker(text: &str) -> Option<bool> {
    if is_thematic_break(text) {
        return None;
    }
    let (rest, first) = if let Some(rest) = text.strip_prefix(['-', '+', '*']) {
        (rest, true)
    } else {
        let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = text.get(..text.len() - rest.len()).unwrap_or_default();
        if !(1..=9).contains(&digits.len()) {
            return None;
        }
        (rest.strip_prefix(['.', ')'])?, digits.parse() == Ok(1))
    };
    let marks = rest.is_empty() || starts_spaced(rest);
    marks.then(|| first && !is_blank(rest))
}

/// The cells of a table row, split on the `|` no backslash escapes.
fn table_cells(line: &str) -> Vec<&str> {
    let row = line.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = match row.strip_suffix('|') {
        Some(inner) if !inner.ends_with('\\') => inner,
        _ => row,
    };
    let mut escaped = false;
    row.split(|c| {
        let ends = c == '|' && !escaped;
        escaped = c == '\\';
        ends
    })
    .map(str::trim)
    .collect()
}

/// A row with pipes over a divider of as many cells.
fn is_table_start(line: &str, next: Option<&str>) -> bool {
    let is_divider = |cell: &&str| {
        let dashes = cell.strip_prefix(':').unwrap_or(cell);
        let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
        !dashes.is_empty() && dashes.trim_matches('-').is_empty()
    };
    let Some(divider) = next.and_then(block_text) else {
        return false;
    };
    let cells = table_cells(divider);
    line.contains('|')
        && block_text(line).is_some()
        && (cells.len() > 1 || divider.contains('|'))
        && cells.iter().all(is_divider)
        && cells.len() == table_cells(line).len()
}

/// Whether a line ends the paragraph above it by starting another block.
fn interrupts_paragraph(line: &str, next: Option<&str>) -> bool {
    let starts = block_text(line).is_some_and(|text| {
        is_fence(text)
            || is_heading(text)
            || is_thematic_break(text)
            || text.starts_with('>')
            || list_marker(text) == Some(true)
    });
    starts || is_table_start(line, next)
}

/// Whether a line starts a block, or an item of a list at any depth.
fn starts_block(line: &str, next: Option<&str>) -> bool {
    let text = line.trim_start_matches([' ', '\t']);
    list_marker(text).is_some() || is_setext_underline(text) || interrupts_paragraph(text, next)
}

/// The places in `text` that inline math cannot run across, in order: the end of a line that the
/// next block, list item or table row follows, and the `|` between two table cells, which stands
/// between spaces (one without may belong to math, `|x|`). Blank lines are not among them. It
/// reads each line once.
pub(crate) fn find_block_ends(text: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.split('\n').collect();
    // A table or heading in a quote is read past the quote's marks.
    let content = |index: usize| {
        let line: &str = lines.get(index)?;
        Some(
            line.trim_end_matches('\r')
                .trim_start_matches([' ', '\t', '>']),
        )
    };
    let mut ends = Vec::new();
    let mut in_table = false;
    let mut start = 0;
    for (index, line) in lines.iter().enumerate() {
        let own = content(index).unwrap_or_default();
        let below = content(index + 1);
        in_table = is_table_start(own, below)
            || in_table && !is_blank(own) && !interrupts_paragraph(own, below);
        if in_table {
            ends.extend(line.match_indices('|').filter_map(|(at, _)| {
                let before = line.get(..at).unwrap_or_default();
                let after = line.get(at + 1..).unwrap_or_default();
                let between = before.ends_with(char::is_whitespace)
                    && (after.is_empty() || after.starts_with(char::is_whitespace));
                between.then_some(start + at)
            }));
        }
        if let Some(next) = lines.get(index + 1) {
            let heading = block_text(own).is_some_and(is_heading);
            let next = next.trim_end_matches('\r');
            if in_table || heading || starts_block(next, content(index + 2)) {
                ends.push(start + line.len());
            }
        }
        start += line.len() + 1;
    }
    ends
}
