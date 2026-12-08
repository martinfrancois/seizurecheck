---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois asked for a third attempt on 2026-11-15 and delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# One shift for the whole picture is not adopted either

## Context and Problem Statement

[ADR 0140](0140-motion-stays-in-the-flash-count.md) and
[ADR 0156](0156-a-shift-test-with-a-return-test-is-not-adopted-either.md) keep motion in the flash
count. [Issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) is still open: of the 23
harmless clips with a verdict, 2 fail ITU-R, Ofcom and ISO (provisional) and 7 fail WCAG.
martinfrancois asked for a third attempt and knew that it might change nothing.

The third attempt began with a diagnosis the second did not make: which condition of the second
reading kept the transitions of each false alarm that stayed
([motion, third attempt](../research/motion-third-attempt.md#diagnosis)). For the street pan, the
tracking shot and the camera move past the panels of Tears of Steel it was the hold near a net
change, on boxes for which the second reading found no shift. One shift of the whole frame explains
78% to 94% of their changed pixels. The picture moves 21 to 67 pixels a frame at 1920 by 1080, and
the second reading searched 16.

So a third reading was built behind a switch: one shift per frame for the whole picture, and a
transition is dropped when that shift explains it. Alone, it passes every harmless clip it ran on
under the broadcast rule sets. It also fails all 12 acceptance tests, in 10 of them because every
rule set passes the scene, and it passes the hologram of Tears of Steel under the broadcast rule
sets. Six further tests bring those back. Five were added for one kind of flash each, and one
narrows another so that it keeps less real motion. With four of them the acceptance tests pass
and at least 39 pinned flash tests fail. With all six, 14 pinned flash tests still fail, and the
credits crawl fails again. Does seizurecheck adopt the reading in any of its forms?

## Decision Drivers

* Passing content that flashes is the worse of the two mistakes (ADR 0140).
* Every pinned flash test, the agreement with Trace's lists and the flashing files keep their
  results. This was set before anything was measured.
* The gain on the harmless clips has to be clearly larger than the second attempt's, which was one
  clip under the broadcast rule sets and two under WCAG.
* A number in a reading needs a source or a measurement that fixes it
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* Time, memory and state per frame
  ([ADR 0054](0054-one-pass-core-with-rule-sets-as-data.md)).

## Considered Options

* Keep motion in the count
* Adopt the shift of the whole picture alone
* Adopt it with the four tests that keep every acceptance scene failing
* Adopt it with all six tests

## Decision Outcome

Chosen option: "Keep motion in the count", because no form of the reading keeps every pinned
flash test, and the form that comes closest to keeping them gains less than the second attempt
did.

What the forms change. "Alone" ran on six of the seven harmless clips that fail a rule set today
and on cuts of the film. The other two ran on every harmless clip below 2160p:

| Case | Today | Shift alone | With four tests | With all six |
| --- | --- | --- | --- | --- |
| Harmless clips that fail ITU-R, Ofcom, ISO or NHK/JBA, of 23 with a verdict | 2 | none of 6 | 0 | 1, the credits crawl |
| Harmless clips that fail WCAG | 7 | 1 of 6, the meadow | 4 | 6 |
| Street pan clip, ITU-R / Ofcom / WCAG | 26.9% / 32.1% / 81.3% | pass | pass / pass / 25.1% | pass / pass / 26.9% |
| Credits crawl clip, ITU-R / Ofcom / WCAG | 34.8% / 37.8% / 47.8% | pass | pass | 34.5% / 37.4% / 47.8% |
| Tracking shot of the film at 272 s, ITU-R / Ofcom / WCAG | 60.8% / 63.6% / 97.1% | pass | pass / pass / 44.3% | pass / pass / 53.1% |
| Hologram at 308 s of Tears of Steel, ITU-R / Ofcom | 35.5% / 38.3% | pass | 35.5% / 38.1% | 35.5% / 38.2% |
| LED flash at 1.9 s of the stroboscope file, WCAG | 57.7% | pass | 49.3% | 54.7% |
| Rifle fire at 492 s of Tears of Steel, ITU-R / Ofcom | 72.3% / 76.6% | pass / 26.2% | 52.8% / 61.5% | 56.4% / 63.7% |
| Acceptance tests that fail with the switch on, of 12 | 0 | 12 | 0 | 0 |
| Pinned flash tests that fail with the switch on, of 417 | 0 | not run | at least 39 | 14 |

The two 2160p clips were not run with the reading. They pass ITU-R, Ofcom, ISO and WCAG today, and
the counts take them as passing. The run of the pinned tests with four tests was stopped at 39
failures, once their cause was known.

The 14 are flashes that pass, or pinned results that move. At 1920 by 1080 a reversing
checkerboard with squares of 5 pixels passes ITU-R and WCAG, and two areas that change in opposite
directions in the same frame pass WCAG. On a frame of 8 by 8 pixels two areas that flash out of
step pass ITU-R, Ofcom and ISO. 14 verdicts on Trace's media, which are 1920 by 1080, leave
Trace's lists. [The research page](../research/motion-third-attempt.md#seizurechecks-own-tests) names
all 14.

What the form with all six tests adds:

* Twelve chosen values without a source: six in the search for the shift and six in the tests.
* 6% to 32% more CPU time on four clips at 1920 by 1080 and 49 to 93 MB more memory.
* One second of state per detection stage: the shifts of the last second and, per pixel, the frame
  of its last rise and its last fall.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1
still gives no method. Step 2 measured the reading. Step 3 asks for the strictest value that gets
every video of the reference set right. No form gets the pinned flashes and the harmless clips
right at once, so step 3 picks nothing, and step 4 stays as ADR 0158 left it: a failure whose
transitions balance says so.

### Two sequences that are the same frames

This is the finding that matters most for whoever tries next. The three attempts tested
transitions, boxes and shifts. Each ran into the same pairs: a sequence of frames that a flash
makes and a sequence that a motion makes, which are equal or nearly equal. Where two sequences
are equal frame for frame, no reading that looks only at the frames can part them. The question is
then which side the texts put that sequence on.

| Pair | Flash | Motion | Equal? |
| --- | --- | --- | --- |
| 1 | Lights in `N` groups that are lit in turn | A picture with period `P` along the motion, panned by `P / N` at each change | Exactly, in every pixel of every frame |
| 2 | A light that goes out, a light that comes on | Dark ground that moves over the light, a light that moves into view | Exactly when the light leaves by the edge of the frame or something as dark as the ground covers it. Otherwise only in the pixels that change |
| 3 | An area that lights up next to one that is lit, pair 1 in one pair of frames when a light is wider than a step | A flat lit area whose edge moves on | Exactly when the lit area reaches the edge of the frame. Otherwise only in the pixels that change |
| 4 | Lights lit in turn whose neighbours differ by less than the critical difference | A ramp of brightness, panned by one light | Not equal. They differ by less than the detector counts as a change |
| 5 | A flash between or over a texture that moves | The texture alone | Not equal. The shift explains a share of the flash's transitions by chance: half of them when the texture has two levels |

Pair 1 with `N = 2` is a reversal: a checkerboard panned by one square, a texture that jumps to
the side and back, two areas that change in opposite directions. The picture is back in place
after two changes, which a test can ask. The acceptance tests with two groups pass with such
tests, and the reversing checkerboard with squares of 5 pixels among the pinned tests does not.
With `N` of 3 or more no picture comes back in place. The frames are those of a fence, a railing,
a row of windows or lines of text at an even distance, filmed in a pan. Two areas that flash out
of step, each lit for two frames of four, go through four such phases, and each single change of
theirs is pair 3.

The texts on pair 1. Under the per-pixel reading of
[ADR 0045](0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md) both sides fail alike:
each pixel goes through `f / N` pairs of opposing changes a second, where `f` is the number of
changes a second. No text takes a moving picture out of the flash count. ITU-R BT.1702-3 Annex 3
names motion compensation and gives no method. The pattern rules of Ofcom and ITU-R exempt a
pattern that flows smoothly in one direction, but from the pattern limits only
([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)). The two sides of pair 1 are one
picture on the screen, so they carry one risk, whatever a viewer calls them. Binnie, Findlay and
Wilkins (1985, [PubMed 2408857](https://pubmed.ncbi.nlm.nih.gov/2408857)) found gratings that
reverse the most and gratings that drift the least epileptogenic. That speaks for a line between
`N = 2` and `N` of 3 or more. It is a measurement on gratings and not a rule of any of the six
texts. So pair 1 is not a mistake of the detector that a better test repairs. It is one
sequence, and seizurecheck fails it.

What follows for the harmless clips, by what moves in them:

| Clip or span | What moves | Pair | Within reach of a test on frames? |
| --- | --- | --- | --- |
| Street pan clip, tracking shot of the film, camera move past the panels | The whole picture, 21 to 67 pixels a frame at 1920 by 1080, across house fronts with rows of windows and railings | 1 for the parts that repeat | In part. The shift alone passes them. The test for a repeat along the motion keeps 7% to 19% of their transitions, and WCAG still fails |
| Credits crawl, credits of the film | Lines of text at an even distance | 1 for the lines | Open. They pass with four tests. With six they fail, because the test for the old picture reads whole pixels and the crawl moves 3.75 pixels a frame |
| Dark interior | The whole picture, in a move that slows down | none | Yes. It passes with every form that ran on it |
| Sea waves | The whole picture, across wave crests | 1 for the crests | In part: WCAG 32.8% becomes 26.1% |
| Car park | A hand-held walk past a fence near the camera, with buildings far away | 1 with `N = 2` where the camera swings back | No. No one shift fits both depths, and in 36 of 129 frames the shifts of the last second sum to less than the longest of them |
| Meadow | A wing that beats | none: a small thing that flickers | No. The picture does not move |
| Fade to black | Nothing. The luminance of the frame falls | none | No |

Read by rows: a reading that drops only what no set of fixed lights lit in turn can produce
reaches the dark interior and the parts of the pans and of the waves that do not repeat along the
motion. The parts that repeat are pair 1 and stay in the count, and with them the pans still fail
WCAG. The credits are open until the test for the old picture reads quarter pixels. The car park,
the meadow and the fade are out of reach, because the picture in them does not move as one.

### What a fourth attempt would need

The diagnosis supports two statements and leaves a third open.

1. The search for the motion is not the obstacle. One whole-pixel shift per frame, found on a
   small pyramid, explains the pans of the reference set. A zoom or a turn needs more, and none
   of the false alarms that stay is one.
2. The obstacle is that "a shift explains this transition" is too weak a statement. It is true
   for pairs 1 to 3, and by chance for half the transitions of pair 5. Each test that takes one
   pair back keeps the transitions of real motion that looks the same, and the pinned tests
   found pairs that six tests did not cover. A fourth reading that asks the same question of
   more frames, more shifts or smaller boxes meets the same pairs.
3. Open: whether a test on the whole neighbourhood, the still pixels with the ones that change,
   would part pairs 2 and 3 where they are not equal. All three attempts asked the pixels with a
   transition only. This attempt's test that the old picture is found where the shift took it
   is a step that way. With it and with a repeat that counts only across a change, 36 of the 39
   pinned tests that were seen to fail pass again, and the credits crawl fails again. It was
   built at whole pixels only, and the crawl moves 3.75 pixels a frame.

So a fourth attempt is worth it when one of these is true:

* a text or a published measurement settles pair 1 for `N` of 3 or more, either way. If a
  picture in steady flow is not a flash, lights lit in turn in three or more groups pass by
  that decision, the acceptance tests with three groups change sides, and the tests for a
  repeat, which keep up to a fifth of the transitions of the pans, can go;
* verdicts of Harding FPA, the analyser that broadcasters accept
  ([existing tools](../research/existing-tools.md)), are measured on the acceptance tests and
  on the harmless clips, as ADR 0156 already asked;
* someone builds statement 3 and it keeps all 12 acceptance tests and every pinned flash test.

Without one of them the next reading is a fourth set of numbers, and the pairs stay.

### Consequences

* Good, because seizurecheck passes nothing it fails today, and no number without a source enters
  the analysis.
* Good, because the acceptance tests grow from seven to twelve.
* Good, because the next attempt starts from five named pairs.
* Bad, because [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) stays open with
  the same counts. Credits and fast pans keep failing the broadcast rule sets.
* Bad, because [issue 52](https://github.com/martinfrancois/seizurecheck/issues/52) is not touched.
  The reading never reached the pattern check.

### Confirmation

Five generated tests in `crates/seizurecheck-core/tests/flash/motion_acceptance.rs` pin one scene
for each way in which the shift of the whole picture explained a flash:
`bars_lit_in_turn_whose_brightness_rises_from_bar_to_bar_fail_every_rule_set` (pair 4),
`lights_between_rows_of_a_texture_that_moves_as_they_change_fail_every_rule_set` and
`lights_lit_in_turn_beside_a_pan_fail_every_rule_set` (pair 1 inside real motion),
`stripes_of_lights_that_go_on_and_off_together_fail_every_rule_set` (pair 2) and
`stripes_that_flash_between_a_texture_that_pans_fail_every_rule_set` (pair 5). With the shift
alone switched on in the throwaway build all 12 tests of the file fail. With three of the four
tests, without the one for the same change at the same place, the first two of the five still
fail. With four and with six tests the 12 pass, and other pinned flash tests fail. A reading
that is to pass any of the 12 needs a decision record that supersedes this one, ADR 0156 and
ADR 0140.

## Pros and Cons of the Options

### Keep motion in the count

Every transition the detector finds counts, as ADR 0140 and ADR 0156 decided.

* Good, because nothing that flashes pixel by pixel is missed, and every pinned result stays.
* Bad, because credits and pans keep failing, which ITU-R BT.1702-3 Annex 3 calls spurious
  detection.

### Adopt the shift of the whole picture alone

Per frame and detection stage one shift of up to 96 pixels at 1920 by 1080, to a quarter of a
pixel. A transition is dropped when the transition test, run against the frames of the lookback
each moved by the motion since then, finds none.

* Good, because the street pan, the credits crawl, the dark interior, the car park and the sea
  waves pass every rule set, and so do the tracking shot and the camera move past the panels of
  the film.
* Bad, because all 12 acceptance tests fail with it. Lights lit in turn at every size, new noise
  under the Trace proposal and stripes of lights that go on and off together pass.
* Bad, because the hologram at 308 s passes the broadcast rule sets and the LED flash passes
  WCAG.

### Adopt it with the four tests that keep every acceptance scene failing

The shift alone, and a transition is kept in a tile of 128 pixels where the shift explains
less than 7/8 of the transitions, in a frame whose shifts of the last second sum to less than
the longest of them, where the frame before repeats along the line of the motion, and where the
same change happened at the same place before.

* Good, because the 12 acceptance tests pass and the hologram fails as today.
* Good, because no harmless clip fails a broadcast rule set and four fail WCAG. That is the
  largest gain of the three attempts.
* Bad, because at least 39 pinned flash tests fail with it. A light that goes out counts as
  explained when the shift brings dark ground over it.
* Bad, because the LED flash loses 8 points of WCAG's window and the rifle fire at 492 s of the
  film 20 points of the frame under ITU-R.

### Adopt it with all six tests

The same, and a transition counts as explained only when what the pixel showed before is found
where the shift took it, and a repeat counts only across a change of the picture.

* Good, because 36 of the 39 pinned tests that were seen to fail pass again.
* Good, because every failure of the flashing files at something that was judged a flash from
  frames holds, but for one of 4 pixels under the Trace proposal at a lightning flash. Spans get
  shorter, and the fights of the film lose spans whose cause the real-footage page leaves open.
* Bad, because 14 pinned flash tests still fail, and each is a flash that passes or a pinned
  result that moves.
* Bad, because the credits crawl fails the broadcast rule sets again, so one clip of 23 changes
  under them and one under WCAG. The second attempt changed one and two.
* Bad, because of twelve chosen values without a source and 6% to 32% more time.

## More Information

- [Motion, third attempt](../research/motion-third-attempt.md): the diagnosis, the exact
  definition, each test with what it answers and what it cost, the generated scenes, the footage,
  the 14 pinned tests and the cost.
- The numbers come from a throwaway build that no longer exists, so none of them can be measured
  again: the reading behind a switch on top of `71964b2`. The tests under "Confirmation" hold the
  verdicts of their scenes today.
- ADR 0140 and ADR 0156 stay in force. This record adds a third reading to them and replaces
  neither.
- [Issue 37](https://github.com/martinfrancois/seizurecheck/issues/37),
  [issue 52](https://github.com/martinfrancois/seizurecheck/issues/52) and
  [issue 67](https://github.com/martinfrancois/seizurecheck/issues/67) stay open.
