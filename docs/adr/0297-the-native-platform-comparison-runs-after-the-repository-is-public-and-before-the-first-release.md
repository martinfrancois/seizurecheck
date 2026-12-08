---
status: accepted
date: 2026-11-30
decision-makers: ["implementing coding agent; martinfrancois delegated the call where it can be changed easily, and accepts or rejects it by merging or not merging the pull request that adds it"]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# The native platform comparison runs after the repository is public and before the first release

## Context and Problem Statement

[ADR 0019](0019-go-public-bar.md) set four parts of a bar for making the repository public, and
[ADR 0256](0256-evidence-backed-reference-acceptance.md) kept them as four release gates: "The
maintainer switches visibility after reading the evidence for all four gates." Gate 4 asks for green
Linux, macOS and Windows runs on the release candidate with identical verdicts on the whole
reference set. Since [ADR 0290](0290-pin-the-report-digest-of-each-whole-footage-file.md) that is
one run started by hand, `gh workflow run ci.yml --ref <candidate> -f footage=all`, which compares
the verdicts and the report digest of each whole footage file on the three platforms.

While the repository is private, that run can't happen without buying minutes. The account's
Actions budget for private repositories stops every hosted job before its first step, as the runs
recorded in [issue 23](https://github.com/martinfrancois/seizurecheck/issues/23) show, and ADR 0290
estimates one `all` run at roughly 1,700 billed minutes, because macOS minutes count ten times
and Windows minutes twice. On a public repository GitHub's standard runners cost nothing. So the switch that
ADR 0256 puts after gate 4 is what makes gate 4 free.

What exists without a native run is emulated, and
[recorded in issue 23](https://github.com/martinfrancois/seizurecheck/issues/23#issuecomment-7482042858):
the Linux ARM64 program under user-mode QEMU gave the x86-64 report digests on 14 whole files,
and the Windows program under Wine on 26. Both were built from a commit before
[pull request 308](https://github.com/martinfrancois/seizurecheck/pull/308) and
[pull request 309](https://github.com/martinfrancois/seizurecheck/pull/309) changed the pattern and red
analyses. Nothing emulates macOS; its only result is the decoder tests on an earlier state of
`seizurecheck-decode` ([Local CI and platforms](../agents/local-ci.md#the-decoder-on-macos-and-windows)).

Which gates must hold before the visibility switch, and which before the first release?

## Decision Drivers

* An unfinished tool that issues verdicts on seizure risk should not be public early (ADR 0019).
* No release, tag or archive before identical verdicts on all three native platforms.
* No billed minutes for a run that is free once the repository is public.
* Someone who builds seizurecheck from source must be able to see what is not checked yet.

## Considered Options

* Gates 1 to 3 before the switch, the native comparison before the first release
* Pay for the native comparison on the private repository first
* Wait for a monthly budget for private repositories
* Self-hosted macOS and Windows runners

## Decision Outcome

Chosen option: "Gates 1 to 3 before the switch, the native comparison before the first release",
because it is the only option that gets native macOS and Windows results without billed minutes
or new machines, and gate 4 still blocks every release.

* Before the switch, the maintainer reads gates 1 to 3 of ADR 0256 on `main` (reference answers
  reviewed, own numeric thresholds, documented broadcasts) and the emulated platform evidence.
* All four gates hold on the release candidate, the head of the release pull request, as ADR
  0256 says. Gates 1 to 3 are checked again there when it differs from the commit read before
  the switch.
* Gate 4 stays a hard gate, for the first release: no tag, no merge of the release pull request
  and no published archive before the `footage=all` run is green on all three platforms for the
  candidate, with identical verdicts and report digests.
* Between the switch and the first release, the README says that no release exists yet and that
  verdicts from a build on macOS or Windows are not yet compared with Linux on a native machine.

This narrows ADR 0256, whose visibility sentence now covers gates 1 to 3 and the emulated
evidence, ADR 0019, whose Confirmation asked for the three platform runs before the switch, and
[ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md), which kept seizurecheck private
until the three platforms were green.
All four gates still decide the first release.

This is a project decision by the implementing agent under martinfrancois's delegation.
martinfrancois accepts it by merging
[pull request 316, which prepares the publication](https://github.com/martinfrancois/seizurecheck/pull/316),
and rejects it by not merging it, in which case the native comparison runs on the private
repository first.

### Consequences

* Good, because the native comparison costs no billed minutes and still holds back the first
  release.
* Good, because macOS and Windows results come from real machines, not from emulation.
* Bad, because the repository is public before all four gates hold, which ADR 0019 meant to
  avoid. What limits that: there is no release archive, so only people who build from source run
  it; the README says what is not checked; gates 1 to 3 are read before the switch; and gate 4
  still blocks the release. What doesn't: a build on macOS or Windows can give verdicts that no
  native run has compared, macOS has no emulated result at all, and the emulated runs predate
  the analysis of the candidate.
* Bad, because a difference that the native run finds is fixed in public, after people could
  have built the program.

### Confirmation

The README's Status section says that no release exists and that macOS and Windows verdicts are
not yet compared natively. `docs/releasing.md` names this record where it says when the
repository goes public, and `docs/first-release-checklist.md` names it in its gate 4 row and in
its last steps.

## Pros and Cons of the Options

### Gates 1 to 3 before the switch, the native comparison before the first release

Read the three gates that need no hosted runner and the emulated evidence, switch, then run the
native comparison for free and hold the release until it is green.

* Good, because nothing is released before gate 4.
* Bad, because the source is public with macOS and Windows verdicts unchecked on native machines.

### Pay for the native comparison on the private repository first

Buy minutes, run `footage=all` while private, and switch only after all four gates, as ADR 0256
says.

* Good, because every gate holds before anyone outside sees the source.
* Bad, because one run bills roughly 1,700 minutes, and each rerun after a fix bills again, for a
  run that costs nothing a few minutes later.

### Wait for a monthly budget for private repositories

Run `footage=all` when the account's monthly allowance for private repositories starts again.

* Good, because it buys nothing.
* Bad, because the allowance is shared with martinfrancois's other private repositories, one `all`
  run needs roughly 1,700 billed minutes of it, and a rerun after a fix waits for the next month.

### Self-hosted macOS and Windows runners

Register a macOS and a Windows machine as runners of the repository.

* Good, because no hosted minutes are billed.
* Bad, because the repository has none: the runner inventory listed zero self-hosted runners in
  every check recorded in [issue 23](https://github.com/martinfrancois/seizurecheck/issues/23), so a
  macOS and a Windows machine would have to be set up and kept running first.
* Bad, because a self-hosted runner on a repository that is about to be public runs code from
  outside contributors' pull requests on that machine.
