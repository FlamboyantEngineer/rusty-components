# Labs

## RC-LABS-1 Standalone labs

- **1.1** Every widget has a lab showing it in each variant, size and state. Each lab is its own
  binary: `cargo run -p rusty-labs --bin <lab>`; `cargo run -p rusty-labs` opens all of them
  behind a picker.
- **1.2** A lab's bar switches the flavor (Reference, shadcn/ui) and the theme (light, dark,
  system) live. `--theme` and `--flavor` set them at launch.
- **1.3** A widget change updates its lab in the same pull request.

## RC-LABS-2 Web labs

- **2.1** `tools/build-web.sh` builds the same labs for the web into `dist/web/`;
  `index.html?lab=<lab>&theme=<light|dark>&flavor=<reference|shadcn>` opens one. CI builds it on
  every pull request.

## RC-LABS-3 Showcases

- **3.1** `node tools/showcase.mjs` screenshots the web labs in light and dark (both flavors with
  `--flavors`) and writes one self-contained HTML file: images embedded as WebP data URIs, each
  opening larger on click. `--interact` runs a script before each screenshot to open a popup.
