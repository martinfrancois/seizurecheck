#!/usr/bin/env bash
# controls.sh PROGRAM CLIP: the build with mimalloc's own checks reports the two faults put into it.
set -u
export MIMALLOC_SHOW_ERRORS=1
MIMALLOC_VERBOSE=1 "$1" --version 2>&1 | grep -iE 'v[0-9]+\.[0-9]+\.[0-9]+|debug|secure|purge_delay' | head -20
failed=0
for fault in overflow double; do
  echo "== $fault"
  SC_GATE_CONTROL=$fault "$1" --no-html --json /dev/null "$2" >/dev/null 2>said; status=$?
  grep mimalloc: said | head -3; echo "exit $status"
  grep -q mimalloc: said || { echo "NOT REPORTED"; failed=1; }
done
exit $failed
