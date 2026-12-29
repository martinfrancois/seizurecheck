---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# A tool version plus an analysis version per standard, enforced by CI

Narrowed by [ADR 0158](0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md):
a change that only adds an interpretation that results list, and can alter no verdict, pins the new
fingerprint and keeps the analysis version. Its pull request shows that every old fingerprint
still holds with that interpretation left out of the fingerprinted text.
[ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md) applies the same to a
change that only adds a kind of warning.

Narrowed by [ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md): each analysis
version is 1 at the first release and goes up from there. Until that release it stays 1, and a
change that alters results updates the pinned digests and the recorded results only. A number
that a record written before the restart names counts no released version.

Narrowed by [ADR 0679](0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md): the tool version
covers the command line, the exit codes and the JSON format, and no library interface.

Narrowed by [ADR 0730](0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md): from 1.0.0 on the tool version also covers
the rule sets, the defaults, the file formats and the operating systems.

## Context and Problem Statement

A broadcaster who passed a film with one release needs to know whether the next release could judge
it differently. Changes that can move a verdict include bug fixes, a new interpretation and a
changed measurement for one rule set only. An Ofcom-only user does not care whether WCAG changed.
How do users know whether an upgrade changes the verdicts they rely on?

## Decision Drivers

* A user asks "did my standard change?", not "did anything change?".
* Nobody should have to remember to flag a verdict change.
* Each report needs a precise identity: this file, this rule set, this analysis version, this
  verdict.

## Considered Options

* A tool version plus an analysis version per standard
* One version number, where any verdict-affecting change is a major release
* One version number and a changelog, nothing enforced

## Decision Outcome

Chosen option: "A tool version plus an analysis version per standard", because the per-standard
counter answers the user's question and the CI check makes forgetting it fail the build.

- The tool version follows Conventional Commits and release-please and covers the command line, the
  JSON format and the library interface.
- Each rule set has its own analysis version, a plain counter that goes up whenever a change could
  alter any verdict for that rule set, whether a bug fix or a new interpretation.
- Every report prints both.
- CI stores a fingerprint of the detailed results on the reference set per rule set. A change that
  alters those results without raising that rule set's analysis version fails the build.
- Each release publishes the reference-set results per rule set and lists which videos changed
  verdict and why.

Origin: interview decision by martinfrancois, Q21, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 19:19:17 UTC):

> Q21 1

This was the agent's recommendation. Conventional Commits and release-please are martinfrancois's
usual setup, a standing rule not discussed in the interview.

### Consequences

* Good, because users can pin and compare by rule set.
* Good, because published per-release results let anyone see what moved.
* Bad, because CI must hold result fingerprints per rule set and recompute them on every change that
  touches the analysis, which costs a full reference-set run.
* Bad, because a change that alters results for reasons outside the analysis, such as a new FFmpeg
  version, also raises analysis versions.

### Confirmation

The check that compares result fingerprints with analysis versions runs in local CI once the
analysis exists. Report tests check that the JSON and HTML print the tool version and each selected
rule set's analysis version. "Analysis version" is defined in `CONTEXT.md`.

## Pros and Cons of the Options

### A tool version plus an analysis version per standard

Two kinds of version, as described above, with CI checking result fingerprints against the analysis
versions.

* Good, because of the reasons above.
* Bad, because there are seven version numbers to explain.

### One version number, where any verdict-affecting change is a major release

A single semantic version whose major number goes up whenever any verdict for any rule set could
change.

* Good, because it is simpler to explain.
* Bad, because an Ofcom-only user cannot tell whether a major release touched Ofcom or only WCAG,
  and major numbers would climb quickly in the early period.

### One version number and a changelog, nothing enforced

A single version number, with verdict changes mentioned in the changelog by whoever writes the
change.

* Good, because it needs the least machinery.
* Bad, because it relies on whoever writes the change remembering to mention that verdicts moved.

## More Information

Interview trace: [design interview](../design-interview-2026-11-13.md), Q21.
