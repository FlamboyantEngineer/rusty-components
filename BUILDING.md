# Clean workspace builds

Use Python 3.11+ (the anti-slop checker reads manifests with `tomllib`), Git and the Rust
toolchain from the workspace manifest. No elevation or
Python packages are required. Every command below that compiles starts a cold local build.
Run from the repository root. From a member, adjust the path to the script as needed.

| Operation | Windows PowerShell | Linux or WSL |
| --- | --- | --- |
| Inspect without changes | `py -3 tools/clean-build.py --preview` | `python3 tools/clean-build.py --preview` |
| Reclaim generated output only | `py -3 tools/clean-build.py --clean` | `python3 tools/clean-build.py --clean` |
| Reduced, workspace and WASM checks | `py -3 tools/clean-build.py smoke` | `python3 tools/clean-build.py smoke` |
| Also time a repeat workspace check | `py -3 tools/clean-build.py smoke --repeat` | `python3 tools/clean-build.py smoke --repeat` |
| Check | `py -3 tools/clean-build.py check --workspace` | `python3 tools/clean-build.py check --workspace` |
| Release | `py -3 tools/clean-build.py build --release --workspace` | `python3 tools/clean-build.py build --release --workspace` |
| Test | `py -3 tools/clean-build.py test --workspace --features rusty-components/full` | `python3 tools/clean-build.py test --workspace --features rusty-components/full` |
| One test module | `py -3 tools/clean-build.py test -p rusty-components --features full --test it table::` | `python3 tools/clean-build.py test -p rusty-components --features full --test it table::` |
| No default features | `py -3 tools/clean-build.py test -p rusty-components --no-default-features` | `python3 tools/clean-build.py test -p rusty-components --no-default-features` |
| Benchmarks | `py -3 tools/clean-build.py bench --workspace` | `python3 tools/clean-build.py bench --workspace` |
| Native labs | `py -3 tools/clean-build.py run -p rusty-labs -- select --theme dark` | `python3 tools/clean-build.py run -p rusty-labs -- select --theme dark` |
| Web labs | `py -3 tools/clean-build.py web` | `tools/build-web.sh` |
| Web with function names | `py -3 tools/clean-build.py web --debug` | `tools/build-web.sh --debug` |
| Clippy feature matrix and API documentation | `py -3 tools/clean-build.py lint` | `python3 tools/clean-build.py lint` |
| Test matrix | `py -3 tools/clean-build.py verify` | `python3 tools/clean-build.py verify` |
| Cleanup fixtures | `py -3 -B tools/test-clean-build.py` | `python3 -B tools/test-clean-build.py` |

`doc`, `rustdoc`, `rustc` and `clippy` take ordinary Cargo arguments too. Keep package, feature,
target, profile and application arguments on the command. Use the repository manifest or
one of the three workspace members. Use a built-in Rust triple for `--target` or
`CARGO_BUILD_TARGET` and one of `dev`, `test`, `release`, `bench` or `web` for `--profile`.
Custom target paths, unsupported profiles, explicit output overrides, Cargo config injection
and unstable flags are rejected before cleanup. For web builds install the `wasm32-unknown-unknown` target and
`wasm-bindgen-cli` matching the `wasm-bindgen` package in Cargo.lock. `--wasm-opt` additionally
needs Binaryen. The `web` profile and `--debug` release build preserve their original strip flags.
The web bundle size check in CI remains a distribution constraint. Use
`verify --web` to include packaging in a verification batch without updating a published
preview. Add `--reduced` to run only the no-default component
and theme tests. Its bundle stays under `.rc-build/target/wasm32-unknown-unknown/web/bundle/`.
Packaging runs inside the private profile directory under the same lease. The wrapper
checks all three outputs before replacing each destination file. If wasm-bindgen or
wasm-opt fails, the published bundle stays intact. Interrupted private staging directories
are part of the next cold cleanup.

## Space and profiles

Start with `--preview`. It probes locks and reports eligible logical bytes without creating,
moving or removing files. `--clean` validates the same outputs again under the exclusive
lease, then performs the ordinary cold cleanup without compiling. The free-space delta measures
the whole volume during cleanup. Hard links, compression and concurrent jobs can change it.

