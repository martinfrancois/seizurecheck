#!/usr/bin/env python3
"""Tables of docs/research/a-flash-that-moves.md from the output of run.sh.

tally.py <output directory>   prints every verdict a method adds to today's, and the totals
tally.py --ranges             prints the ranges of the flashing footage for run.sh
tally.py --sweep <directory>  counts the verdicts of `run.sh sweep <directory>`
"""

import glob
import json
import pathlib
import re
import sys
import tomllib
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parents[3]
PINNED = ROOT / "docs/reference-set/real-footage-results.toml"
TRACE = ROOT / "crates/seizurecheck-core/tests/flash/trace-reference-results.tsv"
# The order of RULE_SETS in seizurecheck-core.
SETS = ["wcag-2-2-sc-2-3-1", "trace-2024", "iso-9241-391-2016", "itu-r-bt1702-3", "ofcom-2017", "nhk-jba-2020"]
FLASHING = ("Arm-", "DOD_", "Lightning", "tears_of_steel_720p")
METHODS = {
    "follow, as JP2007193192A": ["nhk"],
    "follow, by correlation": ["path"],
    "follow, and keep going": ["path+carry"],
    "region 96": ["region 96"],
    "region 192": ["region 192"],
    "region 288": ["region 288"],
    "region 384": ["region 384"],
    "follow or region 192": ["path", "region 192"],
    "follow or region 384": ["path", "region 384"],
    "link 0.4": ["link 0.4"],
    "link 0.5": ["link 0.5"],
    "link 0.6": ["link 0.6"],
}


def failures(peaks, methods):
    """Whether each rule set fails by the count of any of the methods."""
    result = [False] * 6
    for m in methods:
        peak = lambda kind, field: peaks.get(f"{m}/{kind}", [0] * 6)[field]
        red = [peak("red", f) for f in range(3)]
        trace = "trace" if f"{m}/trace" in peaks else "itu"
        found = [
            max(peak("itu", 1), red[1]) > 25,
            max(peak(trace, 2), red[2]) >= 25,
            max(peak("ofcom", 0), red[0]) > 25,
            max(peak("itu", 0), red[0]) > 25,
            max(peak("ofcom", 0), red[0]) > 25,
            max(peak("nhk", 0), red[0]) > 25,
        ]
        result = [a or b for a, b in zip(result, found)]
    return result


def read(directory, pattern):
    rows = {}
    for name in sorted(glob.glob(f"{directory}/{pattern}")):
        for line in open(name):
            row = json.loads(line)
            rows.setdefault(row["name"], []).append(row)
    return rows


def ranges():
    seconds = lambda t: int(t.split(":")[0]) * 60 + int(t.split(":")[1])
    for name in tomllib.loads(PINNED.read_text())["clips"]:
        if not name.startswith(FLASHING):
            continue
        cut = re.fullmatch(r"(\S+) from (\S+) to (\S+)", name)
        if cut is None:
            if name.startswith(("Arm-", "Lightningblackout")):
                print(f"{name}|{name}|0|9999|0")
            continue
        file, start, end = cut[1], seconds(cut[2]), seconds(cut[3])
        for number, at in enumerate(range(start, end, 18)):
            print(f"{file}|{name}|{at}|{min(at + 20, end)}|{number}")
            if at + 20 >= end:
                break


def sweep(out):
    """How many scenes of each kind fail by the count over the whole frame alone."""
    rows = {}
    for name in glob.glob(f"{out}/sweep-*.txt"):
        for line in open(name):
            rows[line.split(" |")[0]] = line
    counts, pairs, slow = defaultdict(lambda: [0] * 7), defaultdict(dict), []
    for line in rows.values():
        # The name can be longer than its column, the six verdicts cannot.
        head = line.split(" |")[0]
        name, verdicts = head[:-36].rstrip(), [head[-36:][i : i + 6].strip() for i in range(0, 36, 6)]
        kind = re.match(r"pan|steady|(flash|lit) over (black|pan)", name)[0]
        rate = float(re.search(r"([\d.]+)/s$", name)[1]) if "/s" in name else 0.0
        if kind == "pan":
            kind += " under 2.9 flashes a second" if rate < 2.9 else " from 2.9 flashes a second on"
        counts[kind][0] += 1
        for i, verdict in enumerate(verdicts):
            counts[kind][i + 1] += verdict.startswith("m")
        if kind.startswith("pan under") and any(v.startswith("m") for v in verdicts):
            slow.append(f"{name}: {' '.join(verdicts)}")
        if " over " in kind:
            pairs[name.split(" ", 3)[3]][kind] = verdicts
    print("kind, scenes, fail by the count alone under", ", ".join(SETS))
    for kind, (number, *found) in sorted(counts.items()):
        print(f"  {kind}: {number}, {found}")
    print("a flash that fails over black by the count alone, and over the pan by any count")
    for i, name in enumerate(SETS):
        flash = [v for v in pairs.values() if len(v) == 3 and v["flash over black"][i].startswith("m")]
        kept = sum(v["flash over pan"][i] != "p" for v in flash)
        steady = sum(v["lit over pan"][i].startswith("m") for v in pairs.values() if len(v) == 3)
        print(f"  {name}: {len(flash)}, {kept}. Steady over the pan: {steady} fail by the count alone")
    print("pans under 2.9 flashes a second that fail by the count alone", *slow, sep="\n  ")


