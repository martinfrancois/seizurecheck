# Working on seizurecheck

seizurecheck is a command-line tool, written in Rust, that gives a pass or fail for a video file
against each published photosensitive epilepsy standard. `README.md` says what exists today,
`CONTEXT.md` fixes the words, `docs/adr/` holds the decisions and their reasons, and `openspec/`
holds the specifications.

Before any task, read [Default workflow](docs/agents/default-workflow.md) and follow it.

## Before opening a pull request

- For an existing issue, check the assignees and open pull requests first. Contributors use
  `/take` for available work. A maintainer can also assign a volunteer during triage.
  See [Solve an issue](CONTRIBUTING.md#solve-an-issue).
- Start with [.github/pull_request_template.md](.github/pull_request_template.md), including
  when a CLI or API supplies the body. Fill in the actual commands and results. For a speed
  claim, compare the same workload on both revisions and check both reports and exit codes.
- Follow the [review and AI disclosure rules](docs/agents/default-workflow.md#the-ai-part-of-the-pull-request-template).
  Give the harness and model. For multiple models, say what each did, including subagent work and review.
  Maintainers and their agents never tick an outside author's personal confirmation. Only the
  author's own agent may do so, after the author explicitly confirms reading and understanding
  every change and gives permission to tick the box.
- When you file the PR as an agent, supply the two confidence percentages in the template
  yourself. Explain each briefly. Never ask a human to supply these estimates.
- Read the published body back. Check the issue link, evidence and declarations survived.

## Rules for every change

- Use the terms in `CONTEXT.md` exactly, in code, docs, specs and messages. A verdict is a pass or
  a fail against one standard. No video is ever called "safe". When a change adds or redefines a
  term, update `CONTEXT.md` in the same change.
- A change in what the tool does goes through an OpenSpec change, archived in the same pull
  request.
- Write the failing test first.
- A choice that the code alone can't explain gets a decision record in `docs/adr/` in the same
  pull request, before anyone asks for it.
- Run the checks in [Default workflow](docs/agents/default-workflow.md#6-run-the-checks) before
  you call work done.
- Before the first change, check that the issue is ready. Run `ci/issue.sh start <number>`
  unless you already hold it. Move its status at each step. Give a new issue its labels and status
  when you create it. [Issues](docs/agents/issue-triage.md) has the steps.
- Nothing that may not be shared goes into the repository, in any form. No standards document or
  extract of one goes in either, whatever its licence. Restate a standard's rule in your own words
  and cite the clause.
- Until version 1.0.0, keep no compatibility with an earlier state of seizurecheck: rename, remove
  or change the format, and write no alias, deprecation, migration or fallback for an earlier
  format. From the first release on, mark each breaking change with `!` and a `BREAKING CHANGE:`
  paragraph instead. [Default workflow](docs/agents/default-workflow.md#before-version-100) has
  the rule.
- A contributor's pull request for an existing issue waits until the contributor holds that
  issue. A new feature starts in the Ideas discussions, and only an issue opened after its approval
  leads to a pull request. A small fix needs no issue. See [CONTRIBUTING.md](CONTRIBUTING.md).
- Nobody reviews, changes or merges an outside contributor's pull request until its author has
  ticked `I understand and reviewed the change`. On martinfrancois's pull requests the agent ticks
  `AI-assisted pull request` and that box itself and fills in the prompts block. Commits and pull
  requests carry no AI attribution trailer and no "generated with" line; the template's AI section
  is the disclosure.
  [Default workflow](docs/agents/default-workflow.md#the-ai-part-of-the-pull-request-template)
  has the rules.
- When the user corrects a repeatable mistake or states a preference for this repository, write it
  into the page under `docs/agents/` that owns the topic, in the same change. Keep this file short
  and put details in those pages.

## Where the details are

- [Default workflow](docs/agents/default-workflow.md): the order of work from task to merge.
- [Specification and decision records](docs/agents/specification-and-decision-records.md): read
  before changing behaviour, writing a spec, making a choice between options, or touching
  `CONTEXT.md` or `docs/adr/`.
- [Testing](docs/agents/testing.md): read before writing a test or adding any video, image or
  expected result.
- [Rust style and determinism](docs/agents/rust-style.md): read before writing Rust, above all
  arithmetic that can change a verdict.
- [Performance engineering](docs/agents/performance-engineering.md): read before optimising hot
  paths, evaluating speedups, investigating wall-time vs CPU-work discrepancies, updating
  `docs/performance-baseline.toml`, or running `cargo xtask benchmark`. Holds the methodology and
  cache/concurrency lessons from the feature-film speedup work.
- [Performance measurements and rejected attempts](docs/performance.md): read before proposing a
  new optimisation (check the rejected-optimisations log first) and for exact *Dominion*
  reproduction commands and historical tables.
- [Dependencies](docs/agents/dependencies.md): read before adding or updating a crate, a tool, a
  GitHub action or the container image, and before writing a tool, a script or a workflow step of
  your own.
- [Documentation and writing](docs/agents/documentation-and-writing.md): read before writing
  prose, including comments, commit messages and pull request text.
- [The README](docs/agents/readme.md): read before changing `README.md` or `docs/demo/`, or an
  option, an exit code, a rule set or a limit that the README names. The README is for users of the
  program; anything only for people who work on the code or the repository goes in
  `CONTRIBUTING.md` or `docs/`, and the README's last section links `CONTRIBUTING.md`
  (martinfrancois's request of 2026-12-07).
- [Local CI and platforms](docs/agents/local-ci.md): read when a check fails, when you change
  `ci/` or `.github/workflows/`, or when a change needs macOS or Windows evidence.
- [Releasing](docs/releasing.md): read before cutting a release, or when you change
  `xtask/src/dist.rs`, `release/`, the release workflows or a version requirement between the
  workspace's crates.
- [What must never be committed](docs/agents/never-commit.md): read before adding a file you did
  not write yourself.
- [Issues: status, labels and triage](docs/agents/issue-triage.md): read before you start work on
  an issue, create or relabel one, or triage the open issues.
- [Repository settings](docs/agents/repository-settings.md): read before you rename a job or a
  matrix entry of `ci.yml`, change `renovate.json`, `SECURITY.md` or the issue forms, or when GitHub refuses a
  merge or a workflow step for a reason no file explains.
