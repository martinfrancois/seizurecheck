---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# A public helper repository builds FFmpeg for three platforms while seizurecheck is private

Narrowed by [ADR 0297](0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md),
under which the three green platforms hold the first release, not the visibility switch.

## Context and Problem Statement

Private repositories on martinfrancois's account have no GitHub Actions minutes, and the development
machine runs Linux. [ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md) made the three-platform FFmpeg
build the first thing to build, and identical verdicts on Linux, macOS and Windows are part of the
claim ([ADR 0019](0019-go-public-bar.md)). While seizurecheck is private, its macOS and Windows jobs cannot run as a
matter of routine. How do macOS and Windows get verified until then?

## Decision Drivers

* The riskiest part of the build, compiling FFmpeg on three platforms, should be tested from the
  first week.
* seizurecheck stays private until the go-public bar is met.
* Nothing public may name seizurecheck while it is private.

## Considered Options

* A small public helper repository for the FFmpeg build, and the full matrix on the main repository
  when it can run
* Linux only until public
* Make the repository public from the start

## Decision Outcome

Chosen option: "A small public helper repository for the FFmpeg build, and the full matrix on the
main repository when it can run", because it tests the hardest part on all three platforms from the
start without making seizurecheck public.

- A public helper repository builds the decode-only FFmpeg for Linux, macOS and Windows, where
  Actions are free, and publishes the libraries. seizurecheck downloads them pinned by version and
  checksum. The helper's name and contents do not mention seizurecheck while seizurecheck is private.
- seizurecheck is verified on Linux locally with every change. Its macOS and Windows jobs exist from day
  one, are started by hand when minutes are available, and run on every pull request once the
  repository is public. [ADR
  0004](0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md) records how
  those jobs are set up, and that making them mandatory takes a ruleset the maintainer sets at
  publication.
- The go-public bar gains a fourth part: all three platforms green, with identical verdicts on the
  whole reference set.

Origin: interview decision by martinfrancois, Q18, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 19:00:02 UTC):

> 1

This was the agent's recommendation.

### Consequences

* Good, because FFmpeg build problems on macOS and Windows surface before analysis code depends on
  them.
* Good, because a decode-only FFmpeg build with checksums is useful to other projects, so the helper
  is a reasonable public repository in its own right.
* Bad, because platform differences in seizurecheck's own arithmetic surface only when the macOS and
  Windows jobs are started by hand.
* Bad, because the helper is a second repository to maintain, with its own releases and updates.

### Confirmation

`.github/workflows/ci.yml` has the three-platform matrix that [ADR
0004](0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md) describes: on a
private repository a manual run starts all three platforms, and once public every pull request does.
The change that adds decoding makes seizurecheck's build fetch the helper's libraries by version and
check their checksums, so a mismatch fails the build.

## Pros and Cons of the Options

### A small public helper repository for the FFmpeg build, and the full matrix on the main repository when it can run

The setup described above: FFmpeg built publicly for three platforms, seizurecheck checked on Linux with
every change and on macOS and Windows by hand.

* Good, because of early three-platform evidence without going public.
* Bad, because of a second repository and manual runs.

### Linux only until public

macOS and Windows are first built and tested after the visibility switch.

* Good, because it is the least work now.
* Bad, because the riskiest part of the plan gets its first real test at the moment of release.

### Make the repository public from the start

Publish seizurecheck now, so GitHub Actions run all three platforms on every change.

* Good, because all three platforms run in CI on every change for free.
* Bad, because martinfrancois wants it private until it works well, and an unfinished tool that
  issues verdicts on seizure risk should not be public early.

## More Information

Interview trace: [design interview](../design-interview-2026-11-13.md), Q18.
