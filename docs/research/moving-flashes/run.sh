#!/usr/bin/env bash
# Runs every measurement of docs/research/a-flash-that-moves.md, inside the CI container:
#   SEIZURECHECK_FOOTAGE=<footage directory> ci/run bash docs/research/moving-flashes/run.sh <part> <output directory>
# A part is scenes, trace, harmless, flashing, built or sweep. `built` writes the verdicts of seizurecheck itself on the
# scenes, on Trace's videos and on every file of the footage, see src/bin/verdicts.rs. The container has no Python, so before flashing write
# <output directory>/ranges.txt with `tally.py --ranges`. `tally.py <output directory>` prints the tables.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
part="$1"
out="$2"
mkdir -p "$out"
export RUSTFLAGS='' LAB_THREADS="${LAB_THREADS:-2}"
cargo build --quiet --release --manifest-path "$here/Cargo.toml"
lab="${CARGO_TARGET_DIR:-$here/target}/release/moving-flashes"
export lab out

case "$part" in
  scenes)
    # At most four at once: a scene keeps its frames for the analysis of seizurecheck itself.
    printf '%s\n' 'A p' 'A t' 'A w' 'A i' 'A g' 'A r' 'A s' 'B p' 'B t' 'B g' 'B o' 'B i' 'B r' 'B s' \
      'C s' 'px blocks' 'C pan of bars' 'D 2' 'D 3' 'D 4' 'D a' 'D t' 'E m' 'E v' 'E w' |
      xargs -d '\n' -P 4 -I{} sh -c '"$lab" scenes "{}" > "$out/scenes-{}.json"'
    LAB_CELL=1 LAB_SKIP=nhk,path,region "$lab" scenes 'B issue' > "$out/full-issue.json"
    # The two controls that a share of 40% fails, pixel by pixel.
    printf '%s\n' '40% shared' 'pan of 240 px blocks, 58' | LAB_CELL=1 LAB_SKIP=nhk,path,region \
      xargs -d '\n' -P 2 -I{} sh -c '"$lab" scenes "{}" > "$out/full-{}.json"'
    ;;
  trace)
    seq 0 7 | xargs -P 8 -I{} sh -c '"$lab" trace {} 8 > "$out/trace-{}.json"'
    # The video at the edge of an area limit, pixel by pixel.
    LAB_CELL=1 LAB_SKIP=nhk,path,region "$lab" trace 0 1 a006f038 > "$out/full-trace.json"
    ;;
  harmless)
    find /footage -maxdepth 1 -type f ! -name '*manifest*' ! -name 'tears_of_steel_720p*' ! -name 'Arm-*' \
      ! -name 'DOD_*' ! -name 'Lightning*' -printf '%f\n' |
      xargs -d '\n' -P 5 -I{} sh -c '"$lab" file "/footage/{}" > "$out/harmless-{}.json"'
    ;;
  flashing)
    # file|name in real-footage-results.toml|first second|last second|part. Long ranges run in parts that share
    # a second and more, so a flash at a seam falls whole into one of them.
    xargs -a "$out/ranges.txt" -d '\n' -P 7 -I{} sh -c '
      IFS="|" read -r file name from to number <<X
{}
X
      LAB_NAME="$name" LAB_FROM=$from LAB_TO=$to "$lab" file "/footage/$file" > "$out/flashing-$name-$number.json"'
    ;;
  built)
    lab="${CARGO_TARGET_DIR:-$here/target}/release/verdicts"
    for of in scenes trace; do
      seq 0 23 | of=$of xargs -P 6 -I{} sh -c '"$lab" $of {} 24 > "$out/built-$of-{}.txt"'
    done
    find /footage -maxdepth 1 -type f ! -name '*manifest*' -printf '%f\n' |
      xargs -d '\n' -P 6 -I{} sh -c '"$lab" file "/footage/{}" > "$out/built-file-{}.txt"'
    ;;
  sweep)
    # Steady pictures that slide, and flashes over them. `tally.py --sweep <output directory>` counts the verdicts.
    lab="${CARGO_TARGET_DIR:-$here/target}/release/verdicts"
    seq 0 23 | LAB_THREADS=1 xargs -P 12 -I{} sh -c '"$lab" sweep {} 24 > "$out/sweep-{}.txt"'
    ;;
  *) echo "scenes, trace, harmless, flashing, built or sweep" >&2; exit 2 ;;
esac
