# Default workflow

The order of work for any task, from the first read to the merge. The pages linked at the end hold
the rules for each topic.

## 1. Read

1. Read `README.md`, `CONTEXT.md` and the decision records in `docs/adr/` whose titles touch the
   task. A record with `status: accepted` is in force.
2. Read the specs the task touches: `openspec list --specs`, then
   `openspec show <spec> --type spec`.
3. Read the page under `docs/agents/` for each kind of work the task includes.

Done when you can say which specs, records and glossary terms the task touches.

## 2. Decide how the task enters the repository

- If the tool will behave differently, start an OpenSpec change. A verdict, an option, an exit
  code, the report, the JSON and an error message all count as behaviour. See
  [Specification and decision records](specification-and-decision-records.md).
- If nothing a user can observe changes, as with tooling, CI, docs, a refactor or a dependency
  update, work from the GitHub issue, or from the request when there is no issue. Such a task needs
  no OpenSpec change.

Either way, one pull request holds one cohesive change. Work that does not belong to it goes into
its own issue and pull request.

When the task has an issue, take it now, before the first change: `ci/issue.sh start <number>`.
[Issues](issue-triage.md) says what that does and how the issue's status follows the work from
here to the merge.

## 3. Branch

Work on a branch off the latest `main`, named `<type>/<short-name>` with a Conventional Commits
type, for example `feat/luminance-flash-itu`. Commit only on that branch. `main` changes through
pull requests alone.

## 4. Test first

Write the test, run it, and watch it fail for the reason you expect. Then write the code that
makes it pass. [Testing](testing.md) says what a test here must cover.

## 5. Record what the code can't say

Before the pull request, go through the choices you made. Each one a later reader could not
recover from the code gets a decision record, and a changed term updates `CONTEXT.md`. The triggers
are in [Specification and decision records](specification-and-decision-records.md).

## 6. Run the checks

```sh
ci/run
```

For a behavior change, first run the affected tests and validate the active OpenSpec change
with `openspec validate <change> --strict`. Archive it before the full `ci/run`, so that run
checks the code and the merged specifications together. Archiving alone needs no preceding full
test run. [ADR 0240](../adr/0240-run-full-ci-after-archiving-the-specification.md) records why.

`ci/run` runs every check CI runs, in the CI container. Fix the cause of what it reports; never
switch off, skip or loosen a check to get a pass. A review fix still needs the affected checks,
and the final commit must pass the complete local `ci/run` before merge.

## 7. Commit and open the pull request

- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/): `feat:`,
  `fix:`, `docs:`, `chore:`, `test:`, `ci:`, `refactor:`, `perf:`.
- One commit per logical change. Fold a review fix into the commit it belongs to, then push the
  rewritten branch with `--force-with-lease` pinned to the remote commit you fetched.
- Read `git diff --cached --stat` before every commit and account for every file it lists.
- Commits carry no AI attribution trailer, and pull request text carries no "generated with" line.
- The pull request says what changes, why, how it was verified with the exact commands and their
  results, and what is out of scope. Say plainly which checks did not run, such as the macOS and
  Windows jobs.
- A pull request that finishes its issue says `Closes #<number>`; then run
  `ci/issue.sh review <number>`. One that does a part says `Part of #<number>`.

## 8. Review, then merge

Every pull request is reviewed in rounds before it merges: one reviewer reads the diff against
these pages, another reads it against the OpenSpec change or the issue. Fix what is justified with
the smallest change, decline a nit in one line, and answer a wrong finding with evidence. Agents
that have a `code-review-loop` skill use it. The default is 3 rounds, and up to 5 for changes that
touch security, data loss or concurrency.

