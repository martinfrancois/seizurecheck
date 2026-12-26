#!/bin/bash
export CARGO_BUILD_JOBS=4 SEIZURECHECK_TEST_MEMORY_MB=1800; T="cargo test -p seizurecheck-core"
NEW="a_flash_that_can_only_draw_a_warning_stays_in_its_batch small_flashes_at_random all6_batches_give_the_largest each_rule_set_gets_its_own_result_on_random_clips"
case $1 in
 cells) cargo fmt --all; git diff; $T --lib -- flash::moving_count; r=$?; echo "RES cells $r"; exit $r;;
 lint) cargo fmt --all --check; a=$?; cargo clippy -p seizurecheck-core --all-targets -- -D warnings; b=$?; cargo xtask check-wording; c=$?; cargo xtask check-adr; d=$?; echo "RES fmt $a clippy $b wording $c adr $d"; [ $a$b$c$d = 0000 ];;
 without) perl -0pi -e 's/if self\.can_enable_bitsliced\(\) \{\n            LONGEST_SLICED_WINDOW/if false {\n            LONGEST_SLICED_WINDOW/' crates/seizurecheck-core/src/flash/counting.rs; git diff --quiet && { echo "RES without: nothing changed"; exit 1; }
  git diff --stat; $T --lib --no-fail-fast -- $NEW > without.log 2>&1; r=$?; tail -60 without.log; echo "RES without $r"; [ $r != 0 ] && grep -q "test result: FAILED" without.log;;
 lib-*) case $1 in lib-batch) A="analysis::batch::";; lib-all6) A="analysis::batch_all6::";; lib-analysis) A="analysis:: --skip analysis::batch::  --skip analysis::batch_all6::";; lib-flash) A="flash::";; lib-rest) A="--skip analysis:: --skip flash::";; esac
  $T --lib --no-fail-fast -- $A; r=$?; echo "RES $1 $r"; exit $r;;
 agreement) $T --test agreement; r=$?; echo "RES agreement $r"; exit $r;;
 burst) $T --lib -- runs_of_a_burst; r=$?; echo "RES burst $r"; exit $r;;
 burst-red) sed -i '/super::counting_bs::BS_RING_W - LONGEST_SLICED_BATCH;/s/LONGEST_SLICED_BATCH/16/' crates/seizurecheck-core/src/flash/counting.rs; git diff | grep '^[+-]'; $T --lib -- runs_of_a_burst > red.log 2>&1; r=$?; tail -40 red.log; echo "RES burst-red $r"; [ $r != 0 ] && grep -q "test result: FAILED" red.log;;
 flash) $T --test flash; r=$?; echo "RES flash $r"; exit $r;;
 many) cargo test --release -p seizurecheck-core --lib -- --ignored each_rule_set_gets_its_own_result_on_many_random_clips; r=$?; echo "RES many $r"; exit $r;;
esac
