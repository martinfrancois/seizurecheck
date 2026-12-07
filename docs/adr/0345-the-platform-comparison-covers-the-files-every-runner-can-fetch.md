---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The platform comparison covers the files every runner can fetch

## Context and Problem Statement

Gate 4 of [ADR 0256](0256-evidence-backed-reference-acceptance.md) asks for green Linux, macOS
and Windows runs with identical verdicts on the whole reference set.
[The reference set](../reference-set/README.md) has three kinds of video: the generated tests,
the openly licensed real footage, and the real broadcasts with a documented outcome.

The run that compares the platforms is `gh workflow run ci.yml --ref <candidate> -f footage=all`.
On each platform it runs the tests of the workspace, which render and analyse the Trace videos,
the generated threshold tests and the rebuilds. Then it analyses every real-footage file whole
and compares the verdicts and the report digest with the pinned ones
([ADR 0290](0290-pin-the-report-digest-of-each-whole-footage-file.md)).

It does not see the third kind. The broadcasts are copyrighted and stay on the maintainer's storage
([ADR 0031](0031-reference-set-storage.md)), and a hosted runner gets only files that anyone
may download (ADR 0290). So on a runner the broadcast test prints "skipped" for all 26 entries.
The two recordings the maintainer holds have run on Linux x86-64 and nowhere else. A comment of
2026-11-21 on
[issue 23, the three-platform run](https://github.com/martinfrancois/seizurecheck/issues/23),
noted that comparing them needs an authorised source of the recordings on each machine. Until
this record, none decided whether gate 4 needs that.

Read to the letter, gate 4 can't be met by the workflow. Does the whole reference set of gate 4
include the privately held recordings?

## Decision Drivers

* The same video must give the same verdict on every platform
  ([ADR 0019](0019-go-public-bar.md), ADR 0256). The decoder is the part that can differ,
  because it links a native FFmpeg build per platform.
* A recording must not leave the maintainer's storage for a machine someone else runs.
* The maintainer should not need machines or manual steps that no other part of the release needs.
* The gate's words and what the run checks must say the same thing.

## Considered Options

* The comparison covers the files every runner can fetch, and the recordings count on Linux x86-64 only
* The maintainer checks the recordings by hand on a Mac and a Windows machine before the release
* Self-hosted runners that hold the recordings
* A private store that hosted runners read the recordings from

## Decision Outcome

Chosen option: "The comparison covers the files every runner can fetch, and the recordings count on Linux x86-64 only",
because it is what the workflow can check on machines the maintainer does not have to run, and the
decoders are compared on 29 real files and on the decoder's own fixtures all the same.

The implementing coding agent proposed the options. On 2026-12-07 martinfrancois was asked whether
the Mac and Windows comparison may leave out his two recordings, with the risk named in the
question: a difference between platforms that shows only with the video format of those two
recordings would go unseen. He chose "Leave them out" (07:45:41 UTC), the option under which
the two recordings count on Linux only and the docs say so. The other options put to him were
that he checks them by hand on a Mac and a Windows machine, or that his own machines become
test runners.

* Gate 4 compares, on Linux, macOS and Windows at the candidate: every test of the workspace,
  and the verdicts and report digests of every whole real-footage file.
* The privately held recordings are outside gate 4. They count for gate 3 on Linux x86-64
  ([ADR 0347](0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md)).
* The [first-release checklist](../first-release-checklist.md) and the README say that the
  recordings were checked on Linux x86-64.
* When the maintainer has a Mac or a Windows machine at hand, he can run a release archive on a
  recording there and compare the JSON report with the Linux one. That is welcome and not
  required.

This narrows gate 4 of ADR 0256: its whole reference set is the part every runner can fetch.

### Consequences

* Good, because the gate and the workflow now ask for the same thing.
* Good, because no recording leaves the maintainer's storage.
* Bad, because a difference between platforms that only shows on a recording's format stays
  unseen. All three platforms still decode the 29 real-footage files and the decoder's
  fixtures, and the run compares the results. No fixture is one of those recordings.

### Confirmation

The run of `ci.yml` with `footage=all` on the candidate is green on the three platforms, and
its broadcast test prints "skipped" for every entry. The comment on the release pull request
that the checklist asks for names the candidate, the run and the platforms.

## Pros and Cons of the Options

### The comparison covers the files every runner can fetch, and the recordings count on Linux x86-64 only

Gate 4 is the workspace tests and the whole real footage on three platforms. The recordings
stay a Linux x86-64 check of gate 3.

* Good, because the workflow can check it and it costs nothing on a public repository.
* Bad, because the recordings' verdicts are not compared across platforms.

### The maintainer checks the recordings by hand on a Mac and a Windows machine before the release

The maintainer puts the recordings on a Mac and a Windows machine of his own, runs the candidate's
archive of each platform on them with a JSON report, and compares the reports with the Linux
ones.

* Good, because it compares the platforms on the recordings themselves.
* Bad, because it needs both machines and a manual step before every release whose analysis
  changed, and nothing checks that the step happened.

### Self-hosted runners that hold the recordings

Register a macOS and a Windows machine of the maintainer's as runners and keep the recordings on
them.

* Good, because the comparison runs with the others, without a manual step.
* Bad, because the repository has no such runner. Every check recorded in issue 23 found
  none, so the maintainer would have to set up two machines and keep them running.
* Bad, because on a public repository such a runner must be limited to workflows that pull
  requests from outside can't start. Otherwise their code runs on the machine that holds the
  recordings.

### A private store that hosted runners read the recordings from

Keep the recordings in private storage that the workflow reads with a secret.

* Good, because hosted runners could then compare them.
* Bad, because it puts copyrighted recordings on machines of a third party, which ADR 0031
  and [ADR 0286](0286-privately-held-recordings-are-pinned-beside-the-files.md) rule out.

## More Information

[Issue 245, which asks for the release gate and the documented results to be reconciled](https://github.com/martinfrancois/seizurecheck/issues/245),
led to this proposal.
[Pull request 316, which prepares the publication](https://github.com/martinfrancois/seizurecheck/pull/316),
holds a record that moves this run after the repository is public and before the first
release. The two changes are independent: that one says when the comparison runs, this one
what it compares.
