#!/usr/bin/env python3
"""Anti-slop ratchet: checks that code claims no more than it proves (docs/ANTI-SLOP.md).

The source rules, read from the files without compiling: tests that assert nothing, tests that
sleep or never run, placeholder comments, commented-out code, module-wide lint suppressions, requirement ids
that no spec defines or no test names, mocking crates and weakened lint tables. Clippy's own lints
are denied by `python3 tools/clean-build.py lint`. The baseline (tools/anti-slop/baseline.json)
counts the findings by rule and file.

A finding that the baseline does not hold fails, and so does a count that went down without the
baseline following it (`--update`), so the baseline only shrinks. Fix a finding; do not hold it.
Where a rule is wrong for one line, say why on it or on the line before it:
`// anti-slop: allow(<rule>) -- <the reason>`.

Usage:
  python3 -B tools/anti-slop/check.py                 check
  ... --update                                        lower the baseline to the fixed counts
  ... --accept                                        take the current counts (moved code)
  ... --list RULE                                     print the findings of one rule
"""
import ast
from collections import Counter, defaultdict
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).absolute().parents[2]
BASELINE = ROOT / "tools" / "anti-slop" / "baseline.json"
SOURCES = ("crates", "labs")
SKIP = {".rc-build", "target", "node_modules", "dist"}

# The lints the workspace turns off. Turning another off weakens a gate: change this list only
# with the reviewer's agreement, in the same pull request.
WORKSPACE_ALLOWED = {
    "clippy": {"module_name_repetitions", "must_use_candidate", "cast_precision_loss",
               "cast_possible_truncation", "cast_sign_loss", "too_many_lines",
               "struct_excessive_bools"},
    "rust": set(),
}

# The lints the workspace table turns on. One taken out, or turned down, weakens a gate as an
# `allow` does. A lint new in the table joins this list.
REQUIRED_LINTS = {
    "rust": {
        "meta_variable_misuse", "missing_docs", "redundant_lifetimes",
        "single_use_lifetimes", "trivial_casts", "trivial_numeric_casts",
        "unit_bindings", "unsafe_code", "unused_import_braces", "unused_lifetimes",
        "unused_macro_rules"},
    "clippy": {
        "all", "allow_attributes", "allow_attributes_without_reason",
        "as_pointer_underscore", "as_underscore", "assertions_on_result_states",
        "cfg_not_test", "cognitive_complexity", "collection_is_never_read",
        "create_dir", "dbg_macro", "debug_assert_with_mut_call",
        "disallowed_script_idents", "doc_include_without_cfg", "empty_drop",
        "empty_enum_variants_with_brackets", "error_impl_error", "exit",
        "fallible_impl_from", "filetype_is_file", "float_cmp_const",
        "fn_to_numeric_cast_any", "format_push_string", "get_unwrap", "infinite_loop",
        "iter_over_hash_type", "large_include_file", "let_underscore_must_use",
        "literal_string_with_formatting_args", "lossy_float_literal", "map_err_ignore",
        "mem_forget", "missing_assert_message", "mixed_read_write_in_expression",
        "needless_collect", "needless_pass_by_ref_mut", "non_zero_suggestions",
        "path_buf_push_overwrite", "pathbuf_init_then_push", "pedantic",
        "precedence_bits", "print_stderr", "print_stdout", "rc_mutex",
        "read_zero_byte_vec", "redundant_clone", "redundant_test_prefix",
        "rest_pat_in_fully_bound_structs", "same_name_method", "str_to_string",
        "string_lit_chars_any", "suspicious_operation_groupings", "todo",
        "trait_duplication_in_bounds", "trivial_regex", "try_err",
        "undocumented_unsafe_blocks", "unimplemented", "unnecessary_safety_comment",
        "unnecessary_safety_doc", "unnecessary_self_imports",
        "unnecessary_struct_initialization", "unneeded_field_pattern",
        "unused_result_ok", "unwrap_in_result", "use_debug", "verbose_file_reads",
        "wildcard_enum_match_arm"},
}
# The lints the `--lib` stages of tools/clean-build.py deny (its `NO_PANICS`).
REQUIRED_NO_PANICS = {"expect_used", "indexing_slicing", "panic", "panic_in_result_fn",
                      "string_slice", "unwrap_used"}

