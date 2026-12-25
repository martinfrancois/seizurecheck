---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent, under martinfrancois's rule of 2026-12-03 that evidence settles whether content fails"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Content that states a display gamma of 2.2 is measured with that power

Narrowed by [ADR 0346](0346-a-png-that-states-a-gamma-ffmpeg-names-no-transfer-function-for-gets-no-verdict.md):
a PNG whose `gAMA` chunk states a value FFmpeg names no transfer function for is no longer read
as sRGB and gets no verdict.

Narrowed by [ADR 0433](0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md):
a file tagged code 4 or code 5 is measured on the display it states and on the BT.1886 display
of a television, and code 5 gets a 2.8 power of its own.

Narrowed by [ADR 0441](0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md):
a PNG whose `gAMA` chunk FFmpeg reads as code 4 is measured with the power that chunk states,
and on the sRGB curve as well.

## Context and Problem Statement

[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) counted seven transfer
tags as one, SDR video, among them the gamma 2.2 of ITU-T H.273 code 4 and the gamma 2.8 of
code 5. [ADR 0042](0042-photometric-model-per-standard-and-content-type.md) measures SDR video on
the BT.1886 display, a 2.4 power, under ITU-R, WCAG, the Trace proposal and NHK/JBA.

ADR 0075 had television signals in mind. FFmpeg 9.0.3 gives the same two codes to PNG pictures:
`populate_avctx_color_fields` in `libavcodec/pngdec.c` turns a `gAMA` chunk between 45,356 and
45,554 (1 / 2.2 is 45,455) into code 4 and one between 35,615 and 35,813 (1 / 2.8) into code 5,
when the file has no `cICP`, `iCCP` or `sRGB` chunk. The PNG specification (Third Edition, the
`gAMA` chunk) defines the value as the exponent between the samples and the wanted display
output, and a viewer that honours it shows the samples through a 2.2 power.

