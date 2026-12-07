"""Lines added per area in the commits that archive an OpenSpec change.

Usage: python3 lines_by_area.py <repository> [<branch>]
"""

import collections
import re
import statistics
import subprocess
import sys

repo = sys.argv[1]
branch = sys.argv[2] if len(sys.argv) > 2 else "origin/main"
# Without --no-renames, a change moved into the archive shows as a rename in braces and is missed.
log = subprocess.run(["git", "-C", repo, "log", branch, "--numstat", "--no-renames", "--format=@@%h"],
                     capture_output=True, text=True, check=True).stdout


def area(path):
    if path.startswith("openspec/changes/archive/"):
        return "archive"
    if path.startswith("openspec/specs/"):
        return "specs"
    if path.startswith("openspec/"):
        return "openspec other"
    if path.startswith("docs/adr/"):
        return "adr"
    if re.search(r"(^|/)tests?/|_test\.rs$|/tests\.rs$|/fixtures/", path):
        return "tests"
    if path.endswith(".rs"):
        return "rust outside tests"
    if path.startswith("docs/") or path.endswith(".md"):
        return "docs"
    return "other"


commits = []
for line in log.splitlines():
    if line.startswith("@@"):
        commits.append(collections.Counter())
        continue
    parts = line.split("\t")
    if len(parts) == 3 and commits:
        commits[-1][area(parts[2])] += 0 if parts[0] == "-" else int(parts[0])

changes = [c for c in commits if c["archive"] > 0]
print(f"commits that add archive lines: {len(changes)} of {len(commits)}")
for name in ("archive", "specs", "rust outside tests", "tests", "adr"):
    print(f"median lines added, {name}: {statistics.median(c[name] for c in changes)}")
share = statistics.median((c["archive"] + c["specs"]) / max(1, sum(c.values())) for c in changes)
print(f"median share of added lines that is OpenSpec: {share:.0%}")
