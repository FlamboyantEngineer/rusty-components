# Clean build verification

The verification used Windows with Python 3.12, Cargo 1.100.1 and wasm-bindgen 0.2.130.
The safety suite also ran on Ubuntu 24.04 under WSL. [BUILDING.md](BUILDING.md) lists the
entry points, direct Cargo and IDE bypasses, supported overrides and interruption recovery.
These results cover local source and package verification on `feature/mandatory-clean-builds`
based on `dev` at `0f1659d`, before the later upstream integration.

## Scope

* `tools/clean-build.py`, `tools/test-clean-build.py`, `tools/build-web.sh`,
  `.github/workflows/ci.yml` and `.gitignore` implement and test the workflow.
* `AGENTS.md`, `README.md`, `CONTRIBUTING.md`, `BUILDING.md`, this report,
  `specs/LABS.md` and the module documentation in `crates/components/src/lib.rs`,
  `labs/src/lib.rs` and `labs/src/main.rs` route compiling commands through the wrapper.
  The lab requirements and numbering are unchanged.
* `crates/components/Cargo.toml` supplies egui text and monochrome emoji fonts and Unix
  time-zone data to the test host only. `crates/components/tests/emoji_picker.rs` retains the
  width and color assertions for enabled renderers. When both are disabled, it checks that
  the default, system and bundled modes all resolve to the host font and the glyphs remain
  monochrome. Production features, Cargo.lock, the web profile and package API are unchanged.

## Inventory

* One workspace covers the theme, widgets and native/web labs. Cargo metadata initially
  resolved both output roots to `target/`. No project Cargo config, user build-directory
  override, IDE build tasks, custom build scripts or native installer were found.
* The original debug tree was 19.56 GiB, including 6.33 GiB incremental. The 97 component
  integration targets created repeated EXE/PDB pairs across default, reduced, persistence
  and lab feature combinations. Glyph and tree binaries each had five copies. There were
  421 EXEs and 446 PDBs across the debug tree, plus 2.64 GiB of WASM debug output.
* The target recognizer matched all 119 names listed by `rustup target list`, including
  two-part WASI and dotted Thumb targets. Only the installed native Windows and WASM targets
  were compiled. Fixtures seed stale output for the additional layouts.
* The first build preserved five preview sources and eight screenshots under
  `.rc-build/preview-inputs/`. The 12 files in `dist/`, installed helper and reference
  checkout HEAD matched their original SHA-256 digests. The workflow leaves these paths
  out of cleanup. Sync regenerates tracked assets, and showcase and interactions use
  existing web files. Neither compiles Rust.

## Verification commands

PowerShell, from the workspace root

```powershell
$env:CARGO_BUILD_JOBS='4'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_PROFILE_TEST_DEBUG='0'
$env:CARGO_INCREMENTAL='0'
$env:CARGO_NET_OFFLINE='true'
python -B tools/test-clean-build.py
python -B tools/clean-build.py --preview
python -B tools/clean-build.py check -p rusty-theme --locked --offline
[IO.File]::WriteAllText((Join-Path $PWD '.rc-build/intermediate/debug/clean-sentinel.o'), 'proof')
python -B tools/clean-build.py check -p rusty-theme --locked --offline
if (Test-Path -LiteralPath .rc-build/intermediate/debug/clean-sentinel.o) { throw 'stale output' }
python -B tools/clean-build.py verify --web
# After supplying dev-only fonts for the reduced test harness
$env:CARGO_BUILD_JOBS='8'
python -B tools/clean-build.py --preview
python -B tools/clean-build.py verify --reduced --web
# After adding host monochrome fonts and checking the color-disabled fallback
$env:CARGO_BUILD_JOBS='10'
python -B tools/clean-build.py verify --reduced --web
cargo fmt --all --check
git diff --check
python -B tools/clean-build.py --preview
```

Linux and WSL, in a shell with the Rust toolchain on PATH

```sh
python3 -B tools/test-clean-build.py
bash -n tools/build-web.sh
```

## Results

