#!/usr/bin/env bats
# Tests of ci/issue.sh against ci/tests/gh, which answers its GraphQL queries from the open issues
# a test writes and records every change the script asks GitHub for.

bats_require_minimum_version 1.5.0

setup() {
  repository_root=$(cd "$BATS_TEST_DIRNAME/../.." && pwd)
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  cp "$BATS_TEST_DIRNAME/gh" "$BATS_TEST_TMPDIR/bin/gh"
  PATH="$BATS_TEST_TMPDIR/bin:$PATH"
  export GH_REPO=example/repository
  export GH_FAKE_ISSUES="$BATS_TEST_TMPDIR/issues.json"
  export GH_FAKE_CALLS="$BATS_TEST_TMPDIR/calls"
  : >"$BATS_TEST_TMPDIR/nodes"
  : >"$GH_FAKE_CALLS"
}

# issue <number> <status, or "" for none> <assignees> <labels, comma separated>
#       <open issues that block it> <states of the pull requests that close it, comma separated>
issue() {
  jq -n --argjson number "$1" --arg status "$2" --argjson assignees "$3" --arg labels "$4" \
    --argjson blocked_by "$5" --arg pulls "$6" '{
      number: $number,
      id: "I_\($number)",
      title: "Issue \($number)",
      status: (if $status == "" then null else {name: $status} end),
      assignees: {totalCount: $assignees},
      labels: {nodes: [$labels | split(",")[] | select(. != "") | {name: .}]},
      issueDependenciesSummary: {blockedBy: $blocked_by},
      closedByPullRequestsReferences: {nodes: [$pulls | split(",")[] | select(. != "") | {state: .}]}
    }' >>"$BATS_TEST_TMPDIR/nodes"
}

issue_sh() {
  jq -s . "$BATS_TEST_TMPDIR/nodes" >"$GH_FAKE_ISSUES"
  run bash "$repository_root/ci/issue.sh" "$@"
}

# Findings go to the workflow summary. Errors from gh go to its log.
issue_sh_separate_streams() {
  jq -s . "$BATS_TEST_TMPDIR/nodes" >"$GH_FAKE_ISSUES"
  run --separate-stderr bash "$repository_root/ci/issue.sh" "$@"
}

calls() {
  cat "$GH_FAKE_CALLS"
}

@test "assignment and closing pull requests update status and preserve contributor eligibility" {
  issue 7 Todo 1 "bug,priority low,size S,help wanted,good first issue" 0 ""
  issue 8 Backlog 1 "bug,priority low,size S" 0 ""
  issue 9 "In progress" 1 "bug,priority low,size S" 0 "OPEN"
  issue 10 "In review" 1 "bug,priority low,size S" 0 "CLOSED"
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$(calls)" = "set status I_7 S_progress
set status I_8 S_progress
set status I_9 S_review
set status I_10 S_progress" ]
}

@test "releasing the last assignee returns ready work to Todo without changing who can claim it" {
  issue 13 "In progress" 0 "enhancement,priority medium,size S" 0 ""
  issue 14 "In progress" 0 "bug,priority low,size S,help wanted" 0 ""
  issue 15 "In review" 0 "bug,priority low,size S" 0 "CLOSED"
  issue 16 "In progress" 0 "bug,priority low,size S,blocked,needs research,help wanted" 0 ""
  issue 17 "In progress" 0 "bug,priority low,size S,good first issue" 2 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$(calls)" = "set status I_13 S_todo
set status I_14 S_todo
set status I_15 S_todo
issue edit [16] [--repo] [example/repository] [--remove-label] [help wanted]
set status I_16 S_backlog
issue edit [17] [--repo] [example/repository] [--remove-label] [good first issue]
set status I_17 S_backlog" ]
}

@test "an unassigned closing pull request is left for its author or a maintainer to claim" {
  issue 19 Todo 0 "bug,priority low,size S,help wanted" 0 "OPEN"
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$(calls)" = "set status I_19 S_backlog" ]
}

@test "with no open issue there is nothing to correct and nothing to report" {
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "no open issue of example/repository needed a correction" ]
  issue_sh audit
  [ "$status" -eq 0 ]
  [ "$output" = "every open issue of example/repository keeps the rules of docs/agents/issue-triage.md" ]
  [ "$(calls)" = "" ]
}

@test "the audit lists an issue that breaks a rule on standard output and fails" {
  issue 30 "In progress" 0 "enhancement,priority low,size S" 0 ""
  issue 31 "In review" 1 "enhancement,priority low,size S" 0 "MERGED"
  issue_sh_separate_streams audit
  [ "$status" -eq 1 ]
  [ "$output" = "#30 Issue 30
  - is In progress without an assignee
#31 Issue 31
  - is In review without an open pull request that closes it" ]
  [ "$stderr" = "" ]
  [ "$(calls)" = "" ]
}

@test "an error of gh fails the audit and the corrections with nothing on standard output" {
  issue 34 "In progress" 0 "" 0 ""
  jq -s . "$BATS_TEST_TMPDIR/nodes" >"$GH_FAKE_ISSUES"
  export GH_FAKE_FAIL="HTTP 502: Bad Gateway"
  for command in audit correct; do
    # Check the file itself so a stray newline on standard output also fails the test.
    status=0
    bash "$repository_root/ci/issue.sh" "$command" >"$BATS_TEST_TMPDIR/out" \
      2>"$BATS_TEST_TMPDIR/err" || status=$?
    [ "$status" -eq 1 ]
    [ ! -s "$BATS_TEST_TMPDIR/out" ]
    [ "$(cat "$BATS_TEST_TMPDIR/err")" = "HTTP 502: Bad Gateway" ]
  done
  [ "$(calls)" = "" ]
}

@test "the audit passes when every open issue keeps the rules" {
  issue 32 Todo 0 "enhancement,priority low,size S,help wanted" 0 ""
  issue 36 Backlog 0 "bug,needs triage" 0 ""
  issue 37 Backlog 1 "bug,fuzzed" 0 ""
  issue 35 Todo 0 "bug,priority low,size S" 0 ""
  issue 33 "In review" 1 "bug,priority high,size M" 0 "OPEN"
  issue_sh audit
  [ "$status" -eq 0 ]
  [ "$output" = "every open issue of example/repository keeps the rules of docs/agents/issue-triage.md" ]
  [ "$(calls)" = "" ]
}

@test "new and backlogged ready issues enter Todo; a dependency keeps work in Backlog" {
  issue 40 "" 0 "bug,priority low,size S" 0 ""
  issue 41 Backlog 0 "documentation,priority medium,size XS,help wanted" 0 ""
  issue 42 Todo 0 "bug,priority low,size S,help wanted" 1 ""
  issue 43 "" 0 "enhancement,needs triage" 0 ""
  issue 44 "" 0 "bug" 0 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#40: Todo
#41: Todo
#42: Backlog; removed help wanted
#43: Backlog
#44: Backlog" ]
}


@test "a close during the sweep is preserved and an estimate edit keeps the contributor label" {
  issue 49 Backlog 0 "bug,priority low,size S" 0 ""
  issue 50 Todo 0 "bug,priority low,priority medium,size S,help wanted" 0 ""
  export GH_FAKE_CLOSED=49
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$(calls)" = "set status I_50 S_backlog" ]
}
