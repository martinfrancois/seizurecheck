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

portable_checks() {
  step cargo fmt --all --check
  step cargo xtask check-adr
  step openspec validate --all --strict --no-interactive
  step cargo deny --locked check
  step actionlint
  step shellcheck ci/check.sh ci/run \
    crates/psecheck-decode/tests/fixtures/generate.sh \
    crates/psecheck-testgen/vendor/update-pse-test-media.sh
}

platform_checks() {
  # psecheck-decode links the FFmpeg libraries this puts in place. It downloads
  # them once and does nothing on a later run.
  step cargo xtask fetch-ffmpeg
  step cargo clippy --locked --workspace --all-targets
  step cargo test --locked --workspace
}

case "${1:-all}" in
  all)
    portable_checks
    platform_checks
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
