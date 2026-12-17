# Labs

## RC-LABS-1 Standalone labs

- **1.1** Every widget has a lab showing it in each variant, size and state. Each lab opens on its
  own with `python3 tools/clean-build.py run -p rusty-labs -- <lab>`; `python3 tools/clean-build.py run -p rusty-labs` opens the first one.
  Either way the picker reaches all of them.
- **1.2** A lab's bar switches the flavor (Reference, shadcn/ui) and the theme (light, dark,
  system) live. `--theme` and `--flavor` set them at launch.
- **1.3** A widget change updates its lab in the same pull request.
- **1.4** The picker is a filterable select field: its labs sit under the groups of
  ui-components' lab index (`LAB_TIERS`: Setup and Layout, then Display to Overlays, the field
  groups, the assemblies and the widgets, in that order), each lab in the group its
  ui-components lab names (or, without a page there, the group of the widget it shows), by title
  within a group. Its search box, focused on opening, narrows the list to the labs whose title
  holds the typed text, ignoring case and accents, and hides groups left empty.

## RC-LABS-2 Web labs

- **2.1** `tools/build-web.sh` builds the same labs for the web into `dist/web/`;
  `index.html?lab=<lab>&theme=<light|dark>&flavor=<reference|shadcn>` opens one. CI builds it
  with that script on every pull request, keeps the result as an artifact and fails when the
  bundle passes `tools/wasm-budget`.
- **2.2** The web labs leave out the bundled Twemoji images (`color-emoji`): the browser draws
  emoji in its own font. The emoji lab offers the Twemoji drawing only natively.

## RC-LABS-3 Showcases

- **3.1** `node tools/showcase.mjs` screenshots the web labs in light and dark (both flavors with
  `--flavors`) and writes one self-contained HTML file: images embedded as WebP data URIs, each
  opening larger on click. `--interact` runs a script before each screenshot to open a popup.