A reviewer of a decoder or input change judges it against files that real tools write and the
damage real faults cause, such as a cut, lost frames, or zeroed or flipped bytes. A finding about
bytes no real tool writes is answered one of two ways: where a refusal of the contradiction is
simple (a few lines, no new parser), the author adds it with a test and a message that says what
is wrong and where; where it needs a new parser or deep logic of a format, the author declines it
in one line as a known limitation on [What a pass does not cover](../what-a-pass-does-not-cover.md),
and it does not reopen the review
([ADR 0317](../adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).

Codex agents use `codex review` as the review engine, covering both Standards and Spec. Keep
the same round budget and a ledger of findings. The first round covers the whole change; later
rounds cover changed code and unresolved findings. Stop early when only nits remain. A failed
or empty review is not approval. Fix justified findings and rerun the affected checks before
the next round. Record the engine, rounds and outcomes in the pull request.

When the review ends in agreement and the complete local `ci/run` passes on the final commit,
the pull request owner merges without waiting for hosted CI. Rebase onto `main` first if it moved,
and rerun `ci/run`. Merge by rebase or squash. A review that ends without agreement leaves the
pull request open, with a comment that states both sides. At the end of the batch, follow the
[hosted audit](local-ci.md#hosted-audit).

While the repository is private, one complete `ci/run` may cover a group of approved pull
requests: see
[One complete check for several pull requests](#one-complete-check-for-several-pull-requests).

After the merge, or when you stop before the issue is done, bring the issue up to date as
[Issues](issue-triage.md#keep-the-status-true-while-you-work) says, and run `ci/issue.sh audit`.

## Before the first release

seizurecheck has no release yet, and nobody else uses it. The owner's rule, in his words
(copyedited):

> Since we are not public yet, we should aim to make the code clean. If something is not needed
> anymore, it should just be removed or renamed to be better. We don't need to keep compatibility
> with anything.

So, until the first release:

- Rename an option, a field, a file, a fixture or a test, and keep no alias for the old name.
- Remove what is no longer needed. Do not mark it deprecated.
- Change a format, and do not read the earlier one too. Write no migration, no fallback for an
  earlier layout and no "old name still accepted" code.
- Name a test, a fixture or a comment after what it checks, never after an earlier behaviour,
  such as "legacy", "old" or "previously refused".
- Docs and specs say what seizurecheck does now. They do not tell readers about a former name, or
  what an earlier analysis version or schema version covered. The commit history keeps that.
- `schema_version` stays 1.0, every analysis version 1 and the release results format 1. A change
  that alters a verdict or the report updates the pinned digests, the schema and the recorded
  results and keeps those numbers
  ([ADR 0329](../adr/0329-the-version-numbers-restart-at-the-first-release.md)).

The rule covers earlier states of seizurecheck only. Formats, codecs, containers and standards of other
tools are the product's job. After the first release, the usual care for released software
applies.
[ADR 0318](../adr/0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md) has
the decision.

## While the repository is private

Nothing public names seizurecheck before the owner publishes it. That covers issues and comments in
other repositories, package registries, and any other repository's code or docs.

### One complete check for several pull requests

Until the repository is public, whoever merges may check a group of approved pull requests with
one complete `ci/run`, so that they do not wait in line for a check each. The owner allowed it
for the private phase only. From the day the repository is public, every pull request passes its
own complete `ci/run` on its final commit again, as [section 8](#8-review-then-merge) says.
[ADR 0303](../adr/0303-one-complete-check-may-cover-several-pull-requests-while-the-repository-is-private.md)
has the decision.

A pass of such a check proves one thing: once every pull request of the group has merged, `main`
has the tree that passed. It does not prove the commits in between. `main` at one of them was
never checked, and neither is the tree that a later revert of one of these pull requests leaves,
so a revert needs its own complete `ci/run`.

The steps keep that proof exact:

1. A pull request is ready when its review ended in agreement, the affected checks pass, its
   description is final and it holds one commit. Its author tells whoever merges which commit
   that is, for example in a comment on the pull request, and from then on pushes nothing to the
   branch.
2. Read the note of step 4 first. A group that is noted as being merged and not struck out was
   left halfway: do what step 5 says for it before anything else. Then fetch. Build a local
   branch from `origin/main` and the recorded commit of each ready pull request, in the order
   they will merge. Leave out a pull request whose branch no longer ends at its recorded commit,
   or whose commit does not apply, and check it alone later. Never push the combined branch.
3. Run one complete `ci/run` on the combined branch.
4. After a pass, fetch. If `origin/main` moved since step 2, go back to step 2. Note that this
   group is being merged, in a place the next person to merge reads before they start. Strike the
   note out after the last merge. Then take the pull requests in that order. Rebase the pull
   request's own branch onto `origin/main`. The tree of the rebased commit must equal the tree
   the combined branch had after that pull request. Push it with `--force-with-lease` pinned to
   the recorded commit. The pushed commit is the recorded one from then on. Squash-merge exactly
   that commit with `gh pr merge --squash --match-head-commit`, fetch, and compare the tree of
   `origin/main` with that same tree. The comparison after the last merge is the proof that
   `main` has the tree that passed.
5. Stop merging when anything in step 4 goes wrong: a tree differs, a push is rejected, a merge
   fails, or the work is interrupted. If no pull request of the group has merged yet, strike out
   the note of step 4 and go back to step 2. If some have, `main` holds a tree that nobody
   checked: run a complete `ci/run` on `origin/main` as it is before anything else merges. If
   that check fails, repair `main` first, through a pull request that passes its own complete
   `ci/run`. Strike out the note of step 4 once `main` has passed. The pull requests that did not
   merge start again at step 1.
6. After a failed check of the combined branch, no pull request of the group merges. Check them
   alone or by halves to find the one that fails.

## Topic pages

- [Specification and decision records](specification-and-decision-records.md)
- [Testing](testing.md)
- [Rust style and determinism](rust-style.md)
- [Dependencies](dependencies.md)
- [Documentation and writing](documentation-and-writing.md)
- [Local CI and platforms](local-ci.md)
- [What must never be committed](never-commit.md)
- [Issues: status, labels and triage](issue-triage.md)
