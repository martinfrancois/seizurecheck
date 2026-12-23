---
status: accepted
date: 2026-12-23
decision-makers: [martinfrancois, "implementing coding agent, for which files count and how the required checks report"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A change of Markdown alone is checked on Linux only

## Context and Problem Statement

A pull request merges once `Check on ubuntu-24.04`, `Check on macos-15` and `Check on windows-2025`
passed ([ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)).
[Pull request 853](https://github.com/martinfrancois/seizurecheck/pull/853) changed four Markdown
files and waited for ten macOS and Windows parts. On 2026-12-23 martinfrancois asked that such a
pull request runs the Linux jobs only. GitHub can cancel a run but not single jobs of it, and a
cancelled part fails its required check, so nobody can do this by hand without a bypass of the
ruleset. martinfrancois allowed that bypass once, for pull request 853. How does a change of
documentation skip two platforms and still merge under the ruleset?

## Decision Drivers

* A change of documentation does not wait for macOS and Windows.
* A change that can behave differently by platform still runs on all three.
* A fault in finding the changed files must run every platform, never skip one.
* The ruleset keeps its three required checks.

## Considered Options

* Skip the two platforms inside `ci.yml` when only Markdown changed
* A `paths-ignore` filter on the workflow
* Run every platform on every change, as before

## Decision Outcome

Chosen option: "Skip the two platforms inside `ci.yml` when only Markdown changed", because the
required checks still report, and one script decides for pull requests and pushes alike.

The job `Find out whether only Markdown changed` runs `ci/docs-only.sh` on each pull request onto
`main` and each push to it. When every changed file ends in `.md`, under its old name too, the parts
run on Linux only. The jobs `Check on macos-15` and `Check on windows-2025` then pass and say in
their log that the platform was skipped. In every other case all platforms run: another file
changed, GitHub lists 300 files or more, no file, or the call fails. A run by hand always checks all
three platforms.

A pull request onto another branch also runs everywhere. When its base changes to `main`, it brings
the code of that branch, but GitHub starts no new run and keeps the checks it has.

Markdown is enough to decide on Linux. `.gitattributes` gives every checkout the same line endings,
so the files are the same bytes everywhere. A name can still differ: Windows refuses `a:b.md` and
`aux.md`, so a file with such a name runs every platform. The checks that read text run in the Linux
job only. The few tests that read a Markdown file run in the Linux parts. A picture, a table of
results or a script under `docs/` is not Markdown, so it still runs everywhere.

A skipped platform records no tree under
[ADR 0410](0410-a-push-to-main-reuses-the-run-that-passed-on-the-same-tree.md), so its run never
stands for a run of all three. The push of such a merge runs the Linux parts again, unless a run by
hand passed the same tree on all three.

### Consequences

* Good, because a pull request of Markdown alone waits for five parts instead of fifteen, and leaves
  the five macOS runners to others.
* Good, because the ruleset stays as it is.
* Bad, because two Markdown names that differ only in case are not noticed. macOS and Windows keep
  one of the two files.
* Bad, because a green `Check on macos-15` no longer always means that something ran there. Its log
  says which it was.
* Bad, because the commit on `main` after such a merge has no macOS or Windows run of its own. Its
  code is that of the commit before it.

### Confirmation

`ci/tests/docs-only.bats` tests which changes count. The test
`a_change_of_markdown_alone_runs_its_parts_on_linux_only` in `xtask/src/main.rs` reads the
conditions in `ci.yml`.

## Pros and Cons of the Options

### Skip the two platforms inside `ci.yml` when only Markdown changed

A job lists the changed files, and the matrix leaves out the two platforms.

* Good, because the names of the required checks stay and always report.
* Good, because a failure of the job runs everything.
* Bad, because it adds a job of a few seconds to every run.

### A `paths-ignore` filter on the workflow

The workflow does not start when only Markdown changed.

* Good, because it needs no script.
* Bad, because the required checks never report, so GitHub holds the pull request forever.
* Bad, because the Linux job, which checks decision records, wording and specs, would not run either.

### Run every platform on every change, as before

Fifteen parts run on each pull request.

* Good, because each commit has a run on every platform.
* Bad, because a change of documentation waits for runners that check the same code again.
