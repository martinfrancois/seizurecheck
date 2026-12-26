#!/bin/bash
# flicker.sh times|cg PROGRAM : the clip of #1071 in the single and the parallel pass, on the runner itself.
P=$(realpath $2); O=$(realpath $(dirname $2)); cd $O; sudo apt-get update >/dev/null; sudo apt-get install -y ffmpeg valgrind time linux-tools-generic linux-tools-common >/dev/null 2>&1; nproc; free -m | sed -n 2p
clip() { ffmpeg -v error -y -f lavfi -i "color=black:s=1920x1080:r=30:d=6,drawbox=c=red:t=fill:enable='mod(n,2)',format=yuv420p" -c:v libx264 -preset ultrafast -qp 4 -frames:v $1 red$1.mkv; }
clip 12; clip 45; clip 90; $P --version
run() { local n=$1 f=$2 t=$3 m=$4; shift 4; env ZZ=1 "$@" /usr/bin/time -f 'wall %e user %U sys %S peak %M KiB' $P --threads $t --memory $m --no-html --json $n.json red$f.mkv > $n.out 2> $n.err; echo "RUN $n exit $? $(tail -1 $n.err) json $(sha256sum < $n.json | cut -c1-12)"; }
if [ $1 = times ]; then
  for r in 1 2; do for t in 4 24; do run single-$t-$r 45 $t 3300MB; run parallel-$t-$r 45 $t 14000MB; run nogroups-$t-$r 45 $t 14000MB ZZ_NOGROUPS=1; run nowindow-$t-$r 45 $t 14000MB ZZ_NOWINDOW=1; done; done
  run single-90 90 4 3300MB; run parallel-90 90 4 14000MB; run parallel-17-45 45 4 17000MB
  for n in single-4-1 parallel-4-1 nogroups-4-1 nowindow-4-1 parallel-24-1 single-90 parallel-90; do echo "== $n"; grep '^ZZ' $n.err; done
  sudo sysctl -q kernel.perf_event_paranoid=-1 kernel.kptr_restrict=0; X=$(ls /usr/lib/linux-tools/*/perf /usr/lib/linux-tools-*/perf 2>/dev/null | head -1); echo "perf $X"
  for w in "single 3300MB" "parallel 14000MB"; do set -- $w; $X stat -e instructions:u $P --threads 4 --memory $2 --no-html red45.mkv 2>&1 >/dev/null | grep -i instr; $X record -q -e cpu-clock -F 400 -o $1.perf $P --threads 4 --memory $2 --no-html red45.mkv >/dev/null 2>$1.perf.err; echo "== perf $1"; $X report -i $1.perf --no-children --stdio -g none --percent-limit 0.6 2>/dev/null | grep -v '^#' | grep . | cut -c1-170 | head -45; done
else
  for w in "single 3300MB" "parallel 14000MB"; do set -- $w; valgrind --tool=callgrind --callgrind-out-file=$1.cg $P --threads 4 --memory $2 --no-html red12.mkv >/dev/null 2>$1.cg.err & done; wait
  for n in single parallel; do echo "== $n"; tail -3 $n.cg.err; callgrind_annotate $n.cg 2>/dev/null | cut -c1-190 | head -60; callgrind_annotate --inclusive=yes $n.cg 2>/dev/null | cut -c1-190 | head -110; done
fi
mkdir -p keep; mv *.err *.json *.cg keep/ 2>/dev/null; exit 0
