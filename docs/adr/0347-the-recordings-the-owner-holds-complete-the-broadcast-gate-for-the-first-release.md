---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The recordings the maintainer holds complete the broadcast gate for the first release

## Context and Problem Statement

Gate 3 of [ADR 0256](0256-evidence-backed-reference-acceptance.md) asks that a small set of real
broadcasts with a documented outcome gets the expected verdict.
[The list of broadcasts](../reference-set/broadcasts.toml) has 26 entries. 21 of them state an
expected verdict, 20 a fail and one a pass.

The maintainer holds a recording of two of the 26, the broadcasts of Ofcom's
[bulletin 178](https://www.ofcom.org.uk/siteassets/resources/documents/about-ofcom/bulletins/broadcast-bulletins/archive/obb178/obb178.pdf?v=332668)
and
[bulletin 287](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/51662/issue_287.pdf). Both
got the Ofcom fail their findings expect, on Linux x86-64. The digest of each recording and the
evidence that links it to its broadcast stay beside the files
([ADR 0286](0286-privately-held-recordings-are-pinned-beside-the-files.md)). The other 24
entries have no recording, and the test reports them as skipped.

That evidence is thinner than the gate's words. Both recordings are failures under one rule
set. Neither is shown to be the version the broadcaster transmitted. The test judges the whole
file, and ADR 0256 says that such a failure does not match the time the finding gives unless
someone maps the recording's time to the broadcast's. The one entry with an expected pass has
no recording.

ADR 0256 names what the evidence for a recording must record. It does not say how many
recordings are a small set, or whether recordings with these limits count. So
[Releasing](../releasing.md) said until now that these checks "do not mark the gate complete".
Does the evidence that exists complete gate 3 for the first release, and if not, what does?

## Decision Drivers

* A missed hazard is the worse error. The gate must not claim more than the recordings show.
* The broadcasts are copyrighted, so a recording enters neither the repository
  ([ADR 0031](0031-reference-set-storage.md)) nor a hosted runner
  ([ADR 0290](0290-pin-the-report-digest-of-each-whole-footage-file.md)).
* The list records no source for more recordings. Its field `obtain` is empty for all 23
  entries documented to fail.
* A gate without a stated way to meet it holds back the release and tests nothing.
* The 12 rebuilds check the limits on frames built from a finding's numbers. ADR 0256 says
  they support the threshold checks and do not replace a broadcast.

## Considered Options

* The recordings the maintainer holds complete the gate, with what they establish stated beside the result
* The gate stays open until a recording is matched to its finding in time
* The gate needs recordings of more broadcasts first
* The first release drops the broadcast gate

## Decision Outcome

Chosen option: "The recordings the maintainer holds complete the gate, with what they establish stated beside the result",
because it keeps the gate, the files that exist can meet it, and it says in the same place what
those files do not show.

The implementing coding agent proposed the four options. On 2026-12-07 martinfrancois was asked
whether the two recordings meet this requirement for the first release. The question named
three things they don't show: both are failures under one rule set, so no real broadcast checks
a pass, neither is proven to be the version that went on air, and the check is that the whole
file fails, not that it fails at the moment the finding describes. He chose "Two are enough"
(07:44:47 UTC), the option that puts those three limits next to the result and lets a recording
he adds later join the check. He then wrote (copyedited, 07:45:02 UTC): "Create an issue to
check the other 24 to make sure." That is
[issue 525, which asks for a check of the other 24 listed broadcasts](https://github.com/martinfrancois/seizurecheck/issues/525).

* Gate 3 holds on a release candidate when the broadcast test passes there with the maintainer's
  directory and prints "checked" for every recording the maintainer has pinned, and for at least
  two. The command is
  `SEIZURECHECK_BROADCASTS=/path ci/run cargo test --locked -p seizurecheck-decode --test broadcasts -- --nocapture`.
  The test passes with every entry skipped too, and it skips a recording whose entry states no
  expected verdict, so the count of "checked" lines is part of the condition.
* The [first-release checklist](../first-release-checklist.md) gives the number of entries
  checked and the number skipped, and says for the checked ones what the result establishes:
  the verdict of the whole file under the rule sets the entry names. It also says what the
  result leaves open: that both are failures under one rule set and no real broadcast checks a
  pass, whether the recording is the transmitted version, and whether the failure lies where
  the finding places it.
* The README states the result in the same terms: how many recordings, which findings, which
  verdict, and the same three limits.
* The other 24 entries are follow-up work, which issue 525 tracks and which does not hold back
  the first release. An entry joins the check when the maintainer pins a recording of it and the
  entry states an expected verdict. Five of the 24 state none yet.
* A recording added later joins the gate once the maintainer pins it. One that does not get its
  expected verdict fails the test, and the gate is open until the test passes again.
* The check runs on Linux x86-64, where the recordings are.
  [ADR 0345](0345-the-platform-comparison-covers-the-files-every-runner-can-fetch.md) says what
  that means for the platform gate.

This narrows gate 3 of ADR 0256: its small set is the recordings the maintainer holds, two today,
and the limits of what they show are part of the evidence. The rest of the gate stands.

### Consequences

* Good, because the gate has a test that can pass or fail on the candidate.
* Good, because the checklist and the README say what two recordings show, in the words of the
  result and no further.
* Bad, because the release rests on two recordings for real broadcasts, both from the United
  Kingdom and both failures under Ofcom's guidance. No real broadcast checks a pass, and none
  checks ITU-R BT.1702-3, the provisional ISO 9241-391, WCAG 2.3.1, the Trace Center 2024
  proposal or the NHK/JBA guideline against a regulator's finding.
* Bad, because a reader of the repository can't repeat the check. ADR 0286 accepted that
  already.

### Confirmation

The broadcast rows of the checklist's evidence table give the checked and skipped counts of
that command and the commit it ran on. For the release candidate they are in the comment on
the release pull request that the checklist asks for.
`crates/seizurecheck-decode/tests/broadcasts.rs` prints "checked" or "skipped" for every entry
of the list.

## Pros and Cons of the Options

### The recordings the maintainer holds complete the gate, with what they establish stated beside the result

Two recordings today. The gate holds when each gets its expected verdict on the candidate, and
the evidence names what the result shows and what it does not.

* Good, because it can be met now and checked again on every candidate.
* Good, because it claims the verdict of a whole file and nothing about its origin or timing.
* Bad, because two failures under one rule set are a small sample.

### The gate stays open until a recording is matched to its finding in time

Someone maps a recording's time to the broadcast's and checks that the failure seizurecheck
reports lies in the part the finding describes, as the last sentence of gate 3 allows.

* Good, because it ties the failure to the finding's own flashing.
* Bad, because the list gives each time in the broadcast's own time and no entry has the
  offset of a file into its broadcast. The entry of bulletin 178 states no flash rate either,
  so its finding gives little to match against.
* Bad, because it still says nothing about whether the recording is the transmitted version.

### The gate needs recordings of more broadcasts first

Set a number above two, for example five, and release once that many recordings get their
verdict.

* Good, because more files from more broadcasters make a lucky match less likely.
* Bad, because the list records no source for any of the failed broadcasts, so it gives no
  basis for saying when the release would follow.

### The first release drops the broadcast gate

Release on gates 1, 2 and 4, keep the two results as extra evidence and take the gate up
again later.

* Good, because the release claims nothing about real broadcasts that two files can't carry.
* Bad, because it removes a part of the bar martinfrancois set in
  [ADR 0019](0019-go-public-bar.md) to guard against a tool that passes generated tests and
  fails on real footage, while results that meet a modest reading of it exist.

## More Information

[Issue 245, which asks for the release gate and the documented results to be reconciled](https://github.com/martinfrancois/seizurecheck/issues/245),
led to this proposal.
[The reference set](../reference-set/README.md#real-broadcasts-with-a-documented-outcome)
describes the list, its precision marks and how the maintainer adds a recording. The follow-up is
[issue 525, which asks for a check of the other 24 listed broadcasts](https://github.com/martinfrancois/seizurecheck/issues/525).
