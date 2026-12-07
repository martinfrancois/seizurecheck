#!/usr/bin/env bash
# The terminal session of the README's demo: `session.sh DIR` runs it in DIR, which holds copies of
# docs/demo/intro.mp4 and teaser.mp4, with seizurecheck on PATH. Each run writes its HTML report
# into DIR. record.sh records the session. DEMO_TYPING and DEMO_PAUSE set the seconds between
# typed characters and after each command; record.sh sets both to 0 to compare the text with
# demo.txt.
set -euo pipefail

typing="${DEMO_TYPING:-0.05}"
pause="${DEMO_PAUSE:-2.5}"
cd "$1"

# Shows a prompt and the command as if typed, then runs it and stops the session unless it ends
# with the exit code `expected`, so a clip that fails to decode can't end up in the recording.
run() {
  local expected="$1" command="$2" i status=0
  printf '$ '
  for ((i = 0; i < ${#command}; i++)); do
    printf '%s' "${command:i:1}"
    if [ "$typing" != 0 ]; then sleep "$typing"; fi
  done
  printf '\n'
  bash -c "$command" || status=$?
  if [ "$status" != "$expected" ]; then
    echo "session.sh: $command ended with exit code $status, not $expected" >&2
    exit 1
  fi
  if [ "$pause" != 0 ]; then sleep "$pause"; fi
}

# intro.mp4 passes every rule set and teaser.mp4 fails them, so their exit codes are 0 and 1.
run 0 "seizurecheck intro.mp4"
run 1 "seizurecheck teaser.mp4"
