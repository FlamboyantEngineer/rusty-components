# Anti-slop checks

Slop is code that claims more than it proves: a test that checks nothing, an `unwrap` that
assumes the value is there, a `_` arm that will swallow next year's variant, a suppression with no
reason, a `// TODO` left in shipped code, a requirement no test names. These checks reject it.
[AGENTS.md](../AGENTS.md#anti-slop-findings) says how to fix a finding; this page says what runs,
where and why.

| Command | What it does | Where it runs |
| --- | --- | --- |
| `python3 tools/clean-build.py lint` | Clippy with the workspace lints, `-D warnings`, over the feature matrix; its last stage is the ratchet below | CI `lint` job |
| `python3 tools/clean-build.py anti-slop` | One Clippy run with the held lints on, then `tools/anti-slop/check.py` against the baseline | inside `lint`; alone to see or lower the counts |
| `python3 -B tools/anti-slop/check.py` | The source rules only, without compiling (seconds) | CI `lint` job |
| `cargo deny --locked check` | Licenses, advisories, yanked crates, sources, wildcard versions (`deny.toml`) | CI `lint` job |
| `cargo machete` | Dependencies a manifest names and no code uses | CI `lint` job |
| `cargo mutants` | Mutates the pilot module and runs its tests against each mutant (`.cargo/mutants.toml`) | locally; the `Mutation` workflow weekly |

## Lints denied outright

The workspace lint table in `Cargo.toml` turns on, besides Clippy's `all` and `pedantic` groups,
the restriction, nursery and rustc lints that catch slop and that the code already meets. The lint
batch runs with `-D warnings`, so one finding fails CI. Among them:

- **Unfinished code:** `todo`, `unimplemented`, `dbg_macro`, `print_stdout`, `print_stderr`, `exit`.
- **Errors that vanish:** `unwrap_in_result`, `unused_result_ok`, `try_err`, `error_impl_error`,
  `fallible_impl_from` (a `From` that panics).
- **Claims the types cannot back:** `cfg_not_test` (a branch that runs only outside tests),
  `float_cmp_const`, `lossy_float_literal`, `as_underscore`, `fn_to_numeric_cast_any`,
  `trivial_numeric_casts`, `mem_forget`, `undocumented_unsafe_blocks` (`unsafe_code` is forbidden).
- **Silenced results and suppressions:** `let_underscore_must_use`, `map_err_ignore` (an error
  dropped as `|_|`), `assertions_on_result_states`, `missing_assert_message`, `allow_attributes`
  and `allow_attributes_without_reason` (`#[allow]`, or any suppression without its reason).
- **Order and reads the code does not have:** `iter_over_hash_type`, `collection_is_never_read`,
  `needless_collect`, `needless_pass_by_ref_mut`, `suspicious_operation_groupings`, `trivial_casts`.
- **Noise:** `redundant_clone`, `use_debug`, `literal_string_with_formatting_args`, `str_to_string`, `unneeded_field_pattern`, `unnecessary_self_imports`,
  `redundant_lifetimes`, `single_use_lifetimes`, `unused_lifetimes`, `unused_macro_rules`,
  `redundant_test_prefix`.

A lint in the table may not be turned down: `check.py` fails when the workspace allows a lint
`WORKSPACE_ALLOWED` does not name, or when a member's `[lints]` is anything but
`workspace = true`. A single suppression is `#[expect(lint, reason = "...")]` on the item, never
`#![allow]` over a module.

## Lints held per file

The lints below had findings when the checks were adopted (2026-12-23, after the review fixes of #214: 3,192 lint
findings, and 619 of the source rules below, 3,811 in all). Rather than turn them off or rewrite thousands of lines at once,
`tools/anti-slop/baseline.json` counts the findings by lint and file. `CLIPPY_RATCHET` in
`check.py` lists them with what each catches:

| Lint | Held at adoption | Held now | Why it is slop |
| --- | ---: | ---: | --- |
| `indexing_slicing` | 1,602 | 0 | an index that panics when out of range, in code that runs every frame |
| `string_slice` | 328 | 0 | a byte slice of a string panics inside a multi-byte character |
| `expect_used`, `unwrap_used`, `panic`, `panic_in_result_fn` | 36, 10, 4, 1 | 0 | a panic in library code |

A byte range of a string or a slice reads with `get(range)`, and an empty string or slice
where the range is off a boundary or past the end: a widget draws less rather than panic
mid-frame. A range that writes takes `get_mut` and does nothing when it misses. An element reads
the same way: walk the items with `iter`, `zip`, `array_windows` or a slice pattern where the
index only pairs two lists, and take `get` with `let … else` or `?` where it is looked up. A
function that indexes a structure it built itself (a graph's node table, a const lookup table)
carries `#[expect(clippy::indexing_slicing, reason = "...")]` naming the invariant.

These zeroed lints stay in the ratchet rather than in the workspace table: the helpers of
`tests/` index, unwrap and panic, and `clippy.toml`'s test allowances reach only `#[test]`
functions, so a workspace `warn` would fail the test crates.

`#[test]` functions may panic, unwrap, expect and index (`clippy.toml`). The helpers they call are
not marked as tests, so in test files (`tests/`, `tests.rs`) the ratchet does not count these six
lints (with `string_slice`) at all: a test states its expectations by panicking. In library code each remaining `expect`
carries `#[expect(clippy::expect_used, reason = "...")]` naming the invariant.

Fixed and moved to the workspace table: `allow_attributes` (360), `allow_attributes_without_reason`
(353), `needless_pass_by_ref_mut` (57), `let_underscore_must_use` (50), `redundant_clone` (42) and
ten more with 1 to 11 each. `wildcard_enum_match_arm` (262) followed: arms name the
library's own variants, and a match over an egui enum (input events, keys, shapes, which egui
extends) carries a reasoned `#[expect]`. `cognitive_complexity` (32) followed too: each tangled
function became named steps, a pass's shared values gathered in a struct its steps take. A `write!` into a `String` goes through `common::append`, which
states once why its result cannot fail.

The ratchet fails on:

- a finding in a file and lint beyond its count, which is every finding in a new file;
- a count that went down without the baseline following it: run
  `python3 tools/clean-build.py anti-slop --update` (or `check.py --update` for the source rules),
  so the baseline only shrinks.

`--update` never raises a count. `--accept` takes the current counts, for code that moved between
files or a lint newly held; review reads that diff. When a lint reaches zero, it moves from
`CLIPPY_RATCHET` to the workspace table, except the lints that test files may break
(`TEST_PANICS`), which stay in the ratchet at zero.

Clippy runs once for the ratchet, with `--workspace --all-targets --features
rusty-components/full`; code behind `persistence` or only on the web is linted by the denied
lints of the feature matrix but not held.

## Source rules

`check.py` reads the sources with a small Rust lexer (strings, characters and comments told apart
from code), compiles nothing, and holds these in the same baseline:

| Rule | Finds | Held |
| --- | --- | ---: |
| `test-without-assertion` | a `#[test]` with no `assert…!`, `panic!`, `get_by_…` query (it panics when nothing matches), `unwrap`/`expect`, or `assert_…`/`expect_…`/`check_…` helper; `#[should_panic]` counts | 0 |
| `sleep-in-test` | `thread::sleep` in a test: wait on the event, not the clock | 0 |
| `placeholder-comment` | `TODO`, `FIXME`, `XXX`, `HACK`, "for now", "in a real", "not implemented", "should work", "hopefully", "for simplicity" and the like | 0 |
| `commented-out-code` | a `//` line that is a statement, an item or a lone brace | 0 |
| `module-wide-suppression` | `#![allow(…)]` or `#![expect(…)]` | 0 |
| `unknown-requirement-id` | an `RC-` id the code names that no spec defines | 0 |
| `requirement-without-test` | a requirement (`- **n.m**`) no test names, in a test file or a `#[cfg(test)]` module (a comment on library code tests nothing): by id in a comment (`RC-MENU-3.1, 3.2`, `RC-TREE-1.1 to 1.4` and `RC-TREE-1.1 to RC-TREE-1.4` name each), or in its name, `rc_<area>_<n>_<m>`, the numbers read in pairs (`rc_menu_3_1_3_2_…` names 3.1 and 3.2) | 189 |
| `weakened-lint` | a lint the workspace turns off beyond `WORKSPACE_ALLOWED`, or a member with its own lint table | 0 |
| `mocking-crate` | `mockall`, `mockito`, `faux` and other stand-ins in `Cargo.lock`: pass a real host through the widget's seam | 0 |

Where a rule is wrong for one line, the line or the one before it says why:
`// anti-slop: allow(test-without-assertion) -- the bounds are the check`. An exemption without a
reason after `--` does not count. `python3 -B tools/anti-slop/test_check.py` tests the checker on
fixture trees.

## Dependencies

`deny.toml`: only permissive licenses (an application must be able to ship the library closed),
no crate with an open advisory, no yanked crate, crates.io only, no `*` versions. Duplicates stay
`tools/check-duplicates.py`'s. `cargo machete` fails on a dependency nothing uses.

## The mutation pilot

`.cargo/mutants.toml` mutates `crates/components/src/number_field/rules.rs`, the bounds, step grid
and scale a number field checks and snaps values by (RC-NUMBER-FIELD-3), and runs the component
crate's unit tests against each mutant (no default features, `--lib`: the integration tests link
too long a binary per mutant). cargo-mutants copies the tree to a scratch directory and builds
there, so it stays outside `clean-build.py`'s output directories.

