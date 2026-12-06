---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Release results name each video

Narrowed by [ADR 0318](0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md),
which drops the comparison with a format 1 predecessor: no release ever published one.

Narrowed by [ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md): the format of the
release results is 1 at the first release, and the formats this record names count no release.

## Context and Problem Statement

The release publishes the digests of the Trace results, as decided in
[ADR 0139](0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md).
A digest cannot tell a user which video changed verdict. The repository now has real-footage
recordings, synthetic pattern expectations and documented rebuild expectations. How should the
release publish and compare these results?
[Issue 45](https://github.com/martinfrancois/seizurecheck/issues/45)

## Decision Drivers

* The release publishes the same verdicts the tests check or the footage task records.
* A user sees the limits behind each Trace fail and the analysis version of each real-footage verdict.
* The release task runs without access to media files.

## Considered Options

* Record Trace verdicts in the digest test and copy the existing reference results
* Generate every result during the release

## Decision Outcome

Chosen option: "Record Trace verdicts in the digest test and copy the existing reference results",
because it identifies per-video changes using the same inputs the repository checks.

The flash tests use the same analysis for the per-video Trace pin and the digests. The pin gives
the verdict and the broken limits. The release also copies the real-footage observations with
their recorded analysis versions and reads the pattern and documented rebuild expectations from
the test generator. The file format goes from 1 to 2. The comparison uses the source, video key
and rule set to match verdicts. A format 1 predecessor supports the rule-set comparison.

### Consequences

* Good, because a user can see a verdict flip with the earlier and current outcomes beside it.
* Good, because a whole-file recording keeps its analysis version even when its time ranges were
  recorded again at a newer version.
* Bad, because a change in a Trace verdict or broken limit requires recording the per-video pin again.

### Confirmation

`the_pinned_verdicts_match_the_results_on_the_trace_media` checks the pin in the flash tests.
The tests in `xtask/src/results.rs` check the release file and both predecessor formats.

## Pros and Cons of the Options

### Record Trace verdicts in the digest test and copy the existing reference results

The existing test writes the small part of the analysis the release needs. The release reads it
and the other checked-in results.

* Good, because CI verifies the Trace pin and the release needs no new analysis run.
* Bad, because the real-footage recordings store verdicts and no broken limits.

### Generate every result during the release

The release job renders and analyses the synthetic videos again and runs seizurecheck on the footage.

* Good, because a fresh record could include the broken limits for the real footage.
* Bad, because a release needs another full analysis run and access to the media, and would need
  to reproduce how the tests select and analyse each video.