# Crates that replace the code under test with a stand-in. Pass a real host, clock or storage
# through the widget's own seam instead.
MOCKING_CRATES = {"mockall", "mockall_double", "mockito", "mocktopus", "faux", "double",
                  "mock-it", "mockiato", "unimock", "httpmock", "wiremock", "mry", "mock_instant",
                  "simulacrum", "pseudo", "galvanic-mock", "fake-clock"}

SLOP_COMMENT = re.compile(
    r"\b(TODO|FIXME|XXX|HACK|for now|in a real|real implementation|simplified version|"
    r"placeholder implementation|not (?:yet )?implemented|stub(?:bed)? out|dummy implementation|"
    r"workaround for now|quick fix|temporary fix|should work|hopefully|for simplicity)\b",
    re.IGNORECASE)
# A `//` comment line that is a statement, an item or a closing brace, not prose.
COMMENTED_CODE = re.compile(
    r"^(?:let (?:mut )?\w+.*=.*;|(?:pub(?:\(\w+\))? )?(?:fn|struct|enum|impl|use|mod) \S.*[;{]|"
    r"[\w.:]+\(.*\);|\w+(?:\.\w+)* [+\-*/]?= .*;|\}|\};|return\b.*;|if .* \{|for .* in .* \{|"
    r"#\[\w.*\])$")
ASSERTS = re.compile(
    r"\bassert\w*!|\bpanic!|\bunreachable!|\.get_by_\w+\(|\.get_all_by_\w+\(|\.unwrap\(\)|"
    r"\.expect\(|\.unwrap_err\(\)|\.expect_err\(|\b(?:assert|expect|check)_\w+\(")
EXEMPT = re.compile(r"anti-slop: allow\(([\w-]+(?:\s*,\s*[\w-]+)*)\)\s*--\s*\S")
ID = re.compile(r"\bRC-[A-Z0-9]+(?:-[A-Z0-9]+)*-\d+(?:\.\d+)?")
# An id and the shorthand after it: `RC-MENU-3.1, 3.2`, `RC-TREE-1.1 to 1.4`.
ID_LIST = re.compile(r"\b(RC-[A-Z0-9]+(?:-[A-Z0-9]+)*)-(\d+(?:\.\d+)?)"
                     r"((?:(?:,|,? and|,? or| to) \d+\.\d+\b)*)")
# A range whose end repeats the area: `RC-TREE-1.1 to RC-TREE-1.4`.
SPELLED_RANGE = re.compile(r"\b(RC-[A-Z0-9]+(?:-[A-Z0-9]+)*)-(\d+\.\d+) to \1-(\d+\.\d+)\b")


def rust_files():
    for top in SOURCES:
        for path in sorted((ROOT / top).rglob("*.rs")):
            if not SKIP.intersection(path.relative_to(ROOT).parts):
                yield path


# What starts a comment, a string (plain, byte or raw) or a character literal. A letter before the
# quote belongs to it only where a name does not end there.
TOKEN = re.compile(r"""//|/\*|'|(?<!\w)(?:b?r(?P<hashes>#*)|b)"|\"""")
STRING_REST = re.compile(r'(?:[^"\\]|\\.)*"?', re.DOTALL)
CHARACTER = re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'")
COMMENT_EDGE = re.compile(r"/\*|\*/")
VISIBLE = re.compile(r"[^\n]")


def lex(text):
    """The text with every string, character literal and comment blanked to spaces (newlines
    kept, so offsets and line numbers still match), and the comments as (line, text)."""
    out, comments = [], []
    done, line = 0, 1  # what `out` covers, and the line there
    at = 0
    while m := TOKEN.search(text, at):
        start, token = m.start(), m.group()
        if token == "//":
            end = text.find("\n", start)
        elif token == "/*":
            depth, end = 1, m.end()
            while depth and (edge := COMMENT_EDGE.search(text, end)):
                depth, end = depth + (1 if edge.group() == "/*" else -1), edge.end()
            end = -1 if depth else end
        elif token == "'":
            character = CHARACTER.match(text, start)
            if not character:  # a lifetime or label
                at = start + 1
                continue
            end = character.end()
        elif m.group("hashes") is not None:
            close = '"' + m.group("hashes")
            end = text.find(close, m.end())
            end = end if end < 0 else end + len(close)
        else:
            end = STRING_REST.match(text, m.end()).end()
        end = len(text) if end < 0 else end
        line += text.count("\n", done, start)
        if token in ("//", "/*"):
            comments.extend(enumerate(text[start:end].split("\n"), line))
        line += text.count("\n", start, end)
        out += text[done:start], VISIBLE.sub(" ", text[start:end])
        at = done = end
    return "".join(out) + text[done:], comments


