#!/usr/bin/env bash
# A terminal session of the README's demo: `session.sh DIR CLIP CODE` runs `seizurecheck CLIP` in
# DIR, which holds copies of docs/demo/intro.mp4 and teaser.mp4, with seizurecheck on PATH, and
# fails unless it ends with exit code CODE. The run writes its HTML report into DIR. record.sh
# records one session per clip. DEMO_TYPING sets the seconds between typed characters; record.sh
# sets it to 0 to compare the text with pass.txt and fail.txt.
set -euo pipefail

typing="${DEMO_TYPING:-0.04}"
cd "$1"
clip="$2"
expected="$3"

# Shows a prompt and the command as if typed, then runs it and stops the session unless it ends
# with the expected exit code, so a clip that fails to decode can't end up in the recording.
command="seizurecheck $clip"
status=0
printf '$ '
for ((i = 0; i < ${#command}; i++)); do
  printf '%s' "${command:i:1}"
  if [ "$typing" != 0 ]; then sleep "$typing"; fi
done
printf '\n'
seizurecheck "$clip" || status=$?
if [ "$status" != "$expected" ]; then
  echo "session.sh: $command ended with exit code $status, not $expected" >&2
  exit 1
fi