[Issue 420](https://github.com/martinfrancois/seizurecheck/issues/420) shows what the grouping
does. An animated PNG switches between black and the grey 94 five times a second. With no colour
chunk or with an `sRGB` chunk it fails all six rule sets: the grey is 22.4 cd/m2 on the sRGB
curve. With a `gAMA` chunk of 45,455 it passed ITU-R, WCAG, the Trace proposal and NHK/JBA,
because a 2.4 power puts the grey at 18.2 cd/m2. A 2.2 power puts it at 22.3 cd/m2. The file
states the brighter display, and seizurecheck measured the darker one.

How is content measured that states a display gamma of 2.2, and what about 2.8?

## Decision Drivers

* A missed hazard is the worse error. A model that reads middle greys darker than the display
  the viewer has passes flashes that display shows.
* A tag is taken as the file states it (ADR 0075), unless evidence says the stated display does
  not exist.
* One rule set has one photometric model for one kind of content. Measuring on two displays
  needs a second photometry and a second count, which is a larger change than this defect asks
  for.
* The verdicts of files with any other transfer tag must not move.

## Considered Options

* Code 4 gets a 2.2 power, and code 5 stays on the BT.1886 display
* Each code gets the power it states: 2.2 for code 4 and 2.8 for code 5
* Both codes are measured on the stated display and on the BT.1886 display, and either failure
  fails
* Only R'G'B' pictures with code 4 get the 2.2 power
* Both codes stay on the BT.1886 display

## Decision Outcome

Chosen option: "Code 4 gets a 2.2 power, and code 5 stays on the BT.1886 display", because for
each code it measures on the one of the two displays a viewer can have that counts more
transitions, and it needs no second photometry.

Step 1 of [ADR 0015](0015-four-step-procedure-for-interpretations.md) gives two candidates for
each code and does not choose between them: ITU-T H.273 and the PNG specification name the
stated display, and ITU-R BT.1886 and ITU-R BT.1702-3 the display of television. None of the 29
real-footage files carries either code, so steps 2 and 3 have no verdict to count on them. This
record keeps their rule, the stricter value, and takes strictness from the counts of grey pairs
below. Step 4: the limits page and issue 494 show what is left.

What changes:

* The decoder maps code 4 to a transfer function of its own, `Transfer::Gamma22`. Code 5 stays
  SDR video.
* Under ITU-R, WCAG, the Trace proposal and NHK/JBA, such content is measured with
  `L = 200 * V ^ 2.2` cd/m2: white at 200, black at 0, `V` from the code value as for SDR video.
  The 8-bit full-range grey 89 is 19.74 cd/m2 and 90 is 20.23 cd/m2.
* Under Ofcom and ISO 9241-391 it keeps the curve fitted to Ofcom's voltage table. Ofcom's
  Annex 1 says a gamma of 2.2 may be assumed, and its table is the display of these two rule
  sets. Their verdicts do not move.
* A report names the transfer function `bt470m`, FFmpeg's name for code 4, and the curve
  `gamma22`. The verdict lists the interpretation `gamma-2-2-content-on-a-gamma-2-2-display`, or
  `gamma-2-2-content-on-the-ofcom-table` under Ofcom and ISO.

The numbers behind the choice, counted over all 32,640 pairs of 8-bit full-range greys. A pair
counts when its greys are 20 cd/m2 or more apart and the darker one is below 160 cd/m2, the
critical difference of ITU-R and WCAG for SDR content:

| Power | Pairs that count | First grey that counts against black |
| --- | --- | --- |
| 2.2 | 24,557 | 90 |
| 2.4 (BT.1886) | 24,045 | 98 |
| 2.8 | 22,988 | 113 |

* Code 4: the 2.2 power counts 576 pairs that 2.4 does not, every flash between black and the
  greys 90 to 97 among them. The 2.4 power counts 64 pairs that 2.2 does not, all with the
  darker grey at 159 or above.
* Code 5: the 2.4 power counts 1,146 pairs that 2.8 does not, among them every flash between
  black and the greys 98 to 112. The 2.8 power counts 89 pairs that 2.4 does not, all with the
  darker grey at 172 or above.
* The Trace proposal also counts a contrast of 1/17 or more when the darker grey is at 160 cd/m2
  or above, and NHK/JBA names no level for the darker grey. Under them the 576 and the 1,146
  stay. The 64 become 53 under Trace and 51 under NHK/JBA, and the 89 become 73 and 75.

A pair that counts is a transition. Whether a file fails also depends on the area and the rate
of its flashes.

Why code 5 does not get the power it states: the 2.4 power counts more, by 1,146 pairs against
89. ITU-R BT.1886 gives the reference display of television a 2.4 power, and ITU-R BT.1702-3
Annex 2 Table 1 measures SDR television on that display. A viewer that follows the tag shows the
file through a 2.8 power: Chromium does, and so does a PNG viewer that honours a `gAMA` chunk of
1 / 2.8. A 2.8 power would count no transition between black and the grey 105, which the 2.4
display shows at 23.8 cd/m2.

### Consequences

* Good, because a PNG that states gamma 2.2 gets the verdicts of its `sRGB` twin on the case of
  issue 420, and a flash from black counts from the grey 90 on, as on the sRGB curve.
* Good, because the report names the transfer function the file states.
* Bad, because one display is still measured where two exist. A television shows a video
  tagged code 4 through a 2.4 power, and a player that follows the tag, such as Chromium, shows
  a video tagged code 5 through a 2.8 power. Transitions among the 64 and 89 pairs above, fewer
  under Trace and NHK/JBA, are not counted for those viewers.
  [Issue 494](https://github.com/martinfrancois/seizurecheck/issues/494) tracks measuring both,
  and [What a pass does not cover](../what-a-pass-does-not-cover.md) has the row.
* Bad, because a file tagged code 4 counted the transitions among those 64 pairs (53 under
  Trace, 51 under NHK/JBA) before this record and does not count them now, so a flash that
  rests on them can pass.
* Bad, because FFmpeg gives code 4 to every `gAMA` value from 45,356 to 45,554, which state
  exponents from 2.1952 to 2.2048, and seizurecheck measured all of them with 2.2. At the two
  ends of that range, 14 and 2 pairs count at the stated exponent and not at 2.2. Since
  [ADR 0441](0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md)
  each is measured with the exponent it states, and
  `a_gama_value_beside_1_over_2_2_is_measured_with_the_exponent_it_states` in
  `crates/seizurecheck-cli/tests/reports.rs` pins one such pair.
* Neutral, because the report of a file tagged code 5 still names its transfer function
  `bt709`, the name of the SDR video group.

### Confirmation

`a_png_that_states_a_gamma_of_2_2_fails_the_flash_its_srgb_twins_fail`,
`a_stated_gamma_of_2_2_counts_a_flash_from_black_at_the_grey_90_and_ofcom_s_curve_at_86`
and `a_stated_gamma_of_2_2_is_reported_with_its_model_under_each_rule_set` in
`crates/seizurecheck-cli/tests/reports.rs` run the command on PNG files with a `gAMA` chunk.
`gamma_2_2_8_bit_codes_on_both_sides_of_20_and_160_cd_m2` in
`crates/seizurecheck-core/tests/photometry.rs` holds the table entries, and
`crates/seizurecheck-core/tests/photometry_tables.rs` pins the digest of each table.
`every_supported_transfer_tag_is_taken_as_stated` in `crates/seizurecheck-decode/src/colour.rs`
holds both codes, and `a_stated_display_gamma_of_2_2_is_taken_as_stated` in
`crates/seizurecheck-decode/tests/decode/facts.rs` reads a file with code 4.

## Pros and Cons of the Options

### Code 4 gets a 2.2 power, and code 5 stays on the BT.1886 display

Code 4 becomes a transfer function of its own with a pure 2.2 power under the rule sets that
measure SDR video on BT.1886. Code 5 stays in the SDR video group.

* Good, because each code is measured on the display that counts more pairs: 576 against 64 for
  code 4, 1,146 against 89 for code 5.
* Good, because a PNG with a `gAMA` chunk of 1 / 2.2 is measured with 2.2, the nominal exponent
  of its chunk. The stored value 45,455 states 2.19998, which moves none of the 8-bit pairs.
* Bad, because the smaller set of pairs passes on the other display until issue 494 is built.

### Each code gets the power it states: 2.2 for code 4 and 2.8 for code 5

Both codes become transfer functions of their own, measured with the stated power.

* Good, because it reads both tags literally, as ADR 0075 reads every other tag.
* Bad, because a 2.8 power does not count 1,146 pairs that a television shows as a transition.

### Both codes are measured on the stated display and on the BT.1886 display, and either failure fails

A rule set would run two photometric models over such a file and fail when either count breaks
a limit.

* Good, because no pair of either display passes.
* Bad, because the analysis has one model per rule set and content. It needs a second
  photometry, a second set of counts and a report that says which display failed. Issue 494
  holds this work.

### Only R'G'B' pictures with code 4 get the 2.2 power

A PNG with the tag would get the 2.2 power, and Y'CbCr video with the same tag would stay on
BT.1886.

* Good, because no video file changes its verdict.
* Bad, because the same tag would mean two displays by the way the pixels are stored, and a
  video tagged code 4 that a player shows through a 2.2 power would keep passing the 576 pairs.

### Both codes stay on the BT.1886 display

Nothing changes, and the limits page says so.

* Good, because it costs nothing.
* Bad, because the PNG of issue 420 keeps passing a flash its viewers see at 22.3 cd/m2.

## More Information

* ITU-T H.273 V4 (07/2024), 8.2, Table 3 describes code 4 as an assumed display gamma of 2.2 and
  code 5 as one of 2.8.
* Chromium reads code 4 as a 2.2 power and code 5 as a 2.8 power: `GetTransferFunction` in
  `ui/gfx/color_space.cc` takes Skia's `kRec470SystemM` and `kRec470SystemBG`. Read on
  2026-12-07.
* The entries of the new tables and their digests were computed outside the code base with
  60-digit decimal arithmetic. The same script gives the 18 digests the repository pins for
  BT.1886.
* The four animated PNGs of issue 420 (160 by 96, black against the grey 94, 10 frames a second),
  in the order ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA. Before: no chunk and `sRGB` fail all six;
  `gAMA` 45,455, with or without `cHRM`, pass, fail, pass, fail, pass, pass. After: all four
  files fail all six.
* None of the 29 files of the real-footage set states code 4 or 5, so no recorded result moves.
  Of the decoder fixtures with a pinned digest, `colour-chunks-twice.mkv` states code 4. Its
  digest changes because the digest covers the name of the transfer function; its samples do
  not. The fixtures that state code 4 and are refused stay refused.
* FFmpeg gives a `gAMA` value outside its four ranges, such as the 1 / 1.8 of old Macintosh
  files, no transfer tag, and seizurecheck reads such a PNG as sRGB. This record does not change
  that.
* Look at this record again when issue 494 is built.
