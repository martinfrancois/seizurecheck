---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13", "martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A video whose colour tags change is measured once in each description

Narrowed by [ADR 0622](0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md),
which gives interlaced video a verdict, and by
[ADR 0506](0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md), which does not follow the full range
that the pictures of AVC-Intra state.

## Context and Problem Statement

A recording that joins SD and HD programmes changes its colour tags partway, from BT.601 to BT.709 or back. So
does a video without colour tags whose height crosses 576 lines, as the height decides its colours
([ADR 0042](0042-photometric-model-per-standard-and-content-type.md)). Players convert each picture by its own
tags. seizurecheck gave such a file no verdict
([issue 917](https://github.com/martinfrancois/seizurecheck/issues/917)), because the analysis takes one colour
description for all frames of a video.

A frame can be converted to another description, but not always without a loss. The table says what a conversion
at the light of BT.1886 does to a grid of 140,607 colours. "Clipped" is the largest change of the luminance, in
percent of white, where a colour lies outside the new primaries. "Reds lost" and "reds gained" count the colours
that change sides at the 80 % share of red by which WCAG 2.3.1 and the other rule sets call a colour a saturated
red.

| From | To | Clipped | Reds lost | Reds gained |
| --- | --- | --- | --- | --- |
| BT.601, 525 lines | BT.709 | 0.04 | 1,161 of 12,739 | 0 |
| BT.601, 625 lines | BT.709 | 0.9 | 26 of 13,144 | 0 |
| BT.709 | BT.601, 525 lines | 2.5 | 0 of 12,739 | 1,011 |
| BT.709 | BT.601, 625 lines | 0.1 | 11 of 12,739 | 0 |
| BT.2020 | BT.709 | 12.5 | 2,553 of 21,752 | 0 |
| BT.601, 525 lines | BT.2020 | 0 | 1,148 of 12,739 | 0 |
| BT.601, 625 lines, or BT.709 | BT.2020 | 0 | 0 | 0 |

So converting everything to one description can hide a red flash that a part fails for on its own, and can make
a part fail that passes on its own. How does seizurecheck measure such a video?

This decision narrows ADR 0192, ADR 0196, ADR 0563 and ADR 0613.

## Decision Drivers

* A flash or a pattern that one part of the file fails for on its own also fails the whole file.
* A flash that spans the change counts.
* A part that passes on its own does not fail for the way it is converted.
* A file whose colours stay the same is read as before, once and with the same report.
* No frame is read with tags that are not its own
  ([ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)).

## Considered Options

* Run the analysis once in each colour description and count the failures that reach a part stored in it
* Convert every picture to the colours of the first one
* Convert every picture to BT.2020
* Analyse each part on its own
* Let the analysis change its colour description between two frames
* Give no verdict

## Decision Outcome

Chosen option: "Run the analysis once in each colour description and count the failures that reach a part stored
in it", because each part is then measured exactly as on its own, and a flash across a change is still seen.

* A run gets the frames of its own description as they are stored, bit for bit, and the others converted to it. The
  conversion keeps the light of each pixel, works in integers and writes a chroma value for every pixel.
* A failure, a warning or a pattern counts in a run only when it reaches a part stored in the run's description.
  For a failure of the flash rules this includes the second before its first frame, as transitions in that second
  count towards it. For the limit of NHK/JBA on how long gentle flashing goes on it includes the time from the
  first change of that flashing. The other parts are answered for by their own runs.
* A rule set fails when it fails in one of the runs. When a run is refused or does not finish, there is no verdict
  at all. Every run, those for another display too, has to read the same number of frames and find the changes at
  the same times.
* Two descriptions are converted into each other when they have one transfer function, and the same primaries or
  the transfer function of SDR television. A change from SDR to HDR video still gives no verdict: the same code
  value is another light there, and how bright a screen shows the SDR part beside the HDR part is not fixed by
  any standard. A change between Y'CbCr and R'G'B', and one that involves YCgCo or BT.2020 with constant
  luminance, gives none either.
* An H.264, HEVC, AV1 or MPEG-4 Part 2 stream can be read whose headers differ in the numbers of the primaries, the
  transfer function or the matrix, when each header states every number in which they differ and the range is the
  same. FFmpeg fills in only what a picture leaves unstated, so the tags of each frame are those of its own header. A
  stream where a header leaves out what another states is still refused under ADR 0192 and ADR 0196, and so is one
  where FFmpeg made up a header. A reserved number counts as left out, as FFmpeg reads it so.
* Two more streams are refused, because decoders can differ in the header a frame has. FFmpeg decodes an H.264 slice
  with the sequence parameter set that was there when its picture parameter set arrived, and another decoder can
  take a later set of the same number. And FFmpeg passes over a visual object header of MPEG-4 Part 2 that comes
  after a picture of its packet, unless the packet holds packed B-frames.
* The still pictures of the report and the marks on them are read without a seek, because a seek can pass over the
  header of a part. FFmpeg would then give its pictures the colour tags of another part.
* In any other codec a change of the tags still gives no verdict. seizurecheck does not read all their headers,
  and in some of them FFmpeg can give a frame the tags of another picture (ADR 0196).
* A picture still has to have the colours its container states
  ([ADR 0440](0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md)). An MP4, MOV
  or Matroska file usually states one description for the whole video, so there is no verdict where a later part has
  another one. Players differ in which of the two they follow. An MPEG transport stream states none.
* A video without colour tags whose height crosses 576 lines gets the colours that ADR 0042 gives each height.
  Where its file holds an ICC profile, every part takes the primaries and the transfer function of the profile.
* Interlaced video whose colours change still gives no verdict
  ([issue 941](https://github.com/martinfrancois/seizurecheck/issues/941)).

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): measurement, in the
table above. No standard speaks of a video in two colour descriptions.

### Consequences

* Good, because recordings that join SD and HD programmes get a verdict.
* Good, because each part fails as it does on its own.
* Bad, because the file is analysed once for each of its descriptions, so two of them take about twice the time.
* Bad, because a flash that spans a change is measured with one side converted. A flash that rests on colours at the
  edge of the primaries on both sides can look smaller in every run. The table bounds the loss.
* Bad, because a converted part that looks worse than it is can still fail within a second of a change, or in
  gentle flashing that goes on across it, where the failure reaches the other part. That is the stricter reading.
* Bad, because the report shows no marks on a failure after the first 1,000 frames of such a video, as reading up
  to it again takes too long.
* Neutral, because a failure at a change can be listed twice, once from each run.
* Neutral, because the flash map and the largest flash area take the larger number of the runs, as they do for two
  displays. Such a number can come from a converted picture. It changes no verdict.
* Neutral, because the analysis versions stay: every file this changes had no verdict.

### Confirmation

`crates/seizurecheck-core/tests/colour_conversion.rs` holds the conversion against values worked out in floating
point by an independent script. `crates/seizurecheck-cli/src/colours.rs` tests on both sides of each limit which
failures a run answers for. In `crates/seizurecheck-cli/tests/findings.rs`,
`a_flash_across_a_change_of_the_colours_fails_every_rule_set` joins two parts that each pass, and
`a_part_with_other_colours_gets_the_verdicts_it_has_on_its_own` joins parts with still pictures, among them a red
that only one of the two descriptions counts as saturated. `crates/seizurecheck-decode/tests/decode/colour_changes.rs`
checks for each codec that the stored samples of a run's own part do not change.

## Pros and Cons of the Options

### Run the analysis once in each colour description and count the failures that reach a part stored in it

Each description gets a run of its own, and one report joins them.

* Good, because each part is measured without any conversion in one of the runs.
* Bad, because each description costs another run.

### Convert every picture to the colours of the first one

One run reads the whole file in the colours it starts with.

* Good, because it takes one run.
* Bad, because a file that starts in HD loses a part of the red flashes of its SD parts, and one that starts in SD
  fails for reds that its HD parts do not have.

### Convert every picture to BT.2020

One run reads the whole file in colours that hold those of the others.

* Good, because it takes one run and clips nothing.
* Bad, because it still loses 9 % of the saturated reds of 525-line video, and a part that was stored in 8 bits is
  rounded again.

### Analyse each part on its own

Each part gets its own verdict, and the file fails when one does.

* Good, because nothing is converted.
* Bad, because a flash across a change is not seen, and each rule set counts within a second.

### Let the analysis change its colour description between two frames

The history of each pixel holds light and not code values, so the next frame could bring another table.

* Good, because it takes one run and converts nothing.
* Bad, because the analysis compares code values in many places for speed, and every one of them would have to
  know which description a value belongs to. A mistake there could hide a flash in every video.

### Give no verdict

The file is refused, as before.

* Good, because nothing is converted.
* Bad, because recordings that every player shows stay unchecked.

## More Information

martinfrancois accepted this decision on 2026-12-28.
