---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13, and the coordinator chose the option on 2026-11-15"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A failure says which interpretations it rests on

Narrowed by [ADR 0166](0166-report-sentences-name-an-interpretation-by-its-reading.md): the
sentences under a failure name each interpretation by its applied reading from the table below,
with its identifier in parentheses, and the JSON report gives that reading.

Narrowed by [ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md): the summary no longer says what the lenient readings do to a
failure or a rule set. The HTML and JSON reports still do.

Narrowed by [ADR 0449](0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md): ITU-R
and Ofcom evaluate their leading-edge allowance for either direction, and Ofcom's 9 frames read as
frames of the video ask for both directions.

Narrowed by [ADR 0453](0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md): a
fail whose every failure rests on the stricter side of a point the text is silent on names that
reading next to the verdict, in the summary and in the HTML report.

## Context and Problem Statement

Step 4 of the [four-step procedure](0015-four-step-procedure-for-interpretations.md) asks that a
report says where a verdict rests on an open reading. The lenient reading of an interpretation is
the reading of the text under which the fewest videos fail. Until now no failure said whether it
rests on one: [ADR 0110](0110-the-report-says-where-the-cores-result-is-incomplete.md) left
`rests_on_interpretation` false, because the core listed interpretations per rule set and not per
failure ([issue 34](https://github.com/martinfrancois/seizurecheck/issues/34)).

seizurecheck applies 54 interpretations across its six rule sets. For some, the lenient reading can be
told from what the stages already hold: a run that started only because the pixel's last direction
had expired, the leading edges of a pixel, the kind of a failure. For others it needs a stage to run
a second time with other numbers, which would double its cost. Which lenient readings does
seizurecheck evaluate, how exactly, and what may the report claim about the others?

## Decision Drivers

* The verdict stays the one of the readings seizurecheck applies
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)). The lenient readings add fields
  and change no verdict, failure, count or area.
* The report never claims more than was evaluated. A failure that remains under every evaluated
  reading must not read as one that rests on no interpretation.
* A failure rests on a reading only when that reading alone removes it, computed exactly, never
  estimated.
* At most 5% more time and 10% more memory at 1920 by 1080 with all six rule sets.
* One source in the code for each interpretation's class, and a test that keeps this record and the
  code the same.

## Considered Options

* Evaluate the readings the stages can tell apart, and name the rest
* Run a second stage for every lenient reading
* Name every interpretation a failure relied on, without evaluating

## Decision Outcome

Chosen option: "Evaluate the readings the stages can tell apart, and name the rest", because it
gives an exact answer for eight readings, at a cost within the drivers but on the flashing
pictures, and names the readings it
does not evaluate where a failure remains, so a report claims nothing it did not measure.

Each interpretation has one of four classes, in its constant in
`crates/seizurecheck-core/src/rule_set/interpretation.rs`:

* Evaluated exactly. Each failure says whether it rests on it.
* Applied reading is the lenient one. The record named in the table decided the reading, and the
  other reading would fail more videos.
