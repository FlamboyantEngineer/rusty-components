# Contributing

## Layout

| Path | What |
| --- | --- |
| `crates/theme` | `rusty-theme`: generated tokens, `Theme`, `Size`, `Weight`, egui styles, fonts |
| `crates/components` | `rusty-components`: the widgets, glyphs and their behaviour tests |
| `labs` | `rusty-labs`: the lab app, one section per lab behind a picker, web entry |
| `specs` | Requirements with `RC-` ids |
| `tools` | `sync.mjs` (tokens and glyphs from ui-components), `build-web.sh`, `showcase.mjs`, `readme-images.mjs` (the README pictures), `anti-slop/` (the checks in [docs/ANTI-SLOP.md](docs/ANTI-SLOP.md)) |

## Building and testing

Follow [BUILDING.md](BUILDING.md). Use `python3 tools/clean-build.py` (PowerShell
`py -3 tools/clean-build.py`) for every compiling task. A build always begins by checking
and cleaning the local workspace outputs. Use the same entry point in editor tasks and CI.

## Adding a widget

1. Read the ui-components component's spec, lab and reference partial.
2. Write its requirements in the right `specs/` file.
3. Implement it in `crates/components/src/`, drawing with `Theme` and `Size`; export it from
   `lib.rs`.
4. Test its behaviour in `crates/components/tests/it/` by role and label, naming the ids: one
   module per file, listed in `main.rs` with the feature its widget is behind.
5. Add its lab: a function in the `labs/src/*_labs.rs` file of its family, and one entry in the
   list of `labs/src/registry.rs` (its id, title, picker group, call and one-line description).
6. Run the gates in [AGENTS.md](AGENTS.md) and attach a showcase to the pull request.

## Dependencies

The egui family in `Cargo.lock` stays on the version the applications that use these crates lock,
so the tests and the showcase check the egui they ship. Every stage of the gates builds with
`--locked`: a change to a `Cargo.toml` brings its lock file along.

An application should get each crate once. `python3 tools/check-duplicates.py` lists the crates the
library brings twice, and CI fails on one its short list does not name. When egui or hayro moves,
pick releases that agree on skrifa and take the pair off the list.

## Branches

Work on a short-lived branch from `dev` and open a pull request to `dev`. CI (`check`) runs the
gates and builds the web labs.
