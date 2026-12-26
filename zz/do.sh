#!/bin/bash
# do.sh WHAT, inside the CI container, in the checkout of the revision under test.
export CARGO_BUILD_JOBS=4 SEIZURECHECK_TEST_MEMORY_MB=1800; T="cargo test -p seizurecheck-core"; bad=0
res() { echo "RES $1 $2"; [ "$2" = 0 ] || bad=1; }
lint() { cargo fmt --all --check; res fmt $?; cargo xtask check-wording; res wording $?; cargo xtask check-adr; res adr $?; cargo clippy -p seizurecheck-core --all-targets -- -D warnings; res clippy $?; }
C=crates/seizurecheck-core/src/flash/counting.rs; I=crates/seizurecheck-core/src/flash/counting/iso.rs
mut() { cp "$1" /tmp/o; sed -i "$2" "$1"; if cmp -s "$1" /tmp/o; then echo "RES fault changed nothing"; exit 1; fi; $T --lib --no-run || { echo "RES fault does not compile"; exit 1; }; $T --lib -- flash::tier flash::counting::iso > /tmp/m.txt 2>&1; r=$?; grep -E '^test .*FAILED|^test result' /tmp/m.txt; echo "RES fault $W: tests exit $r"; [ $r != 0 ] || exit 1; }
W=$1; case $W in
 lint) lint;;
 texts) cargo xtask check-wording; res wording $?;;
 lint-map) lint; $T --lib -- flash::map; res map $?;;
 lib) $T --lib -- flash::; res lib $?;;
 apart) $T --lib -- bands pattern_async; res apart $?;;
 core-lib) $T --lib; res core-lib $?;;
 flash) $T --test flash; res flash $?;;
 agreement) $T --test agreement; res agreement $?;;
 fault-both-started) mut $C 's/(started, started & without & !head.started_after_a_pause())/(started, started \& (without | true))/';;
 fault-start-without) mut $C 's/(started, started & without & !head.started_after_a_pause())/(started, started \& (without | true) \& !head.started_after_a_pause())/';;
 fault-date-late) mut $I 's/let offset = (date - first) as usize;/let offset = (date - first) as usize + 1;/';;
 fault-next-word) mut $I 's/mask\[word + 1\] |= next;/mask[word + 1] |= next << 1;/';;
 program*) export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only; cargo xtask fetch-ffmpeg && cargo build --release --locked -p seizurecheck-cli && cp $CARGO_TARGET_DIR/release/seizurecheck target/zz/out/; res program $?;;
 count-*) (apt-get update && apt-get install -y valgrind) >/dev/null 2>&1; valgrind --version
  export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only; P=${W#count-}
  for r in before after; do D=.; [ $r = before ] && D=target/zz/before; (cd $D && find . -name '*.rs' -not -path './target/*' -exec touch {} + && cargo build --release --locked -p seizurecheck-core --example analysis_speed) && cp $CARGO_TARGET_DIR/release/examples/analysis_speed /tmp/$r; res "build $r" $?; done
  for r in before after; do valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file=/tmp/$r.cg /tmp/$r 'all six' --content sRGB --picture $P --threads 1 --frames 30 > /tmp/$r.log 2>&1 & done; wait
  for r in before after; do echo "RES $P $r $(grep refs /tmp/$r.log)"; done; [ $(grep -l refs /tmp/before.log /tmp/after.log | wc -l) = 2 ]; res counted $?;;
 seeds) SEIZURECHECK_SEEDS=858000..860000 cargo test --release -p seizurecheck-core --test agreement -- --ignored many_moving_flashes; res seeds $?;;
 footage) cargo xtask fetch-ffmpeg && cargo xtask real-footage --require-all; res footage $?;;
 same-*) case $W in
   same-a) L="luma-test_case_1.mp4 luma-test_case_2.mp4 luma-test_case_3.mp4 luma-test_case_4.mp4 luma-test_case_5.mp4 luma-test_case_6.mp4 luma-test_case_7.mp4 luma-test_case_8.mp4 luma-test_case_9.mp4 luma-test_case_10.mp4";;
   same-b) L="Lightningstorm01.webm bird-720p.webm DOD_100849516-720x406-800k.mp4 iss-lab-interlaced-sd.mpg car-park-portrait-25fps.mpg arctic-ice-graphics-50fps.webm lucy-spacecraft-portrait.mp4";;
   same-c) L="big-buck-bunny-meadow-1080p60.mp4 big-buck-bunny-fast-cuts-1080p30.mp4";; esac
  cargo xtask fetch-ffmpeg; 
  for r in before after; do D=.; [ $r = before ] && D=target/zz/before; (cd $D && find . -name '*.rs' -not -path './target/*' -exec touch {} + && cargo xtask fetch-ffmpeg && cargo build --release --locked -p seizurecheck-cli) && cp $CARGO_TARGET_DIR/release/seizurecheck target/zz/out/$r; res "build $r" $?; done
  sha256sum target/zz/out/*
  cargo xtask real-footage --require-all --program /work/target/zz/out/after $L; res "pinned results" $?
  (apt-get update && apt-get install -y python3) >/dev/null 2>&1; python3 --version; res python $?; cd target/zz/out && python3 ../samemap.py before after 8 1 $(for i in $L; do echo $SEIZURECHECK_FOOTAGE/$i; done) | cut -c1-900 | tee /tmp/same.txt; grep -q ' 0 differ' /tmp/same.txt; res same $?;;
esac; exit $bad
