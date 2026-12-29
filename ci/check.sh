#!/usr/bin/env bash
# The checks CI runs, in one place. ci/run executes this file in the CI
# container; .github/workflows/ci.yml calls it on every platform.
#
#   ci/check.sh                   every check
#   ci/check.sh platform          only the checks that compile and run the code
#   ci/check.sh all <part>        one part of every check
#   ci/check.sh platform <part>   one part of the checks that compile and run the code
#   ci/check.sh parts             the names of the parts, one per line: numbers, then remainder
#
# The macOS and Windows jobs run `platform`. The other checks read text that
# is the same on every platform, so the Linux job runs them once. The hosted
# jobs run the parts side by side, one runner each; together the parts run
# every check of the command without a part.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

export OPENSPEC_TELEMETRY=0
# A warning fails the check. A plain `cargo build` outside this script stays
# lenient so work in progress still compiles.
export RUSTFLAGS="-D warnings"

step() {
  printf '\n==> %s\n' "$*"
  "$@"
}

# release/THIRD-PARTY.txt lists the licence of every crate in the program, for the release
# archives. Writing it again must give the committed file, so a dependency change cannot leave
# it stale. cargo-about reads the licence files from the crates' sources, which `cargo fetch`
# downloads. --frozen keeps it from fetching licence texts from the internet, which could change
# from one day to the next.
third_party_is_current() {
  local written status=0
  cargo fetch --locked
  written="$(mktemp)"
  cargo about generate --frozen --manifest-path crates/seizurecheck-cli/Cargo.toml \
    -c release/about.toml release/about.hbs -o "$written" || status=$?
  if [ "$status" -eq 0 ] && ! diff -u release/THIRD-PARTY.txt "$written"; then
    echo "release/THIRD-PARTY.txt is out of date: run the command in docs/releasing.md" >&2
    status=1
  fi
  rm -f "$written"
  return "$status"
}

# The flash and pattern tests of the core run their analyses within a memory limit, 1.8 GB unless
# SEIZURECHECK_TEST_MEMORY_MB names another. Under a larger one more analyses run side by side, and
# the two test programs, which take most of this script's time, finish sooner. When the caller
# named no limit, the task works one out from the processors and the free memory of this
# machine. Without these lines every machine checks under 1.8 GB again. See
# docs/adr/0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md
test_memory_limit() {
  # An empty value is a value: the tests refuse it, as they refuse any other that is no number.
  if [ -z "${SEIZURECHECK_TEST_MEMORY_MB+set}" ]; then
    printf '\n==> cargo xtask test-memory\n'
    SEIZURECHECK_TEST_MEMORY_MB="$(cargo xtask test-memory)"
    export SEIZURECHECK_TEST_MEMORY_MB
  fi
}

# This standalone entry point uses the same estimator as cargo xtask test-memory and only
# needs rustc. The core-only image has no FFmpeg tools or compiled xtask dependencies.
test_memory_limit_linux() {
  if [ -z "${SEIZURECHECK_TEST_MEMORY_MB+set}" ]; then
    SEIZURECHECK_TEST_MEMORY_MB="$(
      dir="$(mktemp -d)" || exit 1
      trap 'rm -rf "$dir"' EXIT
      rustc --edition=2024 ci/test-memory.rs -o "$dir/test-memory" && "$dir/test-memory"
    )"
    export SEIZURECHECK_TEST_MEMORY_MB
  fi
}

built_binary() {
  local dir="${CARGO_TARGET_DIR:-target}/debug" name=$1
  if [ -x "$dir/${name}.exe" ]; then
    printf '%s\n' "$dir/${name}.exe"
  elif [ -x "$dir/$name" ]; then
    printf '%s\n' "$dir/$name"
  fi
}

