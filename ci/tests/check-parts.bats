#!/usr/bin/env bats

bats_require_minimum_version 1.5.0

setup() {
  export GITHUB_REPOSITORY=example/repository GITHUB_RUN_ID=42 GITHUB_RUN_ATTEMPT=2
  export OS=windows-2025 RUN=42
  export -f gh sleep
  cd "$BATS_TEST_DIRNAME/../.." || return 1
}

# Each read gets the next answer. Repeat the last one until the check stops.
answers() {
  printf '%s\n' "$@" >"$BATS_TEST_TMPDIR/answers"
  : >"$BATS_TEST_TMPDIR/reads"
  : >"$BATS_TEST_TMPDIR/waits"
}

gh() {
  local endpoint="repos/example/repository/actions/runs/$RUN/jobs?filter=latest"
  if [[ "$1 $2 $3 $4" != "api --paginate $endpoint --jq" ]]; then
    echo "unexpected gh call: gh $*" >&2
    return 1
  fi
  local read_number answer
  echo "$3" >>"$BATS_TEST_TMPDIR/reads"
  read_number=$(wc -l <"$BATS_TEST_TMPDIR/reads")
  answer=$(head -n "$read_number" "$BATS_TEST_TMPDIR/answers" | tail -n 1)
  # Part 2 of this platform changes between reads. All parts ran on attempt 1.
  jq -n --arg answer "${answer/504/success}" '{
    jobs: [
      {name: "Part 2 on ubuntu-24.04", conclusion: "failure"},
      {name: "Check on windows-2025", conclusion: null, run_attempt: 2},
      (["0", "1", "2", "3", "remainder"][] |
        select(. != "2" or $answer != "missing") |
        {name: "Part \(.) on windows-2025", run_attempt: 1,
         conclusion: (if . != "2" then "success" elif $answer == "null" then null else $answer end)})
    ]
  }' | jq -r "$5"
  # A later page failed after gh had printed all the required jobs.
  if [ "$answer" = 504 ]; then
    echo "gh: Gateway Timeout (HTTP 504)" >&2
    return 1
  fi
}

sleep() {
  [ "$1" = 10 ] || return 1
  echo "$1" >>"$BATS_TEST_TMPDIR/waits"
}

attempts() {
  [ "$(wc -l <"$BATS_TEST_TMPDIR/reads")" -eq "$1" ]
  [ "$(wc -l <"$BATS_TEST_TMPDIR/waits")" -eq "$(($1 - 1))" ]
}

@test "rerunning the summary accepts the latest successful parts from the preceding attempt" {
  answers success
  run -0 ci/check-parts.sh "$OS" "$RUN"
  attempts 1
  [[ "$output" == *"Part remainder on windows-2025: success"* ]]
}

@test "the summary retries a 504 on the run whose tree passed" {
  export GITHUB_RUN_ID=71
  answers 504 success
  run -0 ci/check-parts.sh "$OS" "$RUN"
  attempts 2
  [[ "$output" == *"HTTP 504"*"Part 2 on windows-2025: success"* ]]
}

@test "the summary waits for a missing part to appear" {
  answers missing success
  run -0 ci/check-parts.sh "$OS" "$RUN"
  attempts 2
}

@test "the summary retries a null conclusion and accepts a later success" {
  answers null success
  run -0 ci/check-parts.sh "$OS" "$RUN"
  attempts 2
}

@test "a complete result on the last read passes after mixed errors" {
  answers null missing 504 null null null success
  run -0 ci/check-parts.sh "$OS" "$RUN"
  attempts 7
  [[ "$output" == *"Part 2 on windows-2025: success"* ]]
}

@test "a failed, cancelled or skipped part fails the summary without another read" {
  for conclusion in failure cancelled skipped; do
    answers "$conclusion" success
    run -1 ci/check-parts.sh "$OS" "$RUN"
    attempts 1
    [[ "$output" == *"Part 2 on windows-2025: $conclusion"* ]]
  done
}

@test "a missing part, null conclusion or API error still fails after the last read" {
  for answer in missing null 504; do
    answers "$answer"
    run -1 ci/check-parts.sh "$OS" "$RUN"
    attempts 7
  done
}