* Not evaluated: it needs a second run of a stage, which the table names. Option B, a second stage
  behind an option that is off by default, is
  [issue 94](https://github.com/martinfrancois/seizurecheck/issues/94).
* No reading to test: the text leaves no other reading that seizurecheck could measure.

`RuleSet::lenient_of` gives the class of an interpretation under a rule set. It is the
interpretation's own class, but for `four-rule-sets-judge-patterns`: leaving the pattern rule out
is a lenient reading only where the rule's numbers come from outside its text, ITU-R and NHK/JBA.

A failure is a span of frames. A lenient reading removes it when no frame of the span breaks the
limit under that reading. The failure rests on the readings that each remove it alone, and it says
whether the evaluated readings of the interpretations the verdict relied on remove it together.
The rule set says whether every failure is gone under them together: the verdict under the
lenient readings.

The ten evaluated readings and how the stages tell them apart:

* `runs-in-a-half-open-second`: a run that a transition started only because the pixel's last
  direction had expired carries a mark in its ring place. Such a run is always the oldest of any
  counting window that holds it, so the lenient count is the count without it. The mark takes one
  bit of the frame number, so the highest frame number is 2^30 - 1, more than 99 days at 120 frames
  per second. A later frame ends the analysis with no verdict and exit code 2.
* `pacing-follows-from-the-count` and `ofcom-pacing-follows-from-the-count`: a pixel over the count
  passes when the runs of one of its directions are each 334 ms or 360 ms apart inside the counting
  window. The seven runs of its ring answer that on a failing frame, as
  [ADR 0449](0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md) says.
* `nine-frames-are-360-ms`: each counting stage Ofcom reads, one for luminance and one for red
  flashes, keeps per pixel and direction the older run of the newest pair of runs in that
  direction less than 9 frames apart, 8 bytes per pixel from the first transition the stage sees.
  A pixel over the count passes when neither direction has such a pair inside the counting window.
* `red-flash-by-the-iso-definition`: a red flash failure goes, under ITU-R, Ofcom and NHK/JBA.
* `relaxed-duration-from-the-start-of-the-second`: the relaxed tier keeps a second use of the tier
  per combination with the direction reading, dated from the oldest run of a full ring. When no
  use was dated from a full ring, the verdict does not rely on this interpretation, and a failure
  of the tier is gone together only when the direction reading alone removes it.
* `four-rule-sets-judge-patterns`, `pattern-recommendation-is-a-failure`,
  `nhk-jba-pattern-numbers-from-itu-r` and `changing-tiles-count-toward-the-stationary-limit`:
  the pattern rule holds each pattern against its limit under each combination of the two area
  readings, more than half of the frame and the changing tiles apart. Leaving the rule out and a
  breach as a warning remove every pattern failure.

The report says, per failure, in the HTML report and the summary:

* "This failure rests on `<id>` alone: under its lenient reading, seizurecheck would not report it."
  "alone" is said only when one reading by itself removes the failure.
* "No interpretation alone removes this failure, but seizurecheck would not report it under the lenient
  readings it evaluates for it read together: `<ids>`."
* "This failure rests on each of `<ids>` alone: under the lenient reading of any one of them,
  seizurecheck would not report it."
* "This failure remains under every lenient reading seizurecheck evaluates for it: `<ids>`.", or for a
  kind of failure no evaluated reading can decide, "seizurecheck evaluates no lenient reading for this
  kind of failure."

A failure that remains then gets "seizurecheck does not evaluate the lenient readings of `<ids>`, so
the failure can still rest on one of them." That sentence names the interpretations of the rule
set that can decide this kind of failure, that the verdict relied on, and whose lenient reading is
not evaluated, with the decoder's.

Per rule set the video fails: "The video would pass under the lenient readings seizurecheck evaluates
for this rule set." or "The video would still fail under the lenient readings seizurecheck evaluates
for this rule set." Never a bare "would pass".

The JSON report, schema version 2.3, adds `verdict_under_lenient_readings` to a rule set, and
`rests_on`, `removed_under_lenient_readings`, `lenient_readings_evaluated` and
`lenient_readings_not_evaluated` to a failure. `rests_on_interpretation` is true when `rests_on`
names one. Each interpretation gets `lenient_reading`: `evaluated`, `applied`, `not_evaluated` or
`none`. The report refuses a failure that rests on a reading the list does not class as evaluated,
and a verdict under the lenient readings that contradicts the failures.

`motion-counts-as-flashing` is outside the mechanism. Its lenient reading would take motion out of
the count, and seizurecheck can't tell motion from flashing: the two readings measured for that were
not adopted ([ADR 0140](0140-motion-stays-in-the-flash-count.md),
[ADR 0156](0156-a-shift-test-with-a-return-test-is-not-adopted-either.md)). So it has no reading to
test, and a failure keeps the note of
[ADR 0158](0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md) on its
balanced transitions instead.

The decoder's interpretations, which the command adds to a rule set's list, decide which pictures
the analysis reads, so their lenient readings need the file decoded again or read another way: they
are not evaluated,
and every failure that remains names them. `one-of-several-video-streams` has no reading to test,
because another stream is another video.

The new fields change no line the result digests pin, which name their fields one by one, so the
digests and the analysis versions of
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) stay as they are.

