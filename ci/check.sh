#!/usr/bin/env bash
# The checks CI runs, in one place. ci/run executes this file in the CI
# container; .github/workflows/ci.yml calls it on every platform.
#
#   ci/check.sh            every check
#   ci/check.sh platform   only the checks that compile and run the code
#
# The macOS and Windows jobs run `platform`. The other checks read text that
# is the same on every platform, so the Linux job runs them once.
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
  cargo about generate --frozen --manifest-path crates/psecheck-cli/Cargo.toml \
    -c release/about.toml release/about.hbs -o "$written" || status=$?
  if [ "$status" -eq 0 ] && ! diff -u release/THIRD-PARTY.txt "$written"; then
    echo "release/THIRD-PARTY.txt is out of date: run the command in docs/releasing.md" >&2
    status=1
  fi
  rm -f "$written"
  return "$status"
}

# The flash and pattern tests of the core run their analyses within a memory limit, 1.8 GB unless
# PSECHECK_TEST_MEMORY_MB names another. Under a larger one more analyses run side by side, and
# the two test programs, which take most of this script's time, finish sooner. When the caller
# named no limit, the task works one out from the processors and the free memory of this
# machine. Without these lines every machine checks under 1.8 GB again. See
# docs/adr/0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md
test_memory_limit() {
  # An empty value is a value: the tests refuse it, as they refuse any other that is no number.
  if [ -z "${PSECHECK_TEST_MEMORY_MB+set}" ]; then
    printf '\n==> cargo xtask test-memory\n'
    PSECHECK_TEST_MEMORY_MB="$(cargo xtask test-memory)"
    export PSECHECK_TEST_MEMORY_MB
  fi
}

portable_checks() {
  step cargo fmt --all --check
  step cargo xtask check-adr
  step openspec validate --all --strict --no-interactive
  step cargo deny --locked check
  step third_party_is_current
  step actionlint
  step shellcheck ci/check.sh ci/run ci/in-container.sh ci/issue.sh \
    ci/fuzz-run.sh ci/fuzz-build-ffmpeg.sh ci/fuzz-check-instrumentation.sh \
    crates/psecheck-decode/tests/fixtures/generate.sh \
    crates/psecheck-testgen/vendor/update-pse-test-media.sh
  step python3 ci/test-fuzz-monitor.py
}

platform_checks() {
  # psecheck-decode links the FFmpeg libraries this puts in place. It downloads
  # them once and does nothing on a later run.
  step cargo xtask fetch-ffmpeg
  step cargo clippy --locked --workspace --all-targets
  test_memory_limit
  step cargo test --locked --workspace
  # The program of this platform gives the report the release archives must give, see
  # docs/adr/0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md
  step cargo xtask smoke-test
  # The real footage runs only where its directory is named, and only from what that directory
  # already holds: a check must not download about 75 MB on every run.
  if [ -n "${PSECHECK_FOOTAGE:-}" ]; then
    step cargo xtask real-footage --offline harmless
  fi
}

# The fuzz target of the decoder is a workspace of its own, which the checks above leave out.
# It builds only where cargo-fuzz runs, as in the container of ci/run; running it is a separate
# step, see docs/agents/testing.md.
fuzz_target_checks() {
  step cargo fmt --check --manifest-path crates/psecheck-decode/fuzz/Cargo.toml
  # cargo-fuzz has no --locked and writes the lockfile again, so this checks it first.
  step cargo fetch --locked --manifest-path crates/psecheck-decode/fuzz/Cargo.toml
  step cargo fuzz build -s none --fuzz-dir crates/psecheck-decode/fuzz decode
  # Rust ASan builds separately; native instrumentation is the manual fuzz build.
  step cargo +"$(sed -n 's/^ARG FUZZ_NIGHTLY=//p' ci/Containerfile)" fuzz build -s address \
    --target "$(rustc -vV | sed -n 's/^host: //p')" \
    --fuzz-dir crates/psecheck-decode/fuzz decode
}

case "${1:-all}" in
  all)
    portable_checks
    platform_checks
    fuzz_target_checks
    ;;
  platform)
    platform_checks
    ;;
  *)
    echo "usage: ci/check.sh [all|platform]" >&2
    exit 64
    ;;
esac

printf '\nAll checks passed.\n'
