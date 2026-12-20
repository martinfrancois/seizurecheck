---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, following the fix that martinfrancois's issue 473 proposes"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Trace names its reading of SDR video as television

## Context and Problem Statement

The Trace Center 2024 proposal gives two reference luminances: relative luminance through the
sRGB curve for sRGB content, and the BT.1886 display with white at 200 cd/m2 and black at 0 for
SDR television. It does not say which one applies to a file that may play on a computer or on a
television. [ADR 0042](0042-photometric-model-per-standard-and-content-type.md) settles it by the
file's transfer function: SDR video, tagged BT.709, BT.601 or BT.2020, is measured on the BT.1886
display. The Trace rule set lists no interpretation for that choice, because the proposal names
the BT.1886 display itself.

[Issue 473](https://github.com/martinfrancois/seizurecheck/issues/473) shows that the choice
decides verdicts. The whole frame changes every three frames at 25 frames per second between
black and a signal at 0.361 of the range. That signal is 17.31 cd/m2 on the BT.1886 display and
21.40 cd/m2 on the sRGB curve, either side of the proposal's 20 cd/m2. Tagged BT.709 the file
passes, tagged sRGB it fails, and the pass named no reading. [ADR 0014](0014-fill-gaps-with-named-interpretations.md) and
[ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md) ask a verdict to name each
reading that fills a gap in the text.

How does a Trace verdict on SDR video name the reading, and what is its lenient reading?

## Decision Drivers

* A verdict names every reading that fills a gap of its text.
* An interpretation's summary says what the text of its own rule set says. The existing
  `sdr-video-on-a-bt1886-display` cites Table 1 of ITU-R BT.1702-3 Annex 2, which is no part of
  the proposal.
* The ADR 0165 table gives every interpretation a lenient reading only where one fails fewer
  videos.
* No verdict changes.

## Considered Options

* Give Trace an interpretation of its own, `sdr-video-is-television-on-a-bt1886-display`
* Reword `sdr-video-on-a-bt1886-display` so that it fits ITU-R, WCAG, NHK/JBA and Trace
* Keep listing nothing, since the proposal names the BT.1886 display

## Decision Outcome

Chosen option: "Give Trace an interpretation of its own,
`sdr-video-is-television-on-a-bt1886-display`", because the gap differs from the one the shared
entry fills. Under ITU-R, WCAG and NHK/JBA the open question is which display measures SDR video.
Under Trace the display is the proposal's own, and the open question is whether a file with a
television transfer function is SDR television.

The interpretation:

* says that SDR video is read as SDR television and measured on the BT.1886 display the proposal
  names for it, with white at 200 cd/m2 and black at 0;
* holds whenever the content is SDR video, so on a pass as well as on a fail, and on the
  television measurement of a file that states a display gamma
  ([ADR 0433](0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md));
* has no reading to test. The other reading, the sRGB curve, is no lenient one: it fails more
  flashes between dark greys and fewer near white. In 8-bit narrow range, black against code 95
  is a transition on the sRGB curve (21.40 cd/m2) and none on the BT.1886 display (17.31 cd/m2).
  Code 224 against white is 176.73 cd/m2 against 200 on the BT.1886 display, a Michelson contrast
  of 0.0618, which reaches the proposal's 1/17. On the sRGB curve it is 177.90 cd/m2, a contrast
  of 0.0585, which does not.

This differs from issue 473 in two points. The issue proposes the sRGB curve as the stricter
alternative, which the second pair of code values disproves. It also asks for the reading in the
text summary, which since
[ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md)
lists no interpretations; the HTML report names it instead.

The analysis version of the Trace rule set stays as it is: the list of interpretations changes,
and no verdict does.

### Consequences

* Good, because a Trace verdict on SDR video names the reading it rests on, in the JSON and in
  the HTML report.
* Good, because the summary of each interpretation cites the text of its own rule set.
* Bad, because the reports carry one more interpretation id, and a reader comparing rule sets
  sees two ids for the same display.
* Neutral, because the reading still has no lenient counterpart, so no failure rests on it.

### Confirmation

`trace_names_the_television_reading_of_sdr_video` in
`crates/seizurecheck-core/tests/flash/sdr_video.rs` and
`a_trace_verdict_on_bt709_video_names_its_television_reading` in
`crates/seizurecheck-cli/tests/reports.rs` pin the two files of issue 473.
`the_record_gives_every_interpretation_the_class_the_code_gives_it` holds the row of the ADR 0165
table to the code.

## Pros and Cons of the Options

### Give Trace an interpretation of its own, `sdr-video-is-television-on-a-bt1886-display`

A new interpretation in the Trace rule set, with its own summary, applied reading and record.

* Good, because its words name the gap the proposal leaves.
* Good, because the shared entry keeps citing the table its three rule sets use.
* Bad, because two ids name the BT.1886 display.

### Reword `sdr-video-on-a-bt1886-display` so that it fits ITU-R, WCAG, NHK/JBA and Trace

One interpretation with words general enough for all four rule sets.

* Good, because one id names the display under every rule set that uses it.
* Bad, because the summary could no longer cite the ITU-R table, and the words that fit four
  texts say less about each.
* Bad, because its lenient reading, a dimmer display, is no reading of the proposal, which fixes
  white at 200 cd/m2 and black at 0 for SDR television.

### Keep listing nothing, since the proposal names the BT.1886 display

The Trace rule set stays as it is.

* Good, because it costs nothing.
* Bad, because a pass that rests on the reading does not say so, which ADR 0165 forbids.
