#!/usr/bin/env bash
# The terminal session of the README's demo: `session.sh DIR` runs it in DIR, which holds the clips
# of `cargo xtask demo-clips`, with seizurecheck on PATH. record.sh records it. DEMO_TYPING and DEMO_PAUSE set the
# seconds between typed characters and after each command; record.sh sets both to 0 to compare the
# text with demo.txt.
set -euo pipefail

typing="${DEMO_TYPING:-0.05}"
pause="${DEMO_PAUSE:-2.5}"
cd "$1"

# Shows a prompt and the command as if typed, then runs it.
run() {
  local command="$1" i
  printf '$ '
  for ((i = 0; i < ${#command}; i++)); do
    printf '%s' "${command:i:1}"
    if [ "$typing" != 0 ]; then sleep "$typing"; fi
  done
  printf '\n'
  bash -c "$command"
  if [ "$pause" != 0 ]; then sleep "$pause"; fi
}

run "# slow.apng: half the picture, then a red square, change once a second"
run "seizurecheck slow.apng | grep 'analysis version'"
run "# fast.apng: the same picture, changing 12.5 times a second"
run "seizurecheck fast.apng | grep 'analysis version'"
run "seizurecheck --standard ofcom-annex-1 fast.apng | head -n 4"