def block_end(code, start):
    """The offset after the brace that closes the one before `start`."""
    depth, j = 1, start
    while j < len(code) and depth:
        if code[j] == "{":
            depth += 1
        elif code[j] == "}":
            depth -= 1
        j += 1
    return j


def exempt_lines(comments):
    """Rules exempted by line: an exemption covers its own line and the next code line."""
    found = defaultdict(set)
    for line, text in comments:
        m = EXEMPT.search(text)
        if m:
            for rule in re.split(r"\s*,\s*", m.group(1)):
                found[rule].update({line, line + 1, line + 2})
    return found


TEST_FN = re.compile(r"#\[(?:test|tokio::test|kittest::\w+)\]\s*((?:#\[[^\]]*\]\s*)*)"
                     r"(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)[^{;]*\{")


IGNORED = re.compile(r"#\[\s*(?:cfg_attr\s*\([^\]]*?\b)?ignore\b")
# A suppression over a whole module: inside it, also behind a `cfg_attr`, or on its `mod`.
MODULE_SUPPRESSION = re.compile(r"#!\[\s*(?:cfg_attr\s*\([^\]]*?\b)?(allow|expect)\s*\(")
SUPPRESSED_MODULE = re.compile(
    r"#\[\s*(?:cfg_attr\s*\([^\]]*?\b)?(allow|expect)\s*\([^\]]*\]\s*(?:#\[[^\]]*\]\s*)*"
    r"(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)")


def is_test_path(rel):
    return "tests" in Path(rel).parts or rel.endswith("_tests.rs") or rel.endswith("/tests.rs")


def test_regions(code):
    """Offsets of `#[cfg(test)]` and `#[cfg(all(test, ...))]` modules, where test-only rules also
    apply."""
    for m in re.finditer(r"#\[cfg\((?:test|all\(\s*test\s*,[^\]]*\))\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{", code):
        yield m.start(), block_end(code, m.end())


def scan_sources():
    findings = defaultdict(list)  # rule -> [(file, line, text)]
    tests_name = set()
    for path in rust_files():
        rel = path.relative_to(ROOT).as_posix()
        text = path.read_text(encoding="utf-8")
        code, comments = lex(text)
        exempt = exempt_lines(comments)
        line_of = lambda offset: code.count("\n", 0, offset) + 1  # noqa: E731

        def add(rule, line, what):
            if line not in exempt.get(rule, ()):
                findings[rule].append((rel, line, what))

        regions = list(test_regions(code))
        in_tests = lambda off: is_test_path(rel) or any(a <= off < b for a, b in regions)  # noqa: E731

        for m in TEST_FN.finditer(code):
            body = code[m.end():block_end(code, m.end())]
            if "should_panic" not in m.group(1) and not ASSERTS.search(body):
                add("test-without-assertion", line_of(m.start()), f"fn {m.group(2)}")
        for m in re.finditer(r"\bthread::sleep\b|\bsleep\(", code):
            if in_tests(m.start()):
                add("sleep-in-test", line_of(m.start()), "waits on the clock")
        for m in IGNORED.finditer(code):
            add("ignored-test", line_of(m.start()), "never runs")
        for m in MODULE_SUPPRESSION.finditer(code):
            add("module-wide-suppression", line_of(m.start()), f"#![{m.group(1)}(...)]")
        for m in SUPPRESSED_MODULE.finditer(code):
            if not in_tests(m.start()) and not re.search(r"\bcfg\([^\]]*\btest\b", m.group()):
                add("module-wide-suppression", line_of(m.start()),
                    f"#[{m.group(1)}(...)] mod {m.group(2)}")

        for line, comment in comments:
            body = comment.lstrip("/!* ").strip()
            if comment.lstrip().startswith(("///", "//!")) or EXEMPT.search(comment):
                is_code = False
            else:
                is_code = bool(COMMENTED_CODE.match(body))
            if is_code:
                add("commented-out-code", line, body[:80])
            m = SLOP_COMMENT.search(comment)
            if m:
                add("placeholder-comment", line, m.group(1))

        for line_no, line in enumerate(text.split("\n"), 1):
            for rid in spelled_ids(line):
                findings["_ids"].append((rel, line_no, rid))
        # Only what stands in tests names a requirement: a comment on library code tests nothing.
        named_in = [text] if is_test_path(rel) else [text[a:b] for a, b in regions]
        for part in named_in:
            tests_name.update(spelled_ids(part))
            tests_name.update(fn_ids(part))
    return findings, tests_name


