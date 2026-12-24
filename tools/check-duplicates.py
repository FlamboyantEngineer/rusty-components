#!/usr/bin/env python3
"""Lists the crates an application gets twice through rusty-components, on every platform and with
every feature, and fails on one that ALLOWED does not name. Also fails on an entry that is no
longer needed, so that the list only shrinks. The labs' own duplicates (winit's) are not counted:
applications do not ship them. Reads Cargo.lock, compiles nothing."""
from collections import defaultdict
import os
from pathlib import Path
import subprocess
import sys

# Each crate with the versions in the tree and who asks for them.
ALLOWED = {
    # epaint 0.38 wants skrifa 0.49, hayro 0.10 wants 0.50. The next egui should agree with hayro.
    # hayro 0.9 is no way out: it wants vello_cpu 0.3, which brings skrifa 0.44, and lacks fixes.
    "skrifa": {"0.49", "0.50"},
    "read-fonts": {"0.46", "0.47"},
    # png and hayro-syntax want 0.8, flate2 wants 0.9. Small.
    "miniz_oxide": {"0.8", "0.9"},
    # Derive macros on either side: build time only.
    "syn": {"2", "3"},
}


def compatible(version):
    """The part of a version that Cargo keeps apart: `1`, `0.9` or `0.0.3`."""
    parts = version.split("+")[0].split("-")[0].split(".")
    keep = next((i for i, part in enumerate(parts) if part != "0"), len(parts) - 1)
    return ".".join(parts[:keep + 1])


def main():
    tree = subprocess.run(
        ["cargo", "tree", "--locked", "-p", "rusty-components", "--all-features", "--target", "all",
         "--edges", "normal,build", "--prefix", "none", "--format", "{p}"],
        # Even a metadata query can write target/.rustc_info.json beside the reference checkout.
        env={**os.environ, "CARGO_CACHE_RUSTC_INFO": "0"},
        cwd=Path(__file__).resolve().parents[1], check=True, stdout=subprocess.PIPE, text=True).stdout
    versions = defaultdict(set)
    for line in tree.splitlines():
        name, version = line.split()[:2]
        versions[name].add(compatible(version.removeprefix("v")))
    twice = {name: found for name, found in versions.items() if len(found) > 1}
    if not versions:
        print("cargo tree listed no crates")
        return 1
    failed = False
    for name, found in sorted(twice.items()):
        new = found - ALLOWED.get(name, set())
        failed |= bool(new)
        print(f"{name}: {', '.join(sorted(found))}{'  NEW' if new else ''}")
    for name in sorted(ALLOWED):
        if gone := ALLOWED[name] - twice.get(name, set()):
            failed = True
            print(f"{name}: {', '.join(sorted(gone))} is no longer a duplicate, take it off the list")
    if failed:
        print("See `cargo tree -i <crate>@<version>`: agree on one version, or add it to ALLOWED in "
              "tools/check-duplicates.py with the reason.")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
