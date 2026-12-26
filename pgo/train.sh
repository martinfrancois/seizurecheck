# Every clip with all six rule sets and with Ofcom, on every processor and on one, in the way with several threads and in one pass.
set -uxo pipefail
sudo chmod -R a+rwX pgo; p=$PWD/pgo/generate/seizurecheck
export LLVM_PROFILE_FILE=$PWD/pgo/raw/%m-%p.profraw
run() { local c=$1; shift; d=$(mktemp -d); /usr/bin/time -f "$c $* %e s %U user %M KiB exit %x" "$p" "$@" --json $d/r.json --html $d/r.html pgo/clips/$c > /dev/null; [ -s $d/r.json ] || { echo "no report for $c $*"; exit 1; }; rm -r $d; ls pgo/raw/*.profraw > /dev/null || exit 1; }
n=$(nproc)
for c in film.mp4 flashing.mp4 hdr10.mp4 stripes.mp4; do for r in "" "--rule-set ofcom"; do run $c --threads $n --memory 24GB $r; done; done
for r in "" "--rule-set ofcom"; do run stripes.mp4 --threads 1 $r; run flashing.mp4 --threads $n --memory 6GB $r; done
sudo chmod -R a+rwX pgo; ls -la pgo/raw
