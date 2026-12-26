#!/usr/bin/env bash
# gate.sh REFERENCE PROGRAM CLIPS OUT RUNS [SIDE_BY_SIDE]
#
# Runs PROGRAM RUNS times on the clips and compares the exit code, the messages, the JSON and the HTML report
# of every run, byte for byte, with those of REFERENCE. A run is one of clip x threads x memory, in an order
# drawn from SEED. THREADS: "1 4 all 16". A line "mimalloc:" or a signal counts as a failure too.
# MEMORY: "all little": without --memory (passes side by side), and just above the least (one pass).
set -euo pipefail
reference=$(realpath "$1") program=$(realpath "$2") clips=$(realpath "$3") out=$(realpath -m "$4") runs=$5 side=${6:-1}
mkdir -p "$out/reference" "$out/runs"
export reference program clips out MIMALLOC_SHOW_ERRORS=1
check() { # WHICH CLIP THREADS MEMORY DIRECTORY: the digests of one run
  local which=$1 clip=$2 threads=$3 memory=$4 dir=$5 status=0
  local options=()
  mkdir -p "$dir"; cd "$dir"
  ln -sf "$clips/$clip" "$clip"
  [ "$threads" = all ] || options+=(--threads "$threads")
  [ "$memory" = all ] || options+=(--memory "$(cat "$out/reference/least-$clip")")
  # shellcheck disable=SC2086 # several options
  "$which" "${options[@]}" ${EXTRA:-} --json r.json --html r.html "$clip" >stdout 2>stderr || status=$?
  # sha256sum names a file that is missing.
  { echo "exit $status"; sha256sum r.json r.html stdout stderr 2>&1; } >digests
  cd /
}
one() { # NUMBER CLIP THREADS MEMORY
  local dir=$out/runs/$1 want=$out/reference/$2-$3-$4/digests
  check "$program" "$2" "$3" "$4" "$dir"
  if cmp -s "$dir/digests" "$want" && ! grep -q mimalloc: "$dir/stderr"; then
    echo "same $2 $3 $4" >>"$out/results"; rm -r "$dir"
  else
    echo "DIFFERS run $1 $2 $3 $4: $(diff "$want" "$dir/digests" | tr '\n' ' ') $(tail -c 300 "$dir/stderr" | tr '\n' ' ')" | tee -a "$out/results"
  fi
}
export -f check one
: >"$out/results"
echo "== reference: $("$reference" --version), program: $("$program" --version), $(nproc) processors, $(uname -srm)"
sha256sum "$reference" "$program"
configurations=()
for path in "$clips"/*; do
  clip=$(basename "$path")
  least=$({ "$reference" --no-html --memory 1MB "$path" 2>&1 || true; } | sed -n 's/.*needs about \([0-9.]*\) GB.*/\1/p')
  awk -v l="${least:-0.3}" 'BEGIN { printf "%.1fGB", l + 0.1 }' >"$out/reference/least-$clip"
  for threads in ${THREADS:-1 4 all 16}; do for memory in ${MEMORY:-all little}; do
    configurations+=("$clip $threads $memory")
  done; done
done
start=$SECONDS
printf '%s\n' "${configurations[@]}" | xargs -P "$side" -L 1 bash -c 'check "$reference" "$1" "$2" "$3" "$out/reference/$1-$2-$3"' _
echo "== reference done in $((SECONDS - start)) s"
for path in "$clips"/*; do
  clip=$(basename "$path")
  echo "$clip, --memory $(cat "$out/reference/least-$clip"): $(head -qn 1 "$out/reference/$clip"-*/digests | sort | uniq -c | xargs)," \
    "$(cat "$out/reference/$clip"-*/digests | grep r.json | sort -u | wc -l) JSON," \
    "$(cat "$out/reference/$clip"-*/digests | grep r.html | sort -u | wc -l) HTML," \
    "$(cat "$out/reference/$clip"-*/digests | grep stdout | sort -u | wc -l) summary and" \
    "$(cat "$out/reference/$clip"-*/digests | grep stderr | sort -u | wc -l) message texts of the reference"
done
start=$SECONDS
number=0 round=0
while [ "$number" -lt "$runs" ]; do
  round=$((round + 1))
  while read -r configuration && [ "$number" -lt "$runs" ]; do
    number=$((number + 1)); echo "$number $configuration"
  done < <(printf '%s\n' "${configurations[@]}" | shuf --random-source=<(yes "${SEED:-1} $round"))
done >"$out/plan"
xargs -P "$side" -L 1 bash -c 'one "$@"' _ <"$out/plan"
same=$(grep -c ^same "$out/results" || true) differs=$(grep -c ^DIFFERS "$out/results" || true)
echo "== $same runs the same, $differs different, of $runs, in $((SECONDS - start)) s"
# The comparison itself: a check under one rule set must differ.
first=($(head -n 1 "$out/plan"))
EXTRA='--rule-set ofcom' one control "${first[@]:1}" >/dev/null
grep -q '^DIFFERS run control' "$out/results" || { echo "the comparison finds no difference"; exit 1; }
[ "$same" = "$runs" ]
