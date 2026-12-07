"""Counts the tool calls whose command names an `openspec` subcommand in agent session logs, the calls where OpenSpec reported a failure,
and the time from a failure to the next passing call in the same session.

Usage: python3 openspec_failures.py <claude-code-logs.txt> <codex-logs.txt>

Each argument is a file with one session log path per line: Claude Code's JSONL transcripts and
Codex's JSONL session files. A failure episode runs from the first failing call to the next call
whose output shows a pass; its repair time is capped at 10 minutes, so a session left idle does not
count as repair.
"""

import collections
import datetime
import json
import re
import statistics
import sys

SUBCOMMAND = r"(validate|archive|new|status|instructions|show|list|update|schema|init|change|spec)"
OPENSPEC = re.compile(r"(?:^|[\s;&|(/\"'])openspec(?:\.js)?\s+" + SUBCOMMAND + r"\b")
FAILED = re.compile(r"✗ |has issues|Totals: \d+ passed, [1-9]\d* failed|Validation errors|"
                    r"Aborted\. No files were changed|Archive cancelled|already exists\.|"
                    r"Unknown (artifact|change)|not found|Error: ")
PASSED = re.compile(r"Totals: \d+ passed, 0 failed|is valid|Archived|archived as|✓ ")
CAP_SECONDS = 600

calls = []
seen = set()


def seconds(stamp):
    try:
        return datetime.datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()
    except (AttributeError, ValueError):
        return None


def record(tool, session, call_id, command, output, when):
    if call_id in seen or not OPENSPEC.search(command or ""):
        return
    seen.add(call_id)
    output = output or ""
    calls.append({"tool": tool, "session": session, "when": when,
                  "failed": bool(FAILED.search(output)), "passed": bool(PASSED.search(output))})


def claude_code(path):
    pending = {}
    for line in open(path, errors="replace"):
        if '"tool_use"' not in line and '"tool_result"' not in line:
            continue
        try:
            event = json.loads(line)
        except ValueError:
            continue
        content = (event.get("message") or {}).get("content")
        for part in content if isinstance(content, list) else []:
            if not isinstance(part, dict):
                continue
            if part.get("type") == "tool_use" and part.get("name") == "Bash":
                pending[part.get("id")] = str((part.get("input") or {}).get("command", ""))
            elif part.get("type") == "tool_result" and part.get("tool_use_id") in pending:
                result = part.get("content")
                if isinstance(result, list):
                    result = " ".join(x.get("text", "") for x in result if isinstance(x, dict))
                record("Claude Code", path, part["tool_use_id"], pending.pop(part["tool_use_id"]),
                       str(result), seconds(event.get("timestamp", "")))


def codex(path):
    for line in open(path, errors="replace"):
        if '"CommandExecution"' not in line or "openspec" not in line:
            continue
        try:
            event = json.loads(line)
        except ValueError:
            continue
        payload = event.get("payload") or {}
        item = payload.get("item") or {}
        # Only a finished command carries its output.
        if payload.get("type") != "item_completed" or item.get("type") != "CommandExecution":
            continue
        command = item.get("command")
        command = command[-1] if isinstance(command, list) and command else str(command)
        record("Codex", path, item.get("id"), command, item.get("aggregated_output"),
               seconds(event.get("timestamp", "")))


for reader, listing in ((claude_code, sys.argv[1]), (codex, sys.argv[2])):
    for path in open(listing):
        reader(path.strip())

for tool in ("Claude Code", "Codex"):
    mine = [c for c in calls if c["tool"] == tool]
    by_session = collections.defaultdict(list)
    for c in mine:
        by_session[c["session"]].append(c)
    episodes, repairs = 0, []
    for session_calls in by_session.values():
        session_calls.sort(key=lambda c: c["when"] or 0)
        start = None
        for c in session_calls:
            if c["failed"] and start is None:
                start, episodes = c, episodes + 1
            elif not c["failed"] and start is not None and c["passed"]:
                if c["when"] and start["when"]:
                    repairs.append(c["when"] - start["when"])
                start = None
    capped = [min(CAP_SECONDS, r) for r in repairs]
    print(f"{tool}: {len(mine)} openspec calls, {sum(c['failed'] for c in mine)} failing, "
          f"{episodes} failure episodes")
    if repairs:
        print(f"  repair time: median {statistics.median(repairs):.0f} s, "
              f"90th percentile {sorted(repairs)[int(len(repairs) * 0.9)]:.0f} s, "
              f"total capped {sum(capped) / 3600:.1f} h")
