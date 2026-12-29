#!/usr/bin/env bats

bats_require_minimum_version 1.5.0

cargo() {
  printf '%s\n' "$*" >>"$CARGO_CALLS"
}

setup() {
  check="$BATS_TEST_DIRNAME/../check.sh"
  export -f cargo
  export CARGO_CALLS="$BATS_TEST_TMPDIR/cargo-calls"
  export CARGO_TARGET_DIR="$BATS_TEST_TMPDIR/target"
  export SEIZURECHECK_CONTAINER_ENGINE=echo
  export SEIZURECHECK_TEST_MEMORY_MB=1800
  unset SEIZURECHECK_FOOTAGE
}

part() {
  : >"$CARGO_CALLS"
  run bash "$check" platform "$@"
  [ "$status" -eq 0 ]
}

@test "the complete check refuses recording before the image build or the first test" {
  for setting in SEIZURECHECK_WRITE_SCHEMA=1 SEIZURECHECK_WRITE_NEW=; do
    run -1 env "$setting" "$BATS_TEST_DIRNAME/../run"
    [[ "$output" == *"${setting%=*}"* && "$output" != *"build "* ]]
    run -1 env "$setting" bash "$check" platform remainder
    [[ "$output" == *"${setting%=*}"* ]]
    [ ! -e "$CARGO_CALLS" ]
  done
}

@test "Windows rejects mixed-case recording variables before the first test" {
  run -1 env OSTYPE=msys SeizureCheck_Write_Schema=private-value bash "$check" platform remainder
  [[ "$output" == *"Unset SeizureCheck_Write_Schema "* && "$output" != *"private-value"* ]]
  [ ! -e "$CARGO_CALLS" ]
}

@test "a focused test still receives the schema recording variable" {
  run -0 env SEIZURECHECK_WRITE_SCHEMA=1 "$BATS_TEST_DIRNAME/../run" cargo test -p seizurecheck-report --test schema
  [[ "$output" == *"--env SEIZURECHECK_WRITE_SCHEMA "* ]]
  [[ "$output" == *"ci/in-container.sh cargo test -p seizurecheck-report --test schema" ]]
}

@test "Windows runs the complete generated-fixture package in part 1" {
  part 1 windows-2025
  grep -Fxq 'test --locked -p seizurecheck-testgen' "$CARGO_CALLS"
  part 0 windows-2025
  grep -Fxq 'xtask fetch-ffmpeg' "$CARGO_CALLS"
  grep -Fxq 'clippy --locked --workspace --all-targets' "$CARGO_CALLS"
  grep -Fxq 'test --locked --workspace --exclude seizurecheck-core --exclude seizurecheck-testgen' "$CARGO_CALLS"
  grep -Fxq 'xtask smoke-test' "$CARGO_CALLS"
  for shard in 2 3 remainder; do
    part "$shard" windows-2025
    run -1 grep -q 'seizurecheck-testgen' "$CARGO_CALLS"
  done
}

@test "only the Linux checks lint the program of the Linux releases" {
  local musl
  musl="clippy --locked --package seizurecheck-cli --all-targets --target $(uname -m)-unknown-linux-musl"
  part 0 ubuntu-24.04
  grep -Fxq "$musl" "$CARGO_CALLS"
  for platform in macos-15 windows-2025; do
    part 0 "$platform"
    run -1 grep -Fxq "$musl" "$CARGO_CALLS"
  done
}

@test "a check without a platform name lints that program on Linux alone" {
  part
  grep -q 'clippy .*-unknown-linux-musl$' "$CARGO_CALLS"
  mkdir "$BATS_TEST_TMPDIR/mac"
  cat >"$BATS_TEST_TMPDIR/mac/uname" <<'UNAME'
#!/bin/sh
if [ "$1" = -s ]; then echo Darwin; else echo arm64; fi
UNAME
  chmod +x "$BATS_TEST_TMPDIR/mac/uname"
  PATH="$BATS_TEST_TMPDIR/mac:$PATH" part
  run -1 grep -q 'linux-musl' "$CARGO_CALLS"
}

