---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, under martinfrancois's rule of 2026-12-03 that evidence settles whether content fails"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A PNG that states a gamma is measured with that exponent and on the sRGB curve

## Context and Problem Statement

This record narrows
[ADR 0346](0346-a-png-that-states-a-gamma-ffmpeg-names-no-transfer-function-for-gets-no-verdict.md),
which refused a PNG whose `gAMA` value FFmpeg names no transfer function for. It also narrows
[ADR 0332](0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md) and
[ADR 0433](0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md) for a PNG
whose `gAMA` value FFmpeg turns into transfer code 4 or 5.

A `gAMA` chunk holds a gamma times 100,000, and a viewer that follows it raises each sample to the
power 100,000 over that value (PNG specification, Third Edition, 11.3.2.2 and 13.13). FFmpeg 9.0.3
names a transfer function for four narrow ranges of values and hands on every other value without
a tag. ADR 0346 lists what the viewers do: Chromium and Firefox follow the chunk with a `cHRM`
chunk beside it, and both show a lone chunk within 5% of 1 / 2.2 like a picture without colour
chunks. A player built on FFmpeg shows the frames of an unnamed value as untagged R'G'B', and
those of the code-4 and code-5 ranges through the display gamma of the tag. A television shows
every SDR signal through the BT.1886 display.

