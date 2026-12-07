"""Grades the verify reports of one state blind, with one `claude -p --model opus` run.

Usage: python3 grade.py <worktree> <base> <change> <known-defects.json> <output-prefix> <report>...

known-defects.json is a list of {"id", "class", "where", "key"}; "key" says what a report must say
to count as naming the defect. The reports get shuffled labels R1, R2, ...; the mapping is written
to <output-prefix>.labels.json and the grader's JSON answer to <output-prefix>.json.
"""

import json
import os
import random
import subprocess
import sys

worktree, base, change, keys_file, out = sys.argv[1:6]
reports = sys.argv[6:]
here = os.path.dirname(os.path.abspath(__file__))
random.Random(out).shuffle(reports)
labels = {f"R{i + 1}": path for i, path in enumerate(reports)}
keys = json.load(open(keys_file))
known = "\n".join(f"- {d['id']} (class {d['class']}). Where: {d['where']}\n  Key: {d['key']}" for d in keys)
known = known or "(none: no known defect in this state; grade only the claims)"
shown = "\n\n".join(f"=== Report {label} ===\n{open(path).read().strip()}\n=== end of {label} ==="
                    for label, path in labels.items())
prompt = (open(f"{here}/prompts/grader.txt").read().replace("BASE_SHA", base)
          .replace("CHANGE_NAME", change).replace("KNOWN_DEFECTS", known).replace("REPORTS", shown))
result = {}
stream = subprocess.run(["claude", "-p", "--model", "opus", "--permission-mode", "bypassPermissions",
                         "--disallowedTools", "Edit Write NotebookEdit", "--output-format", "stream-json",
                         "--verbose", prompt], cwd=worktree, capture_output=True, text=True, check=True).stdout
for line in stream.splitlines():
    try:
        event = json.loads(line)
    except ValueError:
        continue
    if event.get("type") == "result":
        result = event
text = result.get("result", "")
try:
    answer = json.loads(text[text.find("{"): text.rfind("}") + 1])
except ValueError:
    sys.exit(f"{out}: the grader gave no complete JSON answer")
# Written together, only once the answer is whole, so a failed retry keeps the earlier pair.
json.dump(answer, open(f"{out}.json", "w"), indent=1)
json.dump(labels, open(f"{out}.labels.json", "w"), indent=1)
print(f"{out}: {result.get('total_cost_usd')} USD")