def spelled_ids(text):
    """Requirement ids a text spells, with the shorthand after one: `RC-MENU-3.1, 3.2` names 3.1
    and 3.2 of RC-MENU, and `RC-TREE-1.1 to 1.4` (or `to RC-TREE-1.4`) every requirement from 1.1
    to 1.4."""
    text = SPELLED_RANGE.sub(r"\1-\2 to \3", text)
    for m in ID_LIST.finditer(text):
        area, previous = m.group(1), m.group(2)
        yield f"{area}-{previous}"
        for joint, number in re.findall(r"(,|and|or|to) (\d+\.\d+)", m.group(3)):
            group, last = number.split(".")
            start = previous.split(".")
            if joint == "to" and len(start) == 2 and start[0] == group:
                for k in range(int(start[1]) + 1, int(last) + 1):
                    yield f"{area}-{group}.{k}"
            else:
                yield f"{area}-{number}"
            previous = number


def fn_ids(text):
    """Requirement ids that test names spell: `rc_chat_1_10_...` for RC-CHAT-1.10, and
    `rc_pdf_viewer_3_1_3_7_...` for RC-PDF-VIEWER-3.1 and 3.7, the numbers read in pairs."""
    for m in re.finditer(r"\bfn (rc_[a-z0-9_]+?)((?:_\d+)+)(?:_[a-z]|\b)", text):
        area = m.group(1).upper().replace("_", "-")
        numbers = m.group(2).strip("_").split("_")
        if len(numbers) % 2:
            continue
        for group, item in zip(numbers[::2], numbers[1::2]):
            yield f"{area}-{group}.{item}"


def spec_ids():
    """Requirement ids by spec file: `## RC-AREA-n Title` groups, `- **n.m**` requirements,
    `**n.m** to **n.k**` ranges."""
    groups, requirements = {}, {}
    for path in sorted((ROOT / "specs").glob("*.md")):
        rel = path.relative_to(ROOT).as_posix()
        area = None
        for line in path.read_text(encoding="utf-8").split("\n"):
            m = re.match(r"#+\s+(RC-[A-Z0-9-]+?)-(\d+)\b", line)
            if m:
                area, group = m.group(1), m.group(2)
                groups[f"{area}-{group}"] = rel
                continue
            m = re.match(r"\s*[-*]\s+\*\*(\d+)\.(\d+)\*\*(?:\s+to\s+\*\*\1\.(\d+)\*\*)?", line)
            if m and area:
                last = int(m.group(3) or m.group(2))
                for k in range(int(m.group(2)), last + 1):
                    requirements[f"{area}-{m.group(1)}.{k}"] = rel
    return groups, requirements


def check_ids(findings, tests_name):
    groups, requirements = spec_ids()
    for rel, line, rid in findings.pop("_ids", []):
        if rid not in groups and rid not in requirements:
            findings["unknown-requirement-id"].append((rel, line, rid))
    for rid, rel in requirements.items():
        # The id of its group names no requirement: a test says which of them it proves.
        if rid not in tests_name:
            findings["requirement-without-test"].append((rel, 0, rid))


def no_panics():
    """The names in the wrapper's `NO_PANICS`, read without running it."""
    tree = ast.parse((ROOT / "tools" / "clean-build.py").read_text(encoding="utf-8"))
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(
                isinstance(target, ast.Name) and target.id == "NO_PANICS" for target in node.targets):
            return set(ast.literal_eval(node.value))
    return set()


