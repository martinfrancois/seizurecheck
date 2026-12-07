"""Counts what the verify test measured, from the files run_verify.sh and grade.py wrote.

Usage: python3 summarise.py <output-directory>

Run names are <state>-<arm>-<model>; the grades are <state>.json with <state>.labels.json, and
<state>.kind holds "defect" or "control" and <state>.classes the class of each known defect as JSON.
"""

import collections
import glob
import json
import os
import statistics
import sys

out = sys.argv[1]
cost = collections.defaultdict(list)
for path in glob.glob(f"{out}/*-*-*.jsonl"):
    arm = os.path.basename(path)[:-6].split("-", 1)[1]
    for line in open(path, errors="replace"):
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if event.get("type") == "result":
            cost[arm].append((event["total_cost_usd"], event["duration_ms"] / 1000))
for arm, runs in sorted(cost.items()):
    print(f"{arm}: {len(runs)} runs, mean {statistics.mean(c for c, _ in runs):.3f} USD, "
          f"mean {statistics.mean(s for _, s in runs):.0f} s")

found = collections.defaultdict(collections.Counter)
claims = collections.defaultdict(collections.Counter)
for path in glob.glob(f"{out}/*.labels.json"):
    state = os.path.basename(path)[: -len(".labels.json")]
    labels = json.load(open(path))
    grades = json.load(open(f"{out}/{state}.json"))
    kind = open(f"{out}/{state}.kind").read().strip()
    classes = json.load(open(f"{out}/{state}.classes"))
    # A known defect left in a control (a finding the review declined) is not counted again.
    for k in grades.get("known", []) if kind == "defect" else []:
        arm = os.path.basename(labels[k["report"]]).split("-", 1)[1].removesuffix(".report.md")
        found[arm][(classes.get(k["defect"], "?"), k["grade"])] += 1
    for c in grades.get("claims", []):
        arm = os.path.basename(labels[c["report"]]).split("-", 1)[1].removesuffix(".report.md")
        claims[(arm, kind)][(c.get("level", "other"), c["grade"])] += 1
for arm, counts in sorted(found.items()):
    print(arm, "known defects:", {f"{c} {g}": n for (c, g), n in sorted(counts.items())})
for (arm, kind), counts in sorted(claims.items()):
    print(arm, kind, "other claims:", {f"{l} {g}": n for (l, g), n in sorted(counts.items())})