Two issues show what the old measurement misses.
[Issue 521](https://github.com/martinfrancois/seizurecheck/issues/521): FFmpeg before 6.0 wrote
50,994 with a `cHRM` chunk into every PNG it encoded from HD video, and older Macintosh software
wrote 55,556. Both files got no verdict, though a black and grey 80 flash shows the grey at 20.6
and 24.8 cd/m2 at the stated exponents.
[Issue 505](https://github.com/martinfrancois/seizurecheck/issues/505): every value from 45,356 to
45,554 was measured with a power of exactly 2.2. With 45,554, an exponent of 2.1952, the greys 12
and 90 are 20.09 cd/m2 apart and passed every rule set.

ADR 0346 counted the pairs of 8-bit full-range greys that count as a transition only at the stated
exponent and only on the sRGB curve: neither display alone covers both groups of viewers. Issue
505 counted the same against 2.2 for the ends of the code-4 range.

How is a PNG that states a gamma measured?

## Decision Drivers

* A missed hazard is the worse error. A viewer may follow the chunk or pass over it, and
  seizurecheck cannot know which.
* The report says how each failure was measured, so a reader can reproduce it.
* Files that state no gamma, or whose `sRGB`, `cICP` or `iCCP` chunk comes first, keep their
  verdicts.
* The decoder follows the tag of the frame, as ADR 0346 does, and does not copy FFmpeg's ranges.
* Every table behind a verdict is pinned. A table built from a value the file chooses cannot have
  a digest of its own.

## Considered Options

* Measure with the stated power and on the sRGB curve, with FFmpeg's display gamma and a
  television where its tag names one, and fail when any fails
* Measure with the stated power alone
* Keep no verdict for the values FFmpeg names no transfer function for
* Read a lone chunk within 5% of 1 / 2.2 as sRGB and every other value as its power

## Decision Outcome

Chosen option: "Measure with the stated power and on the sRGB curve, with FFmpeg's display gamma
and a television where its tag names one, and fail when any fails", because it counts every
transition that one of the groups of viewers sees, and the report keeps one result per rule set
that names the display of each failure.

What changes:

* A PNG states a gamma when its `gAMA` chunk before the picture data is not 0, no `iCCP` chunk
  stands there, and the frames carry no transfer tag or the tag FFmpeg derives from the value:
  code 4 or code 5 without a `cICP` chunk. A `cICP` chunk comes before the gamma in the PNG
  specification, so where FFmpeg takes the tag from one, the file is read by it as before.
* The frames of such a file carry the transfer function of the stated gamma, and the photometric
  model `png_gamma` raises each sample to the power 100,000 over the value, with white at 200
  cd/m2 and black at 0. All six rule sets use it, as each uses the sRGB curve for sRGB content.
* The file is measured again on the sRGB curve. Where FFmpeg tags the frames code 4 or 5, it is
  measured with that display gamma and on a television too, as ADR 0433 measures a file tagged so.
  A rule set measures a display once: Ofcom and ISO 9241-391 read code 4, code 5 and a television
  all with Ofcom's curve.
* A rule set fails when any display fails. Each failure names its display in `measured_with`.
  The interpretation `stated-png-gamma-also-as-other-viewers-show-it` has an evaluated lenient
  reading, the stated power alone.
* The report names the model `png_gamma` with the value of the chunk in `stated_gamma`, and the
  HTML report and the summary give the exponent, such as "a power of 1.8, for the gamma 0.55556
  the PNG states". The colour description names the transfer function `png-gamma-0.55556`.
* The table of a stated gamma is built when the file is read. It is built with one IEEE 754
  division and the `libm` power that every other table uses, and a test pins the tables of three
  values. An exponent above about 48 would carry a level above white past the largest light a
  table holds; such an entry is held at that light.
* What stays refused: two `gAMA` chunks, a chunk that is not four bytes long, and colour chunks
  on different sides of the picture data, as ADR 0346 says. The ranges FFmpeg names SMPTE ST 428
  and linear light for stay refused by name, as
  [ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) says.

### Consequences

* Good, because the files of issues 505, 511 and 521 fail, and no PNG that states a gamma passes
  on a display that one group of its viewers does not see.
* Good, because a file that FFmpeg 4 or 5 wrote from HD video, and an older Macintosh file, get a
  verdict again.
* Bad, because a PNG that states a gamma is decoded and measured two or four times. Animated PNG
  files are small, so the extra time stays short.
* Bad, because a lone chunk within 5% of 1 / 2.2 also fails on the stated power, which the
  browsers read above do not show for such a chunk. A player that follows the chunk, or a
  browser with a `cHRM` chunk beside it, does show it.
* Neutral, because the analysis versions go up for all six rule sets and the report schema goes to
  1.2: the curve `png_gamma` and the field `stated_gamma` are new.

### Confirmation

`a_png_that_states_a_gamma_ffmpeg_names_no_transfer_function_for_fails_at_that_exponent` in
`crates/seizurecheck-cli/tests/reports.rs` runs the command on the files of issue 521 and
issue 511. `a_gama_value_beside_1_over_2_2_is_measured_with_the_exponent_it_states` holds issue
505, `a_png_that_states_a_gamma_fails_where_viewers_that_pass_over_it_see_a_flash` a flash only
the sRGB curve counts, and
`a_gama_value_is_measured_unless_ffmpeg_names_an_unsupported_transfer_function_for_it` the ends
of FFmpeg's four ranges. `a_cicp_chunk_that_names_a_display_gamma_takes_the_place_of_the_gamma`
holds a `cICP` chunk before a gamma. `png_gamma_tables_are_pinned` in
`crates/seizurecheck-core/tests/photometry_tables.rs` pins the tables of three stated values.

## Pros and Cons of the Options

### Measure with the stated power and on the sRGB curve, with FFmpeg's display gamma and a television where its tag names one, and fail when any fails

Each display that a group of viewers sees is measured, and the worst counts.

* Good, because no display a viewer may see is left out.
* Good, because it follows the measurement on several displays of ADR 0433.
* Bad, because a PNG gamma takes two to four measurements.
* Bad, because a display the file's own viewers may never see, the sRGB curve beside a `cHRM`
  chunk, can fail it.

### Measure with the stated power alone

The file is measured the way the chunk says.

* Good, because it is one measurement and follows the file.
* Bad, because a player built on FFmpeg shows the frames of an unnamed value as untagged R'G'B',
  and ADR 0346 counted 89 to 200 pairs that count only on the sRGB curve.

### Keep no verdict for the values FFmpeg names no transfer function for

ADR 0346 as it stands.

* Good, because no curve is guessed.
* Bad, because the files that FFmpeg 4 and 5 wrote from HD video get no verdict, and the code-4
  range keeps its 2.2 power, which misses the flash of issue 505.

### Read a lone chunk within 5% of 1 / 2.2 as sRGB and every other value as its power

What the browsers do, as read in ADR 0346.

* Good, because it follows what Chromium and Firefox show.
* Bad, because players that follow the chunk, and FFmpeg's tag for the code-4 range, show another
  picture, and the rule copies a threshold of the browsers that seizurecheck cannot follow when
  they change it.
