"""How much of each MODIFIED requirement in the archived OpenSpec changes is an unchanged copy.

For every commit on a branch that adds an archived change, each requirement under
`## MODIFIED Requirements` in the change's spec deltas is compared, non-blank line by non-blank
line, with the same requirement in `openspec/specs/` of the commit's parent.

Usage: python3 modified_copies.py <repository> [<branch>]
"""

import difflib
import re
import subprocess
import sys

repo = sys.argv[1]
branch = sys.argv[2] if len(sys.argv) > 2 else "origin/main"


def git(*args, missing_ok=False):
    """Runs git; with missing_ok, a path the commit does not hold gives an empty text."""
    run = subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True)
    if run.returncode and not (missing_ok and "exist" in run.stderr):
        run.check_returncode()
    return run.stdout


def blocks(text, section=None):
    """Requirement name -> its non-blank lines, optionally only within one `## ...` section."""
    found, name, current, inside = {}, None, [], section is None
    for line in text.splitlines():
        if line.startswith("## "):
            if name:
                found[name] = current
            name, current = None, []
            inside = section is None or line.strip().startswith(section)
            continue
        if not inside:
            continue
        m = re.match(r"### Requirement:\s*(.+?)\s*$", line)
        if m:
            if name:
                found[name] = current
            name, current = m.group(1), []
        elif name and line.strip():
            current.append(line.rstrip())
    if name:
        found[name] = current
    return found


total = unchanged = requirements = 0
for commit in git("rev-list", branch).split():
    added = git("diff-tree", "--root", "--no-commit-id", "--name-only", "--diff-filter=A", "-r", commit,
                "--", "openspec/changes/archive").split()
    for path in added:
        m = re.match(r"openspec/changes/archive/[^/]+/specs/(.+)/spec\.md$", path)
        if not m:
            continue
        delta = blocks(git("show", f"{commit}:{path}"), "## MODIFIED")
        before = blocks(git("show", f"{commit}^:openspec/specs/{m.group(1)}/spec.md", missing_ok=True))
        for name, lines in delta.items():
            requirements += 1
            total += len(lines)
            old = before.get(name, [])
            matcher = difflib.SequenceMatcher(a=old, b=lines, autojunk=False)
            unchanged += sum(size for _, _, size in matcher.get_matching_blocks())

print(f"MODIFIED requirements: {requirements}")
print(f"non-blank lines: {total}, unchanged copies: {unchanged} ({unchanged / max(total, 1):.0%})")