portable_checks() {
  step cargo fmt --all --check
  step cargo xtask check-adr
  step cargo xtask check-wording
  step openspec validate --all --strict --no-interactive
  step cargo deny --locked check
  step third_party_is_current
  step actionlint
  step shellcheck ci/check.sh ci/check-environment.sh ci/run ci/in-container.sh ci/issue.sh \
    ci/passed-run.sh ci/docs-only.sh ci/version-only.sh ci/check-parts.sh ci/tests/gh ci/tests/*.bats \
    ci/measure-memory.sh \
    docs/demo/clips.sh docs/demo/record.sh docs/demo/session.sh release/install.sh \
    crates/seizurecheck-decode/tests/fixtures/generate.sh \
    crates/seizurecheck-cli/self-test/generate.sh \
    crates/seizurecheck-testgen/vendor/update-pse-test-media.sh ci/macos-footage.sh \
    .clusterfuzzlite/build.sh scripts/fuzz-findings/run-clusterfuzzlite \
    scripts/fuzz-findings/encrypt scripts/fuzz-findings/report
  step bats ci/tests
}

# The real footage runs only where its directory is named, and only from what that directory
# already holds: a check must not download the clips on every run. Where the memory holds it
# and the tests at once, it runs beside them, because each keeps processors idle that the other
# can use: the footage checks its largest files one at a time, and the last tests of a program
# run on fewer threads than there are processors. Its output follows the smoke test. See
# docs/adr/0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md
real_footage=(cargo xtask real-footage --offline --require-all check)
footage_group=
footage_output=

start_real_footage() {
  printf '\n==> %s\n' "${real_footage[*]}"
  echo "It runs beside the tests and the smoke test; its output follows them."
  footage_output="$(mktemp)"
  trap stop_real_footage EXIT
  # A group of its own, so that a step that fails stops the footage with every process it started.
  set -m
  "${real_footage[@]}" >"$footage_output" 2>&1 &
  footage_group=$!
  set +m
}

stop_real_footage() {
  # The footage is the script's only job. Only while bash counts it as running or stopped: once
  # it has ended, its number may name another group. A stopped group gets CONT so that it ends.
  if [ -n "$footage_group" ] && [ -n "$(jobs -rp)$(jobs -sp)" ]; then
    kill -TERM -- "-$footage_group" 2>/dev/null || true
    kill -CONT -- "-$footage_group" 2>/dev/null || true
    wait "$footage_group" 2>/dev/null || true
  fi
  if [ -n "$footage_output" ]; then
    rm -f "$footage_output"
  fi
}

finish_real_footage() {
  local status=0
  wait "$footage_group" || status=$?
  printf '\n==> output of %s\n' "${real_footage[*]}"
  cat "$footage_output"
  stop_real_footage
  trap - EXIT
  return "$status"
}

# The tests that hosted runners take longest for, split per core integration test binary so a
# part compiles only the test binary (or binaries) it actually runs. Index 0..part_count-1 maps
# to parts 1..part_count. Within each binary, part <n> runs its own filters and skips every
# filter of an earlier part. other_core_tests runs the rest of the core, in part 0, or part 1 on
# Linux.
# Part `remainder` runs the unit tests of the core, whose test program takes longer to compile than
# any other, on a runner of its own. See
# docs/adr/0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md and
# docs/adr/0411-the-unit-tests-of-the-core-run-in-a-part-of-their-own-on-every-platform.md
part_count=3
flash_groups=(
  ""
  ""
  "result_digest:: trace:: generated_digest:: motion_acceptance:: time_range:: default_viewing:: windows::"
)
pattern_groups=(
  "oscillation:: lenient_readings:: other_content:: warnings_in_share_2"
  "pulse:: tile_edges:: warnings_in_share_0 warnings_in_share_3"
  "frame_rates:: motion::"
)

# Emit `--test <name>` arguments for every integration test target of seizurecheck-core other than
# `flash` and `pattern`, so newly added test files run automatically in other_core_tests.
other_core_test_targets() {
  local entry name
  for entry in crates/seizurecheck-core/tests/*.rs crates/seizurecheck-core/tests/*/main.rs; do
    [ -e "$entry" ] || continue
    if [[ "$entry" == */main.rs ]]; then
      name="$(basename "$(dirname "$entry")")"
    else
      name="$(basename "$entry" .rs)"
    fi
    if [[ "$name" != flash && "$name" != pattern ]]; then
      printf -- '--test\n%s\n' "$name"
    fi
  done
}

