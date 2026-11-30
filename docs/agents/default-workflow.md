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

After the merge, or when you stop before the issue is done, bring the issue up to date as
[Issues](issue-triage.md#keep-the-status-true-while-you-work) says, and run `ci/issue.sh audit`.

## While the repository is private

Nothing public names psecheck before the owner publishes it. That covers issues and comments in
other repositories, package registries, and any other repository's code or docs.

## Topic pages

- [Specification and decision records](specification-and-decision-records.md)
- [Testing](testing.md)
- [Rust style and determinism](rust-style.md)
- [Dependencies](dependencies.md)
- [Documentation and writing](documentation-and-writing.md)
- [Local CI and platforms](local-ci.md)
- [What must never be committed](never-commit.md)
- [Issues: status, labels and triage](issue-triage.md)
