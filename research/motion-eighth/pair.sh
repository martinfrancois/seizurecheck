#!/bin/bash
# usage: pair.sh FILE  -> runs the prototype with the review off and on, then compares.
f=$1; n=$(basename "$f"); T=${T:-6}; M=${M:-3000}
t0=$(date +%s.%N)
[ -s $S/js/$n.off.json ] && a=$(cat $S/js/$n.off.code 2>/dev/null || echo ?) || { env -u SEIZURECHECK_MOTION_REVIEW $SC --no-html --threads $T --memory-mb $M --json $S/js/$n.off.json "$f" > $S/js/$n.off.txt 2>&1; a=$?; echo $a > $S/js/$n.off.code; }
t1=$(date +%s.%N)
SEIZURECHECK_MOTION_REVIEW=2 $SC --no-html --threads $T --memory-mb $M --json $S/js/$n.on.json "$f" > $S/js/$n.on.txt 2>&1; b=$?
t2=$(date +%s.%N)
$PY -I $S/src/cmp.py $S/js/$n $a $b $(echo "$t1-$t0; $t2-$t1" | bc)
