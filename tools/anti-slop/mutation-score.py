#!/usr/bin/env python3
"""Scores a cargo-mutants run against the floor (docs/ANTI-SLOP.md).

Usage: python3 -B tools/anti-slop/mutation-score.py <mutants.out> <cargo-mutants exit code>

The score is the share of viable mutants the tests catch, a timeout counting as caught (the
mutant changed behaviour). Fails when cargo-mutants failed for another reason than missed or
timed-out mutants (exit 2 or 3), on an empty or unreadable report, or under the floor. Lists the
missed mutants on stdout and in the job summary.
"""
import json
import os
from pathlib import Path
import sys

FLOOR = Path(__file__).with_name("mutation-floor")


def main(out, code):
    if code not in {0, 2, 3}:
        print(f"cargo-mutants failed with exit code {code}")
        return 1
    try:
        report = json.loads((Path(out) / "outcomes.json").read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        print(f"no readable report in {out}: {error}")
        return 1
    caught, timeout, missed = report["caught"], report["timeout"], report["missed"]
    viable = caught + timeout + missed
    if not viable:
        print("the report holds no viable mutant")
        return 1
    floor = float(next(line for line in FLOOR.read_text(encoding="utf-8").splitlines()
                       if line and not line.startswith("#")))
    score = 100 * (caught + timeout) / viable
    survivors = (Path(out) / "missed.txt")
    survivors = survivors.read_text(encoding="utf-8").splitlines() if survivors.exists() else []
    lines = [f"Mutation score {score:.2f} (floor {floor:g}): {caught} caught, {timeout} timed out, "
             f"{missed} missed, {report['unviable']} unviable.", ""]
    lines += [f"- missed: `{mutant}`" for mutant in survivors]
    print("\n".join(lines))
    if summary := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(summary, "a", encoding="utf-8") as stream:
            stream.write("\n".join(lines) + "\n")
    return 0 if score >= floor else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], int(sys.argv[2])))
