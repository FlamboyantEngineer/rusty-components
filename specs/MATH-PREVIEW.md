# Math preview

Reference: ui-components `specs/MATH-PREVIEW.md`, `labs/reference/math-preview.css`.

Not ported: KaTeX (the default renderer is `pulldown-latex`, which also typesets LaTeX to MathML;
its `\href`, `\url` and HTML commands do not exist, so they make the source invalid rather than
showing as text), an asynchronous renderer (a host renderer answers `Pending` and is asked again
each frame instead), copying as HTML (the markup copies as text) and as an image, reading math
back from an image, a separate entry point (Rust links only what is used), caller attributes and
hook classes.

## RC-MATH-PREVIEW-1 Preview

- **1.1** `MathPreview::new(source)` typesets the source and draws it at 1.1 of the body size,
  inline by default (as wide as the math, in its line) or with `display(MathDisplay::Display)`
  centered on a line of its own. `show` answers the status: `Empty` for blank source, `Pending`
  while the renderer works (showing the muted italic `mathPending` until something has typeset),
  `Ready`, or `Invalid`. The math is one accessibility node of role math named by its source.
  Math wider than its room scrolls sideways inside its box by the wheel, a drag or, once focused,
  the arrows, Home and End; only while it overflows it joins the tab order and shows the focus
  ring inset. MathML is laid out with TeX's rules in the theme's type: single letters italic
  (capital Greek upright), styled letters (`\mathbf`, `\mathit`…) as bold or italic plain
  letters, operators spaced by their form (relations, binary operators, large operators,
  punctuation; none in scripts or for a leading sign), fractions and scripts shrinking by 0.71 a
  level down to half size, large operators enlarged and centered on the math axis with limits
  over and under in display style, fences, radicals, bars, braces and arrows drawn as strokes
  that stretch to their content, tables aligned by `columnalign` with `rowlines` and
  `columnlines`, and `menclose`, `mpadded`, `mphantom`, `mspace` and `merror`.
  Script, Fraktur and double-struck letters, bold and bold italic Greek ones, the variants of Greek
  ones (`\epsilon`, `\phi`) and the Hebrew ones draw as themselves on every platform, from the math
  letters the theme installs with the `math` feature (RC-THEME-3.4). Where a host has replaced the
  theme's fonts, they do so only if a font of the host or, on the web, the browser has them, and
  are italic or bold plain letters otherwise. A bold letter no bold font has (Greek in `\mathbfsfup`
  and `\mathbfsfit`, or marked by `mathvariant` in a renderer's own markup) is drawn 0.06 em
  thicker. A letter such markup calls `script`, `fraktur` or `double-struck` by `mathvariant`
  rather than by its character is a plain one.
- **1.2** Source that does not typeset shows `mathInvalid` in the danger color and strong weight,
  then the renderer's reason, small and muted, then the source as written in small muted
  monospace; inline on one wrapping line, display stacked. A source longer than `max_length`
  characters (10,000 by default) is not typeset; its error is `mathTooLong` and it shows no
  reason. Source whose markup holds no math, or nests past the limit of RC-MATH-PREVIEW-3.1, shows
  the same way without a reason.
- **1.3** Each new source or display typesets again, and returning to an earlier source asks
  again. While newer source is pending the last typeset math stays shown at 0.6 opacity and
  `stale` is set. Each preview keeps its own state under its id while it is drawn: one that a
  frame leaves out gives its math and layout back and typesets again when it returns.
- **1.4** A renderer (`MathRenderer`, `render_latex_math` by default) answers
  `MathTypeset::Ready(mathml)`, `Invalid(reason)` or `Pending`. The markup draws only through the
  allow-list: MathML Core's presentation elements and their presentation attributes; any other
  element is dropped with its content (scripts and styles whole), and so is any other attribute,
  `href`, `style`, `class` and event handlers included; `mathcolor` and `mathbackground` take a
  color word or hex value only. Only the markup's first `<math>` element is drawn.
  `render_latex_math` says colors and rules with those attributes: `\color`, `\textcolor`,
  `\colorbox` and the background of `\fcolorbox` (its frame does not draw); the columns of
  `array` (`l`, `c`, `r`) and `matrix*`; `|` and `:` between and beside columns; and `\hline` and
  `\hdashline` between, above and below rows, dashed ones in dashes. Several rules in one place
  between rows draw as one, and rules around a table are solid.
  `render_latex_math` answers the parser's first error, as a sentence, for invalid source, and
  bounds macro expansion: math of more than 12,000 parts once its macros are expanded is
  `Invalid`, saying so. All the math a pass typesets with it shares a budget (100,000 bytes of
  MathML); math past it is pending, and typesets in the passes that follow.
- **1.5** No source ends the application. `render_latex_math` answers `Invalid` with a reason,
  before parsing, for commands that stand more than 32 deep as each other's arguments without
  braces (`\sqrt\sqrt…`), or that macros could stack that way; for more than 512
  commands in a row that draw nothing (`\relax` and definitions, counted as macros repeat them); for
  a character outside ASCII where the parser reads a number (`\char`, `alignat`'s pairs) or a
  hexadecimal color; and, where the platform can unwind, for any source the parser fails on. White
  space outside ASCII reads as a plain space.

- **1.6** A length the source sets draws at most 50 em across and 10 em up or down, a fraction
  rule at most 2 em thick, and `mathsize` at 0.1 to 5 times the size around the math. A negative
  space goes back to the start of its row at most, and inline math draws inside its text only.

- **1.7** Text on a ground the source names (`\colorbox`) draws in the text color or, where that
  contrasts more with the ground, in the canvas color, so it reads in light and dark. A color the
  source names around the ground or inside it stays.

## RC-MATH-PREVIEW-2 Math field

- **2.1** `MathField::new(label, &mut source)` is a text field (RC-TEXT-FIELD) whose small
  multiline editor, six lines of the monospace face at first, highlights commands in the accent ink, braces and brackets muted and digits in
  the warning tone; below it, `margin-top: 6px`, a bordered group named `mathPreview`
  (`padding: 8px 10px`, at least 2.5 em tall) holds a preview of the source as it stands. The
  preview never changes the source, the caret or focus.
- **2.2** The source follows the field's value contract: `committed`, leaving commits, Escape on
  a changed source restores the committed one. A source that does not typeset is announced
  through a polite live status node named `mathInvalid: reason` (or `mathTooLong`).
- **2.3** The field takes focus on its first frame only with `auto_focus(true)`. With
  `submits(true)` the submit key commits and reports the source in `submitted`, changed or not:
  inline math is then a one-line editor whose Enter submits; display math submits on Ctrl or Cmd
  with Enter. With `cancels(true)` Escape restores a changed source, reports `cancelled` and keeps
  focus at the field, even when the source is unchanged. Keys that confirm an input method
  candidate are the input method's.

## RC-MATH-PREVIEW-3 Markup

- **3.1** `sanitize_math_markup(markup)` reads markup as forgivingly as an HTML parser (unclosed
  elements, stray end tags, attributes run together, character references) and answers its first
  `<math>` element rebuilt through the allow-list of 1.4 as a `MathElement`, or `None` without
  math. Elements nested more than 128 deep, far beyond real formulas, also answer `None`: drawing
  them would overflow the stack.
- **3.2** `math_markup(math, source)` answers the element as standalone MathML in the MathML
  namespace; with `source`, when the math carries no `application/x-tex` annotation, its content
  is wrapped in `semantics` with the source as that annotation, so an editor that reads LaTeX
  gets the source back. A preview's response carries its math for this.
