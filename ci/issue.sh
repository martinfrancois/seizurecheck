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
       ci/issue.sh stop <number>                 unassign yourself and set the status from readiness
       ci/issue.sh status <number>               update the status of an issue
       ci/issue.sh correct                       set the status where the rules leave one choice
       ci/issue.sh audit                         list every open issue that breaks a rule

An account that may not change the issue gets a comment on it from `start` and `stop` instead.
`start` writes `/take`, which the claim workflow answers, and the note on the next line.
`stop` writes `/untake`, which the claim workflow answers too.
EOF
  exit 2
}

case "${1:-} $#" in
  "start 2" | "start 3" | "review 2" | "stop 2" | "status 2" | "correct 1" | "audit 1") ;;
  "stop 3" | "status 3")
    [[ $3 == backlog || $3 == todo ]] || usage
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

# Used by both the interactive start command and the Actions workflow.
triaged_filter='($labels | index("needs triage") == null
        and (map(select(startswith("priority "))) | length == 1)
        and (map(select(startswith("size "))) | length == 1)
        and (map(select(IN("bug", "enhancement", "documentation"))) | length == 1))'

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
    | [.labels.nodes[].name] as $labels
    | [ .id,
        .viewerCanSetStatus,
        (any(.labels.nodes[]; .name == "blocked") or ('"$triaged_filter"' | not)),
        (.issueDependenciesSummary.blockedBy // 0) > 0,
        ([.assignees.nodes[].login | select(. != $me)] | join(","))
      ]
    | map(tostring) | join(" ")')
  read -r issue_id may_set blocked waits_for_an_issue taken_by <<<"$facts"
}

set_status() {
  local wanted=$1 number=$2 status_id
  status_id=$(gh api graphql -f owner="$owner" -f name="$name" -f query='
    query($owner: String!, $name: String!) {
      repository(owner: $owner, name: $name) { planningStatuses(first: 50) { nodes { id name } } }
    }' --jq "(.data.repository.planningStatuses.nodes // [])[] | select(.name == \"$wanted\") | .id")
  if [ -z "$status_id" ]; then
    echo "$repo has no issue status named \"$wanted\"" >&2
    exit 1
  fi
  # A close during a long sweep takes precedence over its earlier open snapshot.
  local current_state
  current_state=$(gh api "repos/$repo/issues/$number" --jq .state)
  if [ "$current_state" != open ]; then
    echo "#$number closed during reconciliation" >&2
    return
  fi
  gh api graphql -f issue="$issue_id" -f status="$status_id" -f query='
    mutation($issue: ID!, $status: ID!) {
      setIssueStatus(input: {issueId: $issue, statusId: $status}) { issue { number } }
    }' --silent
}

start() {
  local number=$1 note=${2:-}
  load_issue "$number"
  if [ -n "$taken_by" ]; then
    echo "#$number is already taken by $taken_by. Ask on the issue before you work on it." >&2
    exit 1
  fi
  if [ "$blocked" = true ] || [ "$waits_for_an_issue" = true ]; then
    echo "#$number is awaiting triage, blocked, or waiting for another issue." >&2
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
  gh issue edit "$number" --repo "$repo" --add-assignee @me >/dev/null
  set_status "In progress" "$number"
  echo "#$number: assigned to you, In progress"
}

review() {
  local number=$1
  load_issue "$number"
  if [ "$may_set" != true ]; then
    echo "#$number: this account may not set a status. The pull request shows the review." >&2
    return
  fi
  correct "$number"
}

stop() {
  local number=$1
  load_issue "$number"
  if [ "$may_set" != true ]; then
    gh issue comment "$number" --repo "$repo" --body "/untake"
    echo "#$number: a /untake comment gives the issue back. Write there what you learned and what is left."
    return
  fi
  gh issue edit "$number" --repo "$repo" --remove-assignee @me >/dev/null
  if [ -n "$taken_by" ]; then
    echo "#$number: you are unassigned. $taken_by still works on it, so its status stays."
    return
  fi
  correct "$number"
  echo "#$number: unassigned. Write on the issue what you learned and what is left."
}

status() {
  load_issue "$1"
  if [ "$may_set" = true ]; then
    correct "$1"
  else
    echo "#$1: this account may not set a status. The maintainer sets it." >&2
  fi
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
    | ('"$triaged_filter"') as $triaged
    | ($blocked or $waits_for_an_issue) as $waiting
    | ([$labels[] | select(IN("help wanted", "good first issue"))]) as $offered_labels
    | ($offered_labels | length > 0) as $offered
    | ([.closedByPullRequestsReferences.nodes[] | select(.state == "OPEN")] | length > 0)
      as $pull_request_open
    | select(.number == '"${2:-null}"' or '"${2:-null}"' == null)
    | '"$1"
}

# The help wanted label records a triage decision. Keep it through assignment so that
# releasing the last assignee reopens a public claim without offering maintainer-only work.
correct() {
  local corrections number wanted remove
  corrections=$(open_issues '
    (if $waiting then "Backlog"
     elif ($triaged | not) then "Backlog"
     elif $assigned then (if $pull_request_open then "In review" else "In progress" end)
     elif $pull_request_open then "Backlog"
     else "Todo" end) as $wanted
    | (if $waiting or ($labels | index("needs triage") != null) then $offered_labels
       elif ($labels | index("help wanted") == null) then ($offered_labels - ["help wanted"])
       else [] end | join(",")) as $remove
    | select($wanted != $status or $remove != "")
    | [.number, .id, (if $wanted == $status then "" else $wanted end), $remove]
    | map(tostring) | join("\u001f")' "${1:-}")
  if [ -z "$corrections" ]; then
    echo "no open issue of $repo needed a correction"
    return
  fi
  while IFS=$'\x1f' read -r number issue_id wanted remove; do
    if [ -n "$remove" ]; then
      gh issue edit "$number" --repo "$repo" --remove-label "$remove" >/dev/null
    fi
    if [ -n "$wanted" ]; then
      set_status "$wanted" "$number"
    fi
    echo "#$number: ${wanted:-status unchanged}${remove:+; removed ${remove//,/, }}"
  done <<<"$corrections"
}

audit() {
  local found
  found=$(open_issues '
    def rule(broken; text): if broken then text else empty end;
    . as $issue
    | ($labels | index("needs triage") != null or (index("fuzzed") != null and ($triaged | not)))
      as $intake
    | ([$labels[] | select(IN("needs human review", "needs research", "needs public repository",
        "needs upstream", "needs real media"))] | length) as $reasons
    | [
        rule($status == "none"; "has no status"),
        rule(($intake | not) and ([$labels[] | select(startswith("priority "))] | length != 1);
          "needs exactly one priority label"),
        rule(($intake | not) and ([$labels[] | select(startswith("size "))] | length != 1);
          "needs exactly one size label"),
        rule(($intake | not) and ([$labels[] | select(IN("bug", "enhancement", "documentation"))] | length != 1);
          "needs exactly one of bug, enhancement and documentation"),
        rule($intake and $status != "Backlog"; "awaits triage and belongs in Backlog"),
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
        rule($waiting and $status == "Todo"; "waits for a blocker and belongs in Backlog"),
        rule($triaged and ($waiting or $assigned or $pull_request_open | not) and $status == "Backlog";
          "can start and belongs in Todo"),
        rule($pull_request_open and ($assigned | not); "has an open closing pull request without an assignee"),
        rule($offered and ($waiting or ($triaged | not)); "offers a blocked or untriaged issue"),
        rule(($labels | index("good first issue") != null and index("help wanted") == null);
          "good first issue requires help wanted")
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
