# Issues: status, labels and triage

How an issue shows at a glance where it stands, and who keeps that true. It holds for maintainers,
for contributors and for coding agents alike. `ci/issue.sh` does the routine steps, and
`ci/issue.sh audit` lists every open issue that breaks a rule of this page. A workflow runs the
audit whenever an issue changes and once a day, and sets the status itself where this page leaves
one choice, as [What the workflow corrects](#what-the-workflow-corrects) says. The people and
agents who work on issues still run the audit before they call their work done.
[ADR 0301](../adr/0301-an-issue-shows-its-state-through-its-status-field.md) has the reasons.

## What every open issue carries

| What | Where | Values |
| --- | --- | --- |
| Status | the issue's own status field | Backlog, Todo, In progress, In review |
| Kind of change | exactly one label | `bug`, `enhancement`, `documentation` |
| Priority | exactly one label | `priority high`, `priority medium`, `priority low` |
| Size | exactly one label | `size XS`, `size S`, `size M`, `size L`, `size XL` |
| Why it cannot start | `blocked` and a label for each reason | see [Blocked issues](#blocked-issues) |
| Open to take | `help wanted`, `good first issue` | see [Issues open to take](#issues-open-to-take) |
| What a user sees | a label where one fits | `missed hazard`, `false rejection`, `no verdict`, `performance`, `accessibility` |
| Area | a label where one fits | `flash`, `pattern`, `decoder`, `testing`, `release` |
| Marks | a label where it holds | `documented limit`, `release blocker`, `needs triage`, `question`, `fuzzed` |

An issue that came in through an issue form carries `needs triage` and stays in Backlog without a
priority or size until it is triaged, as
[New issues from the issue forms](#new-issues-from-the-issue-forms) says. The description of each
label says what it means: `gh label list`. A `release blocker` always has
`priority high`.

The audit checks the rules that leave no choice. Which priority, which size, which of the
"where one fits" labels and whether `good first issue` applies are judgements it cannot check, so
make them with care when you set the labels.

## Status

The status is GitHub's status field of the issue. Never use a label or a project board for it.

| Status | Meaning |
| --- | --- |
| Backlog | Waiting for triage, an external blocker or an open dependency. |
| Todo | Triaged, unassigned and ready to start. |
| In progress | Someone is working on it and is assigned to it. |
| In review | A pull request that closes it is open, and somebody is assigned to the issue. |
| Done | Closed, and every point of its "Done means" holds. A merged pull request that says `Closes #<number>` sets it. |
| Not planned | Closed without the change. The closing comment says why and links the record that decides it, if there is one. |
| Duplicate | Closed because another issue covers it. The closing comment links that issue. |

Close by hand with `gh issue close <number> --reason "not planned" --comment "..."` or
`--reason duplicate`. No label repeats a closed status.

## Keep the status true while you work

The status is only worth reading when everyone who works on an issue moves it. Do each step at
the moment it happens, not at the end.

1. Before the first change, check that the issue is ready. If you already hold it, skip
   `ci/issue.sh start <number>` to avoid a second claim. Otherwise run that command and wait
   for assignment. With maintainer access it assigns the account you act as and sets
   In progress. A coding agent
   assigns the account it acts as, so an agent that works for the maintainer assigns the maintainer.
   The command refuses an issue that somebody else holds, that has `blocked`, or that waits for an
   open issue.
2. When your pull request is open and it finishes the issue, write `Closes #<number>` in its text
   and run `ci/issue.sh review <number>`. A pull request that does only part of an issue says
   `Part of #<number>`, and the issue stays In progress.
3. When it merges, GitHub closes the issue and its status becomes Done. After a part, comment on
   the issue with what landed and what is left. The issue stays In progress and assigned while
   you go on with the rest. If you do not go on, give it back as in step 4.
4. When you stop before the issue is done, for whatever reason, comment on the issue with what
   you tried, what you measured, what you learned and what is left, so the next person does not
   repeat it. If the work showed that the issue cannot go on, record the wait first, as
   [Blocked issues](#blocked-issues) says: `blocked` and the reason, or a "blocked by" link to
   the issue it waits for. Give the issue back with `ci/issue.sh stop <number>`. When the last assignee leaves,
   ready work returns to Todo. A blocker keeps it in Backlog.
5. Before you call your work done, run `ci/issue.sh audit` and fix what it lists, until it
   reports nothing.

An account that may not assign people or set a status cannot do these steps itself. Such an
account claims an available issue with `/take`, as
[CONTRIBUTING.md](../../CONTRIBUTING.md#solve-an-issue) says: the claim bot assigns it when the
issue has `help wanted` and nobody holds it, and otherwise replies with the
reason. `ci/issue.sh start <number> "<note>"` writes that `/take` comment for such an account,
with the note on the next line. Put into the note what a reader should know, for example that a
coding agent does the work. `ci/issue.sh stop` writes the `/untake` comment that gives the issue
back. Add what you learned in a comment of your own.

The claim bots change only the assignee, and the workflow of
[What the workflow corrects](#what-the-workflow-corrects) does the rest in the run that follows
theirs. If a contributor stops before the inactivity timeout, they can comment `/untake`, or a
maintainer can unassign them.
The contributor label stays through assignment and release.

## What the workflow corrects

`.github/workflows/issue-audit.yml` runs `ci/issue.sh correct` and then `ci/issue.sh audit`:

- when an issue is opened, edited, labelled, unlabelled, assigned, unassigned, closed or reopened;
- after the pull request signal completes for an opened, edited, reopened or closed pull request,
  merged ones included;
- after each run of the claim workflows, because an assignment made with their token starts no
  workflow;
- once a day, and by hand from the Actions tab.

`correct` reads every open issue as it is at that moment, whatever event started the run, and
sets the status from the current blockers, triage labels, assignees and closing pull requests.

| The issue | Status |
| --- | --- |
| External blocker or open blocking issue | Backlog |
| Triaged, ready, no assignee and no open closing pull request | Todo |
| Assigned and ready, without an open closing pull request | In progress |
| Assigned and ready, with an open closing pull request | In review |

A new issue from a form waits for triage. If a closing pull request is open without an
assignee, the issue stays in Backlog and the audit asks for an assignee. GitHub has no issue workflow
trigger for editing a dependency link. Run `ci/issue.sh status <number>` after changing
a link to update it immediately. The scheduled audit also picks it up.

The audit lists the remaining issues in its summary and fails. A GitHub API error also fails the
run and prints the error in its log. The audit runs on the default branch. Only the signal
appears on the pull request.

A merge conflict prevents GitHub from starting the pull request signal. A first-time contributor's
workflow can also wait for approval. The next audit reads every open issue. To check immediately,
run Issue audit on the default branch from the Actions tab.

Because `correct` follows the assignee, assign yourself only to an issue you work on: an
assigned issue that can start is In progress.

## Priority

| Label | When |
| --- | --- |
| `priority high` | A wrong verdict on material people really have, in either direction, or something a release waits for. |
| `priority medium` | A wrong verdict that takes rare or constructed material, a refusal of a file in common use, or a cost in time or memory that users notice. |
| `priority low` | Files that break their format's rules, very rare formats, costs only the checks pay, and polish. |

An issue that is simple to do and brings a real benefit ranks one step higher than its urgency
alone gives it. A large issue that is not urgent keeps its priority.

## Size

The size is the expected change in lines, additions plus deletions, tests and docs included: XS up
to 49, S 50 to 199, M 200 to 499, L 500 to 999, XL 1,000 or more. Estimate it when you set the
labels, and correct it when the work shows otherwise.

## Blocked issues

An issue that cannot start because of something outside the issues of this repository gets
`blocked`, the status Backlog, and one label for each thing it waits for:

| Label | It waits for |
| --- | --- |
| `needs human review` | A decision or an action of the maintainer. |
| `needs research` | A workable way. The attempts so far are recorded in the issue. |
| `needs public repository` | The repository being public. |
| `needs upstream` | A fix or a release of a dependency. |
| `needs real media` | Real recordings that nobody has supplied yet. |

- Say in the issue exactly what it waits for. With `needs human review`, write the question so the
  maintainer can answer it without looking anything up: the options, what each one changes, and your
  recommendation.
- A wait for another issue of this repository is GitHub's "blocked by" relationship to that
  issue. The issue stays in Backlog until the dependency closes.
- When an external blocker clears, remove `blocked` and the reason. Reassess whether to
  offer the work to outside contributors.

## Issues open to take

- Add `help wanted` only after checking that an outside contributor can implement and verify
  the issue using the repository and accessible inputs. Keep it off work that needs private
  recordings, the maintainer's account, or a decision only the maintainer can make.
- Keep that decision through assignment. The contributor list filters for unassigned Todo
  issues with `help wanted`. Only this label enables `/take`.
- `good first issue` goes on a ready issue when a newcomer, or a coding agent told only to
  implement the issue, would in about four of five attempts open a pull request that needs no
  comment from a reviewer. That takes a small, clear and low-risk issue that depends on no open
  decision. Judge it when you set the labels, not later.
- A blocked or untriaged issue has neither label. Use `good first issue` only with `help wanted`.

## New issues from the issue forms

Both issue forms add `needs triage` besides `bug` or `enhancement`, so every issue that comes in
through them starts with it. Keep outside reports in Backlog with `needs triage` until a
triager has read the report, checked the current behaviour and searched open and closed issues.
Decide whether the proposed change serves the project's users and fits its scope.

1. Begin every triage comment on an outside report with `@reporter` (their actual login) and
   thank them for what they reported. For a duplicate, link the canonical issue and explain the
   overlap before closing as Duplicate. For an unwanted change, explain the project decision
   and close as Not planned. When the evidence is insufficient, ask the specific questions that
   would settle the decision. Keep the issue in Backlog with `needs triage` and revisit it after
   the reporter replies. Remove the intake label when closing a report.
2. Otherwise set one priority, one size, the labels that fit, and `blocked` with its reason or a
   "blocked by" link where it waits, as for any other issue. Make the title or the body clearer
   where a reader would have to guess.
3. Check the bug report's **Implementation** box and comments for offers to work on the issue.
   For an approved feature, check the linked Ideas discussion too. A clear offer counts
   without `/take`. Check assignees and competing pull requests. Preserve active claims.
   Count only assigned open issues without an open pull request by the volunteer here.
   A closing link or a reference in the title, description or a commit message counts.
   A volunteer at the limit of three can still take an issue their open pull request covers.
   See [ADR 0400](../adr/0400-count-only-issues-without-an-open-pr.md).
4. Remove `needs triage` last. In the same edit, add `help wanted` only when the issue
   is ready and an outside contributor can complete it. Only for that work, assign the
   first eligible volunteer before or in that edit so a later `/take` cannot claim it first.
   Add `good first issue` if appropriate.
5. Verify the assignment, then tag the volunteer, thank them and confirm what was accepted
   and assigned. Skip a confirmation the claim bot already sent. If someone cannot take it,
   tell them why and point them to available work. See [ADR 0399](../adr/0399-volunteering-during-triage.md).
6. Run `ci/issue.sh status <number>` and `ci/issue.sh audit`. The issue workflow also
   sets the status when the labels change.

## Issues from the fuzzer

`.github/workflows/continuous-fuzzing.yml` opens an issue with the labels `bug` and `fuzzed` when the
fuzzer fails, and assigns it to martinfrancois. It stays in Backlog until he has read the finding and
set a priority and a size. Never write in the issue what the crash looks like.
[Testing](testing.md#fuzzing-the-decoder) says how to read a finding.

## Before version 1.0.0

When opening or triaging an issue, including a problem found during other work, decide
whether a production user can trust the result with that issue open. Assign an expected
breaking change as defined in [CONTEXT.md](../../CONTEXT.md) or a problem that prevents production
use to the release milestone that fits the fix. Check existing issues without a milestone
at each release. Carry the fix through implementation and verification.

Check for a pass on the wrong pictures, a missed failure, an unexplained false rejection,
and a report or exit code that can mislead a caller. Consider supported machines, installation
and resource limits too. Judge the effect on users even when the issue has low priority.
Use the milestone descriptions to place the work. Settle changes to the public interfaces
before the freeze and verify the release candidate before 1.0.0.

If a possible fix needs research or a recording, state the evidence still needed. When
the uncertainty itself prevents production use, keep a release issue for how the command
handles the affected input. A research milestone alone cannot block a release.

## Creating an issue

1. Search the open and closed issues for the same problem first. If one covers it, add what you
   know to that issue and open none.
2. Where the repository has an issue form in `.github/ISSUE_TEMPLATE/`, use its headings in its
   order and fill every required field. A coding agent ticks the form's AI box
   (`An AI tool helped prepare this report` or `... this request`) and may fill in
   `AI prompts / session logs` as [Default workflow](default-workflow.md#the-ai-part-of-the-pull-request-template)
   says for pull requests. An agent working for martinfrancois leaves the understanding box under it
   unticked and does not ask him about it. The form calls that box required once the AI box is
   ticked; that is meant for reporters from outside, and martinfrancois's rule makes his issues the
   exception. No automation reads these boxes.
3. Give `gh issue create` the whole label set of the table at the top:
   `--label "bug,missed hazard,decoder,priority medium,size M,help wanted"`. Leave `help wanted`
   out for blocked work, outstanding dependencies and maintainer-only tasks.
4. Link the issues it waits for with "blocked by".
5. Run `ci/issue.sh status <number>` to apply the status immediately.
6. Run `ci/issue.sh audit`.

A problem you find that does not belong to your task gets its own issue this way, in the
repository it lives in. Keep actionable maintainer work in Todo without `help wanted` until the maintainer
starts it. If a prerequisite prevents the work from starting, record the blocker.

## A triage sweep

When asked to triage the issues, go through every open issue, not a sample:

1. Read the issue, its comments and the code it points to. If `main` already does what the issue
   asks, by every point of its "Done means", close it with a comment that names the pull request
   or the code. Likeness is not enough. An issue that asks for a new reading that gives a verdict on
   what is left of a damaged or cut file, or for a reading aimed at one crafted pattern of bytes, is
   closed as not planned, with a comment that names the message seizurecheck refuses the file with or
   the limit that covers it. One that asks to refuse a contradiction no tool writes, with a simple
   check, stays open
   ([ADR 0317](../adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
2. Bring the body up to date where it no longer says what is true, and check the status, the
   labels and the "blocked by" links against this page.
3. Run `ci/issue.sh audit`, fix what it lists, and repeat until one whole pass changes nothing.
4. Report what you changed, with one line of reason for each change.