@test "the unpartitioned check and the other platforms keep the generator in the workspace tests" {
  for platform in macos-15 ubuntu-24.04; do
    part 0 "$platform"
    grep -Fxq 'test --locked --workspace --exclude seizurecheck-core' "$CARGO_CALLS"
  done
  part
  grep -Fxq 'test --locked --workspace' "$CARGO_CALLS"
}

# The part that runs the rest of the core on <platform>.
rest_part() {
  if [ "$1" = ubuntu-24.04 ]; then echo 1; else echo 0; fi
}

@test "every platform runs the unit tests of the core alone in the remainder" {
  for platform in ubuntu-24.04 macos-15 windows-2025; do
    part remainder "$platform"
    [ "$(cat "$CARGO_CALLS")" = 'test --locked -p seizurecheck-core --lib' ]
  done
}

@test "the rest of the core runs in part 0, on Linux in part 1, and nowhere else" {
  for platform in ubuntu-24.04 macos-15 windows-2025; do
    for shard in 0 1 2 3 remainder; do
      part "$shard" "$platform"
      if [ "$shard" != remainder ]; then
        run -1 grep -q -- '--lib' "$CARGO_CALLS"
      fi
      if [ "$shard" = "$(rest_part "$platform")" ]; then
        grep -Fxq 'test --locked -p seizurecheck-core --doc' "$CARGO_CALLS"
        grep -q '^test --locked -p seizurecheck-core --test .*--test chroma ' "$CARGO_CALLS"
        grep -q '^test --locked -p seizurecheck-core --test flash -- --skip ' "$CARGO_CALLS"
        grep -q '^test --locked -p seizurecheck-core --test pattern -- --skip ' "$CARGO_CALLS"
      else
        run -1 grep -q -- '--doc\|--test chroma\|--test flash -- --skip\|--test pattern -- --skip' \
          "$CARGO_CALLS"
      fi
    done
  done
}

@test "every platform runs the frame rate and motion pattern tests in part 3" {
  for platform in ubuntu-24.04 macos-15 windows-2025; do
    part 3 "$platform"
    filters=$(grep '^test --locked -p seizurecheck-core --test pattern --' "$CARGO_CALLS")
    [[ "$filters" == *' -- frame_rates:: motion:: --skip '* ]]
    for shard in 0 1 2; do
      part "$shard" "$platform"
      if [ "$shard" != 0 ]; then
        # A group of its own, besides any skips.
        grep -q '^test --locked -p seizurecheck-core --test pattern -- [^-]' "$CARGO_CALLS"
      fi
      # Linux part 0 runs no pattern test.
      filters=$(grep '^test --locked -p seizurecheck-core --test pattern --' "$CARGO_CALLS" || true)
      # Only to skip them.
      selected=$(sed -E 's/--skip [^ ]+//g' <<<"$filters")
      [[ "$selected" != *'frame_rates::'* && "$selected" != *'motion::'* ]]
    done
    # The rest of the core takes every pattern test no group names, so it must skip these two.
    part "$(rest_part "$platform")" "$platform"
    filters=$(grep '^test --locked -p seizurecheck-core --test pattern -- --skip' "$CARGO_CALLS")
    [[ "$filters" == *' --skip frame_rates:: '* && "$filters" == *' --skip motion::'* ]]
  done
}

@test "every platform has the same parts, ending in the remainder" {
  for platform in '' ubuntu-24.04 macos-15 windows-2025; do
    run bash "$check" parts $platform
    [ "$status" -eq 0 ]
    [ "$output" = "$(printf '0\n1\n2\n3\nremainder')" ]
  done
}

@test "the complete check requires every selected clip from the offline cache" {
  export SEIZURECHECK_FOOTAGE="$BATS_TEST_TMPDIR"
  part
  grep -Fxq 'xtask real-footage --offline --require-all check' "$CARGO_CALLS"
}
