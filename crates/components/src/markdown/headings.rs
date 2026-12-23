//! Heading ids and the outline of a parsed Markdown document (RC-MARKDOWN-1.2, 2.9).

use std::collections::{HashMap, HashSet};

use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization as _;

use super::parse::{MarkdownBlock, MarkdownDocument, MarkdownInline};
use crate::OutlineHeading;

/// The text inline nodes read as: link and emphasis text, code, image alt text.
pub fn markdown_plain_text(nodes: &[MarkdownInline]) -> String {
    plain_text(nodes)
}

pub(super) fn plain_text(nodes: &[MarkdownInline]) -> String {
    let mut text = String::new();
    let mut stack: Vec<std::slice::Iter<'_, MarkdownInline>> = vec![nodes.iter()];
    while let Some(iter) = stack.last_mut() {
        let Some(node) = iter.next() else {
            stack.pop();
            continue;
        };
        match node {
            MarkdownInline::Text(value) | MarkdownInline::InlineCode(value) => {
                text.push_str(value);
            }
            MarkdownInline::Image { alt, .. } => text.push_str(alt),
            MarkdownInline::LineBreak => text.push(' '),
            MarkdownInline::Emphasis(children)
            | MarkdownInline::Strong(children)
            | MarkdownInline::Strikethrough(children)
            | MarkdownInline::Link { children, .. } => stack.push(children.iter()),
        }
    }
    text
}

/// The text a document reads as, its blocks, items and cells in one line: what assistive technology
/// is told of a text drawn as Markdown.
pub(crate) fn document_plain_text(document: &MarkdownDocument) -> String {
    fn add(blocks: &[MarkdownBlock], parts: &mut Vec<String>) {
        for block in blocks {
            match block {
                MarkdownBlock::Heading { children, .. } | MarkdownBlock::Paragraph(children) => {
                    parts.push(plain_text(children));
                }
                MarkdownBlock::CodeBlock { text, .. } => parts.push(text.clone()),
                MarkdownBlock::Blockquote(children) => add(children, parts),
                MarkdownBlock::List(list) => {
                    for item in &list.items {
                        add(&item.children, parts);
                    }
                }
                MarkdownBlock::Table(table) => {
                    let rows = std::iter::once(&table.header).chain(&table.rows);
                    parts.extend(rows.flatten().map(|cell| plain_text(cell)));
                }
                MarkdownBlock::ThematicBreak => {}
            }
        }
    }
    let mut parts = Vec::new();
    add(&document.children, &mut parts);
    let text = parts.join(" ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_mark(character: char) -> bool {
    matches!(
        get_general_category(character),
        GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
    )
}

/// Lower case, accents folded, every run of characters other than letters and digits a hyphen;
/// `section` when nothing is left.
pub(super) fn slugify_heading(text: &str) -> String {
    let mut slug = String::new();
    let mut gap = false;
    for character in text
        .nfkd()
        .filter(|c| !is_mark(*c))
        .flat_map(char::to_lowercase)
    {
        if character.is_alphanumeric() {
            if gap && !slug.is_empty() {
                slug.push('-');
            }
            gap = false;
            slug.push(character);
        } else {
            gap = true;
        }
    }
    if slug.is_empty() {
        "section".to_owned()
    } else {
        slug
    }
}

/// Hands out heading slugs, suffixing repeats `-2`, `-3`, … so they stay unique.
#[derive(Default)]
pub(super) struct HeadingIds {
    used: HashSet<String>,
    next_suffix: HashMap<String, usize>,
}

impl HeadingIds {
    pub(super) fn allocate(&mut self, text: &str) -> String {
        let base = slugify_heading(text);
        let mut id = base.clone();
        let mut count = self.next_suffix.get(&base).copied().unwrap_or(2);
        while self.used.contains(&id) {
            id = format!("{base}-{count}");
            count += 1;
        }
        self.next_suffix.insert(base, count);
        self.used.insert(id.clone());
        id
    }
}

/// Puts `prefix` before the ids of the document's headings (RC-MARKDOWN-2.2).
pub(super) fn prefix_heading_ids(document: &mut MarkdownDocument, prefix: &str) {
    if prefix.is_empty() {
        return;
    }
    let mut stack: Vec<&mut Vec<MarkdownBlock>> = vec![&mut document.children];
    while let Some(blocks) = stack.pop() {
        for block in blocks {
            match block {
                MarkdownBlock::Heading { id, .. } => id.insert_str(0, prefix),
                MarkdownBlock::Blockquote(children) => stack.push(children),
                MarkdownBlock::List(list) => {
                    stack.extend(list.items.iter_mut().map(|item| &mut item.children));
                }
                MarkdownBlock::Paragraph(_)
                | MarkdownBlock::CodeBlock { .. }
                | MarkdownBlock::Table(_)
                | MarkdownBlock::ThematicBreak => {}
            }
        }
    }
}

/// The document's headings in order, as [`Outline`](crate::Outline) takes them, with ids
/// carrying the `heading_id_prefix` the `Markdown` that draws the document uses: for a document
/// parsed apart from it, as its response's document carries the prefix already.
pub fn list_markdown_headings(
    document: &MarkdownDocument,
    heading_id_prefix: &str,
) -> Vec<OutlineHeading> {
    let mut headings = Vec::new();
    let mut stack: Vec<std::slice::Iter<'_, MarkdownBlock>> = vec![document.children.iter()];
    while let Some(iter) = stack.last_mut() {
        let Some(block) = iter.next() else {
            stack.pop();
            continue;
        };
        match block {
            MarkdownBlock::Heading {
                level,
                id,
                children,
            } => headings.push(OutlineHeading::new(
                format!("{heading_id_prefix}{id}"),
                plain_text(children),
                *level,
            )),
            MarkdownBlock::Blockquote(children) => stack.push(children.iter()),
            MarkdownBlock::List(list) => {
                // Items' blocks, in order: push them last first.
                for item in list.items.iter().rev() {
                    stack.push(item.children.iter());
                }
            }
            MarkdownBlock::Paragraph(_)
            | MarkdownBlock::CodeBlock { .. }
            | MarkdownBlock::Table(_)
            | MarkdownBlock::ThematicBreak => {}
        }
    }
    headings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_fold_accents_and_stay_unique() {
        assert_eq!(slugify_heading("Café au lait!"), "cafe-au-lait");
        assert_eq!(slugify_heading("  ** "), "section");
        let mut ids = HeadingIds::default();
        assert_eq!(ids.allocate("Install"), "install");
        assert_eq!(ids.allocate("Install 2"), "install-2");
        assert_eq!(ids.allocate("Install"), "install-3");
    }
}