def main():
    if sys.argv[1] == "--sweep":
        sweep(sys.argv[2])
        return
    if sys.argv[1] == "--ranges":
        ranges()
        return
    out = sys.argv[1]
    pinned = tomllib.loads(PINNED.read_text())["clips"]
    scenes, trace = read(out, "scenes-*.json"), read(out, "trace-*.json")
    footage = {**read(out, "harmless-*.json"), **read(out, "flashing-*.json")}
    recorded = [line.split("\t")[:3] for line in TRACE.read_text().splitlines() if line]
    print(f"{len(scenes)} scenes, {len(trace)} Trace videos, {len(footage)} pieces of footage")
    for label, methods in METHODS.items():
        # A method that LAB_SKIP left out has no output, and its line is left out.
        has = lambda rows: any(f"{m}/itu" in r["peaks"] for r in rows for m in methods)
        print(f"\n{label}")
        added = defaultdict(lambda: [[0, 0] for _ in SETS])
        for name, (row, *_) in scenes.items():
            for i, failed in enumerate(failures(row["peaks"], methods)):
                if row["today"][i] == "p":
                    added[name[0]][i][1] += 1
                    added[name[0]][i][0] += failed
        for group, counts in sorted(added.items()):
            print(f"  scenes {group}:", ", ".join(f"{s} {a} of {n}" for s, (a, n) in zip(SETS, counts)))
        if any(has(rows) for rows in trace.values()):
            new = [f"{s} {v}" for s, v, was in recorded if was == "pass" and failures(trace[v][0]["peaks"], methods)[SETS.index(s)]]
            print(f"  Trace, of {len(recorded)} verdicts: {len(new)} added", new)
        if any(has(rows) for rows in footage.values()):
            new = [
                f"{name} {s}"
                for name, rows in footage.items()
                for i, s in enumerate(SETS)
                if pinned[name][s]["verdict"] == "pass" and any(failures(r["peaks"], methods)[i] for r in rows)
            ]
            print(f"  footage, {len(footage)} pieces: {len(new)} added", new)
            # How near the count comes to the limit of the frame, and to the fields of WCAG and the Trace proposal.
            for s, kind, field, limit in (("itu-r-bt1702-3", "itu", 0, 25), ("wcag-2-2-sc-2-3-1", "itu", 1, 25), ("trace-2024", "trace", 2, 25)):
                near = [
                    (max(r["peaks"].get(f"{m}/{k}", [0] * 3)[field] for m in methods for k in (kind, "red")), name)
                    for name, rows in footage.items()
                    for r in rows
                    if pinned[name][s]["verdict"] == "pass"
                ]
                print(f"    largest where {s} passes: {max(near)[0]:.1f}% against {limit}%, {max(near)[1]}")
    print("\nEach scene: rule sets that fail today, and with link 0.5 (w t i r o n: WCAG, Trace, ISO, ITU-R, Ofcom, NHK/JBA)")
    letters = "wtiron"
    for name, (row, *_) in sorted(scenes.items()):
        today = "".join(c if t == "F" else "." for c, t in zip(letters, row["today"]))
        linked = "".join(c if f else "." for c, f in zip(letters, failures(row["peaks"], ["link 0.5"])))
        area = row["peaks"].get("link 0.5/itu", [0])[0]
        follow = row["peaks"].get("path/itu", [0])[0]
        print(f"  {name:50s} {today} {linked} area linked {area:5.1f}% followed {follow:5.1f}%")
    for name in sorted(glob.glob(f"{out}/full-*.json")):
        for line in open(name):
            row = json.loads(line)
            print(f"  pixel by pixel: {row['name']}", {k: v[:3] for k, v in row["peaks"].items() if k.startswith("link") and any(v[:3])})


main()
