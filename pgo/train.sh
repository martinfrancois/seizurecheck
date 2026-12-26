# train.sh CLIP ARGS...: one clip with all six rule sets and with Ofcom alone.
set -euxo pipefail
chmod +x up/seizurecheck; mkdir -p raw
export LLVM_PROFILE_FILE=$PWD/raw/%m-%p.profraw
c=$1; shift
for r in "" "--rule-set ofcom"; do
  d=$(mktemp -d); e=0
  # shellcheck disable=SC2086 # The rule set is two words or none.
  /usr/bin/time -f "$c $* $r %e s %U user %M KiB exit %x" up/seizurecheck "$@" $r --json "$d/r.json" --html "$d/r.html" "up/$c" > /dev/null || e=$?
  [ "$e" -le 1 ]; [ -s "$d/r.json" ]; rm -r "$d"
done
ls -la raw; [ "$(find raw -name '*.profraw' -size +0 | wc -l)" = 2 ]
