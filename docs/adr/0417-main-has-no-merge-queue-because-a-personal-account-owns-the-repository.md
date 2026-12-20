---
status: accepted
date: 2026-12-18
decision-makers: [martinfrancois]
consulted: []
informed: [Maintainers, contributors and coding agents working on this repository]
---

# Main has no merge queue because a personal account owns the repository

Narrowed by
[ADR 0438](0438-the-hosted-checks-are-the-merge-gate-and-checks-run-locally-before-a-push.md):
a milestone's original pull requests need the Linux check only, and its integration also needs one
complete local `ci/run`.

## Context and Problem Statement

[Issue 364, which asked whether to use GitHub's merge queue](https://github.com/martinfrancois/seizurecheck/issues/364),
weighed a queue against the rules of
[ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md). Under
those rules a pull request merges only when its branch is up to date with `main` and the three
checks `Check on <os>` passed on it, so each merge into a busy `main` makes the next pull request
update its branch and wait for the checks again. A queue tests each pull request on top of the
latest `main` and of the pull requests queued before it, and merges it when the checks pass.

On 2026-12-18 martinfrancois decided to enable the queue on `main`. GitHub refused it: the merge
queue exists only in repositories that an organization owns, and the personal account
`martinfrancois` owns this one. The same day he described a way to get most of a queue's gain by
hand: stack the ready pull requests and let one integration pull request run the checks on all of
them together. Should `main` get a queue anyway, by moving the repository to an organization, or
keep the rules of ADR 0295, and how do several ready pull requests land then?

## Decision Drivers

* No change reaches `main` before the three required checks passed on Linux, macOS and Windows,
  except through the admin bypass that ADR 0295 keeps for a runner outage.
* `main` keeps a linear history of squash and rebase merges.
* The repository URL is written into the docs, the decision records, `Cargo.toml`, the install
  scripts, the HTML report and several workflows, and the redirect of `seizurecheck.com` and the
  Renovate app's access point at it.

## Considered Options

* Keep the ruleset of ADR 0295 and land ready pull requests together through an integration pull request
* Keep the ruleset of ADR 0295 and merge each pull request on its own
* Move the repository to the organization `martin-francois` and require a merge queue on `main`

## Decision Outcome

Chosen option: "Keep the ruleset of ADR 0295 and land ready pull requests together through an
integration pull request", because GitHub offers no queue to a repository that a personal account
owns, martinfrancois declined to move the repository to an organization for it, and he chose the
integration pull request as the way to land several ready pull requests with one run of the checks.
The ruleset "Required merge checks" and the merge rule stay
as ADR 0295 set them, including the three required checks with the branch up to date before
merging and squash or rebase merges only. `ci.yml` gets no `merge_group` trigger, because without
a queue GitHub never sends that event.

When several pull requests are ready, each reviewed and passing its own checks under ADR 0295, they
are stacked on the current `main`, each rebased onto the one before it, and one integration pull
request with the whole stack runs every required check on the combined tree. It is merged by
rebase, so each change keeps its own commits and author and `main` stays linear. Each original pull
request is then closed with a comment that links the commit it landed in.
[Review, then merge](../agents/default-workflow.md#8-review-then-merge) has the steps.

### Consequences

* Good, because the merge rules, the workflows and the repository URL stay as they are.
* Good, because a batch of ready pull requests needs one run of the three required checks, not a
  branch update and a new run for each after the one before it merged.
* Bad, because the stack is built by hand, and a conflict between two pull requests in it has to
  be resolved by hand.

### Confirmation

`gh api repos/martinfrancois/seizurecheck --jq '.organization == null'` prints `true`, because
GitHub adds the `organization` field only to a repository an organization holds. As long as it
does, `gh api repos/martinfrancois/seizurecheck/rulesets/29084933` shows no rule of type
`merge_queue` and shows `strict_required_status_checks_policy: true`. If the repository ever
moves to an organization, this record no longer holds and the queue can be weighed again.
[Review, then merge](../agents/default-workflow.md#8-review-then-merge) describes the integration
pull request.

## Pros and Cons of the Options

### Keep the ruleset of ADR 0295 and land ready pull requests together through an integration pull request

No setting changes. Each pull request passes the merge rule of ADR 0295 on its own, then several
ready ones are stacked and land through one integration pull request that passes the same rule and
is merged by rebase.

* Good, because it needs no setting GitHub refuses on a repository a personal account owns.
* Good, because the batch waits for one run of the checks on the combined tree.
* Bad, because the stack is built by hand, and a conflict between two of its pull requests is
  resolved by hand.

### Keep the ruleset of ADR 0295 and merge each pull request on its own

No setting changes. A pull request merges by squash or rebase under the merge rule of ADR 0295,
which includes a branch up to date with `main` and the three required checks passed on its final
commit.

* Good, because nobody builds a stack.
* Bad, because ready pull requests wait for each other, each updating its branch and running the
  checks again after the merge before it.

### Move the repository to the organization `martin-francois` and require a merge queue on `main`

martinfrancois transfers the repository to his organization `martin-francois`, on GitHub's free
plan, and the ruleset on `main` gets a `merge_queue` rule. Every workflow that reports a required
check then also runs on `merge_group`.

* Good, because the queue tests each pull request against the latest `main` and merges it without
  the author updating the branch.
* Bad, because the repository URL changes. GitHub redirects the old URLs, but each place listed
  under Decision Drivers names `martinfrancois/seizurecheck` and would need checking.
* Bad, because the transfer is a larger change than
  [issue 364](https://github.com/martinfrancois/seizurecheck/issues/364) asked for.

## More Information

The evidence, gathered on 2026-12-18:

* GitHub's docs, in the note at the top of
  [Managing a merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue),
  say: "Pull request merge queues are available in any public repository owned by an
  organization, or in private repositories owned by organizations using GitHub Enterprise Cloud."
  The text comes from `data/reusables/gated-features/merge-queue.md` in the repository
  [github/docs](https://github.com/github/docs), last changed on 2025-01-29.
* A test ruleset with `enforcement: disabled` and only a `merge_queue` rule, set to rebase merges,
  groups of 1 to 5 pull requests, a 5-minute wait, a 60-minute check timeout and every entry green,
  sent to `POST /repos/martinfrancois/seizurecheck/rulesets`, came back with HTTP 422 and
  `Invalid rule 'merge_queue': `, both when it targeted a branch that does not exist and when it
  targeted `~DEFAULT_BRANCH`.
* The same rule sent through the GraphQL mutation `createRepositoryRuleset`, with `type:
  MERGE_QUEUE`, passed the schema's type checks and was refused with `Invalid rules: 'Merge
  queue'`.
* GitHub created no ruleset. The ruleset list read afterwards held the same two rulesets with
  their earlier `updated_at`, and "Required merge checks" read back unchanged.

What GitHub's docs say about the integration pull request, checked on 2026-12-18:

* [About merge methods on GitHub](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/about-merge-methods-on-github):
  rebase and merge "Always updates the committer information and creates new commit SHAs", and
  builds each new commit "using the data and content of the original commit", so the author
  stays.
* [Pull request merges](https://docs.github.com/en/pull-requests/reference/pull-request-merges):
  "A pull request can be marked as merged if its head branch commits become reachable from the
  base branch outside that pull request". The rebase merge of the integration pull request lands
  new commits, not the original heads, so each original stays open until it is closed.
* [Linking a pull request to an issue](https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/linking-a-pull-request-to-an-issue):
  with a closing keyword in a commit message, "The issue will be closed when you merge the commit
  into the default branch".

The test rulesets were disabled, so they could not have changed a merge even if GitHub had
accepted them.