The first run, on dev 6fb34be (2026-12-22, 12 minutes with two jobs): 74 mutants, 55 caught,
17 missed, 2 unviable, a score of 76.39. The unit tests alone caught 50, so the number field's
integration tests run too (`--test it -- number_field`). The floor, `tools/anti-slop/mutation-floor`,
is 75: one more survivor still passes (75.00), two fail (73.61). A surviving mutant names a
behaviour no test asserts: add the test, do not lower the floor. What the survivors ask for:

- `Rules::clamp` with `value < min` or `value > max` replaced by `false` survives: no test types or
  steps a value past a bound with commit behaviour `Snap` and reads the clamped value back.
- `Rules::inside` and `Rules::check` with `<` turned into `<=` (and `>` into `>=`) survive: no test
  puts a value exactly on a bound. Some of these are equivalent (clamping a value equal to the
  bound gives the bound), the ones in `check` are not (a value on the minimum is not `Below`).
- `Rules::origin` returning 0 survives: no test steps an empty field whose minimum is not 0.
- `Rules::step_from` with `&&` turned into `||` survives: no test steps from a value off the grid
  toward a bound.

`.github/workflows/mutation.yml` runs it every Monday on dev, on demand, and on a pull request that
changes the pilot, its tests or the configuration. It fails when cargo-mutants fails or the score
is under the floor, and lists the missed mutants in the job summary. It is not a required check;
a maintainer adds **`Mutation`** to the dev ruleset beside `check` to make it one.
