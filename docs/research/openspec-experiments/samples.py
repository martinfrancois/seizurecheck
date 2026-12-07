"""Draws the two samples read by hand: 20 requirements of the main specs and 15 archived changes
that name a pull request.

Usage: python3 samples.py <repository> [<branch>]
"""

import random
import re
import subprocess
import sys

repo = sys.argv[1]
branch = sys.argv[2] if len(sys.argv) > 2 else "origin/main"


def git(*args):
    return subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True, check=True).stdout


specs = [p for p in git("ls-tree", "-r", "--name-only", branch, "openspec/specs").split() if p.endswith("spec.md")]
requirements = []
for path in specs:
    for m in re.finditer(r"^### Requirement: (.*)$", git("show", f"{branch}:{path}"), re.M):
        requirements.append((path.split("/")[2], m.group(1)))
random.seed(20261207)
for capability, name in random.sample(requirements, 20):
    print(f"requirement\t{capability}\t{name}")

changes = []
for line in git("ls-tree", "-d", branch, "openspec/changes/archive/").splitlines():
    folder = line.split("\t")[1].rsplit("/", 1)[1]
    log = git("log", branch, "--format=%h|%s", "--diff-filter=A", "--",
              f"openspec/changes/archive/{folder}/proposal.md").strip().splitlines()
    if log:
        commit, subject = log[-1].split("|", 1)
        m = re.search(r"\(#(\d+)\)$", subject)
        if m:
            changes.append((folder, commit, m.group(1)))
random.seed(20261207)
for folder, commit, number in random.sample(changes, 15):
    print(f"change\t{folder}\t{commit}\t#{number}")
