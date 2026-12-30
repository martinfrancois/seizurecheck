#!/usr/bin/env bats
# Tests of .github/workflows/continuous-fuzzing.yml. ClusterFuzzLite can list the artifacts of the
# repository without an end, which uses up the GitHub requests that claims and releases need.

bats_require_minimum_version 1.5.0

setup() {
  workflow="$BATS_TEST_DIRNAME/../../.github/workflows/continuous-fuzzing.yml"
}

# run-clusterfuzzlite hands GITHUB_TOKEN to the container when it is set, at whichever level of the
# workflow.
@test "the workflow gives the fuzzer no GitHub token" {
  run -0 grep -F 'run: scripts/fuzz-findings/run-clusterfuzzlite' "$workflow"
  run -1 grep -nE '\bGITHUB_TOKEN["'\'']?[[:space:]]*[:=]' "$workflow"
}

# The step that builds the fuzzer clones with a token, so it must not start that search.
@test "the build of the fuzzer looks for no coverage report" {
  run -0 grep -cF 'google/clusterfuzzlite/actions/build_fuzzers@' "$workflow"
  [ "$output" -eq 1 ]
  run -0 grep -x ' *keep-unaffected-fuzz-targets: true' "$workflow"
}
