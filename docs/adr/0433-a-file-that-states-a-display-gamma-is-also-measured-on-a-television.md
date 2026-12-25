---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, under martinfrancois's rule of 2026-12-03 that evidence settles whether content fails"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A file that states a display gamma is also measured on a television

Narrowed by [ADR 0441](0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md):
a PNG whose `gAMA` chunk FFmpeg reads as code 4 or code 5 is measured with the power that chunk
states, with the tag's display gamma, on a television and on the sRGB curve.

Narrowed by [ADR 0459](0459-measure-fields-on-the-same-displays-as-frames.md).
The fields of an interlaced file use the same displays as its frames.

## Context and Problem Statement

This record narrows
[ADR 0332](0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md):
a file tagged code 4 is measured with a 2.2 power and on the BT.1886 display, and a file tagged
code 5 with a 2.8 power and on the BT.1886 display.

ITU-T H.273 transfer code 4 states a display gamma of 2.2 and code 5 one of 2.8. Such a file
reaches viewers on two displays. A player that follows the tag shows it through the stated
power: Chromium reads code 4 as a 2.2 power and code 5 as a 2.8 power, and a PNG viewer that
honours a `gAMA` chunk shows its power. A television shows every SDR signal through the BT.1886
display, a 2.4 power, whatever the tag says.

