#!/usr/bin/env bash
# Runs OpenSpec's verify workflow once on a prepared state with `claude -p` and keeps the stream,
# the final report and the cost.
#
# usage: run_verify.sh <worktree> <base> <change> <author|independent> <model> <output-prefix>
# OPENSPEC_DIST must name the dist/ folder of an installed @fission-ai/openspec 2.3.0; the
# workflow's text is read from it, so this script carries no copy of it. `openspec` must be on PATH.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
worktree=$1 base=$2 change=$3 arm=$4 model=$5 out=$6
instructions=$(node -e '
  import(process.argv[1] + "/core/templates/workflows/verify-change.js")
    .then((m) => process.stdout.write(m.getVerifyChangeSkillTemplate().instructions));
' "$OPENSPEC_DIST")
prompt=$(python3 - "$here/prompts" "$arm" "$change" "$base" "$instructions" \
  "$(git -C "$worktree" log --format='%h %s%n%n%b' "$base..HEAD")" <<'PY'
import sys
prompts, arm, change, base, instructions, log = sys.argv[1:7]
head = open(f"{prompts}/{arm}.txt").read().replace("GIT_LOG", log.strip())
common = open(f"{prompts}/common.txt").read().replace("CHANGE_NAME", change).replace("BASE_SHA", base)
print(head + common + instructions)
PY
)
(cd "$worktree" && claude -p --model "$model" --permission-mode bypassPermissions \
  --disallowedTools "Edit Write NotebookEdit" --output-format stream-json --verbose "$prompt") > "$out.jsonl"
python3 - "$out.jsonl" > "$out.report.md" <<'PY'
import json, sys
result = {}
for line in open(sys.argv[1], errors="replace"):
    try:
        event = json.loads(line)
    except ValueError:
        continue
    if event.get("type") == "result":
        result = event
print(result.get("result", "NO RESULT"))
PY