def check_manifests(findings):
    root = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    manifests = [ROOT / "Cargo.toml", *(ROOT / member / "Cargo.toml"
                                        for member in root["workspace"]["members"])]
    lints = root.get("workspace", {}).get("lints", {})
    level_of = lambda level: level.get("level") if isinstance(level, dict) else level  # noqa: E731
    for tool, required in REQUIRED_LINTS.items():
        for lint in sorted(required):
            level = level_of(lints.get(tool, {}).get(lint))
            if level not in ("warn", "deny", "forbid"):
                findings["weakened-lint"].append(
                    ("Cargo.toml", 0, f"{tool}::{lint} = {level or 'missing'}"))
    for lint in sorted(REQUIRED_NO_PANICS - no_panics()):
        findings["weakened-lint"].append(
            ("tools/clean-build.py", 0, f"NO_PANICS lacks clippy::{lint}"))
    for tool, table in lints.items():
        for lint, level in table.items():
            level = level_of(level)
            if lint in REQUIRED_LINTS.get(tool, set()):
                continue  # said above
            if level == "allow" and lint not in WORKSPACE_ALLOWED.get(tool, set()):
                findings["weakened-lint"].append(("Cargo.toml", 0, f"{tool}::{lint} = allow"))
    for path in manifests[1:]:
        rel = path.relative_to(ROOT).as_posix()
        member = tomllib.loads(path.read_text(encoding="utf-8"))
        if member.get("lints") != {"workspace": True}:
            findings["weakened-lint"].append((rel, 0, "[lints] is not exactly `workspace = true`"))
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    for package in lock.get("package", []):
        if package["name"] in MOCKING_CRATES:
            findings["mocking-crate"].append(("Cargo.lock", 0, package["name"]))


def counts(findings):
    return {rule: dict(sorted(Counter(f for f, _, _ in items).items()))
            for rule, items in sorted(findings.items()) if items}


def compare(current, baseline, rules):
    new, stale = [], []
    for rule in sorted(rules):
        now, held = current.get(rule, {}), baseline.get(rule, {})
        for file in sorted(set(now) | set(held)):
            a, b = now.get(file, 0), held.get(file, 0)
            if a > b:
                new.append((rule, file, f"{rule}: {file}: {a} (baseline {b})"))
            elif a < b:
                stale.append(f"{rule}: {file}: {a} (baseline {b})")
    return new, stale


def report_new(new, findings):
    """Each file and rule over its count, with every finding of that rule in the file."""
    for rule, file, summary in new:
        print(f"new finding: {summary}")
        for path, line, what in sorted(f for f in findings[rule] if f[0] == file):
            where = f"{path}:{line}" if line else path
            print(f"    {where}: {what}")


def main(args):
    update, accept = "--update" in args, "--accept" in args
    listing = args[args.index("--list") + 1] if "--list" in args else None

    findings, tests_name = scan_sources()
    check_ids(findings, tests_name)
    check_manifests(findings)
    rules = {"test-without-assertion", "ignored-test", "sleep-in-test", "module-wide-suppression",
             "commented-out-code", "placeholder-comment", "unknown-requirement-id",
             "requirement-without-test", "weakened-lint", "mocking-crate"}
    if listing:
        for file, line, what in sorted(findings.get(listing, [])):
            print(f"{file}:{line}: {what}" if line else f"{file}: {what}")
        return 0

    current = counts(findings)
    baseline = json.loads(BASELINE.read_text(encoding="utf-8")) if BASELINE.exists() else {}
    new, stale = compare(current, baseline, rules)
    total = sum(sum(v.values()) for k, v in current.items() if k in rules)
    print(f"anti-slop: {total} findings in {len(rules)} rules, "
          f"{len(new)} files over the baseline, {len(stale)} under it")
    if update or accept:
        # --update only lowers counts; --accept takes the current ones (code that moved between
        # files, or a lint newly held), which review reads in the diff.
        merged = {rule: files for rule, files in baseline.items() if rule not in rules}
        for rule in rules:
            now, held = current.get(rule, {}), baseline.get(rule, {})
            kept = now if accept else {f: min(n, held[f]) for f, n in now.items() if f in held}
            if kept := {f: n for f, n in sorted(kept.items()) if n}:
                merged[rule] = kept
        BASELINE.write_text(json.dumps(dict(sorted(merged.items())), indent=1) + "\n",
                            encoding="utf-8")
        print(f"anti-slop: wrote {BASELINE.relative_to(ROOT)}")
        if update and new:
            report_new(new, findings)
            return 1
        return 0
    report_new(new, findings)
    for line in stale:
        print(f"fixed, lower the baseline with --update: {line}")
    if new:
        print("anti-slop: fix the new findings (docs/ANTI-SLOP.md); `--list <rule>` shows them")
    return 1 if new or stale else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
