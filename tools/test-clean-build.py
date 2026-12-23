"""Managed builds in disposable workspaces only. Run python -B tools/test-clean-build.py."""
import contextlib
import importlib.util
import io
import os
from pathlib import Path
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
        path.write_text(data, encoding="utf-8")
        return path

    def build(self, *args):
        return subprocess.run([sys.executable, "-B", self.script, *args], cwd=self.root,
                              text=True, capture_output=True, timeout=60)

    def test_staging_rechecks_artifacts_that_cross_max_path(self):
        m = self.m
        unit = m.WORK / "wasm32-unknown-unknown/web/build/widget/0123456789abcdef/out"
        path = self.seed(unit / ("a" * (234 - len(str(unit))) + ".rmeta"))
        self.assertLess(len(str(path)), 260)
        staged = m.TRASH / ("old-" + "a" * 32) / path.relative_to(m.WORK)
        self.assertGreater(len(str(staged)), 260)
        with m.exclusive():
            m.clean()
        self.assertFalse(path.exists())
        self.assertFalse(m.TRASH.exists())

    def test_profiles_custom_scratch_and_multi_stage(self):
        m = self.m
        run = "a" * 32
        protected = [self.seed(m.LEGACY / "ui-components-glyph-reference/.git/config"),
                     self.seed(m.LEGACY / "wasm-bindgen.exe"),
                     self.seed(self.root / "dist/web/index.html"),
                     self.seed(self.root / "specs/check.md")]
        tree = m.LEGACY / f"tree-preview-{run}"
        self.seed(tree / "light.png")
        self.seed(tree / "example.rs")
        self.seed(tree / "build.log")
        paths = [self.seed(root / rel) for root in [m.OUT, m.WORK, m.LEGACY]
                 for rel in ["debug/build/wasm-bindgen/0123456789abcdef/out/artifact.rlib",
                             "debug/incremental/foo/stale.o", "release/old.pdb",
                             "debug/examples/demo.exe", "web/old.wasm",
                             "wasm32-unknown-unknown/web/app.wasm", "doc/fixture/index.html",
                             "aarch64-unknown-linux-gnu/debug/deps/name.so",
                             "wasm32-wasip1/release/old.wasm", "wasm32v1-none/debug/app.wasm",
                             "thumbv8m.main-none-eabi/debug/deps/old.rlib",
                             "debug/.fingerprint/fixture-abc/lib-fixture.json",
                             "debug/.cargo-lock"]]
        paths += [self.seed(tree / "preview.exe"), self.seed(m.LEGACY / f"check-{run}.log")]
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
        self.assertFalse(tree.exists())
        self.assertTrue(all(p.read_text() == "stale" for p in protected))
        for name in ["light.png", "example.rs", "build.log"]:
            self.assertTrue((m.EVIDENCE / tree.name / name).exists())
        self.assertEqual((m.EVIDENCE / f"check-{run}.log").read_text(), "stale")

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

    def test_lint_avoids_per_feature_incrementals_and_honors_overrides(self):
        m = self.m
        with patch.dict(os.environ, {"CARGO_PROFILE_DEV_DEBUG": "2"}), \
                patch.object(m.subprocess, "run") as run:
            os.environ.pop("CARGO_PROFILE_DEV_INCREMENTAL", None)
            m.cargo(["check"])
            self.assertNotIn("CARGO_PROFILE_DEV_INCREMENTAL", run.call_args.kwargs["env"])
            m.cargo(["clippy"], compact=True)
            self.assertEqual(run.call_args.kwargs["env"]["CARGO_PROFILE_DEV_INCREMENTAL"], "false")
            self.assertEqual(run.call_args.kwargs["env"]["CARGO_PROFILE_DEV_DEBUG"], "2")
            os.environ["CARGO_PROFILE_DEV_INCREMENTAL"] = "true"
            m.cargo(["clippy"], compact=True)
            self.assertEqual(run.call_args.kwargs["env"]["CARGO_PROFILE_DEV_INCREMENTAL"], "true")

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
        stale = self.seed(m.LEGACY / "debug/old.exe")
        m.main(["--preview"])
        self.assertFalse(m.STATE.exists())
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

    def test_native_lock(self):
        m = self.m
        path = self.seed(m.LEGACY / "debug/.cargo-build-lock", "")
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

    def test_generated_sources_are_private_to_the_generating_unit(self):
        m = self.m
        key = "91bc149c23d7b15d"
        for unit, name, data in [("glutin_glx_sys", "glx_extra_bindings.rs", "bindings"),
                                 ("serde", "private.rs", "#[doc(hidden)]\npub mod __private230 {}"),
                                 ("x11-dl", "config.rs", "pub mod config { pub mod libdir {\n}\n}")]:
            split = self.seed(m.WORK / "debug/build" / unit / key / "out" / name, data)
            legacy = self.seed(m.LEGACY / "release/build" / f"{unit}-{key}" / "out" / name, data)
            with patch.object(m, "stage") as stage:
                for directory in ("debug", f"debug/build/{unit}/not-a-hash/out",
                                  f"debug/build/other/{key}/out", f"debug/build/{unit}/{key}"):
                    with self.subTest(directory=directory, name=name):
                        other = self.seed(m.WORK / directory / name, data)
                        with self.assertRaises(m.Unsafe):
                            m.main(["build"])
                        stage.assert_not_called()
                        self.assertTrue(split.exists() and legacy.exists() and other.exists())
                        other.unlink()
                if unit in {"x11-dl", "serde"}:
                    self.seed(split, "fn user_source() {}")
                    with self.assertRaises(m.Unsafe):
                        m.main(["build"])
                    stage.assert_not_called()
                    self.assertTrue(split.exists() and legacy.exists())
                    self.seed(split, data)
                m.main(["build"])
                stage.assert_called_once()
                self.assertFalse(split.exists() or legacy.exists())

    def test_long_type_notes_belong_to_their_unit(self):
        m = self.m
        key = "988f0d4a57c6df2b"
        note = self.seed(m.WORK / f"debug/build/rusty-components/{key}/out"
                         / f"rusty_components-{key}.long-type-16680104683115864570.txt")
        with patch.object(m, "stage") as stage:
            for name in [f"rusty_components-{'0' * 16}.long-type-1.txt",
                         f"rusty_components-{key}.long-type-notes.txt", "long-type-1.txt"]:
                with self.subTest(name=name):
                    other = self.seed(note.with_name(name))
                    with self.assertRaises(m.Unsafe):
                        m.main(["build"])
                    stage.assert_not_called()
                    other.unlink()
            m.main(["build"])
            stage.assert_called_once()
        self.assertFalse(note.exists())

    def test_long_type_notes_in_legacy_deps(self):
        m = self.m
        key = "988f0d4a57c6df2b"
        note = self.seed(m.WORK / f"debug/deps/rusty_components-{key}.long-type-16680104683115864570.txt")
        with patch.object(m, "stage") as stage:
            for name in ["rusty_components-short.long-type-1.txt",
                         f"rusty_components-{key}.long-type-notes.txt", "long-type-1.txt"]:
                with self.subTest(name=name):
                    other = self.seed(note.with_name(name))
                    with self.assertRaises(m.Unsafe):
                        m.main(["build"])
                    stage.assert_not_called()
                    other.unlink()
            m.main(["build"])
            stage.assert_called_once()
        self.assertFalse(note.exists())

    def test_lint_batch_ends_with_the_anti_slop_ratchet(self):
        self.assertEqual(self.m.batch("lint")[-1], ["anti-slop"])
        self.assertEqual(self.m.batch("anti-slop"), [["anti-slop"]])
        for args in (["anti-slop", "--update", "--accept"], ["anti-slop", "--web"],
                     ["lint", "--update"]):
            with self.subTest(args=args), self.assertRaises(self.m.Unsafe):
                self.m.main(args)

    def test_protected_and_ambiguous_inputs(self):
        m = self.m
        stale = self.seed(m.OUT / "debug/old.exe")
        for key in ["debug/recipes.txt", "debug/fixtures/artifact.exe",
                    "debug/.git/config", "debug/main.rs", "debug/Cargo.toml",
                    "debug/wasm-bindgen.exe", "debug/.fingerprint/lib-private.rs"]:
            with self.subTest(key=key), patch.object(m, "stage") as start:
                path = self.seed(m.WORK / key)
                with self.assertRaises(m.Unsafe):
                    m.main(["build"])
                start.assert_not_called()
                self.assertTrue(stale.exists())
                self.assertTrue(path.exists())
                path.unlink()
                if path.parent.name != "debug":
                    path.parent.rmdir()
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
                    m.reject_mounts()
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
                blocked = self.build("check")
                self.assertNotEqual(blocked.returncode, 0)
                self.assertIn("busy Cargo output", blocked.stderr)
            finally:
                resume.touch()
                _, errors = raw.communicate(timeout=40)
            self.assertEqual(raw.returncode, 0, errors)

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

    def test_web_packaging_keeps_the_same_lock_and_profile_flags(self):
        m = self.m
        self.seed(self.root / "labs/web/index.html", "fixture")
        self.seed(self.root / "Cargo.lock", 'name = "wasm-bindgen"\nversion = "0.2.130"\n')
        self.seed(m.LEGACY / "wasm-bindgen.exe")

        def link(args, **_):
            self.assertTrue((m.STATE / "active").is_file())
            profile = args[args.index("--profile") + 1]
            self.seed(m.OUT / "wasm32-unknown-unknown" / profile / "rusty_labs.wasm")

        def bind(args, **_):
            self.assertTrue((m.STATE / "active").is_file())
            self.assertTrue(Path(args[-1]).is_file())
            dest = args[args.index("--out-dir") + 1]
            self.seed(dest / "rusty_labs_bg.wasm")
            self.seed(dest / "rusty_labs.js")

        with m.exclusive(), patch.object(m, "stage", side_effect=link) as compile_step, \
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

    def test_protected_file_appearing_during_handoff_is_preserved(self):
        m = self.m
        self.seed(m.WORK / "debug/stale.o")
        real_detach = m.detach
        inserted = []

        def add_file(src, dest, locks):
            real_detach(src, dest, locks)
            if dest.name == "debug":
                inserted.append(self.seed(dest / "private.rs"))

        with patch.object(m, "detach", add_file), patch.object(m, "stage") as start:
            with self.assertRaises(m.Unsafe):
                m.main(["build"])
            start.assert_not_called()
        self.assertEqual(inserted[0].read_text(), "stale")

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
