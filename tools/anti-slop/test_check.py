"""The anti-slop checker on small fixture trees. Run python3 -B tools/anti-slop/test_check.py."""
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import shutil
import tempfile
import unittest

MANIFEST = """[workspace]
members = ["crates/widgets"]

[workspace.lints.clippy]
pedantic = { level = "warn", priority = -1 }
too_many_lines = "allow"
"""
MEMBER = '[package]\nname = "widgets"\n\n[lints]\nworkspace = true\n'
LOCK = 'version = 4\n[[package]]\nname = "widgets"\nversion = "0.1.0"\n'
SPEC = "# Widget\n\n## RC-WIDGET-1 Contract\n\n- **1.1** One.\n- **1.2** to **1.3** Two and three.\n"


class Check(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="rusty components anti-slop ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        script = self.root / "tools/anti-slop/check.py"
        script.parent.mkdir(parents=True)
        shutil.copyfile(Path(__file__).with_name("check.py"), script)
        spec = importlib.util.spec_from_file_location("anti_slop_fixture", script)
        self.m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.m)
        self.m.REQUIRED_LINTS = {"clippy": {"pedantic"}}
        self.seed("tools/clean-build.py", f"NO_PANICS = {tuple(self.m.REQUIRED_NO_PANICS)!r}\n")
        self.seed("Cargo.toml", MANIFEST)
        self.seed("crates/widgets/Cargo.toml", MEMBER)
        self.seed("Cargo.lock", LOCK)
        self.seed("specs/WIDGET.md", SPEC)
        self.seed("crates/widgets/tests/it/widget.rs",
                  "// RC-WIDGET-1.1, RC-WIDGET-1.2\n#[test]\nfn one() { assert!(true); }\n"
                  "#[test]\nfn rc_widget_1_3_three() { assert!(true); }\n")

    def seed(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def findings(self, rule):
        found, named = self.m.scan_sources()
        self.m.check_ids(found, named)
        self.m.check_manifests(found)
        return sorted((f, line, what) for f, line, what in found.get(rule, []))

    def run_main(self, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = self.m.main(list(args))
        return status, out.getvalue()

    def test_a_clean_tree_passes(self):
        status, out = self.run_main()
        self.assertEqual(status, 0, out)
        self.assertIn("anti-slop: 0 findings", out)

    def test_a_test_without_an_assertion_is_found_and_strings_do_not_hide_it(self):
        rel = "crates/widgets/tests/it/quiet.rs"
        self.seed(rel, '#[test]\nfn draws() {\n    let s = "assert!(x) }";\n    render(s);\n}\n'
                       "#[test]\nfn reads() { harness.get_by_label(\"Name\"); }\n"
                       "#[test]\n#[should_panic]\nfn refuses() { parse(\"\"); }\n"
                       "#[test]\nfn checks() { expect_rows(&h, 2); }\n")
        self.assertEqual(self.findings("test-without-assertion"), [(rel, 1, "fn draws")])

    def test_an_exemption_needs_a_reason(self):
        rel = "crates/widgets/src/lib.rs"
        body = "#[test]\nfn shareable() { bound(&value()); }\n"
        self.seed(rel, "// anti-slop: allow(test-without-assertion)\n" + body)
        self.assertEqual(len(self.findings("test-without-assertion")), 1)
        self.seed(rel, "// anti-slop: allow(test-without-assertion) -- compile-time check\n" + body)
        self.assertEqual(self.findings("test-without-assertion"), [])

    def test_sleeps_count_only_in_tests(self):
        self.seed("crates/widgets/src/worker.rs",
                  "fn wait() { std::thread::sleep(D); }\n"
                  "#[cfg(test)]\nmod tests {\n    fn poll() { std::thread::sleep(D); }\n}\n")
        self.seed("crates/widgets/tests/it/slow.rs", "fn wait() { thread::sleep(D); }\n")
        self.assertEqual(self.findings("sleep-in-test"),
                         [("crates/widgets/src/worker.rs", 4, "waits on the clock"),
                          ("crates/widgets/tests/it/slow.rs", 1, "waits on the clock")])

    def test_placeholder_comments_and_commented_code_but_not_prose_or_strings(self):
        rel = "crates/widgets/src/lib.rs"
        self.seed(rel, "// TODO: handle the rest\n"
                       "// let width = measure(ui);\n"
                       "// The field keeps its draft for now, then commits it.\n"
                       "/// Draws the row; a closing brace ends it.\n"
                       'const HINT: &str = "TODO";\n'
                       "// for each row in the table we draw a line\n")
        self.assertEqual(self.findings("placeholder-comment"),
                         [(rel, 1, "TODO"), (rel, 3, "for now")])
        self.assertEqual(self.findings("commented-out-code"),
                         [(rel, 2, "let width = measure(ui);")])

    def test_module_wide_suppressions(self):
        rel = "crates/widgets/src/lib.rs"
        self.seed(rel, "#![allow(clippy::pedantic)]\n#[expect(dead_code, reason = \"x\")]\nfn a() {}\n")
        self.assertEqual(self.findings("module-wide-suppression"), [(rel, 1, "#![allow(...)]")])
        self.seed(rel, '#![cfg_attr(all(), expect(clippy::unwrap_used, reason = "x"))]\n'
                       '#[expect(dead_code, reason = "x")]\npub(crate) mod parts;\n'
                       '#[expect(dead_code, reason = "x")]\n#[cfg(test)]\nmod tests {}\n'
                       '#[cfg(test)]\n#[expect(dead_code, reason = "x")]\nmod more_tests {}\n')
        self.assertEqual(self.findings("module-wide-suppression"),
                         [(rel, 1, "#![expect(...)]"), (rel, 2, "#[expect(...)] mod parts")])

    def test_an_ignored_test_never_runs(self):
        rel = "crates/widgets/tests/it/flaky.rs"
        self.seed(rel, '#[test]\n#[ignore = "flaky"]\nfn one() { assert!(true); }\n'
                       "#[test]\n#[cfg_attr(unix, ignore)]\nfn two() { assert!(true); }\n"
                       'const S: &str = "#[ignore]";\n')
        self.assertEqual(self.findings("ignored-test"),
                         [(rel, 2, "never runs"), (rel, 5, "never runs")])

    def test_a_lint_taken_out_of_its_table_is_found(self):
        self.m.REQUIRED_LINTS = {"clippy": {"pedantic", "todo", "exit"}}
        self.seed("Cargo.toml", MANIFEST + 'todo = "allow"\n')
        self.seed("tools/clean-build.py", "NO_PANICS = " + repr(
            tuple(self.m.REQUIRED_NO_PANICS - {"panic"})) + "\n")
        self.assertEqual(self.findings("weakened-lint"),
                         [("Cargo.toml", 0, "clippy::exit = missing"),
                          ("Cargo.toml", 0, "clippy::todo = allow"),
                          ("tools/clean-build.py", 0, "NO_PANICS lacks clippy::panic")])

    def test_the_id_of_a_group_names_no_requirement(self):
        self.seed("crates/widgets/tests/it/widget.rs",
                  "// RC-WIDGET-1, RC-WIDGET-1.1 to 1.2\n#[test]\nfn one() { assert!(true); }\n")
        self.assertEqual(self.findings("unknown-requirement-id"), [])
        self.assertEqual(self.findings("requirement-without-test"),
                         [("specs/WIDGET.md", 0, "RC-WIDGET-1.3")])

    def test_requirement_ids(self):
        self.seed("crates/widgets/src/lib.rs", "// RC-WIDGET-1.4 and RC-WIDGET-1 and RC-OTHER-2.1\n")
        self.assertEqual([w for _, _, w in self.findings("unknown-requirement-id")],
                         ["RC-OTHER-2.1", "RC-WIDGET-1.4"])
        self.seed("specs/WIDGET.md", SPEC + "- **1.4** Four.\n")
        self.assertEqual(self.findings("requirement-without-test"),
                         [("specs/WIDGET.md", 0, "RC-WIDGET-1.4")])

    def test_shorthand_after_an_id_names_requirements(self):
        self.seed("specs/WIDGET.md", SPEC + "- **1.4** to **1.6** Four to six.\n")
        self.seed("crates/widgets/tests/it/widget.rs",
                  "// RC-WIDGET-1.1, 1.2 and 1.3\n#[test]\nfn one() { assert!(true); }\n"
                  "// RC-WIDGET-1.4 to 1.5, 1.9\n#[test]\nfn two() { assert!(true); }\n")
        self.assertEqual(self.findings("requirement-without-test"),
                         [("specs/WIDGET.md", 0, "RC-WIDGET-1.6")])
        self.assertEqual(self.findings("unknown-requirement-id"),
                         [("crates/widgets/tests/it/widget.rs", 4, "RC-WIDGET-1.9")])

    def test_a_range_may_repeat_its_area(self):
        self.seed("specs/WIDGET.md", SPEC + "- **1.4** to **1.6** Four to six.\n")
        self.seed("crates/widgets/tests/it/widget.rs",
                  "// RC-WIDGET-1.1 to RC-WIDGET-1.5\n#[test]\nfn one() { assert!(true); }\n")
        self.assertEqual(self.findings("requirement-without-test"),
                         [("specs/WIDGET.md", 0, "RC-WIDGET-1.6")])

    def test_test_names_spell_ids_in_pairs(self):
        self.seed("specs/WIDGET.md", SPEC + "- **1.4** to **1.6** Four to six.\n")
        self.seed("crates/widgets/tests/it/widget.rs",
                  "#[test]\nfn rc_widget_1_1_1_2_1_3_one() { assert!(true); }\n"
                  "#[test]\nfn rc_widget_1_4_1_5() { assert!(true); }\n"
                  "#[test]\nfn rc_widget_1_6_1_odd() { assert!(true); }\n")
        self.assertEqual(self.findings("requirement-without-test"),
                         [("specs/WIDGET.md", 0, "RC-WIDGET-1.6")])

    def test_a_comment_on_library_code_names_no_tested_requirement(self):
        self.seed("specs/WIDGET.md", SPEC + "- **1.4** to **1.6** Four to six.\n")
        self.seed("crates/widgets/src/lib.rs",
                  "// RC-WIDGET-1.4\nfn draw() {}\n"
                  "#[cfg(test)]\nmod tests {\n    // RC-WIDGET-1.5\n    #[test]\n"
                  "    fn five() { assert!(true); }\n}\n")
        self.seed("crates/widgets/src/gated.rs",
                  "// RC-WIDGET-1.4\nfn paint() {}\n"
                  '#[cfg(all(test, not(target_arch = "wasm32")))]\nmod tests {\n    #[test]\n'
                  "    fn rc_widget_1_6_six() { assert!(true); }\n}\n")
        self.assertEqual(self.findings("requirement-without-test"),
                         [("specs/WIDGET.md", 0, "RC-WIDGET-1.4")])

    def test_weakened_lints_and_mocking_crates(self):
        self.seed("Cargo.toml", MANIFEST + 'missing_errors_doc = "allow"\n')
        self.seed("crates/widgets/Cargo.toml", MEMBER + '\n[lints.rust]\ndead_code = "allow"\n')
        self.seed("Cargo.lock", LOCK + '[[package]]\nname = "mockall"\nversion = "0.13.0"\n')
        self.assertEqual(self.findings("weakened-lint"),
                         [("Cargo.toml", 0, "clippy::missing_errors_doc = allow"),
                          ("crates/widgets/Cargo.toml", 0,
                           "[lints] is not exactly `workspace = true`")])
        self.assertEqual(self.findings("mocking-crate"), [("Cargo.lock", 0, "mockall")])

    def test_the_baseline_only_shrinks(self):
        rel = "crates/widgets/src/lib.rs"
        self.seed(rel, "// TODO one\n// FIXME two\n")
        status, out = self.run_main()
        self.assertEqual(status, 1)
        self.assertIn(f"new finding: placeholder-comment: {rel}: 2 (baseline 0)", out)
        self.assertEqual(self.run_main("--update")[0], 1, "--update never takes new findings")
        self.assertEqual(self.run_main("--accept")[0], 0)
        self.assertEqual(self.run_main()[0], 0)
        self.seed(rel, "// TODO one\n")
        status, out = self.run_main()
        self.assertEqual(status, 1)
        self.assertIn("fixed, lower the baseline with --update", out)
        self.assertEqual(self.run_main("--update")[0], 0)
        held = json.loads((self.root / "tools/anti-slop/baseline.json").read_text())
        self.assertEqual(held, {"placeholder-comment": {rel: 1}})


if __name__ == "__main__":
    unittest.main()