| Check | Cleanup | Build or test |
| --- | --- | --- |
| Preview | 23,997,656,623 bytes in 23.19 s | read only |
| First theme check | 50,268 files, 23,997,656,623 bytes in 160.12 s | 75.80 s |
| Identical theme check | 583 files, 141,650,135 bytes in 3.52 s | 60.14 s, rebuilt dependencies and removed sentinel |
| Initial verification | 582 files, 141,625,554 bytes in 3.41 s | 1,186.53 s until reduced test failure |
| Interrupted output preview | 9,953,326,156 bytes in 2.51 s | read only |
| Reduced retry | 3,776 files, 9,953,326,156 bytes in 24.92 s | 339.38 s until emoji test failures |
| Final reduced matrix | 1,410 files, 3,991,176,480 bytes in 7.69 s | 1,717.09 s, passed |
| Final preview | 7,325,707,116 bytes in 4.09 s | read only |
| Safety fixtures | disposable only | 16/16 Windows in 178.08 s, 16/16 WSL in 12.38 s |

The initial cleanup removed about 143 MiB/s by logical file length. The workspace
suite passed 1,417 tests (10m34s build) before the test-only adjustments. In the
reduced run (4m21s build), 232 unit tests passed but a menu test hit an empty font
family. The runner returned Cargo status 101. The next attempt passed that test but
10 picker tests lacked emoji support. Running the remaining 48 prebuilt test binaries
under the checkout lease exposed four reaction tests needing a host glyph. The final
changes supply host fonts, test the disabled renderer and retain all default assertions.

The native lab executable built in 4m04s and the debug WASM library built in 4m22s.
The optimized web build took 14m53s. The private bundle's HTML matched the source.
`rusty_labs_bg.wasm` measured 14,522,614 bytes against the unchanged 15,500,000-byte
web limit. The managed run left the original published preview intact.
All 1,078 reduced tests passed with zero failures or ignored tests (2m38s build).
A final read-only preview recognized all generated output. Checksums for the protected
files still matched the original inventory.

The safety checks include unmanaged Cargo locks, overlapping invocations, stale and
foreign markers, interruption, locked artifacts, redirects, a simulated Linux bind
mount and a clean reporting success with leftovers. Fixtures include a release example
because this workspace has no Cargo examples. The staging scan repeated immediately
before cleanup was added after the first theme checks.

Format, whitespace, WSL and Git Bash syntax checks passed. WSL coverage was limited to
fixtures and shell syntax. Debug web flags were checked in fixtures. The native GUI,
live publishing into `dist/web`, optional Binaryen optimization, benchmarks, full Clippy
feature matrix and hosted CI jobs were not run in this pass. No extra cleanup followed
the final verification.

## Integration checks

The merge with `9ce8e8c` was checked separately on Windows. Two private copies
started with empty output directories. The staged crates, labs, tools, workspace
manifest and lockfile matched the checked inputs by SHA-256 after line ending
normalization. These independent batches ran concurrently.

```powershell
$env:RUSTC=(rustup which rustc)
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_PROFILE_TEST_DEBUG='0'
$env:CARGO_BUILD_JOBS='4'
cargo fmt --all --check
python -B tools/test-clean-build.py
python -B tools/clean-build.py lint
# In the second copy, with the same compiler and profile settings
$env:CARGO_BUILD_JOBS='9'
python -B tools/clean-build.py verify
```

Formatting, 16 safety tests and all 16 Clippy configurations passed with
warnings denied. The workspace passed 1,421 tests and the reduced build passed
1,078. The examples command, native labs and WebAssembly library built successfully.
The default test build took 6m 10s, native labs 2m 13s, WebAssembly 2m 50s and
the reduced test build 5m 30s. The optimized package size above refers to the
earlier local build. With empty targets, cleanup took 1.80s for lint and 1.98s for verification. The builds took 1,248.67s and 1,438.39s respectively.

## CI portability

The first hosted run exposed two environment dependencies. Forced terminal
colors split the text in the cold-build assertion. Both builds of the fixture
now request plain Cargo messages. With `CARGO_TERM_COLOR=always`, all 16 safety
tests passed on Windows and Ubuntu under WSL. Separately, this Ubuntu host and
the hosted test environment omitted the `US/Eastern` alias. Unix test hosts now
use the bundled time-zone data. The production dependencies are unchanged.

PowerShell

```powershell
$env:CARGO_TERM_COLOR='always'
python -B tools/test-clean-build.py
```

Ubuntu under WSL

```sh
CARGO_TERM_COLOR=always python3 -B tools/test-clean-build.py
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=6
python3 -B tools/clean-build.py test --locked -p rusty-components --test time_zone_field --no-default-features
python3 -B tools/clean-build.py test --locked -p rusty-components --test time_zone_field
CARGO_NET_OFFLINE=true python3 -B tools/clean-build.py test --locked -p rusty-components --no-default-features
```

