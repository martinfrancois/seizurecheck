#!/bin/bash
export CARGO_BUILD_JOBS=4 SEIZURECHECK_TEST_MEMORY_MB=1800; T="cargo test -p seizurecheck-core"
NEW="a_flash_that_can_only_draw_a_warning_stays_in_its_batch small_flashes_at_random all6_batches_give_the_largest each_rule_set_gets_its_own_result_on_random_clips"
case $1 in
 lint) cargo fmt --all --check; a=$?; cargo clippy -p seizurecheck-core --all-targets -- -D warnings; b=$?; cargo xtask check-wording; echo "RES fmt $a clippy $b wording $?"; [ $a$b = 00 ];;
 without) python3 - <<'P' || perl -0pi -e 's/if self\.can_enable_bitsliced\(\) \{\n            LONGEST_SLICED_WINDOW/if false {\n            LONGEST_SLICED_WINDOW/' crates/seizurecheck-core/src/flash/counting.rs
import sys; sys.exit(1)
P
  git diff --stat; $T --lib -- $NEW 2>&1 | tail -60; r=${PIPESTATUS[0]}; echo "RES without $r"; [ $r != 0 ];;
 lib) $T --lib --no-fail-fast; r=$?; echo "RES lib $r"; exit $r;;
 agreement) $T --test agreement; r=$?; echo "RES agreement $r"; exit $r;;
 flash) $T --test flash; r=$?; echo "RES flash $r"; exit $r;;
 many) cargo test --release -p seizurecheck-core --lib -- --ignored each_rule_set_gets_its_own_result_on_many_random_clips; r=$?; echo "RES many $r"; exit $r;;
esac
