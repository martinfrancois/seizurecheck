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

# The workflow tells a finding from an error of gh by the stream, so these keep them apart.
issue_sh_separate_streams() {
  jq -s . "$BATS_TEST_TMPDIR/nodes" >"$GH_FAKE_ISSUES"
  run --separate-stderr bash "$repository_root/ci/issue.sh" "$@"
}

calls() {
  cat "$GH_FAKE_CALLS"
}

@test "an assigned issue in Todo that can start goes to In progress and is no longer offered" {
  issue 7 Todo 1 "enhancement,help wanted,good first issue" 0 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#7: In progress; removed help wanted, good first issue" ]
  [ "$(calls)" = "issue edit [7] [--repo] [example/repository] [--remove-label] [help wanted,good first issue]
set status I_7 S_progress" ]
}

@test "an assigned issue in Backlog that can start goes to In progress" {
  issue 8 Backlog 1 "bug" 0 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#8: In progress" ]
  [ "$(calls)" = "set status I_8 S_progress" ]
}

@test "an assigned issue that is blocked, waits for an issue or is not triaged keeps its status" {
  issue 9 Backlog 1 "blocked,needs human review" 0 ""
  issue 10 Todo 1 "" 1 ""
  issue 11 Todo 1 "needs triage" 0 ""
  issue 12 Backlog 1 "blocked,needs upstream" 0 "OPEN"
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "no open issue of example/repository needed a correction" ]
  [ "$(calls)" = "" ]
}

@test "an issue In progress without an assignee goes back to Todo and is offered" {
  issue 13 "In progress" 0 "enhancement" 0 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#13: Todo; added help wanted" ]
  [ "$(calls)" = "issue edit [13] [--repo] [example/repository] [--add-label] [help wanted]
set status I_13 S_todo" ]
}

@test "an issue In progress without an assignee that already has help wanted gets no label" {
  issue 14 "In progress" 0 "help wanted" 0 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#14: Todo" ]
  [ "$(calls)" = "set status I_14 S_todo" ]
}

@test "an issue In progress without an assignee that has only good first issue gets help wanted" {
  issue 15 "In progress" 0 "good first issue" 0 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#15: Todo; added help wanted" ]
  [ "$(calls)" = "issue edit [15] [--repo] [example/repository] [--add-label] [help wanted]
set status I_15 S_todo" ]
}

@test "an issue In progress without an assignee that is blocked goes to Backlog, not offered" {
  issue 16 "In progress" 0 "blocked,needs research,help wanted" 0 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#16: Backlog; removed help wanted" ]
  [ "$(calls)" = "issue edit [16] [--repo] [example/repository] [--remove-label] [help wanted]
set status I_16 S_backlog" ]
}

@test "an issue In progress without an assignee that waits for an issue goes to Todo, not offered" {
  issue 17 "In progress" 0 "good first issue" 2 ""
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#17: Todo; removed good first issue" ]
  [ "$(calls)" = "issue edit [17] [--repo] [example/repository] [--remove-label] [good first issue]
set status I_17 S_todo" ]
}

@test "an issue In progress without an assignee that is not triaged or has an open pull request stays" {
  issue 18 "In progress" 0 "needs triage" 0 ""
  issue 19 "In progress" 0 "" 0 "OPEN"
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "no open issue of example/repository needed a correction" ]
  [ "$(calls)" = "" ]
}

@test "an assigned issue with an open pull request that closes it goes to In review" {
  issue 20 "In progress" 1 "" 0 "OPEN"
  issue 21 Todo 1 "help wanted" 0 "MERGED,OPEN"
  issue 22 Backlog 1 "" 0 "OPEN"
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "#20: In review
#21: In review; removed help wanted
#22: In review" ]
  [ "$(calls)" = "set status I_20 S_review
issue edit [21] [--repo] [example/repository] [--remove-label] [help wanted]
set status I_21 S_review
set status I_22 S_review" ]
}

@test "a pull request that is not open, or an issue nobody holds, leaves the status as it is" {
  issue 23 "In progress" 1 "" 0 "CLOSED"
  issue 24 "In progress" 1 "" 0 "MERGED"
  issue 25 Todo 0 "" 0 "OPEN"
  issue 26 "In review" 1 "" 0 "OPEN"
  issue_sh correct
  [ "$status" -eq 0 ]
  [ "$output" = "no open issue of example/repository needed a correction" ]
  [ "$(calls)" = "" ]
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
    # Not `run`, which drops trailing newlines: the workflow counts every byte on standard output.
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
  issue 33 "In review" 1 "bug,priority high,size M" 0 "OPEN"
  issue_sh audit
  [ "$status" -eq 0 ]
  [ "$output" = "every open issue of example/repository keeps the rules of docs/agents/issue-triage.md" ]
  [ "$(calls)" = "" ]
}
