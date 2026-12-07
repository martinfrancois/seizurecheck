---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Each release publishes the reference-set results from the pinned digests

Narrowed by [ADR 0238](0238-release-results-name-each-video.md), which adds per-video results
and comparisons from the checked-in reference set.

## Context and Problem Statement

"Each release publishes the reference-set results per rule set and lists which videos changed
verdict and why" ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)). The
repository already pins, per rule set, the analysis version and the SHA3-256 digest of every
verdict, failure, window and interpretation on the Trace Center's test videos, in the table
`PINNED` of `crates/seizurecheck-core/tests/flash/result_digest.rs`. A change that alters those
results without a new analysis version fails that test. Real footage gets recorded results in
work that is not on `main` yet. What does a release publish, and where does it come from?

## Decision Drivers

* The published results must be the ones the tests of that commit enforce, not a second
  measurement that could disagree with them.
* One command writes the file, the same in the workflow and on a maintainer's machine.
* A user of one rule set can see whether it changed since the release before.
* The release takes minutes, not the length of a reference-set run.

## Considered Options

* Copy the pinned table into `reference-results.json`
* Analyse the Trace videos again in the release
* Publish nothing until the results exist per video

## Decision Outcome

Chosen option: "Copy the pinned table into `reference-results.json`", because the table is what
the tests enforce on every commit, so copying it publishes exactly the results the release was
checked with.

`cargo xtask reference-results [--previous <file>] <out>` reads `PINNED` from the test file and
writes, per rule set of `seizurecheck_core::rule_set::RULE_SETS`, its identifier, standard, edition,
analysis version and results digest. A rule set without a pinned digest gets `null`. It refuses
a table whose rows it cannot all read, an analysis version that differs from the rule set's, and
a row for a rule set that does not exist, so a change of the file's layout stops the release
rather than dropping a rule set. With `--previous`, the file of the release before, it adds
`changes`: each rule set that is new or whose analysis version or digest moved. The release
workflow fetches that file from the newest published release.

### Consequences

* Good, because the file cannot claim results that the commit's tests did not check.
* Good, because a user sees from `changes` whether their rule set moved, and the changelog of
  the release says why.
* Bad, because the file does not yet list which videos changed verdict: the digest says that
  something moved, not what. An issue tracks results per video, which also brings in the real
  footage once its results are on `main`.
* Bad, because the task reads a Rust test file with a regular expression. Its tests read the
  repository's own file on every run, so a new layout fails `ci/run` at once.

### Confirmation

The tests in `xtask/src/results.rs` read the repository's table for every rule set and check
`changes` against a changed previous file.
`cargo xtask reference-results dist/reference-results.json` writes the file locally.

## Pros and Cons of the Options

### Copy the pinned table into `reference-results.json`

The decision described above.

* Good, because it needs no analysis run and agrees with the tests by construction.
* Bad, because it has digests, not verdicts per video.

### Analyse the Trace videos again in the release

The maintenance crate would render and analyse the 334 Trace videos that apply to the five rule
sets and write each verdict.

* Good, because it gives verdicts per video and so the list of changed videos.
* Bad, because it repeats the harness of `crates/seizurecheck-core/tests/flash/trace.rs`, the sets,
  the mapping of Trace's rule set names and the conversion of frames, in a second place that
  could drift from the tests.

### Publish nothing until the results exist per video

The release would leave the file out until a per-video list exists.

* Good, because nothing partial is published.
* Bad, because a user then has no way to see from a release whether their rule set changed.