# The libtest arguments for target $1 (`flash` or `pattern`) in part $2, one per line.
# Prints nothing when part $2 > 0 has no filters for that target.
target_test_arguments() {
  local target=$1 part=$2 group filter own_filters=""
  local -a groups=()
  case "$target" in
    flash) groups=("${flash_groups[@]}") ;;
    pattern) groups=("${pattern_groups[@]}") ;;
    *)
      echo "ci/check.sh: unknown core test target $target" >&2
      return 1
      ;;
  esac
  if [ "$part" -gt 0 ]; then
    own_filters="${groups[$((part - 1))]}"
    if [ -z "$own_filters" ]; then
      return 0
    fi
    # Word splitting on purpose: a group is a list of filters, and no filter holds a space.
    # shellcheck disable=SC2086
    printf '%s\n' $own_filters
  fi
  for ((group = 0; group < part_count; group++)); do
    if [ "$part" -gt 0 ] && [ "$group" -ge $((part - 1)) ]; then
      break
    fi
    if [ -z "${groups[$group]}" ]; then
      continue
    fi
    # shellcheck disable=SC2086
    for filter in ${groups[$group]}; do
      printf -- '--skip\n%s\n' "$filter"
    done
  done
}

run_core_target_part() {
  local target=$1 part=$2 listed arguments=() argument
  listed="$(target_test_arguments "$target" "$part")"
  if [ "$part" -gt 0 ] && [ -z "$listed" ]; then
    return 0
  fi
  while IFS= read -r argument; do
    [ -n "$argument" ] && arguments+=("$argument")
  done <<<"$listed"
  step cargo test --locked -p seizurecheck-core --test "$target" -- "${arguments[@]}"
}

# The tests of the core that neither the remainder nor a group of a numbered part takes: the
# documentation tests, the other integration test programs, and the tests of `flash` and `pattern`
# that no group names.
other_core_tests() {
  local other_targets=() arg
  while IFS= read -r arg; do
    [ -n "$arg" ] && other_targets+=("$arg")
  done < <(other_core_test_targets)
  # Without a target, `cargo test` would run every test of the core here.
  if [ "${#other_targets[@]}" -gt 0 ]; then
    step cargo test --locked -p seizurecheck-core "${other_targets[@]}"
  fi
  step cargo test --locked -p seizurecheck-core --doc
  run_core_target_part flash 0
  run_core_target_part pattern 0
}

# The part that runs other_core_tests: part 0, which compiles the core's library for the other
# crates anyway, except on Linux, where part 0 also runs the checks that read text and builds the
# fuzz target, so part 1 takes them.
other_core_tests_part=0
if [[ "${3:-}" = ubuntu-24.04 ]]; then
  other_core_tests_part=1
fi

# Filter the core crate only. Each other workspace package runs in full on one runner.
part_tests() {
  local part=$1
  if [ "$part" = remainder ]; then
    step cargo test --locked -p seizurecheck-core --lib
    return
  fi
  if [ "$part" -gt 0 ]; then
    if [ -z "${flash_groups[$((part - 1))]}" ] && [ -z "${pattern_groups[$((part - 1))]}" ]; then
      echo "ci/check.sh: part $part has no filter in flash_groups or pattern_groups" >&2
      return 1
    fi
    run_core_target_part flash "$part"
    run_core_target_part pattern "$part"
  fi
  if [ "$part" -eq "$other_core_tests_part" ]; then
    other_core_tests
  fi
}

