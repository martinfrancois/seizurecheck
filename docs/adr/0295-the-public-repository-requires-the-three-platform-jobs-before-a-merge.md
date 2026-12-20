---
status: accepted
date: 2026-11-29
decision-makers: [martinfrancois, "implementing coding agent, for naming seizurecheck's check contexts in martinfrancois's ruleset for his public repositories"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The public repository requires the three platform jobs before a merge

Narrowed by
[ADR 0373](0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md), under which each
required check `Check on <os>` passes when every part of its platform's checks passed on a runner
of its own.

Narrowed by [ADR 0416](0416-an-agent-merges-only-when-martinfrancois-says-so.md): an agent
merges a pull request, or arms its auto-merge, only under the three conditions that record names.

Narrowed by [ADR 0417](0417-main-has-no-merge-queue-because-a-personal-account-owns-the-repository.md):
several ready pull requests can land together through one integration pull request that passes the
same rule.

Narrowed by [ADR 0438](0438-the-hosted-checks-are-the-merge-gate-and-checks-run-locally-before-a-push.md): each
pull request needs focused local tests. A pull request of a milestone needs the Linux check, and the
milestone's integration needs all three and one complete local `ci/run`.

Narrowed by [ADR 0464](0464-a-change-of-markdown-alone-is-checked-on-linux-only.md): for a change of
Markdown alone, the macOS and Windows checks pass without running their parts.

Narrowed by [ADR 0470](0470-a-draft-pull-request-is-checked-on-linux-only.md): on a draft, which
cannot be merged, the macOS and Windows checks fail without running their parts.

Narrowed by [ADR 0471](0471-a-release-that-changes-only-the-version-runs-no-part.md): for a release
that changes only the version and the changelog, the three checks pass without running their parts.

## Context and Problem Statement

While the repository was private, hosted minutes were scarce, so the macOS and Windows jobs of
`ci.yml` ran only when started by hand, and an agent merged a pull request once the review
agreed and the complete local `ci/run` passed
([ADR 0004](0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md),
[ADR 0039](0039-review-loop-then-agent-merges.md)). A hosted audit at the end of a batch then
looked at the hosted runs after the merges. For the private phase only, one complete `ci/run`
could also cover a combined branch of several approved pull requests
([ADR 0303](0303-one-complete-check-may-cover-several-pull-requests-while-the-repository-is-private.md)). On a public repository GitHub runs the standard
runners at no cost, and the matrix's `exclude` expression starts all three jobs on every pull
request and every push to `main`. ADR 0004 already said that the jobs only become mandatory
through a ruleset that someone sets when the repository goes public. `ci/run` covers Linux
x86-64 only; the macOS ARM64 and Windows x86-64 results exist only in the hosted jobs, and the
fourth release gate asks for identical results on all three
([ADR 0256](0256-evidence-backed-reference-acceptance.md)). What makes the three jobs mandatory
on the public repository, and when may a pull request merge?

## Decision Drivers

* No change reaches `main` before its macOS and Windows jobs passed, because a local run cannot
  show them.
* martinfrancois's settings for his public repositories: a ruleset on the default branch with the CI
  jobs as required checks, linear history, no force push, a bypass for repository admins, squash
  and rebase merges only, auto-merge allowed.
* A setting kept outside the repository must be written down where the next maintainer finds it.
* A runner outage must not lock the maintainer out of `main`.
* martinfrancois allowed one check for several pull requests while the repository was private and
  ruled it out for the public repository.

## Considered Options

* A ruleset on `main` that requires the three jobs, and merges wait for them
* No ruleset: merge after the local `ci/run` and audit the hosted runs afterwards
* A classic branch protection rule that requires the three jobs

## Decision Outcome

Chosen option: "A ruleset on `main` that requires the three jobs, and merges wait for them",
because GitHub itself holds every merge until macOS and Windows passed, except a bypass by the
repository admin, and it is the setting martinfrancois uses on his other public repositories.

The ruleset, named "Required merge checks", targets the default branch and has these rules:

* required status checks `Check on ubuntu-24.04`, `Check on macos-15` and `Check on windows-2025`,
  from the GitHub Actions app, with the branch up to date before merging;
* required linear history;
* no force push and no deletion;
* changes through a pull request, merged by squash or rebase, with no required approval and every
  review thread resolved;
* a bypass for the repository admin role, used only when a runner outage blocks a merge, with the
  reason in the pull request.

A pull request merges when the review agrees, the complete local `ci/run` passed on its own final
commit and the three required checks passed. A check of a combined branch of several pull
requests no longer counts for any of them, so this supersedes ADR 0303. Arming GitHub's auto-merge is allowed, because the
ruleset holds the merge until the checks pass. The hosted audit at the end of a batch is no
longer needed, because no merge happens before the hosted jobs ran.

This narrows ADR 0004, whose jobs are now required, and ADR 0039, whose merge now also waits for
the required checks. The `exclude` expression of ADR 0004 stays in `ci.yml`: on the public
repository it excludes nothing.

### Consequences

* Good, because a change that breaks only macOS or Windows can't merge.
* Good, because the merge rules are the same as on martinfrancois's other public repositories.
* Bad, because each merge waits for the slowest of the three jobs, up to their 30-minute limit.
* Bad, because the release pull request gets no CI by itself, since a workflow opened it. Its
  required checks report only after someone starts `ci.yml` by hand on its branch, as
  `docs/releasing.md` says.
* Bad, because the ruleset lives in the repository settings, not in a file. Renaming a job or a
  matrix entry in `ci.yml` without changing the ruleset leaves a required check that never
  reports, and every pull request waits for it.

### Confirmation

`gh api repos/martinfrancois/seizurecheck/rulesets` lists the ruleset, and
`gh api repos/martinfrancois/seizurecheck/rulesets/<id>` shows the three contexts above. They are the
names the job `check` of `.github/workflows/ci.yml` gets from `Check on ${{ matrix.os }}`, and a
comment there points to this record. `docs/agents/default-workflow.md` and
`docs/agents/local-ci.md` describe the same merge rule.

## Pros and Cons of the Options

### A ruleset on `main` that requires the three jobs, and merges wait for them

A repository ruleset with the rules listed in the decision, set by the maintainer in the repository
settings once the repository is public.

* Good, because GitHub refuses a merge until all three platforms passed.
* Good, because a ruleset can bypass for admins only, so a runner outage is not a lock-out.
* Bad, because it is a setting outside the repository.

### No ruleset: merge after the local `ci/run` and audit the hosted runs afterwards

The practice of the private repository, kept after publication.

* Good, because merges never wait for a hosted runner.
* Bad, because a macOS or Windows failure is found after the merge, and the fix needs another
  pull request.
* Bad, because nothing stops a merge whose jobs failed.

### A classic branch protection rule that requires the three jobs

The older branch protection setting for `main`, with the same three required checks.

* Good, because it gives the same required checks.
* Bad, because martinfrancois's other public repositories use rulesets, and two mechanisms for one
  concern mean two places to look.

## More Information

The settings of martinfrancois's ruleset were read from his public repository
[martinfrancois/java-streams-skill](https://github.com/martinfrancois/java-streams-skill) on
2026-11-29. The check names were read from `.github/workflows/ci.yml` at the same date. The
maintainer applies the ruleset after the repository is public;
[pull request 316, which prepared the publication](https://github.com/martinfrancois/seizurecheck/pull/316),
lists it with the other settings.
