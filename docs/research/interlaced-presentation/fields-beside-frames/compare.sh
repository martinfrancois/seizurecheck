#!/usr/bin/env bash
# Measures each file as woven frames and, with --presentation, as fields, with a command built from
# main at bed6da1f, the last commit with that option. Prints one line per file and measurement.
set -uo pipefail
bin=${1:?seizurecheck built from bed6da1f}
out=${2:?directory for the reports}
shift 2
mkdir -p "$out"
printf 'file\tmeasurement\texit\tverdicts (rule set: verdict [failure kinds])\n'
for f in "$@"; do
  n=$(basename "$f")
  for m in frames fields; do
    extra=(); [ $m = fields ] && extra=(--presentation spatial-bob-repeat)
    "$bin" "${extra[@]}" --no-html --json "$out/$n.$m.json" "$f" > "$out/$n.$m.txt" 2> "$out/$n.$m.err"
    code=$?
    v=$(jq -r '[.rule_sets[] | "\(.id): \(.verdict) [\([.failures[].kind] | unique | join(","))]"] | join("; ")' "$out/$n.$m.json" 2>/dev/null || head -c 200 "$out/$n.$m.err")
    printf '%s\t%s\t%s\t%s\n' "$n" "$m" "$code" "$v"
  done
done
