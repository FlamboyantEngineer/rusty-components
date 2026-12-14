# Contributing

## Layout

| Path | What |
| --- | --- |
| `crates/theme` | `rusty-theme`: generated tokens, `Theme`, `Size`, `Weight`, egui styles, fonts |
| `crates/components` | `rusty-components`: the widgets, glyphs and their behaviour tests |
| `labs` | `rusty-labs`: the lab app, one module section and one binary per lab, web entry |
| `specs` | Requirements with `RC-` ids |
| `tools` | `sync.mjs` (tokens and glyphs from ui-components), `build-web.sh`, `showcase.mjs` |

## Adding a widget

1. Read the ui-components component's spec, lab and reference partial.
2. Write its requirements in the right `specs/` file.
3. Implement it in `crates/components/src/`, drawing with `Theme` and `Size`; export it from
   `lib.rs`.
4. Test its behaviour in `crates/components/tests/` by role and label, naming the ids.
5. Add its lab: a `Lab` variant, a function in `labs/src/labs.rs`, a binary in
   `labs/src/bin/`, and its id in `tools/showcase.mjs`.
6. Run the gates in [AGENTS.md](AGENTS.md) and attach a showcase to the pull request.

## Branches

Work on a short-lived branch from `dev` and open a pull request to `dev`. CI (`check`) runs the
gates and builds the web labs.