Every top-level build starts with the same cleanup, even under budget. The wrapper samples
private artifacts and intermediates after each Cargo stage. The default 8 GiB budget
(`RC_BUILD_BUDGET_GIB`) warns on oversized working sets. It never evicts files that the
current operation still needs. To reduce peak use, choose `smoke` for fast feedback, avoid
building unnecessary features and use `--clean` after the last consumer has exited.
`smoke` checks the theme and components without default features, then the workspace,
then the WASM labs under one lease. It leaves the published web bundle alone.
`smoke --repeat` inserts one identical workspace check before switching to WASM. Compare
the two workspace stage times to measure warm reuse. The first workspace check can already
reuse compatible dependencies from the reduced stage. A new invocation always starts cold.

Preview and stage reports split the private total into `target` (final artifacts) and
`intermediate` (dependency builds and working files). They also show logical bytes for
incremental data, examples, symbol files, release, web and WASM when present. These
categories overlap. A web example for WASM belongs to three categories. Changes in total
between stages show how much an extra feature combination or target adds to the batch.
For temporary examples, use `build --example <name>` to link only the one being tested.

Free space below 20 GiB triggers a warning. After cleanup and before each Cargo stage,
the wrapper requires at least 2 GiB free for checks and lint or 4 GiB for other stages.
Set `RC_BUILD_MIN_FREE_GIB` to a measured requirement for your workload. Both settings
take positive finite GiB values. Packaging needs at least 1 GiB free after compilation.
These estimates cannot reserve disk space or guarantee that a large build will fit.

Development and test profiles already use `debug = 0`. Dev is incremental within a batch.
Tests and the one-pass lint feature matrix default to nonincremental compilation.
Use `CARGO_PROFILE_DEV_DEBUG=2` or `CARGO_PROFILE_TEST_DEBUG=2` for native symbols.
The release, web and wasm-bindgen settings are unchanged.

## Ownership and interruptions

* The wrapper holds a host-specific OS lease and an atomic checkout-wide marker at
  `.rc-build/active` through compilation, tests, execution and packaging. Windows and WSL share
  the marker even when OS locks differ. A second build fails immediately. Close running labs
  before retrying. A normal exit releases both guards.
  After a hard interruption the same host and platform can reclaim its stale marker under an
  exclusive lease, and an empty one, which names nobody. A foreign marker blocks the build.
  Inspect it and verify the owning platform has no remaining jobs before removing it. The next
  invocation finishes an interrupted cleanup and probes the Cargo locks. A nonempty
  `.rc-build/pending/` must carry the wrapper's exact staging tag, inside it or in
  `.rc-build/pending-owner`, which outlives a cleanup stopped half way.
* The private artifact and intermediate roots are `.rc-build/target` and
  `.rc-build/intermediate`. The wrapper overrides shared Cargo output settings for its child
  processes and checks the effective directories. Both are private to the wrapper: every
  build deletes them whole, so **keep nothing of your own inside these roots**. Other directories
  like `.rc-build/preview-inputs/` are left alone. The wrapper detaches both roots into a
  private staging tree. A full workspace `cargo clean` removes that tree across every profile
  and triple. Failed cleanup stops the build. The reported bytes sum file lengths. Disk usage can differ due
  to hard links and filesystem compression. Newly compiled outputs remain until the next run.
* Builds leave `target/` at the root to rust-analyzer and direct Cargo commands.
  `--clean` checks Cargo's `CACHEDIR.TAG` there and considers only recognized profile and
  target directories with Cargo locks, compiler metadata, flycheck output, rustdoc's `doc` and
  an empty `tmp`. Ambiguous
  directories retain the tag and metadata for later inspection. The reference checkout
  (`ui-components-glyph-reference/`), installed `wasm-bindgen.exe` and unknown siblings stay.
  `--preview` reports the same selection. A nested `.git`, patch or diff in a candidate
  stops cleanup before any output moves. Inspect and preserve the work before retrying.
* A symbolic link, junction, mount, special file, file in use, held Cargo lock or file tracked by
  Git inside an output directory stops the command before anything is moved. Nothing outside
  `.rc-build/`, `target/` and `dist/web/` is ever touched.
* The `smoke`, `lint` and `verify` operations each run a fixed sequence under a single cleanup and
  lock. A top-level invocation cannot opt out. Direct Cargo commands, rust-analyzer defaults,
  editor extensions and builds of this library from a different workspace bypass this script.
  Use these commands for editor build tasks. The repository has no IDE tasks, build hook or
  separate native packaging pipeline. Cargo format, dependency tool installation, token sync,
  Playwright interactions, showcase screenshots and CI artifact upload consume existing files
  without compiling the workspace. cargo-mutants builds its mutants in a copy of the tree in the OS temporary directory, outside
  these outputs.
