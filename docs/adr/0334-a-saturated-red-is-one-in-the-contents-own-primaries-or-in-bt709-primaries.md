---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A saturated red is one in the content's own primaries or in BT.709 primaries

Narrowed by [ADR 0407](0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md):
a red transition under the BT.709 test alone can rule out the NHK/JBA relaxed tier and
suppress the warning for that use.

Narrowed by [ADR 0448](0448-extended-flashing-counts-red-runs-and-small-areas-over-the-count-limit.md):
the state of the second test has a warning for extended flashing of its own, from red flashes
alone, which joins the warnings of the first state.

## Context and Problem Statement

[ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md) takes the red
share R/(R+G+B) from linear light in the content's own primaries. The share then depends on the
file and not on the light. [Issue 422](https://github.com/martinfrancois/seizurecheck/issues/422)
shows it with two clips of the same light: BT.709 light (1, 0.05, 0.05) against a green, 6.25
flashes a second. Coded in BT.709 primaries the red has a share of 0.9091 and every rule set
fails. Coded in BT.2020 primaries the same light is (0.6460, 0.1156, 0.0656), a share of 0.7809,
and every rule set passed. A grade to a wide-gamut master turned a failing flash into a pass.

The amount of other light a red tolerates before it drops under 0.8 shows the size of the gap.
For the light (1, k, k) of BT.709 primaries, written in each set of primaries, the share reaches
0.8 at:

| Primaries the file is coded in | k at a share of 0.8 |
| --- | --- |
| BT.601, 525 lines | 0.1398 |
| BT.709 | 0.1250 |
| BT.601, 625 lines | 0.1204 |
| Display P3 | 0.0815 |
| BT.2020 | 0.0392 |

In which primaries is the red share read, so that light that fails in a BT.709 file fails in
every file that holds it?

## Decision Drivers

* Light that is a saturated red in a BT.709 file is one in every file that holds it.
* Missing a hazard is the worse error. No colour that is a saturated red today stops being one,
  and no red transition that is counted today stops being counted.
* Every result on content in BT.709 primaries and in 525-line primaries stays as it is, with the
  interpretations it lists.
* WCAG 2.2 defines the share with the R, G and B of its relative luminance, which are linear sRGB
  values, so BT.709 primaries. ISO 9241-391 (2014 draft), Annex C, draws one saturated-red region
  for PAL and HDTV together and another for NTSC. ITU-R BT.1702-3, Ofcom and the NHK/JBA
  guideline give no number and take ISO's definition
  ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)). The Trace Center 2024
  proposal applies the share to normalized linear values and names no primaries. No text defines
  the share for BT.2020 or P3 primaries.
* Exact integer arithmetic.

## Considered Options

* Keep the share of the content's own primaries
* The share in BT.709 primaries for all content
* One red test that either share passes
* Two red tests, each read apart

## Decision Outcome

Chosen option: "Two red tests, each read apart", because it is the only one that reads content
in 625-line, P3 and BT.2020 primaries once as a BT.709 file of the same light is read and once
as it was read before, so nothing that is counted today is lost.

A colour is a saturated red when its red share is 0.8 or more in the content's own primaries or
in BT.709 primaries. These are two red tests. In BT.709 light the second one is `R > 0` and
`R >= 4 * (G + B)`. Written in the content's own light r, g, b it is:

| Primaries | The BT.709 test in the content's own light | The larger region |
| --- | --- | --- |
| BT.709 | r >= 4 g + 4 b | the same |
| BT.601, 525 lines | r >= 4.3380 g + 4.6625 b | own |
| BT.601, 625 lines | r >= 3.9186 g + 3.7861 b | BT.709 |
| Display P3 | r >= 2.7713 g + 2.9850 b | BT.709 |
| Cinema-white P3 | r >= 3.1598 g + 2.8357 b | BT.709 |
| BT.2020 | r >= 2.1140 g + 2.0232 b | BT.709 |

The own test is r >= 4 g + 4 b. Both coefficients of a row lie on one side of 4, so for every
set of primaries one region holds the other. Content in BT.709 and in 525-line primaries has the
own test alone, because the BT.709 test finds no red there that the own test does not find.
What its results find and list does not change, and it runs the stages it ran before. Content in 625-line, P3 and BT.2020 primaries has
both tests, and the flag a caller reads of a pixel is the BT.709 test, which holds every red of
the own test.

The red rule is read under each test apart. A red transition is a change between a colour that
passes a test and a colour that fails the same test, as far apart as the rule set's distance
asks. So under each test a transition has exactly one saturated red, as
[ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md) and
[ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md) have it:

* Every reading of the red rule runs once under each test, with the flags of that test and counts
  of its own: the comparison within 66 ms, the legs of one component
  ([ADR 0280](0280-count-synchronized-single-channel-red-excursions.md)) and the turning points of
  the share (ADR 0291), which follow the share of the test.
