# Agent Instructions

This repository ports ui-components' design and basic widgets to egui: `crates/theme`
(`rusty-theme`, tokens to egui styles), `crates/components` (`rusty-components`, the widgets) and
`labs` (`rusty-labs`, a standalone lab per widget). Read [README.md](README.md),
[CONTRIBUTING.md](CONTRIBUTING.md) and the spec of the area you change ([specs/](specs/README.md))
first.

## Gates

Run all build, lint, run and test commands through `tools/clean-build.py`. Each top-level
invocation owns one clean workspace until its last stage exits. See [BUILDING.md](BUILDING.md)
for PowerShell syntax, output ownership and troubleshooting. Keep new scratch work and reports
in the OS temporary directory. Every build clears the private `.rc-build/target/` and
`.rc-build/intermediate/` trees. Preserve other files such as `.rc-build/preview-inputs/`.
`--clean` also removes recognized Cargo outputs from a tagged root `target/`.

Use `python3 tools/clean-build.py smoke` for a single cold batch of reduced, workspace and
WASM checks. Keep the full gates below. Inspect `--preview` before using `--clean` to release
disk space without compiling. Respect the 8 GiB soft budget and low-space warnings. Never
prune intermediate files between stages or share this workspace's private build directories.
To measure reuse within that batch, run `smoke --repeat`. It repeats the workspace check
under the same lease. The next top-level invocation always starts cold. Record logical bytes
and the measured volume delta separately. Leave unexpected files and review evidence in place.

Before every commit, run these checks and confirm that all pass. Use `py -3` in place of `python3` in PowerShell.

```sh
cargo fmt --all --check
python3 tools/check-duplicates.py
python3 -B tools/test-clean-build.py
python3 -B tools/anti-slop/check.py
python3 tools/clean-build.py lint
python3 tools/clean-build.py verify
```

A change to `Cargo.toml` or `Cargo.lock` also runs `cargo deny --locked check` and `cargo machete`;
a change to `tools/anti-slop/` runs `python3 -B tools/anti-slop/test_check.py`.

The lint batch runs Clippy with warnings denied for all workspace targets with every feature, then
for the components with `full`, the defaults, no defaults, each feature that changes the source alone and the web's code (it needs
the `wasm32-unknown-unknown` target), then builds the API documentation. The default features are the text fonts only: a command on the
components alone needs `--features full` to reach every widget.
The verification batch tests the workspace with `full` and `persistence` and the components and
the theme without default features; `verify --web` packages the web labs too. CI packages
`tools/build-web.sh` and enforces `tools/wasm-budget` on the `web-labs` artifact.

Never weaken a lint, allow a warning crate-wide or skip a test to get green.

## Anti-slop findings

Lints and checks reject code that claims more than it proves ([docs/ANTI-SLOP.md](docs/ANTI-SLOP.md)).
The lint batch denies the lints; `python3 -B tools/anti-slop/check.py` fails on any other finding
that `tools/anti-slop/baseline.json` does not hold; the held ones predate the checks. Fix a finding;
do not hold it.

- **Prove the value instead of assuming it.** No `unwrap`, `expect`, `panic!`, out-of-range index
  or byte slice of a string in library code: match, use `get`, `char_indices`, or make the type
  carry the invariant. Name every enum variant instead of a `_` arm.
- **A suppression says why.** `#[expect(lint, reason = "...")]` on the item, never `#[allow]`,
  never `#![allow]` over a module, never a lint turned down in a manifest.
- **A test asserts what a user sees.** An `assert…!`, a role and label query, or an
  `assert_…`/`expect_…` helper; a test that only runs code fails. Wait on the event, not
  `thread::sleep`. Drive the real widget through `egui_kittest` and a real host: no mocking
  crates.
- **Shipped code is finished.** No `TODO`, `FIXME`, "for now" comments, commented-out code,
  `dbg!` or prints.
- **Every requirement is tested.** A new `RC-` requirement is named by a test; an id the code
  names exists in a spec.

`python3 -B tools/anti-slop/check.py --update` lowers the baseline after you fixed held
findings; `--accept` moves counts with moved code, which review reads in the diff. Where a source
rule is wrong for one line, write `// anti-slop: allow(<rule>) -- <reason>` on it. A mutant that
survives in the `Mutation` workflow names a behaviour no test asserts: add the test, do not lower
the floor.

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
- Every widget has a lab under `labs/src/`, registered in `labs/src/registry.rs` (`Lab`); a widget
  change updates its lab in the same pull request.
- Keep the scope to the widgets [specs/README.md](specs/README.md) lists (the rich text editor
  goes through `crates/components/src/rich_text/engine/` for every use of canvist): no other
  complex components without an explicit request.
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
   and tooltips before each shot: it hides the labs' outline, so a script's points are those of a
   page without one, and the run fails when a script's input changes nothing. Look at the PNGs in
   `dist/shots/` yourself before sharing.
3. Publish the live labs for the reviewer to try: the three files of `dist/web/`
   (`index.html`, `rusty_labs.js`, `rusty_labs_bg.wasm`) as one web page, linking
   `index.html?lab=<lab>` for the lab you changed. In a claude.ai project, stage them under the
   home directory and publish them as a private artifact with `publish_files`.

To measure how far a widget drifts from ui-components, run the optional pixel comparison,
`node tools/pixel-parity/run.mjs` ([its README](tools/pixel-parity/README.md)): it fetches and
installs ui-components only when run, never in a build or in CI.

Playwright runs from any directory in agent containers; elsewhere run `npm install` in `tools/`
first.
