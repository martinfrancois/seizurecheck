---
status: accepted
date: 2026-12-01
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# A release of the own FFmpeg build skips the seven-day wait when the pinning pull request tests it

Narrowed by
[ADR 0330](0330-an-ffmpeg-point-release-with-a-memory-fix-skips-the-wait-and-renovate-opens-it-at-once.md),
which lets a point release of FFmpeg that fixes a memory error in a part the build enables skip
the wait in the helper repository too.

## Context and Problem Statement

seizurecheck links a decode-only FFmpeg that martinfrancois's public repository
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static) builds
([ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md),
[ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md)). Some fixes in seizurecheck need a
change inside FFmpeg, so the build carries patches to FFmpeg's MPEG-1 and MPEG-2 decoder and
publishes releases with them. On 30 November 2026 it published v9.0.2-4 at 18:20 UTC, for
[issue 166](https://github.com/martinfrancois/seizurecheck/issues/166), and v9.0.2-5 at 21:59 UTC, for
[issue 104](https://github.com/martinfrancois/seizurecheck/issues/104).

[ADR 0005](0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md) and
`docs/agents/dependencies.md` say that a release of anything is used only once it is seven days
old, with security fixes as the standing exemption. ADR 0005 also names a one-time exception for
OpenSpec 2.0.0. The reason is that most bad releases are found and
pulled within that time. The pull requests that pin the two releases,
[pull request 342](https://github.com/martinfrancois/seizurecheck/pull/342) and
[pull request 363](https://github.com/martinfrancois/seizurecheck/pull/363), were reviewed and checked
and waited unmerged. Does the wait apply to a release of the project's own FFmpeg build?

## Decision Drivers

* The wait protects against a bad release that other users find and that gets pulled. It only
  works where other people use the release in that week.
* A change of the FFmpeg build can move what seizurecheck decodes, and so a verdict. Whatever stands in
  for the wait has to show that it did not, except where the change meant it to.
* Fixes that need a patch should reach `main` when they are checked, not a week later.
* The FFmpeg source, dav1d, zlib and the build images inside the build are other people's releases
  and keep their wait.

## Considered Options

* Pin a release of the own build at once when the pinning pull request tests the build
* Keep the seven-day wait for the own build too

## Decision Outcome

Chosen option: "Pin a release of the own build at once when the pinning pull request tests the
build", because nobody but seizurecheck uses or reviews the build in that week, so the wait finds
nothing, while the tests of the pinning pull request check exactly what a bad build would break.

The pinning pull request must show three things:

1. Every decoder fixture keeps its pinned value.
2. The 23 MPEG-2 samples of FFmpeg's test suite give the same result.
3. The real footage passes.

`docs/agents/dependencies.md` says how each is run and compared. If any of them fails, the
exemption does not apply. The exemption removes only the wait. The other steps of moving to a new
build stay as they are. The exemption covers what the
helper repository adds, its patches and build scripts. The FFmpeg source, dav1d, zlib and the
build images keep the seven-day wait that the helper repository's own `renovate.json` sets.

martinfrancois added a second rule the same day, so that the patches do not stay in the build longer
than needed: every patch the build applies has an open seizurecheck issue that tracks its upstream
state, created with the patch. The patch goes when an FFmpeg release carries the fix, and seizurecheck
then pins a build of that release. Sending a patch to FFmpeg is the maintainer's step.

Origin: martinfrancois's answer to the decision card "Using a new release of your own FFmpeg build
before it is seven days old" on 1 December 2026, the option "Yes, when the pinning pull request
tests the build". Before answering he asked why seizurecheck has its own build; the reasons are ADR 0024
and ADR 0030. The rule on upstream tracking is his instruction of the same day: "ensure that we also
keep track if we need to upstream something for FFmpeg".

### Consequences

* Good, because a fix that needs a patch can merge once its build is released and tested.
* Good, because the three tests run on the build seizurecheck will ship, which a week of waiting does
  not.
* Bad, because a defect that the three tests do not reach, such as a crash on a platform seizurecheck
  does not test locally, gets no week in which someone else might find it. The macOS and Windows
  jobs run only by hand while the repository is private
  ([ADR 0004](0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md)), so
  between such runs the helper's own smoke test on each platform is what checks the build there.
* Bad, because the patches can pile up, since each FFmpeg update needs them rebased by hand. The
  upstream issues are there to keep that count down.

### Confirmation

`docs/agents/dependencies.md`, section "New releases wait seven days", names the exemption and its
three tests. A pull request that moves the tag in `crates/seizurecheck-decode/ffmpeg-pin.toml` to a
release younger than seven days says in its text what ran and where the results are. For every line
of `patches/ffmpeg-<version>/series` in the helper repository, an open seizurecheck issue named "Offer
the FFmpeg patch for ... upstream" exists.

## Pros and Cons of the Options

### Pin a release of the own build at once when the pinning pull request tests the build

The pull request that moves `ffmpeg-pin.toml` to the new release runs the decoder fixtures, the 23
MPEG-2 samples of FFmpeg's test suite and the real footage with it, and may merge before the
release is seven days old when all three hold.

* Good, because the check is the one that matters for seizurecheck, the decoded pictures and the
  verdicts.
* Good, because it matches what happened before:
  [pull request 263](https://github.com/martinfrancois/seizurecheck/pull/263) pinned v9.0.2-3 on
  19 November, one day after its release.
* Bad, because there is no time for outside eyes on the build.

### Keep the seven-day wait for the own build too

Treat a release of ffmpeg-decode-static like any other release: pin it when it is seven days old.

* Good, because one rule covers every release, with no exemption to explain.
* Bad, because the wait finds nothing when nobody else uses the build. The fix for issue 166 could
  not merge before 7 December 18:20 UTC, and the one for issue 104 not before 21:59 UTC that day.
* Bad, because a release candidate built before then would have neither fix.

## More Information

The samples of FFmpeg's test suite are listed in
[MPEG video samples of FFmpeg's test suite](../research/mpeg-samples-of-ffmpegs-test-suite.md),
and the real footage in [Real footage](../reference-set/real-footage.md). Look at this decision
again when the helper build gains users other than seizurecheck, since the wait would then find
something.
