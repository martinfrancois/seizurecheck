---
status: accepted
date: 2026-12-03
decision-makers: ["implementing coding agent, under martinfrancois's standing rule that security fixes skip the wait; the way they are found is the agent's choice"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An FFmpeg point release with a memory fix skips the wait, and Renovate opens it at once

## Context and Problem Statement

FFmpeg 9.0.3 was tagged on 28 November 2026. It carried backported fixes for out of bounds writes
and reads in the MP4, ASF and NUT readers, which seizurecheck opens, and in the HEVC, VVC and VP9
decoders, which the build enables, and for reads of uninitialised memory in the MP4 reader and the
HuffYUV decoder
([issue 398, the move to FFmpeg 9.0.3](https://github.com/martinfrancois/seizurecheck/issues/398)).
None of these fixes had a CVE, none was on FFmpeg's security page, and none came with an
advisory that Renovate reads. `docs/agents/dependencies.md` exempts security fixes from the
seven-day wait, but nothing marked 9.0.3 as one.

The helper repository's `renovate.json` set a seven-day wait for every FFmpeg release
([ADR 0321](0321-a-release-of-the-own-ffmpeg-build-skips-the-wait-when-the-pinning-pull-request-tests-it.md)).
On 3 December 2026 it also turned out that Renovate has not run on that repository at all: it has
no Dependency Dashboard and no Renovate branch or pull request since it was created on
13 November. Who notices a point release of FFmpeg that fixes memory errors, how, and does it wait?

## Decision Drivers

* A crafted file can reach the readers seizurecheck opens and the decoders the build enables. A known
  memory error in one of them is a fixed risk that the wait would keep open; the wait protects
  only against a possible bad release.
* A check that waits for an advisory would not have fired for 9.0.3.
* The established tool for noticing a new release is Renovate, which the helper repository already
  configures.
* Point releases that fix no memory error and have no advisory keep the seven-day wait.

## Considered Options

* Renovate opens point releases of FFmpeg at once, and the person who handles the pull request reads the release's commits for memory fixes
* Keep Renovate's seven-day hold and watch FFmpeg's tags some other way
* Treat every FFmpeg point release as a security fix

## Decision Outcome

Chosen option: "Renovate opens point releases of FFmpeg at once, and the person who handles the
pull request reads the release's commits for memory fixes", because it uses the tool the helper
repository already configures, gives the signal on Renovate's first run after the tag, and keeps
the wait for releases that fix nothing the build uses. The pull request cannot merge by itself:
the helper's `renovate.json` turns automerge off for FFmpeg, and its CI fails until a person adds
the checksum.

The helper's `AGENTS.md`, section "Security fixes in FFmpeg point releases", gives the command
that lists the commits and the rule for each; `docs/agents/dependencies.md`, section of the same
name, says what follows here. A release whose commits fix a memory error in a part the build
enables is a security fix: the helper builds it once its patches, checksum and CI pass, and this
repository pins that build at once, with the three tests of ADR 0321. When the pin comes before
the FFmpeg version is seven days old and no advisory covers it, the pinning pull request names the
fixing commits where the advisory would go. A release without such a fix and without an advisory
waits seven days, which the person handling the pull request keeps, since Renovate no longer does.

Narrows ADR 0321, under which the FFmpeg version inside the build waited seven days in the helper
repository unless an advisory made it a security fix. Renovate has not run on the helper repository yet, so the rule in its
`renovate.json` is untested; until it runs, the maintainer or an agent working for him checks
FFmpeg's tags of the pinned line when he works on the build.

### Consequences

* Good, because a fix like those in 9.0.3 can reach the build within days of the tag.
* Good, because the check uses Renovate and `gh api`, nothing written for this repository.
* Bad, because reading the commits is work by hand: 9.0.2 to 9.0.3 had 1,004 commits, and the
  filter kept 507, all of which the person reads. The filter can also miss a fix whose message
  names no memory error.
* Bad, because nothing opens these pull requests until Renovate runs on the helper repository,
  which is the maintainer's step. Until then the check runs only when someone sees the tag.
* Bad, because the seven-day wait for other FFmpeg point releases rests on a person, not on
  Renovate.

### Confirmation

The helper's `renovate.json` has the rule for `FFmpeg/FFmpeg` patch updates with
`minimumReleaseAge` null. A pull request here that pins a build of the helper before it is seven
days old gives the results of the three tests of ADR 0321; when the FFmpeg version inside is
younger than seven days and no advisory covers it, the pull request also names the fixing commits.
`gh issue list -R martinfrancois/ffmpeg-decode-static --search "Dependency Dashboard in:title"`
lists a dashboard once Renovate runs there.

## Pros and Cons of the Options

### Renovate opens point releases of FFmpeg at once, and the person who handles the pull request reads the release's commits for memory fixes

A rule in the helper's `renovate.json` lifts the seven-day hold for FFmpeg patch updates. Whoever
handles the pull request lists the commits between the two tags and decides.

* Good, because the signal comes from the established tool.
* Good, because the seven-day wait still applies to a release without such a fix or an advisory.
* Bad, because the wait for such a release now rests on a person's rule, not on Renovate.

### Keep Renovate's seven-day hold and watch FFmpeg's tags some other way

A scheduled job, a feed reader or a person watches FFmpeg's tags and opens an issue.

* Good, because Renovate keeps holding FFmpeg for seven days.
* Bad, because it is a second watcher for what Renovate already tracks, and a scheduled job here
  is a tool of our own.

### Treat every FFmpeg point release as a security fix

Every point release of the pinned line is pinned at once.

* Good, because nobody has to read commits.
* Bad, because it drops the wait for releases that fix nothing the build uses, which is the case
  the wait exists for.

## More Information

The command and the filter were measured on 9.0.2 to 9.0.3: 1,004 commits on 11 pages, 507 kept,
among them the twelve commits that
[issue 398, the move to FFmpeg 9.0.3](https://github.com/martinfrancois/seizurecheck/issues/398) lists.
The helper's rule came with
[pull request 18 of the build, which opens FFmpeg point releases at once](https://github.com/martinfrancois/ffmpeg-decode-static/pull/18).
Look at this again when FFmpeg publishes advisories that Renovate or OSV reads.
