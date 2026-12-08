---
status: accepted
date: 2026-12-08
decision-makers: [martinfrancois]
consulted: [coordinating coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# seizurecheck finds hazards and writes no corrected copy of a video

## Context and Problem Statement

[ADR 0026](0026-version-1-scope-files-in-verdicts-out.md) kept fixing videos out of version 1 and
listed it in the README as left out "for now". It said nothing about later versions.

[Issue 598](https://github.com/martinfrancois/seizurecheck/issues/598) asked whether seizurecheck
should write a copy of a failing video with less flashing. Several tools do: HardingFPA's FX
plug-in, Interra's BATON Content Corrector, Telestream's Vidfixer and OpenPhotosense change the
footage; Apple's VideoFlashingReduction and FFmpeg's `photosensitivity` filter reduce flashing by
their own measures without a verdict. seizurecheck knows which pixels in which frames break which
limit, so it could aim a change at exactly those. The issue offered three answers: keep it out, add
a separate `reduce` command after 1.0.0, or write a separate program on top of the library.

Does seizurecheck write corrected copies of videos, now or after version 1?

## Decision Drivers

* seizurecheck exists to find the flashes and patterns the standards limit. Every hour spent
  elsewhere is an hour not spent on hazards it still misses.
* A corrected copy needs its own research per kind of failure (luminance, red, patterns), an
  encoder that leaves the passing pixels alone, and a check of the copy. That is a second product.
* A reducer built before motion and flashing can be told apart
  ([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)) would dim harmless pans.
* Users who need a fix have tools for it today, listed in [issue 598](https://github.com/martinfrancois/seizurecheck/issues/598).

## Considered Options

* Write no corrected copy, and reconsider only on clear demand once the project is popular
* A `reduce` command after 1.0.0
* A separate program that uses the library

## Decision Outcome

Chosen option: "Write no corrected copy, and reconsider only on clear demand once the project is
popular", because martinfrancois wants the work to go into detecting hazards. His words on
2026-12-08 (copyedited; the original stands in the message of the commit that added this record):

> My current verdict is never. The focus is on detecting them. If the project gains enough
> popularity and demand for such a feature, I might rethink it.

So seizurecheck reads a video and reports verdicts. It writes no changed copy of the video, in
version 1 or later. martinfrancois may reconsider once the project is in wide use and users ask
for the feature; [issue 598](https://github.com/martinfrancois/seizurecheck/issues/598) is the one to reopen then. This narrows ADR 0026, whose
"not yet" left fixing videos open after version 1. The other exclusions of ADR 0026 (live
sources, games, still images, audio, a graphical front end) stay as that record left them.

### Consequences

* Good, because the analysis and its tests keep one job: reading and judging.
* Good, because no output of seizurecheck can be mistaken for a corrected video that passes.
* Bad, because a user with a failing video edits it in another tool and checks it again. [Issue
  593](https://github.com/martinfrancois/seizurecheck/issues/593) asks the docs to say how.
* Neutral, because the failure report already names when and where a limit broke, which shows a
  user where to start editing.

### Confirmation

The README lists fixing a video as something seizurecheck does not do and links this record. No
command or option of seizurecheck writes a changed copy of the video it reads. A pull request that
adds one needs a record that supersedes this one.

## Pros and Cons of the Options

### Write no corrected copy, and reconsider only on clear demand once the project is popular

seizurecheck reads videos and reports verdicts. A corrected copy is reconsidered only when many
users ask for it.

* Good, because all effort goes into detection.
* Bad, because users who want a fix in one step use another tool.

### A `reduce` command after 1.0.0

Change only the pixels and frames of each failure by the smallest dimming or blending that brings
them under the limit, write a high-quality copy, check the copy and report both verdicts.

* Good, because seizurecheck knows exactly where each failure is.
* Bad, because it needs research per kind of failure and an encoder path the project does not
  have, and it waits on [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37).

### A separate program that uses the library

A second program, released apart from seizurecheck, that calls the library to find the failures
and writes the changed copy.

* Good, because the checker's scope and tests stay as they are.
* Bad, because it is the same work as the command, in a second program to release.

## More Information

[Issue 598](https://github.com/martinfrancois/seizurecheck/issues/598), closed as not planned on
2026-12-08 with the decision. [ADR 0026](0026-version-1-scope-files-in-verdicts-out.md) is the
version 1 scope this record narrows.
