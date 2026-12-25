//! Heading ids and the outline of a parsed Markdown document (RC-MARKDOWN-1.2, 2.9).

use std::collections::{HashMap, HashSet};

use unicode_normalization::UnicodeNormalization as _;

use super::parse::{MarkdownBlock, MarkdownDocument, MarkdownInline};
use crate::OutlineHeading;
use crate::common::letters::is_mark;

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

/// `text` with the variant characters a heading may hold spelled out: ligatures, raised, lowered and
/// circled digits, simple fractions, a few signs and full-width letters. A full table of variants
/// (NFKD) weighs 60 kB; any other one stays as it is.
fn spell_variants(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        // `c` counted from `first` of its row, as the same step from `letter`.
        let from = |first: char, letter: char| {
            let step = u32::from(c).saturating_sub(u32::from(first));
            char::from_u32(u32::from(letter) + step).unwrap_or(c)
        };
        match c {
            'ﬀ' => plain.push_str("ff"),
            'ﬁ' => plain.push_str("fi"),
            'ﬂ' => plain.push_str("fl"),
            'ﬃ' => plain.push_str("ffi"),
            'ﬄ' => plain.push_str("ffl"),
            'ﬅ' | 'ﬆ' => plain.push_str("st"),
            '¹' => plain.push('1'),
            '²' => plain.push('2'),
            '³' => plain.push('3'),
            '⁰' | '⁴'..='⁹' => plain.push(from('⁰', '0')),
            '₀'..='₉' => plain.push(from('₀', '0')),
            '①'..='⑨' => plain.push(from('①', '1')),
            '¼' => plain.push_str("1/4"),
            '½' => plain.push_str("1/2"),
            '¾' => plain.push_str("3/4"),
            'ª' => plain.push('a'),
            'º' => plain.push('o'),
            '™' => plain.push_str("tm"),
            '№' => plain.push_str("no"),
            '！'..='～' => plain.push(from('！', '!')),
            _ => plain.push(c),
        }
    }
    plain
}

/// Lower case, accents folded, every run of characters other than letters and digits a hyphen;
/// `section` when nothing is left.
pub(super) fn slugify_heading(text: &str) -> String {
    let mut slug = String::new();
    let mut gap = false;
    for character in spell_variants(text)
        .nfd()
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

    // RC-MARKDOWN-1.2: ligatures, raised digits, full-width letters and their like read as plain
    // letters; a rarer variant stays as it is written.
    #[test]
    fn slugs_spell_out_variant_characters() {
        for (heading, slug) in [
            ("Eﬃcient ﬁlters", "efficient-filters"),
            ("Area in m² and m³", "area-in-m2-and-m3"),
            ("10⁰ to 10⁹, H₂O", "100-to-109-h2o"),
            ("Step ① and ⑨", "step-1-and-9"),
            ("½ cup", "1-2-cup"),
            ("Acme™ 1º №5", "acmetm-1o-no5"),
            ("Ｆｕｌｌ　ｗｉｄｔｈ！９", "full-width-9"),
            ("한국 가이드", "한국-가이드"),
            ("Ⅳ", "ⅳ"),
        ] {
            let slug: String = slug.nfd().collect();
            assert_eq!(slugify_heading(heading), slug, "{heading}");
        }
    }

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