### Consequences

* Good, because a reader sees per failure which open reading decides it, and per rule set whether
  the evaluated readings would pass the video.
* Good, because a failure that remains under them names the readings seizurecheck does not evaluate,
  so nobody reads it as resting on no interpretation.
* Bad, because 34 of the readings are not evaluated, among them every reading of the photometry and
  the pattern scan, so a failure can rest on one of them unseen until
  [issue 94](https://github.com/martinfrancois/seizurecheck/issues/94) is done.
* Bad, because the flashing pictures, where every pixel changes at every frame, take 6.4 and 7.2%
  more instructions per frame, over the 5% of the drivers. The coordinating agent, to which
  martinfrancois delegated the choice, accepted this on 2026-11-15: the still, pan and noise
  pictures stay within the drivers, the reading that costs most, Ofcom's nine frames, is the one an
  audit found deciding a failure, and the close pair per direction, 0.8 and 0.6 points of it, is
  what a correct claim costs, since a leading edge can be a rise or a fall.
  [Issue 100](https://github.com/martinfrancois/seizurecheck/issues/100) has a way to save part of it.
* Bad, because a file with more than 2^30 - 1 frames gives no verdict.
* Neutral, because each counting stage Ofcom reads holds 8 bytes more per pixel once it sees a
  transition.

### Confirmation

`the_record_gives_every_interpretation_the_class_the_code_gives_it` in
`crates/seizurecheck-core/tests/rule_set.rs` reads the table below and fails when it and the code
differ, also when an interpretation is missing from the table. The tests in
`crates/seizurecheck-core/tests/flash/lenient_readings.rs` and
`crates/seizurecheck-core/tests/pattern/lenient_readings.rs` give, per evaluated reading, a video that
fails as applied and passes under the reading, one that fails under both, and a pair case where
one exists. `a_failure_under_both_readings_lists_the_readings_not_evaluated` pins the readings a
remaining failure names.

## Pros and Cons of the Options

### Evaluate the readings the stages can tell apart, and name the rest

The stages keep what tells the lenient readings apart where that is cheap, and the report names
the readings it does not evaluate.

* Good, because the answer is exact where it is given.
* Good, because it stays within the cost the drivers allow, but on pictures where every pixel
  changes at every frame.
* Bad, because most readings stay unevaluated.

### Run a second stage for every lenient reading

Every lenient reading runs its stage again with its own numbers.

* Good, because every failure would say what it rests on.
* Bad, because a second photometry, transition detection or pattern check doubles the cost of the
  stage, and some readings change several stages at once.

### Name every interpretation a failure relied on, without evaluating

Each failure lists the interpretations of its kind, with no lenient evaluation.

* Good, because it costs nothing.
* Bad, because it says nothing about which reading decides the failure, which step 4 asks for.

## More Information

The table gives every interpretation, the reading seizurecheck applies, its lenient reading, the
class, the record that decided it and the rule sets it has that class under.
`four-rule-sets-judge-patterns` has a row per class.

| Interpretation | Applied reading | Lenient reading | Class | Source | Rule sets |
| --- | --- | --- | --- | --- | --- |
| `srgb-content-on-a-200-cd-m2-screen` | sRGB curve on a screen with white at 200 cd/m2 | a dimmer screen, such as the 80 cd/m2 of the sRGB standard, which turns the same code values into smaller changes | not evaluated: needs a second photometry | [ADR 0042](0042-photometric-model-per-standard-and-content-type.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `sdr-video-on-a-bt1886-display` | BT.1886 display, white at 200 cd/m2, black at 0 | a dimmer display or a raised black | not evaluated: needs a second photometry | [ADR 0042](0042-photometric-model-per-standard-and-content-type.md) | ITU-R, WCAG, NHK/JBA |
| `sdr-video-is-television-on-a-bt1886-display` | SDR video is SDR television, on the BT.1886 display | none: the sRGB curve, the proposal's other reference, fails more flashes between dark greys and fewer near white | no reading to test | [ADR 0452](0452-trace-names-its-reading-of-sdr-video-as-television.md) | Trace |
| `sdr-video-on-the-ofcom-table` | curve fitted to the voltage table of the Ofcom Guidance Notes | a dimmer display than the table's | not evaluated: needs a second photometry | [ADR 0042](0042-photometric-model-per-standard-and-content-type.md) | Ofcom, ISO |
| `gamma-2-2-content-on-a-gamma-2-2-display` | 2.2 power, white at 200 cd/m2, black at 0 | a dimmer display or a raised black | not evaluated: needs a second photometry | [ADR 0332](0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md) | ITU-R, WCAG, Trace, NHK/JBA |
| `gamma-2-2-content-on-the-ofcom-table` | curve fitted to the voltage table of the Ofcom Guidance Notes | a dimmer display than the table's | not evaluated: needs a second photometry | [ADR 0332](0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md) | Ofcom, ISO |
| `gamma-2-8-content-on-a-gamma-2-8-display` | 2.8 power, white at 200 cd/m2, black at 0 | a dimmer display or a raised black | not evaluated: needs a second photometry | [ADR 0433](0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md) | ITU-R, WCAG, Trace, NHK/JBA |
| `gamma-2-8-content-on-the-ofcom-table` | curve fitted to the voltage table of the Ofcom Guidance Notes | a dimmer display than the table's | not evaluated: needs a second photometry | [ADR 0433](0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md) | Ofcom, ISO |
| `png-gamma-content-on-a-power-of-its-gamma` | power of 1 / gamma, white at 200 cd/m2, black at 0 | a dimmer display or a raised black | not evaluated: needs a second photometry | [ADR 0441](0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `pq-at-its-absolute-luminance` | the luminance the PQ curve codes, with no tone mapping | the content tone mapped to the peak of a real display | not evaluated: needs a second photometry | [ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `hlg-on-a-1000-cd-m2-display` | the BT.2100 reference display with its peak at 1,000 cd/m2 | a dimmer HLG display | not evaluated: needs a second photometry | [ADR 0090](0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `hdr-limits-from-itu-r` | the HDR limits of ITU-R BT.1702-3: from 160 cd/m2 on, a Michelson contrast of more than 1/17 | the limits as the text states them for a screen of 200 cd/m2: no luminance transition and no pair of stripes from a darker state of 160 cd/m2 or more (for stripes the second stage is the pattern check) | not evaluated: needs a second transition detection | [ADR 0333](0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md) | Ofcom, ISO |
| `hdr-limits-of-the-understanding-page` | from 160 cd/m2 on, a Michelson contrast of 1/17 or greater | more than 1/17, as Guideline 1 of ITU-R words it | not evaluated: needs a second transition detection | [ADR 0042](0042-photometric-model-per-standard-and-content-type.md) | WCAG |
| `transition-within-66-ms` | a new high or low that reaches the critical difference within 66 ms of the first frame that shows the change | a shorter time to reach it, which finds fewer transitions | not evaluated: needs a second transition detection | [ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md) | Trace |
| `transitions-within-66-ms-or-between-turning-points` | transitions within 66 ms and transitions between turning points counted apart, the count that breaks the limit deciding | a limit of time for a change, which finds fewer transitions | not evaluated: needs a second transition detection | [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `red-transitions-run-between-turning-points` | independent counts from sampled colour changes, synchronized single-channel excursions and synchronized excursions between turning points of the red share | a shorter time for a sampled colour change to reach the critical difference | not evaluated: needs a second transition detection | [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `scene-change-within-66-ms` | a change that reaches the strength within 66 ms of the first frame that shows it | a shorter time to reach it, which finds fewer scene changes | not evaluated: needs a second transition detection | [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md) | NHK/JBA |
| `an-inversion-counts-however-long-it-takes` | an inversion that undoes the change before it counts however long it takes | an inversion counts only within the 66 ms of a scene change | evaluated exactly | [ADR 0530](0530-an-inversion-counts-however-long-it-takes.md) | NHK/JBA |
| `red-transition-within-66-ms` | independent counts from sampled colour changes, synchronized single-channel excursions and synchronized excursions between turning points of the red share | a shorter time for a sampled colour change to reach the critical difference | not evaluated: needs a second transition detection | [ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md) | WCAG |
| `luminance-extrema-ignore-subcritical-reversals` | turning points are separated by the critical difference, without a duration cutoff | every local reversal starts a new change | not evaluated: needs a second transition detection | [ADR 0235](0235-wcag-luminance-transitions-follow-adjacent-extrema.md) | WCAG |
| `runs-in-a-half-open-second` | a transition in the direction of the last one, a second or more later, starts a run | the last direction never expires: that transition continues the run before | evaluated exactly | [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `pacing-follows-from-the-count` | the allowance applies only when the rises and the falls are both far enough apart | either direction: a pixel whose runs in one direction are each at least 334 ms apart within the counting window passes | evaluated exactly | [ADR 0449](0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md) | ITU-R |
| `ofcom-pacing-follows-from-the-count` | the allowance applies only when the rises and the falls are both far enough apart | either direction: a pixel whose runs in one direction are each at least 360 ms apart within the counting window passes | evaluated exactly | [ADR 0449](0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md) | Ofcom |
| `nine-frames-are-360-ms` | the 9 frames are 360 ms, 9 frames at 25 frames per second | 9 frames of the video: a pixel whose rises and falls are each 9 frames apart passes at any frame rate | evaluated exactly | [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md) | Ofcom |
| `leading-edge-spacing-on-synchronized-red` | the synchronized red sequence exceeds the transition limit in one second | the leading-edge allowance applied to the synchronized red sequence too, which needs a separate count | not evaluated: needs a second count | [ADR 0280](0280-count-synchronized-single-channel-red-excursions.md) | ITU-R, Ofcom |
| `guideline-1-decides-the-bright-image-boundary` | from 160 cd/m2 on, a Michelson contrast of more than 1/17 | the same: the 1/17 or more of the note under Figure 3 finds more | applied reading is the lenient one | [ADR 0052](0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md) | ITU-R |
| `flash-area-is-counted-per-pixel` | the pixels that each saw too many transitions within one second, at any time in it | only pixels that changed at the same time, which needs another count | not evaluated: needs a second count | [ADR 0045](0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `wcag-concurrent-flash-area` | per-pixel counts with a bound on the area of successive bursts | only the area flashing concurrently, including bursts the rectangle bound does not distinguish | not evaluated: needs a second count | [ADR 0282](0282-bound-wcag-area-for-sequential-bursts.md) | WCAG |
| `motion-counts-as-flashing` | motion counts as flashing | outside the mechanism, see below | no reading to test | [ADR 0140](0140-motion-stays-in-the-flash-count.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `a-flash-that-moves-counts` | a flash that moves across the picture counts as one flash | only the count of each pixel decides, wherever the object that flashes goes | evaluated exactly | [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `the-whole-frame-is-analysed` | the whole frame, with no border trimmed for overscan | none: the texts name the screen, and a trimmed border is no reading of them | no reading to test | [ADR 0036](0036-analyse-the-whole-frame.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `fast-flashes-merge` | either the plain count or the count after merging fast flashes can fail | only one count applied | not evaluated: needs a second count | [ADR 0456](0456-iso-counts-short-bursts-and-merges-fast-flashes.md) | ISO |
| `red-flash-by-the-iso-definition` | ISO's red flash definition, within the limits of luminance flashes | no red flash fails: the text has no red limit of its own | evaluated exactly | [ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md) | ITU-R, Ofcom, NHK/JBA |
| `red-on-linear-light-counted-apart` | red share and chromaticity from linear light, red flashes counted apart | red measured another way, or counted together with luminance flashes | not evaluated: needs a second transition detection | [ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `red-share-in-bt709-primaries` | red share read in BT.709 primaries too | red share in the content's own primaries alone, in which fewer colours are saturated reds | evaluated exactly | [ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `red-against-black-counts` | a change between saturated red and black is a red transition | black, which has no chromaticity, gives no red transition | not evaluated: needs a second transition detection | [ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md) | ITU-R, Ofcom, WCAG, ISO, Trace, NHK/JBA |
| `fast-flashes-within-15-ms-merge` | a transition 15 ms or less after the last counted one takes its place | a longer merge interval | not evaluated: needs a second count | [ADR 0047](0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md) | Trace |
| `transitions-pass-a-synchrony-gate` | a transition counts when changes in its direction within 20 ms fill the area in a window | a stricter gate | not evaluated: needs a second window search | [ADR 0046](0046-trace-2024-admits-transitions-through-a-synchrony-gate.md) | Trace |
| `window-scales-with-the-frame` | the window scaled to a display of 1920 by 1080 CSS pixels | a window that covers more of the frame, as on a smaller display | not evaluated: needs a second window search | [ADR 0049](0049-flash-area-windows-scale-with-the-frame.md) | WCAG, Trace |
| `window-scales-with-the-size-shown-at` | the window scaled to the size the page shows the video at | a window that covers more of the frame, as on a page that shows the video smaller | not evaluated: needs a second window search | [ADR 0370](0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md) | WCAG, Trace |
| `ten-degree-field-as-the-known-display-rectangle` | the 10 by 7.5 degree rectangle of technique G176 | a larger window | not evaluated: needs a second window search | [ADR 0367](0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md) | WCAG |
| `ten-degree-field-as-a-square` | a square with the area of a circle of 10 degrees | a larger window | not evaluated: needs a second window search | [ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md) | Trace |
| `ten-degree-field-also-as-tall-as-the-circle` | also a rectangle as high as the 10 degree circle, with its area | the rule set's own window alone | not evaluated: needs a second window search | [ADR 0445](0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md) | WCAG, Trace |
| `flash-windows-from-both-ends-of-a-range` | the windows from the nearest and from the farthest distance | the windows from the farthest distance alone | not evaluated: needs a second window search | [ADR 0590](0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md) | WCAG, Trace |
| `fine-balanced-patterns-do-not-count` | a transition in a fine balanced pattern does not count | the same: counting it would fail more | applied reading is the lenient one | [ADR 0055](0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md) | WCAG |
| `percentages-are-shares-of-the-sdr-peak` | 10 and 20 percent are 20 and 40 cd/m2 | shares of a brighter peak, which give larger differences | not evaluated: needs a second transition detection | [ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) | NHK/JBA |
| `hdr-reading-for-pq-and-hlg-content` | the guideline's HDR reading once one pixel goes above 200 cd/m2 | the same: the SDR reading finds more | applied reading is the lenient one | [ADR 0211](0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md) | NHK/JBA |
| `relaxed-tier-above-three-flashes` | more than 3 flashes pass within the relaxed tier | the same: without the tier more fail | applied reading is the lenient one | [ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) | NHK/JBA |
| `relaxed-duration-from-the-start-of-the-second` | a full ring dates the flashing from the first frame of its second | the flashing begins with the oldest run the ring holds | evaluated exactly | [ADR 0086](0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md) | NHK/JBA |
| `scene-change-on-most-of-the-frame` | 80% of the pixels with a strong transition, counted like one pixel, and every inversion | a larger share of the frame | not evaluated: needs a second transition detection | [ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md) | NHK/JBA |
| `red-has-no-relaxed-tier` | red flashes fail above 3 within one second | the relaxed tier for red flashes too | not evaluated: needs a second count | [ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md) | NHK/JBA |
| `four-rule-sets-judge-patterns` | the pattern rule applies with numbers from outside its text | the rule gives no numbers, so no pattern fails | evaluated exactly | [ADR 0093](0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md) | ITU-R, NHK/JBA |
| `four-rule-sets-judge-patterns` | the pattern rule applies | none: the text states the limits | no reading to test | [ADR 0093](0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md) | Ofcom, ISO |
| `nhk-jba-pattern-numbers-from-itu-r` | ITU-R's 40% and 25% of the frame | most of the screen: more than half of the frame | evaluated exactly | [ADR 0093](0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md) | NHK/JBA |
| `pattern-recommendation-is-a-failure` | a breach of 5.3 is a failure | a breach is a warning, because 5.3 is a recommendation | evaluated exactly | [ADR 0093](0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md) | ISO |
| `stripes-differ-by-the-flash-critical-difference` | stripes differ by the flash critical difference | a larger difference | not evaluated: needs a second pattern check | [ADR 0094](0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `every-edge-needs-the-critical-difference` | every edge reaches the critical difference on its own | stripes of equal luminance as well | not evaluated: needs a second pattern check | [ADR 0094](0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `clearly-discernible-is-difference-and-band` | critical difference and the band | a larger difference or a narrower band | not evaluated: needs a second pattern check | [ADR 0094](0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `pattern-band-0-41-to-18-5-cycles-per-degree` | 0.41 to 18.5 cycles per degree | a narrower band | not evaluated: needs a second pattern check | [ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `pattern-default-viewing-distance` | 3 to 9 picture heights | one distance, which moves stripes out of the band | not evaluated: needs a second pattern check | [ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `pattern-distance-at-a-size-shown-at` | 3,240 to 9,720 CSS pixels | one distance, which moves stripes out of the band | not evaluated: needs a second pattern check | [ADR 0370](0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `pattern-coarse-end-on-a-16-9-screen` | coarse end on a 16:9 screen turned the other way | the coarse end on the picture of the video's own shape | not evaluated: needs a second pattern check | [ADR 0442](0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `pattern-band-over-a-range-of-distances` | every distance of the stated range | one distance, which moves stripes out of the band | not evaluated: needs a second pattern check | [ADR 0590](0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `pattern-band-ends-widened` | band ends widened for the scan angle and the rounding | band ends not widened | not evaluated: needs a second pattern check | [ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `patterns-are-chains-of-edges` | chains of edges of similar spacing | none: the texts give no other measurable definition | no reading to test | [ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `periods-may-differ-by-3-8` | neighbouring periods differ by one sample or 3/8 | a smaller difference | not evaluated: needs a second pattern check | [ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `any-stripes-count` | any stripes count, k stripes on a plain surround are k pairs | only even stripes count | not evaluated: needs a second pattern check | [ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `stripes-continue-on-the-next-line` | 7/10 of the pixels with a chain continue on the next line | a higher share | not evaluated: needs a second pattern check | [ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `a-stripe-the-frame-edge-cuts-counts` | a stripe the frame edge cuts counts | it does not count | not evaluated: needs a second pattern check | [ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `no-kind-of-picture-is-exempt` | fences, blinds, brick and cloth count | none: the texts name no exception | no reading to test | [ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `checkerboards-are-not-counted` | checkerboards are not counted | the same: counting them would fail more | applied reading is the lenient one | [ADR 0097](0097-checkerboards-are-not-counted.md) | ITU-R, Ofcom, NHK/JBA |
| `a-checkerboard-has-crossing-chains` | half the chains along rows and columns, half along both diagonals | a looser test that finds more checkerboards | not evaluated: needs a second pattern check | [ADR 0097](0097-checkerboards-are-not-counted.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `a-pattern-counts-after-half-a-second` | a pattern counts after 0.5 s on screen | a longer time on screen | not evaluated: needs a second pattern check | [ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md) | ITU-R, Ofcom, NHK/JBA |
| `a-short-absence-makes-a-flashing-pattern` | a gap under 0.5 s keeps the time on screen | a gap starts the time on screen again | not evaluated: needs a second pattern check | [ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `pattern-area-is-one-connected-pattern` | each connected pattern on its own | the same: adding them up would fail more | applied reading is the lenient one | [ADR 0099](0099-pattern-area-is-the-pixels-of-one-connected-pattern.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `patterns-are-one-when-tiles-touch` | one pattern where tiles share a side | smaller tiles, which split patterns | not evaluated: needs a second pattern check | [ADR 0099](0099-pattern-area-is-the-pixels-of-one-connected-pattern.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `motion-classes-from-polarity-flips` | tile classes by light-dark flips within 0.5 s | a stricter test for changing tiles | not evaluated: needs a second pattern check | [ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `changing-tiles-count-toward-the-stationary-limit` | changing tiles count toward the stationary limit | they count toward the changing limit alone | evaluated exactly | [ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `an-edge-tile-counts-toward-the-pattern-next-to-it` | a tile that holds a pattern's last lines counts toward the pattern next to it when it passes the coherence test together with one kept tile | only kept tiles count, so a pattern loses its last lines wherever they fall against the tiles | not evaluated: needs a second pattern check | [ADR 0175](0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `a-flip-that-keeps-both-stripe-ends-is-deep` | a flip whose stripe keeps both its ends is deep | a flip is deep by its distance to the nearer end alone, so the end tiles of a reversal can flow | not evaluated: needs a second pattern check | [ADR 0176](0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `an-end-tile-is-judged-with-the-tile-ahead` | a flowing tile is judged with the tile its stripes continue into | each tile by its own flips alone, so the end tiles of an oscillation can flow | not evaluated: needs a second pattern check | [ADR 0177](0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `a-tile-whose-stripes-move-to-and-fro-is-changing` | a tile whose stripes move to and fro is changing | each tile by its own flips alone, so the tiles between the edges of oscillating stripes are stationary | not evaluated: needs a second pattern check | [ADR 0179](0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn` | a tile is changing when the edges of its neighbourhood turn, when its stripes have no end in reach, or when its flips have a side and no edges moved with them | each tile by its flips and its own stripe moves within 0.5 s alone, so a slow or small oscillation is stationary and the flips of noise at soft edges can flow | not evaluated: needs a second pattern check | [ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `bounded-flat-stripe-turns` | bounded stripe turns on both axes count as changing | each pixel keeps the motion class of its tile | evaluated exactly | [ADR 0281](0281-count-observed-turns-of-bounded-flat-stripes.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `held-textured-stripes` | held full-frame stripes count when every dark sample meets the contrast rule | only patterns found by scan chains count | evaluated exactly | [ADR 0283](0283-measure-full-frame-textured-stripes-in-held-pictures.md) | ITU-R, Ofcom, ISO, NHK/JBA |
| `held-dot-rectangle` | verified rows of held dots count inside their measured rectangle | only full-frame lattices qualify for dot-row projection | evaluated exactly | [ADR 0285](0285-measure-rows-inside-a-held-dot-rectangle.md) | ITU-R, Ofcom, ISO, NHK/JBA |

2026-12-07: the ISO row cites 5.3, the number ISO 9241-391:2016 gives the draft's 5.3.1, because
a test compares this table with the code
([ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md)).

The cost is in [`docs/performance.md`](../performance.md#the-lenient-readings): no more
instructions per frame on a still picture, 0.3% more on a pan, and 6.4 to 7.2% more on the
flashing pictures, where every pixel changes at every frame. Each counting stage Ofcom reads holds
8 bytes more per pixel.
