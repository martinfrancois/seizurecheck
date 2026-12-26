#!/bin/bash
# Do 12 threads on this runner take the affected path? 0.7.0 must be wrong and the repair right.
set -uo pipefail
nproc; free -m | head -2
cd zz; python3 draw.py; bad=0
for clip in wrong-pass:1 wrong-fail:0; do
  file=${clip%:*}.mp4; right=${clip#*:}
  for run in v070:1 v070:12 repaired:12; do
    ./"${run%:*}" --threads "${run#*:}" --memory 40000MB --rule-set ofcom --no-html "$file" >out.txt 2>err.txt; code=$?
    echo "$file ${run%:*} ${run#*:} threads: exit $code, right is $right; $(grep ZZ err.txt | sort -u | tr '\n' ';')"
    case $run in v070:12) [ $code != "$right" ] || bad=1;; *) [ $code = "$right" ] || bad=1;; esac
  done
done
exit $bad