All five alias, validation and offset tests passed in both configurations.
The reduced build started empty (0.31 s cleanup, 161.68 s build).
The default run reclaimed 600,713,951 bytes in 0.50 s and built in 111.85 s.
The full reduced-feature suite passed all 1,078 tests in a separate fresh Ubuntu
workspace. Compilation and tests took 172.68 s.

## Linux native output

The next Linux cleanup identified two additional generated files from the
native labs. The runner now recognizes `glx_extra_bindings.rs` from
`glutin_glx_sys` and `config.rs` from `x11-dl` only in those generators'
hashed Cargo output directories. It checks the X11 module header too.
The new fixture rejects mislocated and replaced source files. All 17 safety
tests passed with forced colors on Windows (130.304 s) and WSL (7.249 s).

The final Ubuntu checks ran in two fresh copies with the locked crates available.

```sh
export CARGO_NET_OFFLINE=true CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
export CARGO_BUILD_JOBS=7
cargo fmt --all --check
CARGO_TERM_COLOR=always python3 -B tools/test-clean-build.py
python3 -B tools/clean-build.py lint
python3 -B tools/clean-build.py --preview
# In the other copy, with the same profile settings
export CARGO_BUILD_JOBS=15
python3 -B tools/clean-build.py verify
python3 -B tools/clean-build.py --preview
python3 -B tools/clean-build.py test --locked -p rusty-components --no-default-features
```

The 16 Clippy checks passed in 463.16 s. The verification batch passed
1,421 workspace and 1,078 reduced tests, and built the native and web labs
in a total of 362.39 s. Both previews accepted all outputs. The next invocation
cleaned 14,743,902,262 bytes in 3.41 s and passed all 1,078 reduced tests
again in 96.06 s.

## Windows storage follow-up, December 22, 2026

On `39ba030`, with Python 3.13.2, Cargo 1.100.1, offline dependencies and two build jobs,
the existing private outputs totaled 7,591,205,667 logical bytes. The intermediate root
held 7,432,297,658 bytes and the artifact root held 158,908,009 bytes. Overlapping categories
included 1,288,695,344 bytes of WASM output, 1,130,926,188 bytes of incremental files and
1,804,746,752 bytes of PDBs. The component unit had 180 executables for 104 names and
three feature variants of the library. This checkout uses one integration harness. No
separate example, release or web-profile outputs were present in the original tree.

```powershell
$env:CARGO_BUILD_JOBS='2'
$env:CARGO_NET_OFFLINE='true'
py -3 -B tools/test-clean-build.py
py -3 -B tools/clean-build.py --preview
py -3 -B tools/clean-build.py --clean
py -3 -B tools/clean-build.py smoke
py -3 -B tools/clean-build.py --preview
py -3 -B tools/clean-build.py --clean
```

All 22 fixtures in the full run passed, including two actual cold fixture builds. A subsequent
focused run passed the existing escape checks and a new target and profile fixture. It
verified that both flag forms and `CARGO_BUILD_TARGET` reject unsafe input before cleanup.
After preview,
the initial cleanup took 41.76 s. Volume free space increased by 7,697,850,368 bytes
during this interval. Other processes used the same volume, so this measurement includes
unrelated activity. A concurrent preview refused to run during the smoke batch.

| Check under one lease | Seconds | Logical bytes after stage |
| --- | ---: | ---: |
| No default features | 111.49 | 229,732,662 |
| Workspace | 243.49 | 755,435,578 |
| WASM lab library | 196.62 | 1,277,011,470 |

The cold batch passed in 553.34 s including stage inspections. A warm top-level run
would violate the cold-build requirement. The final preview matched the batch output.
Cleaning this new output took 26.70 s and measured a separate volume increase of
849,498,112 bytes. No generated Cargo files remained. SHA-256 inventories matched for
preview evidence (474,779 bytes), the legacy reference checkout and helper (50,896,415 bytes),
`dist/` (121,040,315 bytes) and component test sources.

These checks covered the Windows smoke batch and isolated packaging fixtures. They did
not rerun the full `verify`, lint, WSL or web distribution gates. The installed wasm-bindgen
version matched the lockfile at 0.2.130.
