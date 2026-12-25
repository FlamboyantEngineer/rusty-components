//! The document's look as canvist's layout theme, from the tokens and ui-components' reference
//! stylesheet (`labs/reference/rich-text-editor.css`, "Prose typography").

use std::sync::Arc;

use canvist::layout::{
    BlockPatch, BlockRule, Chrome, Color, Decorations, EmbedRule, EmbedStyle, FontSize, FontSpec,
    Insets, LeafStyle, MarkRule, MarkerKind, MarkerStyle, Motion, TextPatch, TextStyle, Theme,
};
use egui::{Color32, Stroke};
use rusty_theme::Theme as Tokens;

/// The texts of a disc, a circle and a square bullet: all as wide as a disc, which every font has,
/// and told apart by word joiners, which take no room. [`super::paint`] draws their shapes.
pub(super) const BULLETS: [&str; 3] = ["•", "•\u{2060}", "•\u{2060}\u{2060}"];

/// The colors and type the document is drawn in, read from the tokens once per frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EditorLook {
    /// `--ref-font-size`.
    pub font_size: f32,
    pub text: Color32,
    pub muted: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub link: Color32,
    pub selection: Color32,
    /// The text is muted, as a disabled field's is.
    pub disabled: bool,
    /// The weight faces are installed, so bold text draws with the strong face.
    pub weights: bool,
}

impl EditorLook {
    /// The look of an editor in `theme`; `selection` is egui's text selection color.
    pub(crate) fn new(theme: &Tokens, selection: Color32, disabled: bool) -> Self {
        // `.ui-rich-text-editor[data-disabled] .ui-rich-text-editor__frame { color: muted }`.
        let tone = |color| if disabled { theme.muted() } else { color };
        Self {
            font_size: theme.tokens.font_size,
            text: tone(theme.text()),
            muted: theme.muted(),
            surface: theme.surface(),
            border: theme.border(),
            border_strong: theme.border_strong(),
            link: theme.accent_ink(),
            selection,
            disabled,
            weights: theme.weights,
        }
    }

    /// A code block's outline: `.ui-rich-text-editor__content pre { border: 1px solid
    /// var(--ref-border) }`, drawn around the background layout gives code blocks.
    pub(super) fn code_border(&self, fill: Color32) -> Option<Stroke> {
        (fill == self.surface).then(|| Stroke::new(1.0, self.border))
    }

    /// canvist's theme for this look.
    pub(super) fn theme(&self) -> Arc<Theme> {
        Arc::new(build(self))
    }
}

fn color(color: Color32) -> Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color::rgba(r, g, b, a)
}

/// The type families canvist's fonts name; the measurer maps them to egui's.
const SANS: &str = "Geist, sans-serif";
const MONO: &str = "Geist Mono, monospace";
/// `--ref-font-weight-strong`, headings and bold text.
const STRONG: u16 = 600;
/// `.ui-rich-text-editor__content { line-height: 1.55 }`.
const LINE_HEIGHT: f32 = 1.55;

