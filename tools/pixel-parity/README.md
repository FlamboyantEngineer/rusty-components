# Pixel parity with ui-components

An occasional check, not a gate: it draws the same layouts with ui-components and with the web
labs, then compares the pictures by their pixels (specs/LABS.md, Tools and process). Run it when you want to know how
far the port has drifted; nothing in CI or in the builds runs it.

```sh
node tools/pixel-parity/run.mjs                       # every case, light and dark, reference flavor
node tools/pixel-parity/run.mjs --cases tabs,badge-tones --themes dark
node tools/pixel-parity/run.mjs --ui-components ../ui-components --skip-web-build
```

`npm run parity` in `tools/` does the same.

## What a run does

1. **ui-components, only now.** Without `--ui-components <checkout>` it clones
   FlamboyantEngineer/ui-components (shallow, `--ref`, default `dev`) into
   `<os tmp>/rusty-pixel-parity/ui-components` and runs `npm ci --ignore-scripts` there. Later
   runs fetch that ref and reinstall only when its lock file changed; `--no-update` skips the
   fetch. Delete the folder to reclaim the space. Nothing else installs ui-components.
2. Builds ui-components' reference stylesheets and fonts, and bundles `ui/cases.tsx` (the cases
   written with ui-components' React components) with that checkout's esbuild.
3. Builds the web labs (`tools/build-web.sh`) unless `--skip-web-build`. The labs draw a case
   alone with `?parity=<case>` (`labs/src/parity.rs`, RC-LABS-1.5).
4. Screenshots each case in Chromium at device scale 1 with reduced motion, once a page has
   drawn the same picture twice, in each theme and flavor.
5. Compares the two pictures in the page (`measure.mjs`) and writes `index.html` (self-contained,
   failing cases first, ui-components, rusty-components and the difference side by side),
   `report.json` and the PNGs under `--out` (default `<os tmp>/rusty-pixel-parity/report`).

## How pictures are compared

- **Pixels.** A pixel differs when its color is more than 48 away (largest channel) from the
  pixel at the same place and from every pixel within 1 px of it in the other picture, both ways,
  so antialiasing and a half-pixel shift do not count. The share of differing pixels over the
  content box of both pictures must stay within `--tolerance` percent (default 3).
- **Boxes, gaps and margins.** Each picture splits into rows of ink (runs of rows with any pixel
  24 away from the background, rows closer than 3 px joined) and each row into items (columns
  closer than 6 px joined). The report names every margin (left, top), content width and height,
  row height, gap above a row, item width, height and top, and gap before an item that differs by
  more than `--box-tolerance` px (default 1) or, for widths and heights, `--size-tolerance`
  percent (default 4), whichever is larger.
- A case passes when both hold. `--fail` exits 1 when any case fails.

## Adding a case

Add its id, width and height to `cases.json`, draw it with ui-components in `ui/cases.tsx` and with
rusty-components in `labs/src/parity.rs` (the unit test there checks both lists match). Use the
same props, text and sizes on both sides; leave out what one library cannot draw yet.

## Known floors

egui shapes text a few percent narrower than Chromium and has no font features (tabular
numbers), so text-heavy cases never reach 0%. Text lines follow CSS's `line-height: 1.5`
(RC-THEME-3.2), but glyph ink measures a pixel or two shorter and sits a pixel or two lower in
its line than Chromium draws it, so text-only rows often show 2 px notes on their top and height.
