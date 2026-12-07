#!/usr/bin/env bash
# One run of the skills trial: an agent plans and archives one OpenSpec change in a scratch
# worktree, told either to use the generated skills (arm S) or to follow the repository's docs
# (arm D; remove .agents/skills/openspec* and .claude/skills/openspec* from its worktree first).
#
# usage: run_trial.sh <worktree> <S|D> <t1|t2|t3> <output-prefix>
# `openspec` 2.3.0 must be on PATH inside the worktree.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
worktree=$1 arm=$2 task=$3 out=$4
prompt="$(python3 -c '
import sys
common, task, arm = (open(p).read() for p in sys.argv[1:4])
print(common.replace("TASK_TEXT", task.strip()) + "\n" + arm)
' "$here/prompts/common.txt" "$here/prompts/$task.txt" "$here/prompts/$arm.txt")"
(cd "$worktree" && timeout 1800 claude -p --model haiku --permission-mode bypassPermissions \
  --output-format stream-json --verbose "$prompt") > "$out.jsonl"
