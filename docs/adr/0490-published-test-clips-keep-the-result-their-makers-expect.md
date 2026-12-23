---
status: accepted
date: 2026-12-23
decision-makers: ["martinfrancois, who asked for the clips in issue 437", "implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Published test clips keep the result their makers expect

## Context and Problem Statement

The makers of Luma, another WCAG analyser, published ten of their test clips under CC BY 4.0
([Zenodo record 7049057](https://zenodo.org/records/7049057)) and the result they expect of each in
a [paper](https://web.archive.org/web/20240218211449/https://www.includia.com/luma-paper.pdf).
seizurecheck gives another WCAG verdict on three of them
([issue 437](https://github.com/martinfrancois/seizurecheck/issues/437)). How does the reference set
hold clips whose makers expect a result, and which side does the standard's text support where the
two differ?

## Decision Drivers

* The expectation of a source stays as published, even where seizurecheck disagrees
  ([ADR 0256](0256-evidence-backed-reference-acceptance.md)).
* A change of a verdict or of a report on these clips must not go unseen.
* No video enters this repository
  ([ADR 0130](0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md)).

## Considered Options

* A third kind of clip in the real footage check, with an expected verdict per rule set
* A list and a task of their own
* Clips drawn again by the generator of the synthetic tests

## Decision Outcome

Chosen option: "A third kind of clip in the real footage check, with an expected verdict per rule
set", because that check already downloads by digest, pins verdicts and report digests, and fails
on a difference that no finding explains.

`real-footage.toml` lists the clips under `[[published]]` with the DOI, the publisher's MD5, our
SHA3-256 and the expected verdict. Only the rule sets the makers name have an expectation. The
four clips that test the area are checked twice: at the default viewing condition, and on a screen
of 480 by 360 mm seen from 914 mm, where 10 degrees are about 160 of the clip's 480 pixels, the
width of the paper's window. The complete check includes all ten.

On clips 4 and 6 the text allows both results, and on clip 10 it supports seizurecheck's:

* Clips 4 and 6, the window. The definition of the flash thresholds limits the area in any 10 degree
  field "at typical viewing distance". Its first note estimates that field as 341 by 256 pixels of a screen
  with 1024 by 768, and the Understanding page makes them CSS pixels and asks to analyse a video at
  the largest scale a user may view. The paper takes a third of the frame each way, which is the
  same rectangle for a video that fills a screen of 1024 by 768. On the 1920 by 1080 display of
  [ADR 0021](0021-viewing-condition-default-with-override.md) the same rectangle is a smaller part
  of the video, so the flashes cover more than a quarter of it. Both readings follow the text at
  their own screen, and seizurecheck keeps the larger screen, the stricter one.
* Clip 10, the red flash. It alternates a red with a red share of 0.90 and a grey of the same
  luminance. WCAG 2.2, and WCAG 2.1 since its edition of
  [September 2023](https://www.w3.org/TR/2023/REC-WCAG21-20230921/), ask for a distance of more than
  0.2 in the CIE 1976 UCS diagram. By the text's sRGB formula the two lie 0.196 apart, and
  seizurecheck, which reads the file as standard-definition video, measures 0.197. The clip passes by
  both. The paper uses the formula of WCAG 2.0 and of the
  [2018 edition of WCAG 2.1](https://www.w3.org/TR/2018/REC-WCAG21-20180605/), which gives 278
  against its limit of 20. seizurecheck checks the current edition
  ([ADR 0010](0010-current-editions-only-one-wcag-choice.md)), and
  [issue 432](https://github.com/martinfrancois/seizurecheck/issues/432) covers how reports name it.

### Consequences

* Good, because a WCAG user can see where seizurecheck agrees with another published tool, where it
  does not, and why.
* Good, because the two runs of the area clips tell a difference of the window from a difference of
  the analysis.
* Bad, because the verdict on clip 10 rests on the colours assumed for it. The file states none, and
  seizurecheck reads it with the BT.1886 curve and the primaries of 525-line video. With the same
  curve and BT.709 primaries the two colours would lie 0.211 apart and the clip would fail, as
  [issue 432](https://github.com/martinfrancois/seizurecheck/issues/432) records.
* Bad, because the complete check needs ten more downloads, 0.4 MB together.

### Confirmation

`cargo xtask real-footage published` compares the 14 runs with `real-footage-results.toml` and the
expectations. In `xtask/src/footage.rs`,
`a_published_clip_needs_a_finding_where_it_differs_from_what_its_makers_expect` covers a difference,
a finding and a finding that no longer holds.

## Pros and Cons of the Options

### A third kind of clip in the real footage check, with an expected verdict per rule set

The list of real footage gains clips whose makers say what they expect, and the check compares the
verdicts with it.

* Good, because downloads, pins and findings work as for the other clips.
* Bad, because these clips are drawn, not filmed, so the name "real footage" fits them badly.

### A list and a task of their own

A second list and a new `xtask` command hold and check the clips.

* Good, because the name would fit.
* Bad, because it repeats the download, the pins and the findings.

### Clips drawn again by the generator of the synthetic tests

The test generator draws each clip from its description in the paper.

* Good, because the tests would need no download.
* Bad, because a copy is not the clip that Luma was tested with, and its compression matters to
  clip 10.
