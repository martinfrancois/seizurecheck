#!/usr/bin/env bash
# Keeps an issue's status, assignee and labels in step with the work on it, and checks every open
# issue against docs/agents/issue-triage.md. Needs the GitHub CLI, signed in. Runs on the host,
# not in the CI container.
# Why: docs/adr/0301-an-issue-shows-its-state-through-its-status-field.md.
#
# The GraphQL and jq programs name their own variables with a dollar sign, which the shell must
# leave alone.
# shellcheck disable=SC2016
set -euo pipefail

usage() {
  cat >&2 <<'EOF'
usage: ci/issue.sh start <number> [note]         take an issue: assign yourself, status In progress
       ci/issue.sh review <number>               a pull request that closes it is open: In review
       ci/issue.sh stop <number> backlog|todo    give an issue back: unassign yourself, set the status
       ci/issue.sh status <number> backlog|todo  set the status of an issue nobody works on
       ci/issue.sh correct                       set the status where the rules leave one choice
       ci/issue.sh audit                         list every open issue that breaks a rule

An account that may not change the issue gets a comment on it from `start` and `stop` instead.
`start` writes `/take`, which the claim workflow answers, and the note on the next line.
EOF
  exit 2
}

case "${1:-} $#" in
  "start 2" | "start 3" | "review 2" | "correct 1" | "audit 1") ;;
  "stop 3" | "status 3")
    case $3 in
      backlog) waiting_status=Backlog ;;
      todo) waiting_status=Todo ;;
      *) usage ;;
    esac
    ;;
  *) usage ;;
esac
if [ "$1" != audit ] && [ "$1" != correct ] && ! [[ $2 =~ ^[0-9]+$ ]]; then
  usage
fi

# The repository is the one this script lives in, wherever it is called from, unless GH_REPO
# names another.
cd "$(dirname "${BASH_SOURCE[0]}")/.."
repo=${GH_REPO:-$(gh repo view --json nameWithOwner --jq .nameWithOwner)}
owner=${repo%/*}
name=${repo#*/}