fn build(look: &EditorLook) -> Theme {
    let em = look.font_size;
    let base = TextStyle {
        font: FontSpec {
            family: Arc::from(SANS),
            size: em,
            weight: 400,
            italic: false,
        },
        line_height: LINE_HEIGHT,
        color: color(look.text),
        background: None,
        decorations: Decorations::default(),
        letter_spacing: 0.0,
        baseline_shift: 0.0,
        motion: Motion::None,
    };
    // `:is(p, ul, ol, blockquote, pre) { margin: 0 0 0.6em }`.
    let after = 0.6 * em;
    let mut builder = Theme::builder(base)
        .chrome(Chrome {
            background: Color::rgba(0, 0, 0, 0),
            selection: color(look.selection),
            caret: color(look.text),
            caret_width: 1.5,
        })
        .markers(MarkerStyle {
            // The browser's list marker gap and disc, circle and square bullets.
            gap: 0.4 * em,
            bullets: BULLETS.map(Arc::from).to_vec(),
            checkbox: em,
            color: None,
        });
    let list = |marker| {
        // `:is(ul, ol) { padding-inline-start: 1.5em }`.
        BlockPatch::new()
            .padding(Insets::new(0.0, 0.0, 0.0, 1.5 * em))
            .space(0.0, after)
            .marker(marker)
    };
    let heading = |level: i64, scale: f32| {
        // `h1 { font-size: 1.6em }` and so on; `margin: 1em 0 0.4em` in the heading's own size.
        BlockRule::new(
            "heading",
            BlockPatch::new()
                .text(TextPatch::new().size(FontSize::Px(scale * em)))
                .space(scale * em, 0.4 * scale * em),
        )
        .when("level", level)
    };
    let rules = [
        BlockRule::new("paragraph", BlockPatch::new().space(0.0, after)),
        BlockRule::new(
            "heading",
            // `:is(h1, h2, h3) { line-height: 1.25; font-weight: strong }`.
            BlockPatch::new().text(TextPatch::new().weight(STRONG).line_height(1.25)),
        ),
        heading(1, 1.6),
        heading(2, 1.3),
        heading(3, 1.1),
        BlockRule::new(
            "blockquote",
            // `blockquote { padding-inline-start: 12px; border-inline-start: 3px solid border;
            // color: muted }`.
            BlockPatch::new()
                .border_left(3.0, color(look.border))
                .padding(Insets::new(0.0, 0.0, 0.0, 12.0))
                .text(TextPatch::new().color(color(look.muted)))
                .space(0.0, after),
        ),
        BlockRule::new("bulletList", list(MarkerKind::Bullet)),
        BlockRule::new("orderedList", list(MarkerKind::Ordered)),
        // A task list keeps `padding-inline-start: 0.25em` beside its checkboxes.
        BlockRule::new(
            "taskList",
            list(MarkerKind::Task).padding(Insets::new(0.0, 0.0, 0.0, 0.25 * em + em + 6.0)),
        ),
        // `.ui-rich-text-editor__task-item[data-checked] > …content { color: muted;
        // text-decoration: line-through }`.
        BlockRule::new(
            "taskItem",
            BlockPatch::new().text(TextPatch::new().color(color(look.muted)).strike(true)),
        )
        .when("checked", true),
        BlockRule::new("paragraph", BlockPatch::new()).within("listItem"),
        BlockRule::new("paragraph", BlockPatch::new()).within("taskItem"),
        BlockRule::new(
            "codeBlock",
            // `pre { padding: 8px 10px; border: 1px solid border; border-radius: radius;
            // background: surface }`, with code in the mono face at 0.9em.
            BlockPatch::new()
                .text(TextPatch::new().family(MONO).size(FontSize::Em(0.9)))
                .padding(Insets::symmetric(8.0, 10.0))
                .background(color(look.surface), 6.0)
                .space(0.0, after),
        ),
        BlockRule::new(
            "horizontalRule",
            // `hr { margin: 12px 0; border-top: 1px solid border-strong }`.
            BlockPatch::new()
                .leaf(LeafStyle::Rule {
                    thickness: 1.0,
                    color: color(look.border_strong),
                })
                .space(12.0, 12.0),
        ),
    ];
    for rule in rules {
        builder = builder.block(rule);
    }
    let marks = [
        MarkRule::new("bold", "strong", TextPatch::new().weight(STRONG)),
        MarkRule::new("italic", "em", TextPatch::new().italic(true)),
        MarkRule::new("underline", "u", TextPatch::new().underline(true)),
        MarkRule::new("strike", "s", TextPatch::new().strike(true)),
        // `code { background: surface; font-family: mono; font-size: 0.9em }`.
        MarkRule::new(
            "code",
            "code",
            TextPatch::new()
                .family(MONO)
                .size(FontSize::Em(0.9))
                .background(color(look.surface)),
        ),
        // `a { color: accent-ink }`, underlined as the browser underlines links.
        MarkRule::new(
            "link",
            "a",
            TextPatch::new().color(color(look.link)).underline(true),
        ),
    ];
    for rule in marks {
        builder = builder.mark(rule);
    }
    builder
        .embed(EmbedRule::new("hardBreak", EmbedStyle::LineBreak))
        .build()
}
