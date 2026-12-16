# Agent Instructions

This repository ports ui-components' design and basic widgets to egui: `crates/theme`
(`rusty-theme`, tokens to egui styles), `crates/components` (`rusty-components`, the widgets) and
`labs` (`rusty-labs`, a standalone lab per widget). Read [README.md](README.md),
[CONTRIBUTING.md](CONTRIBUTING.md) and the spec of the area you change ([specs/](specs/README.md))
first.

## Gates

Before every commit, all must pass:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p rusty-components --lib --features persistence -- -D warnings
cargo clippy -p rusty-components --no-default-features --all-targets -- -D warnings
cargo test --workspace
cargo build -p rusty-labs --lib --target wasm32-unknown-unknown   # the web labs still build
```

CI also lints the library with each feature alone, builds the web labs with `tools/build-web.sh`
and fails when the bundle passes `tools/wasm-budget`; the built labs are the run's `web-labs`
artifact. A change that touches a feature gate runs
`cargo clippy -p rusty-components --lib --no-default-features --features <feature> -- -D warnings`
for that feature.

Never weaken a lint, allow a warning crate-wide or skip a test to get green.

## Rules

- ui-components is the reference. A widget follows the component of the same name: its spec and
  lab there for behaviour, `labs/reference/<name>.css` for drawing. Colors, type, sizes, radii,
  shadows, focus and durations come from the tokens (`Theme`, `Size`), never literals; a
  component-specific length (a padding, a gap) carries the CSS it came from in a comment.
- Never edit `crates/theme/tokens.json`, `crates/theme/src/generated.rs`,
  `crates/components/src/glyph/generated.rs` or `crates/components/src/emoji_picker/generated.txt`
  by hand. Change the tokens or emoji data in ui-components and run `npm run sync` in `tools/`
  against a ui-components checkout.
- Every behaviour change updates its spec (`specs/`) and its tests, which name the `RC-` ids.
  Tests drive widgets through `egui_kittest` by role and label, as a user would.
- Every widget has a lab in `labs/src/labs.rs` (layouts in `labs/src/layout_labs.rs`, charts in
  `labs/src/chart_labs.rs`, overlays in `labs/src/overlay_labs.rs`, fields in
  `labs/src/field_labs.rs`, simple fields in `labs/src/simple_field_labs.rs`, inline edit and
  tags in `labs/src/editing_labs.rs`, pickers in `labs/src/picker_labs.rs` (file upload, file
  field and signature pad in `labs/src/file_labs.rs`, the asset picker in
  `labs/src/asset_lab.rs`), forms and commands in
  `labs/src/form_labs.rs`, scrolling collections and trees in `labs/src/scroll_labs.rs`,
  transfer lists, facet lists, relation columns and step list editors in
  `labs/src/arrange_labs.rs`, QR codes and barcodes in `labs/src/code_labs.rs`, character
  grids in `labs/src/character_labs.rs`, emoji pickers in `labs/src/emoji_labs.rs`, the data
  views (timeline, calendar view, board, dashboard grid, relation matrix, table, pivot table) in
  `labs/src/data_view_labs.rs`, text and comparison in `labs/src/text_labs.rs`, comment
  composers and threads, chat transcripts, message scrollers, message composers and the chat in
  `labs/src/conversation_labs.rs`, the annotation layer, diagram canvas and state machine view
  in `labs/src/canvas_labs.rs`, the PDF viewer in `labs/src/pdf_labs.rs`, the code editor and
  completion list in `labs/src/code_editor_labs.rs`, the expression field in
  `labs/src/expression_labs.rs`, the rich text editor in
  `labs/src/rich_text_labs.rs`), registered in `labs/src/labs.rs` (`Lab`); a widget change
  updates its lab in the same pull request.
- Keep the scope to basic widgets, layouts (stacks, rows, split views, dock panels), the chart
  family, overlays (popovers, dialogs, drawers, toasts, tours and the like) and the fields asked
  for (input, text field, number field, and the simple fields from textarea to pin input, masked
  text field, color swatches, grid size picker, inline edit, tag group and tags input) and the
  pickers (combobox, select field, date, color and file fields and the like) and the forms and
  commands (find bar, search pane, forms, wizards, filter bars, command palette and the like)
  and the collections (scroll regions, trees, transfer lists, character grids, emoji pickers,
  QR codes, barcodes and the like) and the data views (timeline, calendar view, board,
  dashboard grid, relation matrix, table and pivot table) and the text and comparison widgets
  (code blocks, math previews, attachments, image hotspots, media viewers, text diffs, tree
  compares, merge views, redline compares and markdown) and the conversation components
  (comment composers, comment threads, chat transcripts, message scrollers, message composers
  and the chat) and the canvases (annotation layer, diagram canvas and state machine view)
  and the PDF viewer and the code editor (with its completion list and the expression field) and
  the editors asked for (the rich text editor on the canvist engine, whose every use goes through
  `crates/components/src/rich_text/engine/`) unless asked: no other complex components without
  an explicit request.
- Never name a host application or its domain terms anywhere in the repository, including
  commit messages and pull request text. Use neutral sample data in labs and tests.

## Showing your work

Reviewers judge widgets by eye, so every change that alters what a widget draws comes with
proof, in light and dark:

1. Build the web labs: `tools/build-web.sh` (needs `rustup target add wasm32-unknown-unknown`
   and `cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock>`).
   It builds on the small `web` profile without function names; `--debug` keeps the names for
   reading a panic in the browser console.
2. Screenshot them into one self-contained HTML showcase:
   `node tools/showcase.mjs --labs <lab,…> --flavors --out <file.html> --title "…" --note "…"`.
   Images are embedded as data URIs and open larger on click. Add
   `--interact tools/interactions/open-overlays.mjs` (or your own script) to open menus, selects
   and tooltips before each shot. Look at the PNGs in `dist/shots/` yourself before sharing.
3. Publish the live labs for the reviewer to try: the three files of `dist/web/`
   (`index.html`, `rusty_labs.js`, `rusty_labs_bg.wasm`) as one web page, linking
   `index.html?lab=<lab>` for the lab you changed. In a claude.ai project, stage them under the
   home directory and publish them as a private artifact with `publish_files`.

Playwright runs from any directory in agent containers; elsewhere run `npm install` in `tools/`
first.