# Sets issue_id, may_set (whether this account may set the status), blocked (the label),
# waits_for_an_issue (an issue that blocks it is open) and taken_by (assignees other than this
# account, separated by commas).
load_issue() {
  local facts
  facts=$(gh api graphql -f owner="$owner" -f name="$name" -F number="$1" -f query='
    query($owner: String!, $name: String!, $number: Int!) {
      viewer { login }
      repository(owner: $owner, name: $name) {
        issue(number: $number) {
          id
          viewerCanSetStatus
          labels(first: 50) { nodes { name } }
          assignees(first: 10) { nodes { login } }
          issueDependenciesSummary { blockedBy }
        }
      }
    }' --jq '
    .data.viewer.login as $me
    | .data.repository.issue
    | [ .id,
        .viewerCanSetStatus,
        any(.labels.nodes[]; .name == "blocked"),
        (.issueDependenciesSummary.blockedBy // 0) > 0,
        ([.assignees.nodes[].login | select(. != $me)] | join(","))
      ]
    | map(tostring) | join(" ")')
  read -r issue_id may_set blocked waits_for_an_issue taken_by <<<"$facts"
}

set_status() {
  local wanted=$1 status_id
  status_id=$(gh api graphql -f owner="$owner" -f name="$name" -f query='
    query($owner: String!, $name: String!) {
      repository(owner: $owner, name: $name) { planningStatuses(first: 50) { nodes { id name } } }
    }' --jq "(.data.repository.planningStatuses.nodes // [])[] | select(.name == \"$wanted\") | .id")
  if [ -z "$status_id" ]; then
    echo "$repo has no issue status named \"$wanted\"" >&2
    exit 1
  fi
  gh api graphql -f issue="$issue_id" -f status="$status_id" -f query='
    mutation($issue: ID!, $status: ID!) {
      setIssueStatus(input: {issueId: $issue, statusId: $status}) { issue { number } }
    }' --silent
}

# A blocked issue has the status Backlog, whatever was asked for.
backlog_when_blocked() {
  if [ "$blocked" = true ] && [ "$waiting_status" != Backlog ]; then
    echo "the issue is blocked, so its status becomes Backlog, not $waiting_status" >&2
    waiting_status=Backlog
  fi
}

start() {
  local number=$1 note=${2:-}
  load_issue "$number"
  if [ -n "$taken_by" ]; then
    echo "#$number is already taken by $taken_by. Ask on the issue before you work on it." >&2
    exit 1
  fi
  if [ "$blocked" = true ] || [ "$waits_for_an_issue" = true ]; then
    echo "#$number is blocked or waits for an open issue, so it cannot start yet." >&2
    exit 1
  fi
  if [ "$may_set" != true ]; then
    # The claim workflow (.github/workflows/claim-issue.yml) assigns the commenter for a line
    # that reads `/take`, or replies with the reason it cannot.
    gh issue comment "$number" --repo "$repo" --body "/take${note:+
$note}"
    echo "#$number: this account may not assign or set a status, so a /take comment claims it." \
      "The claim bot's reply on the issue says whether you are assigned."
    return
  fi
  gh issue edit "$number" --repo "$repo" --add-assignee @me \
    --remove-label "help wanted,good first issue" >/dev/null
  set_status "In progress"
  echo "#$number: assigned to you, In progress"
}

review() {
  local number=$1
  load_issue "$number"
  if [ "$may_set" != true ]; then
    echo "#$number: this account may not set a status. The pull request shows the review." >&2
    return
  fi
  set_status "In review"
  echo "#$number: In review"
}

stop() {
  local number=$1
  load_issue "$number"
  if [ "$may_set" != true ]; then
    gh issue comment "$number" --repo "$repo" --body "I've stopped working on this."
    echo "#$number: a comment says that you stopped. Write there what you learned and what is left."
    return
  fi
  gh issue edit "$number" --repo "$repo" --remove-assignee @me >/dev/null
  if [ -n "$taken_by" ]; then
    echo "#$number: you are unassigned. $taken_by still works on it, so its status stays."
    return
  fi
  backlog_when_blocked
  set_status "$waiting_status"
  if [ "$blocked" = false ] && [ "$waits_for_an_issue" = false ]; then
    gh issue edit "$number" --repo "$repo" --add-label "help wanted" >/dev/null
  fi
  echo "#$number: unassigned, $waiting_status. Write on the issue what you learned and what is left."
}

status() {
  local number=$1
  load_issue "$number"
  if [ "$may_set" != true ]; then
    echo "#$number: this account may not set a status. The maintainer sets it." >&2
    return
  fi
  backlog_when_blocked
  set_status "$waiting_status"
  echo "#$number: $waiting_status"
}

# Runs the jq program it is given on every open issue, with these facts of the issue bound:
# $labels, $status ("none" when it has none), $blocked (the label), $waits_for_an_issue (an issue
# that blocks it is open), $assigned, $started (In progress or In review), $offered (`help wanted`
# or `good first issue`) and $pull_request_open (an open pull request closes it).
# closedByPullRequestsReferences lists open pull requests only, unless asked for closed ones too.
open_issues() {
  gh api graphql --paginate -f owner="$owner" -f name="$name" -f query='
    query($owner: String!, $name: String!, $endCursor: String) {
      repository(owner: $owner, name: $name) {
        issues(states: OPEN, first: 50, after: $endCursor) {
          pageInfo { hasNextPage endCursor }
          nodes {
            number
            id
            title
            status { name }
            assignees { totalCount }
            labels(first: 50) { nodes { name } }
            issueDependenciesSummary { blockedBy }
            closedByPullRequestsReferences(first: 10) { nodes { state } }
          }
        }
      }
    }' --jq '
    .data.repository.issues.nodes[]
    | [.labels.nodes[].name] as $labels
    | (.status.name // "none") as $status
    | ($labels | index("blocked") != null) as $blocked
    | ((.issueDependenciesSummary.blockedBy // 0) > 0) as $waits_for_an_issue
    | (.assignees.totalCount > 0) as $assigned
    | ($status == "In progress" or $status == "In review") as $started
    | ([$labels[] | select(IN("help wanted", "good first issue"))]) as $offered_labels
    | ($offered_labels | length > 0) as $offered
    | ([.closedByPullRequestsReferences.nodes[] | select(.state == "OPEN")] | length > 0)
      as $pull_request_open
    | '"$1"
}

# Sets the status of each open issue for which docs/agents/issue-triage.md leaves one choice, from
# the issue's state as it is now, whatever event led here. An issue can start when it is not
# blocked, no issue that blocks it is open and it does not have `needs triage`.
# - assigned, Backlog or Todo, can start, no open pull request closes it: In progress, without
#   `help wanted` and `good first issue`;
# - assigned, Backlog, Todo or In progress, can start, an open pull request closes it: In review,
#   without those labels;
# - In progress, nobody assigned, triaged, no open pull request closes it: Todo, or Backlog when
#   blocked, with `help wanted` when it can start and without both labels when it waits.
# The labels change before the status, so that a run that stops between the two leaves a state the
# next run corrects. The workflow .github/workflows/issue-audit.yml runs this before the audit. See
# docs/adr/0372-a-workflow-corrects-the-issue-status-where-the-rules-leave-one-choice.md
correct() {
  local corrections number wanted remove add
  local -a edit
  # One line per issue to correct: number, id, status, labels to remove, label to add. The
  # separator is the unit separator, so that an empty field stays a field for `read`.
  corrections=$(open_issues '
    ($labels | index("needs triage") != null) as $untriaged
    | ($blocked or $waits_for_an_issue) as $waiting
    | ($waiting or $untriaged | not) as $can_start
    | ($offered_labels | join(",")) as $remove_offer
    | if $assigned and $can_start and $pull_request_open
        and IN($status; "Backlog", "Todo", "In progress")
      then [.number, .id, "In review", $remove_offer, ""]
      elif $assigned and $can_start and IN($status; "Backlog", "Todo")
      then [.number, .id, "In progress", $remove_offer, ""]
      elif ($assigned | not) and $status == "In progress" and ($untriaged | not)
        and ($pull_request_open | not)
      then [.number, .id, (if $blocked then "Backlog" else "Todo" end),
        (if $waiting then $remove_offer else "" end),
        (if $waiting or ($labels | index("help wanted") != null) then "" else "help wanted" end)]
      else empty end
    | map(tostring) | join("\u001f")')
  if [ -z "$corrections" ]; then
    echo "no open issue of $repo needed a correction"
    return
  fi
  while IFS=$'\x1f' read -r number issue_id wanted remove add; do
    edit=()
    if [ -n "$remove" ]; then
      edit+=(--remove-label "$remove")
    fi
    if [ -n "$add" ]; then
      edit+=(--add-label "$add")
    fi
    if [ "${#edit[@]}" -gt 0 ]; then
      gh issue edit "$number" --repo "$repo" "${edit[@]}" >/dev/null
    fi
    set_status "$wanted"
    echo "#$number: $wanted${remove:+; removed ${remove//,/, }}${add:+; added $add}"
  done <<<"$corrections"
}

audit() {
  local found
  found=$(open_issues '
    def rule(broken; text): if broken then text else empty end;
    . as $issue
    | ([$labels[] | select(IN("needs human review", "needs research", "needs public repository",
        "needs upstream", "needs real media"))] | length) as $reasons
    | ($blocked or $waits_for_an_issue or $assigned or $started) as $taken_or_waiting
    | [
        rule($status == "none"; "has no status"),
        rule([$labels[] | select(startswith("priority "))] | length != 1;
          "needs exactly one priority label"),
        rule([$labels[] | select(startswith("size "))] | length != 1;
          "needs exactly one size label"),
        rule([$labels[] | select(IN("bug", "enhancement", "documentation"))] | length != 1;
          "needs exactly one of bug, enhancement and documentation"),
        rule($labels | index("needs triage") != null;
          "still has needs triage: set its labels and its status, then remove it"),
        rule(($labels | index("release blocker") != null)
          and ($labels | index("priority high") == null);
          "is a release blocker without priority high"),
        rule($blocked and $reasons == 0; "is blocked without a label that names what it waits for"),
        rule(($blocked | not) and $reasons > 0; "names what it waits for without the blocked label"),
        rule($blocked and $status != "Backlog" and $status != "none";
          "is blocked, so its status is Backlog, not \($status)"),
        rule($waits_for_an_issue and $started; "is \($status) while an issue that blocks it is open"),
        rule($started and ($assigned | not); "is \($status) without an assignee"),
        rule($status == "In review" and ($pull_request_open | not);
          "is In review without an open pull request that closes it"),
        rule($offered and $taken_or_waiting;
          "has help wanted or good first issue although nobody can take it now"),
        rule(($offered | not) and ($taken_or_waiting | not);
          "is ready and unassigned without help wanted")
      ]
    | select(length > 0)
    | "#\($issue.number) \($issue.title[0:70])\n" + (map("  - " + .) | join("\n"))')
  if [ -n "$found" ]; then
    printf '%s\n' "$found"
    exit 1
  fi
  echo "every open issue of $repo keeps the rules of docs/agents/issue-triage.md"
}

case $1 in
  start) start "$2" "${3:-}" ;;
  review) review "$2" ;;
  correct) correct ;;
  stop) stop "$2" ;;
  status) status "$2" ;;
  audit) audit ;;
esac
