#!/usr/bin/env bats

cargo() {
  printf '%s\n' "$*" >>"$CARGO_CALLS"
}

setup() {
  check="$BATS_TEST_DIRNAME/../check.sh"
  export -f cargo
  export CARGO_CALLS="$BATS_TEST_TMPDIR/cargo-calls"
  export CARGO_TARGET_DIR="$BATS_TEST_TMPDIR/target"
  export SEIZURECHECK_TEST_MEMORY_MB=1800
  unset SEIZURECHECK_FOOTAGE
}

part() {
  : >"$CARGO_CALLS"
  run bash "$check" platform "$@"
  [ "$status" -eq 0 ]
}

@test "Windows runs the complete generated-fixture package on its remainder runner" {
  part remainder windows-2025
  grep -Fxq 'test --locked -p seizurecheck-testgen' "$CARGO_CALLS"
  part 0 windows-2025
  grep -Fxq 'xtask fetch-ffmpeg' "$CARGO_CALLS"
  grep -Fxq 'clippy --locked --workspace --all-targets' "$CARGO_CALLS"
  grep -Fxq 'test --locked --workspace --exclude seizurecheck-core --exclude seizurecheck-testgen' "$CARGO_CALLS"
  grep -Fxq 'xtask smoke-test' "$CARGO_CALLS"
}

@test "the unpartitioned check and the other platforms keep the generator in the workspace tests" {
  for platform in macos-15 ubuntu-24.04; do
    part 0 "$platform"
    grep -Fxq 'test --locked --workspace --exclude seizurecheck-core' "$CARGO_CALLS"
  done
  part
  grep -Fxq 'test --locked --workspace' "$CARGO_CALLS"
}

@test "the Linux remainder takes the frame rate and motion pattern tests from part 2" {
  for shard in 2 remainder; do
    part "$shard" ubuntu-24.04
    filters=$(grep '^test --locked -p seizurecheck-core --test pattern --' "$CARGO_CALLS")
    [[ "$filters" != *' frame_rates::'* && "$filters" != *' motion::'* ]]
  done
  for platform in macos-15 windows-2025; do
    part 2 "$platform"
    filters=$(grep '^test --locked -p seizurecheck-core --test pattern --' "$CARGO_CALLS")
    [[ "$filters" == *' frame_rates::'* && "$filters" == *' motion::'* ]]
  done
}
