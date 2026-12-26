# Labs

## RC-LABS-1 Standalone labs

- **1.1** Every widget has a lab showing it in each variant, size and state. Each lab opens on its
  own with `python3 tools/clean-build.py run -p rusty-labs -- <lab>`; `python3 tools/clean-build.py run -p rusty-labs` opens the first one.
  Either way the picker reaches all of them.
- **1.2** A lab's bar switches the flavor (Reference, shadcn/ui) and the theme (light, dark,
  system) live. A window too narrow for the bar's title and controls on one line wraps them onto
  more, down to 360 px wide, and none lies on another. `--theme` and `--flavor` set them at launch.
  The window's title names the
  shown lab. On the web so does the browser tab's, and the address follows what is shown
  (`?lab=…&theme=…&flavor=…`, its other parameters kept), so a copied link or a reload opens it.
- **1.4** The picker is a filterable select field: its labs sit under the groups of
  ui-components' lab index (`LAB_TIERS`: Setup and Layout, then Display to Overlays, the field
  groups, the assemblies and the widgets, in that order), each lab in the group its
  ui-components lab names (or, without a page there, the group of the widget it shows), by title
  within a group. Each time the picker opens, its search box takes keyboard focus so typing
  immediately filters the list without a second click. It narrows the list to the labs whose title
  holds the typed text, ignoring case and accents, and hides groups left empty. The bar reuses
  the same sorted index across frames and searches. Opening it again restores the full list.
- **1.5** `--parity <case>` natively, or `?parity=<case>` on the web, draws only that pixel-parity
  case (`labs/src/parity.rs`, the ids of `tools/pixel-parity/cases.json`) on the canvas color with
  a 16 px margin and no bar, for the pixel comparison (`tools/pixel-parity`, under Tools).
- **1.6** A lab with two or more sections shows an outline of them (the `Outline` widget, named
  "Lab sections") in a column at the window's left when the window is at least 960 px wide, as
  ui-components' labs do (`UIC-LABS-2.6`). It lists the section titles in page order, a section
  drawn inside another nested under it, and follows the page as the lab redraws. Following an
  entry scrolls the page so its title sits just under the top; otherwise scroll tracking marks
  the section being read. A narrower window or a lab with fewer sections shows no outline,
  and `--outline off` (`?outline=off` on the web) hides it.
- **1.7** On long pages with independent samples, a fully offscreen sample can keep its measured
  space until it returns to view. Its heading and any nested headings stay in the outline.
  Changing the lab, available space, scale or theme triggers fresh measurements. Keyboard focus,
  dragging, Tab navigation and the accessibility tree still reach the controls. The long transcript
  and pinned table reuse grouping and row order while their data and settings stay the same.
- **1.9** A lab's content is as wide as the window leaves it beside the outline, 980 px at most, and
  the page opens at its top.
- **1.10** In a window too narrow for a sample the page also scrolls sideways, and the titles and
  notes keep to the window's width.

## RC-LABS-2 Web labs

- **2.2** The web labs leave out the bundled Twemoji images (`color-emoji`) and the monochrome
  emoji fonts (`monochrome-emoji`): the browser draws emoji in its own font, and shortcuts spell
  the modifiers those fonts draw. The emoji lab offers the Twemoji and monochrome drawings only
  natively.

## Tools and process

These notes say how the labs are built, shown and kept up to date. They describe the repository's
tools and review rules, which no test in the test run can prove, so they carry no requirement id.

- A widget change updates its lab in the same pull request.
- Native labs built with the `a11y` feature (`python3 tools/clean-build.py run -p
  rusty-labs --features a11y`) reach the system's screen reader. It is off by default: tests read
  the accessibility tree in process.
- `tools/build-web.sh` builds the same labs for the web into `dist/web/`;
  `index.html?lab=<lab>&theme=<light|dark>&flavor=<reference|shadcn>` opens one. CI builds it
  with that script on every pull request, keeps the result as an artifact and fails when the
  bundle passes `tools/wasm-budget`.
- `node tools/showcase.mjs` screenshots the web labs in light and dark (both flavors with
  `--flavors`) and writes one self-contained HTML file: images embedded as WebP data URIs, each
  opening larger on click. `--interact` runs a script before each screenshot to open a popup.
  The script presses fixed points, so the labs then show without their outline, unless the script
  exports `outline = true`. A script whose input changes no pixel of a lab fails the run, and so
  do a lab of `--labs` it sends no input to and an id in `--labs` that names no lab.
- `node tools/pixel-parity/run.mjs` compares the pixels of the same layouts drawn by
  ui-components and by the web labs (`tools/pixel-parity/README.md`). It is never part of CI or
  of a build: only a run fetches ui-components, into the OS temporary directory (or uses the
  checkout `--ui-components` names), and installs its packages there. For each case, theme and
  flavor it reports the share of pixels that differ beyond antialiasing (a few percent pass), and
  the margins, row heights, gaps between rows and items, and item boxes that differ by more than
  `--box-tolerance` px, in one self-contained HTML report.
- `node tools/readme-images.mjs` cuts the README pictures (`docs/images/*.webp`) from the
  web labs at two pixels per point. Its table names each picture's labs, themes and crops.