ADR 0332 measured each code on one of the two: code 4 at 2.2 and code 5 on the BT.1886 display,
under ITU-R, WCAG, the Trace proposal and NHK/JBA. It counted the pairs of 8-bit full-range greys
that one display counts as a transition and the other does not. For code 4, the 2.4 display
counts 64 pairs the 2.2 power does not, all with the darker grey at 159 or above. For code 5, the
2.8 power counts 89 pairs the 2.4 display does not, all with the darker grey at 172 or above.
[Issue 494](https://github.com/martinfrancois/seizurecheck/issues/494) gives the two cases: a file
tagged code 4 that flashes between the greys 232 and 255 shows 159.4 against 200 cd/m2 on a
television, a transition under ITU-R and WCAG, and 162.4 against 200 on the stated display,
which is none. A file tagged code 5 that flashes between 235 and 255 shows 159.1 against 200
cd/m2 at the stated 2.8 power and 164.4 against 200 on a television.

How is a file that states a display gamma measured so that a flash either display shows counts?

## Decision Drivers

* A missed hazard is the worse error. A viewer has one of the two displays, and seizurecheck
  cannot know which.
* The report must say on which display each failure was found, or a reader cannot reproduce it.
* The verdicts of files with any other transfer tag must not move, and neither must the
  verdicts of rule sets whose display is the same for both readings.
* The interlaced measurement of
  [ADR 0364](0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md) already measures one
  file twice and fails a rule set when either fails.

## Considered Options

* Measure the file on the stated display and on a television, and fail when either fails
* Report the television as the lenient or strict reading of an interpretation
* Keep one display per code, as ADR 0332 does

## Decision Outcome

Chosen option: "Measure the file on the stated display and on a television, and fail when either
fails", because it counts every transition either display shows, and the report keeps one result
per rule set that names the display of each failure.

What changes:

* The decoder maps code 5 to a transfer function of its own, `Transfer::Gamma28`, as ADR 0332
  did code 4. Under ITU-R, WCAG, the Trace proposal and NHK/JBA it is measured with
  `L = 200 * V ^ 2.8` cd/m2: white at 200, black at 0, `V` from the code value as for SDR video.
  The 8-bit full-range grey 112 is 19.98 cd/m2 and 113 is 20.48 cd/m2. Under Ofcom and ISO
  9241-391 it keeps the curve fitted to Ofcom's voltage table, as SDR video and code 4 do. The
  report names the transfer function `bt470bg`, FFmpeg's name for code 5, the curve `gamma28`,
  and the interpretation `gamma-2-8-content-on-a-gamma-2-8-display`, or
  `gamma-2-8-content-on-the-ofcom-table` under Ofcom and ISO.
* The command measures a file whose frames state code 4 or code 5 a second time, with the frames
  given the transfer function of SDR video, so the BT.1886 display. The second pass runs the rule
  sets whose model differs between the two readings: ITU-R, WCAG, the Trace proposal and
  NHK/JBA. Ofcom's curve stands for both displays, so Ofcom and ISO 9241-391 measure the file
  once.
* A rule set measured on both fails when either fails. Its `photometric_model` stays the stated
  display, the new `also_measured_with` lists the BT.1886 display, and each failure and warning
  names its display in `measured_with`. The failures of the stated display come first. The
  transition count is the higher of the two at each time, as for the fields of ADR 0364.
* Such a result lists the interpretation `stated-display-gamma-also-on-a-television`. Its lenient
  reading, the stated display alone, is evaluated exactly: a failure measured on the television
  rests on it.
* The summary says "Measured on the display the file states, a gamma of 2.2, and on the BT.1886
  display of a television; a rule set fails when either fails.", and a failure's line names its
  display, for example "luminance flashes on a display with a gamma of 2.2: ...".
* The JSON schema goes to version 1.1: the three fields are new, and a report of a file measured
  on one display carries none of them.
* The analysis versions of ITU-R (3), WCAG (4), the Trace proposal (3) and NHK/JBA (4) go up.
  Ofcom and ISO keep theirs: their verdicts cannot move.

Step 1 of [ADR 0015](0015-four-step-procedure-for-interpretations.md) gives the two displays,
and this record measures both instead of choosing. None of the real-footage files and none of the
Trace reference videos carries code 4 or 5, so their recorded verdicts stay as they are, and so do
the result digests of the Trace videos. The report digests of the real footage move, because every
report carries the schema version and the analysis versions.

### Consequences

* Good, because a flash that either display shows as a transition counts. The 64 pairs of code 4
  and the 89 pairs of code 5 that ADR 0332 left out count now.
* Good, because each failure names the display it was found on, so the report says which viewers
  see it.
* Good, because Chromium, Firefox and WebKit show a PNG whose only colour chunk is a `gAMA` chunk
  within 5% of 1 / 2.2 on the sRGB curve, and the 20 pairs of greys that curve counts and the 2.2
  power does not under ITU-R and WCAG are all counted on the television.
* Good, because a file that fails on the stated display alone still fails, as before.
* Bad, because such a file is decoded and analysed twice, which doubles the time of the frames'
  analysis for it.
* Bad, because the fields of an interlaced file tagged code 4 or 5 are measured on one display:
  the field model of ADR 0364 runs once. Each keeps the display that measured its fields before:
  code 4 the 2.2 power of ADR 0332, code 5 the television, as when it was read as SDR video. So
  no field failure is lost, but a flash between the two fields that only the other display
  counts passes. [What a pass does not cover](../what-a-pass-does-not-cover.md)
  has it in the row of field flashes, and
  [issue 789](https://github.com/martinfrancois/seizurecheck/issues/789) tracks it.
* Neutral, because FFmpeg names code 5 `bt470bg`, and much 625-line SD video carries it. Such
  a file now gets the 2.8 power besides the BT.1886 display that measured it before, so it can
  only gain failures. Every verdict of the real-footage set stays the same.
* Neutral, because a PNG with a `gAMA` chunk that FFmpeg tags code 4 is measured on a television
  too, although a PNG viewer follows the chunk. A PNG can reach a television as a frame of a
  video made from it, and the extra display never removes a failure.
* Neutral, because a `gAMA` value in the range FFmpeg tags code 4 or 5 was still measured with
  exactly 2.2 or 2.8 on the stated display, until
  [ADR 0441](0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md)
  gave it its own exponent.
  `a_gama_value_beside_1_over_2_2_is_measured_with_the_exponent_it_states` in
  `crates/seizurecheck-cli/tests/reports.rs` pins a pair that neither 2.2 nor the television counts.

### Confirmation

`a_stated_display_gamma_of_2_2_is_also_measured_on_a_television`,
`a_stated_display_gamma_of_2_8_is_measured_with_that_power_and_on_a_television`,
`the_summary_names_the_display_of_each_failure_of_a_file_measured_on_two` and
`a_ycbcr_file_that_states_a_display_gamma_fails_on_the_display_that_counts_its_flash` in
`crates/seizurecheck-cli/tests/reports.rs` run the command on files tagged code 4 and 5, the last
on full-range Y'CbCr in Matroska with the greys of issue 494. `crates/seizurecheck-cli/src/displays.rs`
tests which rule sets measure again. `gamma_2_8_codes_on_both_sides_of_20_and_160_cd_m2` in
`crates/seizurecheck-core/tests/photometry.rs` holds table entries computed outside the code base,
and `crates/seizurecheck-core/tests/photometry_tables.rs` pins the digest of each 2.8 table.
`every_supported_transfer_tag_is_taken_as_stated` in `crates/seizurecheck-decode/src/colour.rs`
maps code 5 to `Transfer::Gamma28`.

## Pros and Cons of the Options

### Measure the file on the stated display and on a television, and fail when either fails

The command runs the analysis twice and combines the two results per rule set.

* Good, because no transition either display shows is lost.
* Good, because the core keeps one photometric model per rule set and kind of content; the
  command gives the frames the other transfer function for the second pass.
* Bad, because a second pass costs time.

### Report the television as the lenient or strict reading of an interpretation

The applied reading stays one display, and the other is named as a reading.

* Good, because it needs no second pass when the reading is not evaluated.
* Bad, because a lenient reading never changes a verdict
  ([ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md)), so a flash that only
  the other display counts would still pass.

### Keep one display per code, as ADR 0332 does

The file is measured on the display its code states and on no other.

* Good, because it costs nothing.
* Bad, because the 64 and the 89 pairs stay uncounted for the viewers of the other display.

## More Information

The extra display is chosen by the transfer function of the frames, in
`crates/seizurecheck-cli/src/displays.rs`. The table exponent is
`GAMMA28_EXPONENT` in `crates/seizurecheck-core/src/photometry/table.rs`, from ITU-T H.273 V4
(07/2024) Table 3, code 5.
