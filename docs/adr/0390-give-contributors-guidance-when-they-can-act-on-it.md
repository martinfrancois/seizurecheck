---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [Contributors and maintainers]
---

# Give contributors guidance when they can act on it

## Context and Problem Statement

Six of seven outside pull requests checked on 12 December 2026 omitted the template
headings. Only [PR 673](https://github.com/martinfrancois/seizurecheck/pull/673)
included them. The others were
[PR 672](https://github.com/martinfrancois/seizurecheck/pull/672),
[PR 683](https://github.com/martinfrancois/seizurecheck/pull/683),
[PR 684](https://github.com/martinfrancois/seizurecheck/pull/684),
[PR 687](https://github.com/martinfrancois/seizurecheck/pull/687),
[PR 688](https://github.com/martinfrancois/seizurecheck/pull/688) and
[PR 689](https://github.com/martinfrancois/seizurecheck/pull/689).

Contributors who supply a description through a CLI or API have to copy the template
first. Those who claim an issue after opening a pull request still see the claim
warning until the next hourly check. How should the repository handle these two
points of confusion?

## Decision Drivers

* Tell contributors which sections to add while they can still edit the description.
* Give the reminder no write access to pull requests from forks.
* Keep a claim warning while any other conflict remains.

## Considered Options

* Give a read-only template reminder and recheck warnings after a claim
* Enforce every checkbox with a third-party action
* Leave reminders and cleanup to reviewers and the hourly check

## Decision Outcome

Chosen option: "Give a read-only template reminder and recheck warnings after a claim".
The reminder reads the event payload and lists missing headings in an Actions warning
and job summary. It runs when an outside contributor opens, edits, reopens or marks
a pull request ready for review. The issue audit keeps its own
[signal](0382-a-pull-request-signals-the-issue-audit-on-the-default-branch.md).

The [shared claim workflows](0327-contributors-claim-an-issue-with-take-through-the-shared-claim-workflows.md)
report a successful assignment to a separate job. That job rechecks existing warnings
on pull requests closing the issue. Both it and the hourly check delete the bot's
warning and remove the conflict label once all conflicts clear.

### Consequences

The reminder leaves the pull request open and its description untouched.
A first-time contributor's workflow can wait for approval. A complete list of
headings says nothing about the author's declarations.
[Issue 535](https://github.com/martinfrancois/seizurecheck/issues/535)
tracks checking those declarations.

### Confirmation

Run `ci/run cargo test -p xtask the_pr_template_reminder_tracks_the_current_headings`.
Remove one heading from a test event and run the reminder step with that event as
`GITHUB_EVENT_PATH`. Check that the warning names the missing section and the summary
links to the template. Restore the heading and confirm that the warning disappears.
Check that the cleanup job requires the claim workflow's `claimed` output and both
callers enable `delete-resolved`.

## Pros and Cons of the Options

### Give a read-only template reminder and recheck warnings after a claim

The reminder needs no checkout or token permissions. Only the shared claim check
writes to a pull request. The hourly run covers assignments outside the claim flow.

### Enforce every checkbox with a third-party action

[Require Checklist](https://github.com/mheap/require-checklist-action) requires
every box to be ticked. The template asks for exactly one of two AI choices.

### Leave reminders and cleanup to reviewers and the hourly check

This avoids a new workflow. Contributors have to wait for a reviewer to point out
missing sections, and the old warning can remain for an hour after a successful claim.