platform_checks() {
  local part=${1:-} platform=${2:-}
  if [ -n "$part" ] && [ "$part" != 0 ]; then
    # Hosted native jobs set the budget for their dedicated runners. Core-only Linux jobs
    # use the same memory estimator as the full suite without building the entire xtask.
    if [[ "$platform" != macos-15 && "$platform" != windows-2025 ]]; then
      test_memory_limit_linux
    fi
    # Part 1 is the shortest on Windows, where the generator's tests take longest.
    if [ "$part" = 1 ] && [ "$platform" = windows-2025 ]; then
      step cargo test --locked -p seizurecheck-testgen
    fi
    part_tests "$part"
    return
  fi
  # seizurecheck-decode links the FFmpeg libraries this puts in place. It downloads
  # them once and does nothing on a later run.
  step cargo xtask fetch-ffmpeg
  step cargo clippy --locked --workspace --all-targets
  # Only a release builds the musl program. This compiles its allocator with the image's C compiler and
  # checks the code that only that program and its tests have, see
  # docs/adr/0661-the-musl-programs-allocate-with-mimalloc.md.
  # Nothing is linked, so the FFmpeg libraries of this machine are enough.
  if [[ "$platform" != macos-15 && "$platform" != windows-2025 && "$(uname -s)" = Linux ]]; then
    step cargo clippy --locked --package seizurecheck-cli --all-targets --target "$(uname -m)-unknown-linux-musl"
  fi
  test_memory_limit
  local footage_when=
  if [ -n "${SEIZURECHECK_FOOTAGE:-}" ]; then
    footage_when="$(cargo xtask footage-beside)"
  fi
  if [ "$footage_when" = beside ]; then
    start_real_footage
  fi
  if [ -n "$part" ]; then
    local excluded=(--exclude seizurecheck-core)
    if [ "$platform" = windows-2025 ]; then
      excluded+=(--exclude seizurecheck-testgen)
    fi
    step cargo test --locked --workspace "${excluded[@]}"
    part_tests 0
  else
    step cargo test --locked --workspace
  fi
  # The program of this platform gives the report the release archives must give, see
  # docs/adr/0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md.
  # Reuse the xtask and seizurecheck binaries just built by `cargo test --workspace` so Cargo
  # does not relink both under single-package feature graphs.
  local xtask_bin cli_bin
  xtask_bin="$(built_binary xtask)"
  cli_bin="$(built_binary seizurecheck)"
  if [ -n "$xtask_bin" ] && [ -n "$cli_bin" ]; then
    step "$xtask_bin" smoke-test --program "$cli_bin"
  else
    step cargo xtask smoke-test
  fi
  if [ -n "$footage_group" ]; then
    finish_real_footage
  elif [ -n "${SEIZURECHECK_FOOTAGE:-}" ]; then
    step "${real_footage[@]}"
  fi
}

# The fuzz target of the decoder is a workspace of its own, which the checks above leave out.
# It builds only where cargo-fuzz runs, as in the container of ci/run; running it is a separate
# step, see docs/agents/testing.md.
fuzz_target_checks() {
  step cargo fmt --check --manifest-path crates/seizurecheck-decode/fuzz/Cargo.toml
  # cargo-fuzz has no --locked and writes the lockfile again, so this checks it first.
  step cargo fetch --locked --manifest-path crates/seizurecheck-decode/fuzz/Cargo.toml
  step cargo fuzz build -s none --fuzz-dir crates/seizurecheck-decode/fuzz decode
}

if [ "${1:-}" = parts ]; then
  seq 0 "$part_count"
  echo remainder
  exit 0
fi

ci/check-environment.sh
part="${2:-}"
# At most two digits, so that the comparison cannot overflow.
if [ -n "$part" ] &&
  ! [[ "$part" = remainder ]] &&
  ! [[ "$part" =~ ^(0|[1-9][0-9]?)$ && "$part" -le $part_count ]]; then
  echo "ci/check.sh: there is no part $part; the parts are 0 to $part_count and remainder" >&2
  exit 64
fi

case "${1:-all}" in
  all)
    if [ -n "$part" ] && [ "$part" != 0 ]; then
      platform_checks "$part" "${3:-}"
    else
      portable_checks
      platform_checks "$part" "${3:-}"
      # The README shows the demo's text; it must be what the program prints now. Once is
      # enough: the platform jobs compare the verdicts themselves.
      cli_bin="$(built_binary seizurecheck)"
      if [ -n "$cli_bin" ]; then
        step env SEIZURECHECK_PROGRAM="$cli_bin" docs/demo/record.sh check
      else
        step docs/demo/record.sh check
      fi
      fuzz_target_checks
    fi
    ;;
  platform)
    platform_checks "$part" "${3:-}"
    ;;
  *)
    echo "usage: ci/check.sh [all|platform] [<part>], or ci/check.sh parts" >&2
    exit 64
    ;;
esac

printf '\nAll checks passed.\n'
