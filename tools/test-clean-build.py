"""Managed builds in disposable workspaces only. Run python -B tools/test-clean-build.py."""
import contextlib
import importlib.util
import io
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


class CleanBuild(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="rusty components clean ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        subprocess.run(["git", "init", "-q", self.root], check=True, timeout=20)
        self.script = self.root / "tools/clean-build.py"
        self.script.parent.mkdir()
        shutil.copyfile(Path(__file__).with_name("clean-build.py"), self.script)
        spec = importlib.util.spec_from_file_location("managed", self.script)
        self.m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.m)
        self.seed(self.root / "Cargo.toml",
                  '[package]\nname = "fixture"\nversion = "0.1.0"\nedition = "2024"\n')
        self.seed(self.root / "src/lib.rs", "pub fn fixture() {}")
        self.seed(self.root / "Cargo.lock",
                  'version = 4\n[[package]]\nname = "fixture"\nversion = "0.1.0"\n')
        self.console = io.StringIO()
        context = contextlib.redirect_stdout(self.console)
        context.__enter__()
        self.addCleanup(context.__exit__, None, None, None)

    @staticmethod
    def seed(path, data="stale"):
        path.parent.mkdir(parents=True, exist_ok=True)
        # Cargo writes LF on every platform, including its cache signature.
        path.write_text(data, encoding="utf-8", newline="\n")
        return path

    def build(self, *args):
        return subprocess.run([sys.executable, "-B", self.script, *args], cwd=self.root,
                              text=True, capture_output=True, timeout=60)

    def test_staging_rechecks_artifacts_that_cross_max_path(self):
        m = self.m
        unit = m.WORK / "wasm32-unknown-unknown/web/build/widget/0123456789abcdef/out"
        path = self.seed(unit / ("a" * (234 - len(str(unit))) + ".rmeta"))
        self.assertLess(len(str(path)), 260)
        staged = m.TRASH / ("old-" + "a" * 32) / "0" / path.relative_to(m.WORK)
        self.assertGreater(len(str(staged)), 260)
        with m.exclusive():
            m.clean()
        self.assertFalse(path.exists())
        self.assertFalse(m.TRASH.exists())

    def test_a_batch_cleans_once_whatever_the_private_files_are_called(self):
        m = self.m
        kept = [self.seed(m.LEGACY / "debug/old.rlib"),
                self.seed(self.root / "dist/web/index.html"),
                self.seed(self.root / "specs/check.md")]
        paths = [self.seed(root / rel) for root in [m.OUT, m.WORK]
                 for rel in ["debug/incremental/foo/stale.o", "web/old.wasm",
                             "debug/.cargo-lock", "flycheck0/stdout",
                             "debug/deps/libwidget.rlib.tmp558c7f8", "doc/.DS_Store",
                             "debug/recipes.txt", "debug/main.rs", "new-compiler/odd.name"]]
        phases = []
        sentinel = m.OUT / "debug/first-stage.rlib"

        def observe(args, **kwargs):
            self.assertTrue((m.STATE / "active").is_file())
            self.assertFalse(any(p.exists() for p in paths))
            self.assertEqual(sentinel.exists(), bool(phases))
            self.seed(sentinel)
            phases.append(args)

        with patch.object(m, "stage", observe):
            m.main(["verify"])
        self.assertEqual(phases, m.batch("verify"))
        self.assertTrue(sentinel.exists())
        self.assertTrue(all(p.read_text() == "stale" for p in kept))

    def test_clean_removes_only_what_cargo_tagged_at_the_root(self):
        m = self.m
        helper = self.seed(m.LEGACY / "wasm-bindgen.exe")
        reference = self.seed(m.LEGACY / "ui-components-glyph-reference/.git/config")
        stale = self.seed(m.LEGACY / "debug/old.exe")
        self.seed(m.LEGACY / "debug/.cargo-lock", "")
        self.seed(m.LEGACY / "flycheck0/stderr")
        self.seed(m.LEGACY / "doc/static.files/main.js")
        self.seed(m.LEGACY / "doc/fixture/index.html")
        self.seed(m.LEGACY / ".rustdoc_fingerprint.json")
        self.seed(m.LEGACY / ".rustc_info.json")
        (m.LEGACY / "tmp").mkdir()
        m.main(["--clean"])
        self.assertTrue(stale.exists(), "no tag, so not Cargo's")
        tag = self.seed(m.LEGACY / "CACHEDIR.TAG", m.CARGO_TAG.decode() + "\n# More.\n")
        m.main(["--preview"])
        self.assertTrue(stale.exists())
        m.main(["--clean"])
        self.assertFalse(stale.exists() or tag.exists())
        self.assertEqual(sorted(m.LEGACY.iterdir()), sorted([helper, reference.parents[1]]))

    def test_legacy_cache_tag_does_not_claim_unknown_files_or_reference_material(self):
        m = self.m
        tag = self.seed(m.LEGACY / "CACHEDIR.TAG", m.CARGO_TAG.decode())
        keep = [self.seed(m.LEGACY / name) for name in
                ("review.diff", "samples/expected.png", "flycheck0/timing.csv", "notes.md",
                 "debug/notes.rs", "debug/.cargo-lock", "release/unverified.exe", ".rustc_info.json",
                 "tmp/results.txt", "doc/handbook.md", ".rustdoc_fingerprint.json")]
        keep.append(self.seed(m.STATE / "preview-inputs/example.rs"))
        generated = self.seed(m.LEGACY / "web/.cargo-lock", "")
        old = self.seed(m.OUT / "debug/stale.rlib")
        m.main(["--preview"])
        self.assertTrue(old.exists())
        m.main(["--clean"])
        self.assertFalse(old.exists())
        self.assertFalse(generated.exists())
        self.assertEqual(tag.read_bytes(), m.CARGO_TAG)
        self.assertTrue(all(path.read_text() == "stale" for path in keep))

    def test_patch_or_checkout_inside_output_stops_before_detach(self):
        m = self.m
        stale = self.seed(m.OUT / "release/a.rlib")
        for name in ("debug/changes.patch", "web/experiment/.git", "debug/comparison.diff"):
            evidence = self.seed(m.WORK / name)
            with self.assertRaisesRegex(m.Unsafe, "review evidence"):
                m.main(["--clean"])
            self.assertTrue(stale.exists())
            self.assertEqual(evidence.read_text(), "stale")
            evidence.unlink()

    def test_profile_breakdown_counts_each_byte_only_once_in_the_total(self):
        m = self.m
        files = [self.seed(m.OUT / "wasm32-unknown-unknown/web/examples/demo.wasm"),
                 self.seed(m.WORK / "debug/incremental/demo.o"),
                 self.seed(m.WORK / "release/examples/demo.pdb")]
        self.assertEqual(m.working_size(), sum(path.stat().st_size for path in files))
        m.main(["--preview"])
        for category in ("target=5", "intermediate=10", "examples=10", "symbols=5",
                         "incremental=5", "web=5", "release=5", "wasm32-unknown-unknown=5"):
            self.assertEqual(self.console.getvalue().count(category), 2)

    def test_smoke_repeat_measures_warm_workspace_with_one_cleanup(self):
        m = self.m
        reduced, workspace, wasm = m.batch("smoke")
        with patch.object(m, "clean", wraps=m.clean) as cleanup, patch.object(m, "stage") as launch:
            m.main(["smoke", "--repeat"])
            cleanup.assert_called_once_with()
            self.assertEqual([call.args[0] for call in launch.call_args_list],
                             [reduced, workspace, workspace, wasm])
            with self.assertRaises(m.Unsafe):
                m.main(["verify", "--repeat"])
            cleanup.assert_called_once_with()

    def test_budget_is_soft_cleanup_is_explicit_and_preview_only_reads(self):
        m = self.m
        stale = self.seed(m.WORK / "debug/stale.o")
        logs = io.StringIO()
        with patch.dict(os.environ, {"RC_BUILD_BUDGET_GIB": "0.000000001"}), \
                contextlib.redirect_stderr(logs), patch.object(m, "stage") as launch:
            m.main(["--preview"])
            self.assertTrue(stale.exists())
            self.assertFalse((m.STATE / "active").exists())
            m.main(["--clean"])
            self.assertFalse(stale.exists())
            self.assertIn("over budget", logs.getvalue())
            self.assertIn("Volume free-space change", self.console.getvalue())
            launch.assert_not_called()

    def test_stage_space_and_budget_rechecked_without_nested_cleanup(self):
        m = self.m
        out = m.OUT / "debug/new.rlib"
        warnings = io.StringIO()
        calls = []
        real_cargo = m.cargo

        def observe(args, *pos, **kwargs):
            if args[0] != "check":
                return real_cargo(args, *pos, **kwargs)
            self.assertTrue((m.STATE / "active").exists())
            self.assertEqual(out.is_file(), bool(calls))
            self.seed(out)
            calls.append(args)

        usage = shutil.disk_usage(self.root)
        with patch.object(m, "cargo", observe), patch.object(m, "clean", wraps=m.clean) as clean, \
                patch.dict(os.environ, {"RC_BUILD_BUDGET_GIB": "0.000000001",
                                        "RC_BUILD_MIN_FREE_GIB": "2"}), \
                patch.object(shutil, "disk_usage", return_value=usage._replace(free=3 * m.GIB)) as disk, \
                contextlib.redirect_stderr(warnings):
            m.main(["smoke"])
            clean.assert_called_once()
            self.assertEqual(calls, m.batch("smoke"))
            self.assertIn("below 20 GiB", warnings.getvalue())
            self.assertIn("over budget", warnings.getvalue())
            disk.return_value = usage._replace(free=m.GIB)
            with self.assertRaisesRegex(m.Unsafe, "insufficient space"):
                m.main(["check"])
            self.assertEqual(len(calls), 3)
            self.assertFalse((m.STATE / "active").exists())

    def test_untagged_pending_and_bad_settings_leave_output_alone(self):
        m = self.m
        stale = self.seed(m.TRASH / ("old-" + "a" * 32) / "debug/stale.rlib")
        with self.assertRaisesRegex(m.Unsafe, "staging tag"):
            m.main(["--clean"])
        self.assertTrue(stale.exists())
        for value in ["0", "-1", "NaN", "inf", "bad"]:
            with patch.dict(os.environ, {"RC_BUILD_MIN_FREE_GIB": value}):
                with self.assertRaises((m.Unsafe, ValueError)):
                    m.main(["check"])
                self.assertTrue(stale.exists())

    def test_an_interrupted_cleanup_that_lost_its_tag_goes_on(self):
        m = self.m
        self.seed(m.WORK / "debug/deps/a.rlib")
        real_cargo = m.cargo

        def interrupt(args, *a, **kwargs):
            if args[0] == "clean":
                (m.TRASH / "CACHEDIR.TAG").unlink()
                raise KeyboardInterrupt
            return real_cargo(args, *a, **kwargs)

        with patch.object(m, "cargo", interrupt), self.assertRaises(KeyboardInterrupt):
            m.main(["--clean"])
        self.assertTrue(any(m.TRASH.iterdir()), "the cleanup stopped half way")
        m.main(["--clean"])
        self.assertFalse(m.TRASH.exists())
        self.assertFalse(m.TRASH_OWNER.exists(), "the mark goes with the tree")
        # A tree the wrapper did not make still stops it.
        self.seed(m.TRASH / "notes.md")
        with self.assertRaisesRegex(m.Unsafe, "Inspect it, then delete it"):
            m.main(["--clean"])

    def test_lint_avoids_per_feature_incrementals_and_honors_overrides(self):
        m = self.m
        with patch.dict(os.environ, {"CARGO_PROFILE_DEV_DEBUG": "2"}), \
                patch.object(m.subprocess, "run") as run:
            os.environ.pop("CARGO_PROFILE_DEV_INCREMENTAL", None)
            m.cargo(["check"])
            self.assertNotIn("CARGO_PROFILE_DEV_INCREMENTAL", run.call_args.kwargs["env"])
            m.cargo(["clippy"], compact=True)
            self.assertEqual(run.call_args.kwargs["env"]["CARGO_PROFILE_DEV_INCREMENTAL"], "false")
            self.assertEqual(run.call_args.kwargs["env"]["RUSTDOCFLAGS"], "-D warnings")
            self.assertEqual(run.call_args.kwargs["env"]["CARGO_PROFILE_DEV_DEBUG"], "2")
            os.environ["CARGO_PROFILE_DEV_INCREMENTAL"] = "true"
            m.cargo(["clippy"], compact=True)
            self.assertEqual(run.call_args.kwargs["env"]["CARGO_PROFILE_DEV_INCREMENTAL"], "true")

    def test_added_rustflags_keep_the_callers_and_paths_with_spaces(self):
        m = self.m
        with patch.object(m.subprocess, "run") as run:
            for given, first in [({"RUSTFLAGS": "-C debuginfo=1"}, ["-C", "debuginfo=1"]),
                                 ({"CARGO_ENCODED_RUSTFLAGS": "-Clto"}, ["-Clto"]), ({}, [])]:
                with patch.dict(os.environ, given):
                    m.cargo(["build"], rustflags=["--remap-path-prefix=/a b=/c"])
                flags = run.call_args.kwargs["env"]["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
                self.assertEqual(flags, [*first, "--remap-path-prefix=/a b=/c"])

    def test_two_real_builds_cold_with_shared_overrides(self):
        m = self.m
        external = self.seed(self.root / "shared/not-ours.txt")
        self.seed(self.root / ".cargo/config.toml",
                  '[build]\ntarget-dir = "shared"\nbuild-dir = "shared"\n')
        with patch.dict(os.environ, {k: str(external.parent) for k in
                                    ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR",
                                     "CARGO_BUILD_BUILD_DIR")}):
            for _ in range(2):
                stale = self.seed(m.WORK / "release/abandoned.o")
                # Keep the exact compilation assertion independent of CI terminal colors.
                result = self.build("build", "--locked", "--offline", "--color", "never")
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("Compiling fixture", result.stderr)
                self.assertFalse(stale.exists())
                self.assertTrue((m.OUT / "debug/libfixture.rlib").is_file())
                self.assertEqual(external.read_text(), "stale")
                self.assertEqual(list(external.parent.iterdir()), [external])

    def test_reduced_matrix_and_member_arguments_share_the_wrapper(self):
        m = self.m
        with patch.object(m, "stage") as commands, patch.object(m, "web") as web:
            m.main(["verify", "--reduced", "--web"])
            self.assertEqual([call.args[0] for call in commands.call_args_list],
                             m.batch("verify")[1:])
            web.assert_called_once_with([], proof=True)
        manifest = self.seed(self.root / "labs/Cargo.toml", "")
        initial = Path.cwd()
        try:
            os.chdir(manifest.parent)
            # Flags after -- here belong to the running application.
            with patch.object(m, "stage") as commands:
                m.main(["run", "--", "--target-dir", "app directory"])
                commands.assert_called_once_with(
                    ["run", "--manifest-path", manifest, "--", "--target-dir", "app directory"])
        finally:
            os.chdir(initial)

    def test_preview_and_conflicting_build_leave_outputs(self):
        m = self.m
        stale = self.seed(m.OUT / "debug/old.exe")
        m.main(["--preview"])
        self.assertEqual(list(m.STATE.iterdir()), [m.OUT])
        with m.exclusive():
            competing = self.build("check")
            self.assertNotEqual(competing.returncode, 0)
            self.assertIn("active", competing.stderr)
        self.assertTrue(stale.is_file())

    def test_foreign_marker_blocks_and_abandoned_local_marker_recovers(self):
        m = self.m
        guard = m.STATE / "active"
        with m.exclusive():
            local = guard.read_bytes()
        guard.write_bytes(b"managed-v1 foreign-platform\n")
        stale = self.seed(m.OUT / "release/old.pdb")
        with patch.object(m, "stage") as launch:
            with self.assertRaises(m.Unsafe):
                m.main(["check"])
            launch.assert_not_called()
        self.assertEqual(guard.read_bytes(), b"managed-v1 foreign-platform\n")
        self.assertTrue(stale.exists())
        guard.write_bytes(local)
        with m.exclusive():
            self.assertEqual(guard.read_bytes(), local)
        self.assertFalse(guard.exists())

    def test_an_empty_marker_is_stale_and_a_full_disk_leaves_none(self):
        m = self.m
        guard = self.seed(m.STATE / "active", "")
        with m.exclusive():
            self.assertTrue(guard.read_bytes().startswith(b"managed-v1 "))
        with patch.object(os, "link", side_effect=OSError(28, "No space left")), \
                self.assertRaises(OSError):
            with m.exclusive():
                self.fail("started without a marker")
        self.assertFalse(guard.exists())
        self.assertFalse(list(m.STATE.glob("marker-*")))

    def test_preexisting_link_cannot_be_truncated_when_publishing_markers(self):
        m = self.m
        protected = self.seed(self.root / "private.txt", "preserved")
        m.STATE.mkdir()
        link = m.STATE / "marker-existing"
        os.link(protected, link)
        with patch.object(m.uuid, "uuid4") as new_id:
            new_id.return_value.hex = "existing"
            with self.assertRaises(FileExistsError):
                m.publish(m.STATE / "active", b"managed")
        self.assertEqual(protected.read_text(), "preserved")
        self.assertTrue(link.is_file())
        self.assertFalse((m.STATE / "active").exists())

    def test_native_lock(self):
        m = self.m
        path = self.seed(m.OUT / "debug/.cargo-build-lock", "")
        with m.native_lock(path):
            competing = self.build("check")
            self.assertNotEqual(competing.returncode, 0)
            self.assertIn("busy Cargo output", competing.stderr)
        self.assertTrue(path.exists())

    def test_locked_artifact(self):
        m = self.m
        locked = self.seed(m.WORK / "debug/fixture.exe")
        if os.name == "nt":
            with locked.open("rb"), patch.object(m, "stage") as stage:
                with self.assertRaisesRegex(m.Unsafe, "busy artifact"):
                    m.main(["--preview"])
                with self.assertRaises((OSError, m.Unsafe, subprocess.CalledProcessError)):
                    m.main(["build"])
                stage.assert_not_called()
                self.assertTrue(locked.is_file())
        else:
            import fcntl
            with locked.open("rb") as file, patch.object(m, "stage") as stage:
                fcntl.flock(file, fcntl.LOCK_SH)
                with self.assertRaises(m.Unsafe):
                    m.main(["build"])
                stage.assert_not_called()

    def test_lint_visits_each_feature_the_source_names(self):
        self.seed_features()
        alone = [stage[stage.index("--features") + 1] for stage in self.m.batch("lint")
                 if "--no-default-features" in stage and "--features" in stage]
        self.assertEqual(alone, ["charts", "pdf"])

    def test_the_tests_of_saved_state_are_linted_and_run(self):
        self.seed_features()
        root = Path(__file__).resolve().parents[1] / "crates/components"
        gated = [stage for stage in self.m.batch("verify") if "full,persistence" in stage]
        self.assertEqual(len(gated), 1)
        names = gated[0][gated[0].index("--") + 1:]
        # A test behind the feature that none of the names selects would run nowhere.
        for path in [*root.glob("src/**/*.rs"), *root.glob("tests/it/*.rs")]:
            text = path.read_text(encoding="utf-8")
            for found in re.finditer(
                    r'#\[cfg\([^\n]*feature = "persistence"[^\n]*\n(?:#\[test\]\nfn|mod) (\w+)', text):
                name = found[1] if found[1] != "tests" else path.stem
                with self.subTest(path=path.name, name=name):
                    self.assertTrue(any(part in name for part in names))
        self.assertTrue(any("full,persistence" in stage and "--tests" in stage
                            for stage in self.m.batch("lint")))

    def test_lint_checks_native_screen_reader(self):
        self.seed_features()
        self.assertTrue(any("rusty-labs" in stage and "a11y" in stage and "--target" not in stage
                            for stage in self.m.batch("lint")))

    def seed_features(self):
        self.seed(self.root / "crates/components/Cargo.toml",
                  '[features]\ndefault = ["fonts"]\nfull = ["charts", "pdf", "fonts"]\n'
                  'charts = []\npdf = []\nfonts = ["egui/fonts"]\n')
        self.seed(self.root / "crates/components/src/pdf/view.rs",
                  '#[cfg(all(feature = "pdf", feature="charts"))]\nfn page() {}\n'
                  '#[cfg(feature = "full")]\nfn all() {}\n')

    def test_lint_denies_panics_in_libraries_but_not_in_test_helpers(self):
        self.seed_features()
        for stage in self.m.batch("lint"):
            with self.subTest(stage=stage):
                self.assertEqual("clippy::unwrap_used" in stage, "--lib" in stage)
        self.assertEqual(self.m.batch("lint")[-1][0], "doc")
        with self.assertRaises(self.m.Unsafe):
            self.m.main(["lint", "--update"])

    def test_tracked_files_in_build_storage_stop_every_command(self):
        m = self.m
        stale = self.seed(m.OUT / "debug/old.exe")
        subprocess.run(["git", "-C", self.root, "add", "-f", stale], check=True, timeout=15)
        with self.assertRaises(m.Unsafe):
            m.main(["build"])
        self.assertTrue(stale.exists())

    def test_redirect_inside_output(self):
        m = self.m
        if sys.platform.startswith("linux"):
            # A bind mount at the parent can have the same st_dev as the checkout.
            mountpoint = str(m.STATE).replace(" ", r"\040")
            with patch.object(Path, "read_text", return_value=f"1 0 8:1 / {mountpoint} rw"):
                with self.assertRaises(m.Unsafe):
                    m.reject_mounts(m.STATE)
        sentry = self.seed(self.root / "outside/home.exe")
        redirect = m.OUT / "debug/build"
        redirect.parent.mkdir(parents=True)
        if os.name == "nt":
            subprocess.run(["powershell.exe", "-NoProfile", "-Command",
                            "New-Item -ItemType Junction -Path $env:REDIRECT -Target $env:REAL | Out-Null"],
                           check=True, timeout=20, env={**os.environ, "REDIRECT": str(redirect),
                                                      "REAL": str(sentry.parent)})
        else:
            redirect.symlink_to(sentry.parent, target_is_directory=True)
        try:
            with self.assertRaises(m.Unsafe):
                m.main(["build"])
            self.assertTrue(sentry.exists())
        finally:
            if os.name == "nt":
                redirect.rmdir()
            else:
                redirect.unlink()

    @unittest.skipIf(os.name == "nt", "a junction inside the output covers Windows")
    def test_a_redirected_target_is_left_alone(self):
        m = self.m
        shared = self.root / "shared"
        stale = self.seed(shared / "debug/old.exe")
        self.seed(shared / "CACHEDIR.TAG", m.CARGO_TAG.decode())
        m.LEGACY.symlink_to(shared, target_is_directory=True)
        with patch.object(m, "stage") as stage:
            m.main(["build"])
            stage.assert_called_once()
        with self.assertRaisesRegex(m.Unsafe, "redirect"):
            m.main(["--clean"])
        self.assertTrue(stale.exists())

    def test_actual_unmanaged_cargo_owns_native_locks(self):
        # The build script only signals the fixture and waits with an upper bound.
        import time
        started = self.root / "started"
        resume = self.root / "resume"
        self.seed(self.root / "build.rs", """
fn main() {
    std::fs::write("started", b"").unwrap();
    for _ in 0..400 {
        if std::path::Path::new("resume").exists() { break }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
""")
        with subprocess.Popen(["cargo", "build", "--locked", "--offline"], cwd=self.root,
                              env=self.m.cargo_env(self.m.LEGACY, self.m.LEGACY),
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as raw:
            try:
                end = time.monotonic() + 40
                while not started.exists() and raw.poll() is None and time.monotonic() < end:
                    time.sleep(0.05)
                self.assertTrue(started.exists(), "unmanaged fixture did not start")
                blocked = self.build("--clean")
                self.assertNotEqual(blocked.returncode, 0)
                self.assertIn("busy Cargo output", blocked.stderr)
            finally:
                resume.touch()
                _, errors = raw.communicate(timeout=40)
            self.assertEqual(raw.returncode, 0, errors)
        self.assertEqual(self.build("--clean").returncode, 0)
        self.assertFalse(any(self.m.LEGACY.iterdir()), "Cargo's own tag was not recognized")

    def test_real_example_doc_and_failure_status(self):
        self.seed(self.root / "examples/demo.rs", "fn main() {}")
        result = self.build("build", "--examples", "--release", "--offline")
        self.assertEqual(result.returncode, 0, result.stderr)
        examples = self.m.OUT / "release/examples"
        self.assertTrue(any(examples.glob("demo*")))
        result = self.build("doc", "--no-deps", "--offline")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(examples.exists())
        docs = self.m.OUT / "doc/fixture/index.html"
        self.assertTrue(docs.exists())
        result = self.build("test", "--offline", "--test", "absent")
        self.assertEqual(result.returncode, 101, result.stderr)
        self.assertFalse(docs.exists())
        self.assertFalse((self.m.STATE / "active").exists())

    def test_failed_or_interrupted_packaging_preserves_dist_and_releases_scratch(self):
        m = self.m
        dest = self.root / "dist/web"
        base = m.OUT / "wasm32-unknown-unknown/web"
        base.mkdir(parents=True)
        old = [self.seed(dest / name, "old bundle") for name in m.WEB_FILES]
        for error in (subprocess.CalledProcessError(42, "wasm-opt"), KeyboardInterrupt()):
            with m.exclusive(), self.assertRaises(type(error)):
                with m.web_bundle(base, dest) as bundle:
                    self.seed(bundle / "rusty_labs.js", "partial")
                    raise error
            self.assertEqual(list(base.iterdir()), [])
            self.assertFalse((m.STATE / "active").exists())
            self.assertTrue(all(path.read_text() == "old bundle" for path in old))
        with m.exclusive(), self.assertRaisesRegex(m.Unsafe, "three web bundle files"):
            with m.web_bundle(base, dest) as bundle:
                self.seed(bundle / "rusty_labs.js", "partial")
        self.assertTrue(all(path.read_text() == "old bundle" for path in old))
        self.assertEqual(list(base.iterdir()), [])

    def test_web_packaging_keeps_the_same_lock_and_profile_flags(self):
        m = self.m
        self.seed(self.root / "labs/web/index.html", "fixture")
        self.seed(self.root / "Cargo.lock", 'name = "wasm-bindgen"\nversion = "0.2.130"\n')
        self.seed(m.LEGACY / "wasm-bindgen.exe")

        def link(args, rustflags=(), **_):
            self.assertTrue((m.STATE / "active").is_file())
            if args[0] == "fetch":
                return
            self.assertEqual(rustflags, [f"--remap-path-prefix={index}=/c"])
            profile = args[args.index("--profile") + 1]
            self.seed(m.OUT / "wasm32-unknown-unknown" / profile / "rusty_labs.wasm")

        def bind(args, **_):
            self.assertTrue((m.STATE / "active").is_file())
            self.assertTrue(Path(args[-1]).is_file())
            dest = args[args.index("--out-dir") + 1]
            self.seed(dest / "rusty_labs_bg.wasm")
            self.seed(dest / "rusty_labs.js")

        index = self.root / "cargo home/registry/src/index"
        index.mkdir(parents=True)
        with m.exclusive(), patch.dict(os.environ, {"CARGO_HOME": str(self.root / "cargo home")}), \
                patch.object(m, "stage", side_effect=link) as compile_step, \
                patch.object(m.subprocess, "check_output", return_value="wasm-bindgen 0.2.130"), \
                patch.object(m.subprocess, "run", side_effect=bind) as bindgen:
            for args, profile in [([], "web"), (["--debug"], "release")]:
                m.web(args)
                self.assertIn(profile, compile_step.call_args.args[0])
                flags = bindgen.call_args.args[0]
                self.assertEqual("--remove-name-section" in flags, not args)
                self.assertEqual("--remove-producers-section" in flags, not args)
                self.assertEqual((self.root / "dist/web/index.html").read_text(), "fixture")
            dest = self.root / "dist/web/index.html"
            dest.unlink()
            protected = self.seed(self.root / "outside/keep.html", "important")
            os.link(protected, dest)
            with self.assertRaisesRegex(m.Unsafe, "unsafe web destination"):
                m.web([])
            self.assertEqual(protected.read_text(), "important")

    def test_refuse_escaping_args(self):
        for args in [["check", "--config", "extra.toml"], ["build", "--target-dir=../"],
                     ["rustc", "--", "--emit=llvm-ir=../outside"],
                     ["rustc", "--", "--codegen=incremental=../outside"],
                     ["rustc", "--", "-C", "incremental=../outside"],
                     ["check", "--manifest-path", str(self.root / "src/../Cargo.toml")],
                     ["doc", "--manifest-path", "../Cargo.toml"], ["rustc", "--", "-o", "../dir"]]:
            with self.subTest(args=args), self.assertRaises(self.m.Unsafe):
                self.m.main(args)

    def test_target_and_profile_are_validated_before_cleanup(self):
        m = self.m
        stale = self.seed(m.WORK / "debug/keep.o")
        with patch.object(m, "clean") as clean, patch.object(m, "stage") as stage, \
                patch.dict(os.environ):
            os.environ.pop("CARGO_BUILD_TARGET", None)
            for option, invalid in [
                    ("--target", ["../custom.json", r"C:\shared\target.json",
                                  "x86_64-unknown-linux-gnu.json", "unknown-unknown-unknown"]),
                    ("--profile", ["../debug", "custom", "release/other"])]:
                cases = [[option], [option + "="]]
                for value in invalid:
                    cases.extend(([option, value], [option + "=" + value]))
                for case in cases:
                    with self.subTest(case=case), self.assertRaises(m.Unsafe):
                        m.main(["check", *case])
            os.environ["CARGO_BUILD_TARGET"] = "../custom.json"
            with self.assertRaises(m.Unsafe):
                m.main(["smoke"])
            clean.assert_not_called()
            stage.assert_not_called()
            self.assertTrue(stale.is_file())
            self.assertFalse((m.STATE / "active").exists())
        for profile in ["dev", "release", "bench", "test", "web"]:
            m.validate(["check", "--profile", profile, "--target=wasm32-unknown-unknown"])
            m.validate(["check", "--profile=" + profile, "--target", "thumbv8m.main-none-eabi"])
        m.validate(["run", "--", "--profile=personal", "--target=../app-data.json"])

    def test_clean_claiming_success_with_leftovers_still_stops(self):
        m = self.m
        self.seed(m.WORK / "release/stale.o")
        real_cargo = m.cargo

        def skip_clean(args, *a, **kwargs):
            if args[0] != "clean":
                return real_cargo(args, *a, **kwargs)

        with patch.object(m, "cargo", skip_clean), patch.object(m, "stage") as start:
            with self.assertRaises(m.Unsafe):
                m.main(["check"])
            start.assert_not_called()

    def test_failed_clean_prevents_compiler_and_next_attempt_recovers(self):
        m = self.m
        self.seed(m.WORK / "debug/incremental/a.bin")
        real_cargo = m.cargo

        def fail(args, *a, **kwargs):
            if args[0] == "clean":
                raise subprocess.CalledProcessError(73, args)
            return real_cargo(args, *a, **kwargs)

        with patch.object(m, "cargo", fail), patch.object(m, "stage") as start:
            with self.assertRaises(subprocess.CalledProcessError):
                m.main(["check"])
            start.assert_not_called()
        with patch.object(m, "stage", side_effect=KeyboardInterrupt):
            with self.assertRaises(KeyboardInterrupt):
                m.main(["check"])
        self.assertFalse((m.STATE / "active").exists())
        self.assertFalse(m.TRASH.exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
