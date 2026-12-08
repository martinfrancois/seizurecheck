---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Version 1 takes files in and gives verdicts out, nothing else

Narrowed by [ADR 0366](0366-seizurecheck-finds-hazards-and-writes-no-corrected-copy-of-a-video.md):
fixing videos is left out after version 1 too: seizurecheck writes no corrected copy of a video,
and the question comes back only on clear demand once the project is in wide use.

## Context and Problem Statement

The brief says the tool "should work with any kind of content". That could grow without limit: still
images, live streams, screen capture, game testing, fixing hazardous videos. Each is its own project
with its own failure modes. What does version 1 include?

## Decision Drivers

* The claim from [ADR 0007](0007-definite-verdict-per-standard-and-version.md) must be true for what is included.
* The library split ([ADR 0013](0013-command-line-program-with-a-library.md)) keeps later additions possible.
* Users must not assume the tool covers what it does not.

## Considered Options

* Files in, verdicts out, nothing else
* Files in, verdicts out, plus still images
* Files in, verdicts out, plus stream and screen-capture input

## Decision Outcome

Chosen option: "Files in, verdicts out, nothing else", because none of the excluded items is needed
to make the claim true, and each would bring its own failure modes.

- In: any video file FFmpeg can decode, and animated images such as GIF, animated WebP and APNG.
  They come through the same decoder, and they are what WCAG is most often applied to.
- Not yet, listed in the README as such: fixing videos (Harding sells a separate "legaliser" for
  this); live sources such as screen capture, streams and cameras; game or app testing, IRIS's main
  use, which needs capture; graphical front ends; audio; still images.

Origin: interview decision by martinfrancois, Q15, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:52:15 UTC):

> 1

This was the agent's recommendation.

### Consequences

* Good, because version 1's tests cover everything version 1 accepts.
* Good, because a later capture front end can feed frames into the same analysis core.
* Bad, because game studios, IRIS's main users, cannot test live gameplay with version 1; they have
  to record it to a file first.
* Bad, because a single still image with a hazardous pattern cannot be checked.

### Confirmation

The README has a "not yet" list with the excluded items. The command rejects input it cannot decode
as a video or animated image with exit code 2 ([ADR 0027](0027-command-defaults-exit-codes-and-report.md)). Tests
include a GIF, an animated WebP and an APNG.

## Pros and Cons of the Options

### Files in, verdicts out, nothing else

Video files and animated images in, JSON and HTML verdicts out, with the excluded items listed
above.

* Good, because scope matches the claim.
* Bad, because of the exclusions above.

### Files in, verdicts out, plus still images

A still image gets the pattern verdict only.

* Good, because it is cheap to add.
* Bad, because it widens what "video analysis tool" means and adds a second kind of report.

### Files in, verdicts out, plus stream and screen-capture input

The first option plus live input from streams and screen capture, analysed as it arrives.

* Good, because it opens the game and web testing uses.
* Bad, because of real-time constraints, dropped frames and platform-specific capture code.

## More Information

Interview trace: [design interview](../design-interview-2026-11-13.md), Q15.