* The findings of the two tests are joined as
  [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
  joins the two readings of luminance transitions: a frame fails when it fails under either
  test, and failures of the same limit that overlap or follow each other are one span.
* The transitions of the two tests never go into one count. A run of changes in one direction
  counts once, at its first change, so a transition of the BT.709 test could join a run of the
  own test, date it earlier and move a burst of seven runs out of the second.
* The second test adds red findings alone. Its state judges no luminance flash, has no relaxed
  tier and no warning, and reads no scene change and no pattern, so those are what the own
  test's reading of the content finds.
* A red failure that both tests find is one span with the frames of both. It reports the larger
  of the two flash areas and the rectangle around both. Where the two areas are equal, it names
  the first window in row order. Under the Trace Center 2024 proposal its focus
  ([ADR 0253](0253-trace-focus-shows-the-first-reported-failing-frame.md)) is that of the test
  whose failure begins first and, where both begin at one frame, the focus that holds more
  pixels over the limit, then the first in row order.
* On content with two red tests the count timelines of a result come luminance, red, then scene
  changes, whichever test has the red count.
* These rules for the window, the focus and the order of the counts hold where the two red
  tests join. The two readings of luminance transitions join as before
  ([ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)),
  so no result on content with one red test changes: on equal areas the window is that of the
  failure that begins first and, at one frame, of the first reading, and the counts come in the
  order the readings give them.
* The list of interpretations that each rule set carries gains the entry
  `red-share-in-bt709-primaries` for every content, as it holds every interpretation a rule set
  can rely on. A result lists the entry among the interpretations it relied on only on content
  with two red tests.
* Reading the share in the content's own primaries alone is the lenient reading of the
  interpretation below, and it is evaluated
  ([ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md)): a red failure rests on
  the interpretation when no frame of it fails under the own test.

The light is converted with a 3 by 3 matrix per set of primaries, derived from the
chromaticities of the two sets with exact fractions, in units of 1/65,536, each entry rounded to
the nearest unit. Near a share of 0.8 that rounding moves the share by less than 0.00001, so a colour whose
exact share in BT.709 primaries is that close to 0.8 can lie on the other side of the limit than
in a BT.709 file. The
white stays the content's: cinema-white P3 is not adapted to D65, as for its chromaticity
([ADR 0278](0278-cinema-white-p3-keeps-independent-colour-tags.md)). A component of BT.709 light
is below zero for a colour outside the BT.709 gamut. Every column of every matrix sums to more
than zero, so the sum R + G + B is above zero for any light and the share is defined. The
chromaticity of a colour stays that of its light, from the matrix of the content's own
primaries.

A result on content that has the second test lists the interpretation
`red-share-in-bt709-primaries` beside `red-on-linear-light-counted-apart`, which every result
keeps ([ADR 0069](0069-a-result-names-what-the-red-rule-rests-on.md)).

### Two colours that only the BT.709 test calls red

Two colours that are saturated reds in BT.709 primaries and not in the content's own make no red
transition between them: under each test they lie on the same side. They made none before this
decision either. For the distance of 0.2 that the six rule sets ask, such a pair exists only in
BT.2020 primaries:

| Primaries | Widest pair of reds of the BT.709 test alone | Widest pair of any two saturated reds |
| --- | --- | --- |
| BT.601, 625 lines | 0.1266 | 0.1432 |
| Display P3, cinema-white P3 | 0.1682 | below 0.1998 |
| BT.2020 | 0.2150 | 0.2620 |

In BT.2020 primaries the pair is an orange red on the edge of the gamut towards green and a
purple red on the edge towards blue. At least one of the two lies outside the Display P3 gamut:
the saturated reds of BT.2020 content inside that gamut span less than 0.2. A pair of which one
colour is a red of the own test counts under that test, as it did before.
[What a pass does not cover](../what-a-pass-does-not-cover.md) names the limit.

### Consequences

* Good, because the two clips of issue 422 get the same verdicts through the command, a fail
  for red flashes under every rule set over the same frames. Their colours as generated videos
  fail every rule set for red flashes in the tests.
* Good, because no file whose result fails today passes. The readings of the own test are the ones
  that ran before, on the same flags and the same shares, with the same counts, and the second
  test can only add failures to theirs.
* Good, because what a result on content in BT.709 or 525-line primaries finds and lists does
  not change: its verdicts, failures, warnings, counts and the interpretations it relied on.
  Such content runs the stages it ran before. The rule set that a result carries has one more
  entry in its own list of interpretations, as after every new interpretation.
* Bad, because more content fails. Beside the same red light, a saturated red now holds about
  3.2 times (BT.2020), 1.5 times (Display P3) and 1.04 times (625 lines) the green and blue light
  that the own test allowed, measured on greyish reds with as much green as blue in BT.709 light.
* Bad, because content in 625-line, P3 and BT.2020 primaries costs more: one more flag per pixel
  with nine more multiplications, and every detection stage and count of the red rule a second
  time. On PQ content in BT.2020 primaries under ITU-R, Ofcom, WCAG, ISO 9241-391 (provisional)
  and the Trace Center 2024 proposal together
  that is 8 detection stages for red in place of 4 and, at the start of an analysis, 18 counts
  in place of 9. The time was not measured.
* Bad, because the match with a BT.709 file is not exact. The matrix is rounded, the light of
  each component is rounded to units of 1/65,536 cd/m2, which near black is a large part of it,
  and a wide-gamut file rounds the same light to other code values than a BT.709 file does. So a
  colour that close to a share of 0.8 or to the distance of a rule set, and a colour of a few
  units of light, can count in one file and
  not in the other.
* Bad, because the same light can still be a saturated red in a 525-line file and none in a
  BT.709 file, so the two files can count different runs. That is the region ISO's figure draws
  for NTSC, and it is unchanged.
* Neutral, because two reds of the BT.709 test alone make no transition between them, see above.
* Neutral, because a red failure that both tests find reports the larger of the two flash areas
  and not the area of both together, as the join of ADR 0325 does for luminance flashes.

### Confirmation

Tests hold a red on both sides of a BT.709 share of 0.8 for each matrix, with green and blue
light varied apart, and the 525-line limit on its own share. Through the analysis they hold the
colours of the two clips of the issue as generated videos, a Display P3 and a 625-line red on
both sides of the limit, PQ and HLG reds on both sides of it against black, and a gradual BT.2020
red flash between turning points of the BT.709 share. Four tests hold what the own test keeps:
a red of the own test against a red of the BT.709 test alone on both sides of a distance of 0.2,
a fall from a red of the own test two frames back where the BT.709 test alone sees a rise, a
gradual Display P3 flash whose turning points only the own share finds, and a burst of seven
runs after a red of the BT.709 test alone, on both sides of a second. One test holds the limit
above. Five tests hold what the second test adds and leaves alone: greys in each set of
primaries against the same greys in BT.709 primaries, the order of the count timelines, a Trace
focus and a WCAG window where the two tests find different pixels, and the lenient reading. Two
tests hold what content with one red test keeps: the order of the count timelines of a BT.709
video where the two readings of luminance transitions give them red first, and the window and
focus of the first reading where two readings of luminance transitions tie. The
expected values come from exact fractions and the tables of the transfer functions, computed
outside the code.

## Pros and Cons of the Options

### Keep the share of the content's own primaries

The share comes from the linear light of the file's own red, green and blue, as ADR 0048 decided.

* Good, because nothing changes.
* Bad, because a red flash that fails in a BT.709 file passes as the same light in a P3 or
  BT.2020 file.

### The share in BT.709 primaries for all content

The light of every file is converted to BT.709 primaries first, and the share is taken there.

* Good, because the answer depends on the light alone.
* Bad, because 525-line content loses saturated reds: its own region is the larger one, so
  reds between r >= 4 g + 4 b and r >= 4.3380 g + 4.6625 b would pass where they fail today.

### One red test that either share passes

Each pixel gets one flag, set when either share is 0.8 or more, and the detectors run once on
it with the shares of the larger region.

* Good, because it costs one test per pixel and no further stage.
* Bad, because flashes that fail today pass, which a review of that version found. With one flag
  a red of the own test and a red of the BT.709 test alone lie on the same side, so a change between them, about 0.2620 apart at most
  in BT.2020 primaries, is no transition. Counting changes between two saturated reds by their
  shares does not mend it: on BT.2020 content, four frames of the PQ colour (400, 64, 64), one of
  (400, 64, 355) and one of (400, 343, 64) then give rises only, where today the third colour
  falls from the first.
* Bad, because the turning points follow another share. A gradual Display P3 flash over
  (70, 0, 33), (70, 34, 0) and (35, 27, 0) turns at the first colour by the own share and at the
  second by the BT.709 share, which is too close to the third to count.

### Two red tests, each read apart

The detectors keep the own test as it is and read the BT.709 test beside it.

* Good, because it meets the second and third drivers by construction, and the first up to the
  rounding of the matrix and of the code values that the consequences name.
* Bad, because of the cost on content with two tests and the limit on two reds of the BT.709
  test alone.

## More Information

The matrices follow from the chromaticities of ITU-R BT.709-6, BT.601-7, BT.2020-2, SMPTE
EG 432-1 and RP 431-2. The one for BT.2020 agrees to four decimals with the matrix of ITU-R
BT.2087-0 for the conversion to BT.709.

2026-12-07: the draft's Annex C, cited here, is Annex E of the published ISO 9241-391:2016, with
the same red share of 0.8 and the same regions for NTSC and for PAL and HDTV
([ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md)).
