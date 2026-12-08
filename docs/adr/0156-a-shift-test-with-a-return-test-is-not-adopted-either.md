---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A shift test with a return test is not adopted either

## Context and Problem Statement

[ADR 0140](0140-motion-stays-in-the-flash-count.md) keeps motion in the flash count, because the
first candidate passed lights that are lit in turn and coarse noise. It named one direction that
was not tried: inside a box that balances, test whether a shift of bounded size explains the
change. [Issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) is still open: 2 of 23
harmless clips fail ITU-R, Ofcom and ISO (provisional), 7 fail WCAG and 4 the Trace proposal.

That direction was built and measured
([motion, second attempt](../research/motion-second-attempt.md)). A shift test alone passes
lights lit in turn with small squares, lights in three groups, reversing checkerboards and
textures that shake. With three more conditions it keeps failing what fails today for a flash:
the two acceptance cases of ADR 0140, the generated scenes, Trace's test media, the rebuilds of
documented broadcasts and the five flashing files. Does seizurecheck adopt it?

## Decision Drivers

* Passing content that flashes is the worse of the two mistakes (ADR 0140).
* A number in a reading needs a source or a measurement that fixes it
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md)).
* The harmless clips should pass, above all under the broadcast rule sets.
* Time, memory and state per frame
  ([ADR 0054](0054-one-pass-core-with-rule-sets-as-data.md)).

## Considered Options

* Keep motion in the count
* Adopt the reading with its four conditions
* Adopt the shift test without the return test
* Adopt the reading with a shorter history or a hold on the own box only

## Decision Outcome

Chosen option: "Keep motion in the count", because the reading changes too little for what it
adds, and what it adds are places where flashing content could pass.

What it changes, whole files:

| Case | Today | With the reading |
| --- | --- | --- |
| Harmless clips that fail ITU-R, Ofcom, ISO, of 23 with a verdict | 2 | 1 |
| Harmless clips that fail NHK/JBA, of 21: the two 2160p clips were not run | 2 | 1 |
| Harmless clips that fail WCAG | 7 | 5 |
| Harmless clips that fail the Trace proposal | 4 | 4 |
| Credits crawl clip, ITU-R / Ofcom / WCAG | 34.8% / 37.8% / 47.8% | 7.9% / 10.9% / 20.2% |
| Street pan clip, ITU-R / Ofcom / WCAG | 26.6% / 31.9% / 81.0% | 26.6% / 31.9% / 80.2% |
| The credits of the whole film under WCAG | fail, 56.2% | fail in five stretches, up to 44.4% |
| Hologram at 308 s of Tears of Steel, ITU-R / Ofcom | 32.7% / 35.5% | 32.6% / 35.5% |
| LED flash at 0.9 s of the stroboscope file, WCAG | 31.2% | 31.3% |
| Trace's sets: broadcast, WCAG, Trace proposal | 137 of 138, 48 of 52, 172 of 176 | the same |

One clip stops failing the broadcast rule sets, the credits crawl, and one more stops failing
WCAG, the sea waves. The street pan, four WCAG failures and all four failures under the Trace
proposal stay, and the credits of the whole film still fail WCAG in parts. Four short spans of
the film that fail WCAG today with 25.4% to 28.8% of the window pass with the reading (at 160.3,
452.2, 571.6 and 713.3 s). They were not judged from frames, so whether they are motion is open.

What it adds:

* Four conditions with eleven chosen values: a box of 128 pixels, a search radius of 16, a balance
  limit of 1/4, a dense share of 3/4, an explained share of 7/8, a returned share of 3/4, a net
  change of 1/8 that holds a box and its neighbours, one second for the hold and the history, a step
  of a quarter of a pixel, a quarter of the range of four pixels, and a sample of 256 transitions.
  No text gives any of them. The net change of 1/8 and the neighbours rest on two clips: 1/16 leaves
  the crawl failing WCAG with 32.5%, and without the neighbours, measured at 1/16, the LED flash at
  0.9 s loses a third of its span and a point of area.
* Each condition is a rule under which transitions are dropped. The generated scenes that
  attack them all fail, and whoever chose the values also made the scenes. The first
  candidate looked sound on real footage until two generated scenes sank it.
* 12% to 42% more CPU time on three clips at 1920 x 1080 and three times the time on a
  fourth, about 600 MB more memory at that size in the prototype, and one second of state per
  detection stage where the analysis keeps 66 ms today.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1
still gives no method. Step 2 measured the reading. Step 3 asks for the strictest value that gets
every video of the reference set right, and no measured value gets the harmless clips right: one
more passes, and the pan stays. So step 3 picks no value, and ADR 0015 says of that case that "where
evidence runs out it leans strict". That leaves step 4 as in ADR 0140: the report has to say when a
failure looks like motion ([issue 72](https://github.com/martinfrancois/seizurecheck/issues/72)).

### What a third attempt would need

The false alarms that stay fall into four classes
([the counters](../research/motion-second-attempt.md#the-harmless-clips)).

1. Motion beside or soon after a change of luminance: a cut, a fade, a person who walks
   through. A flash on moving content is undercounted per pixel, so any reading has to leave
   motion alone near a net change, or it loses the hologram. A rule that counts such a flash in
   full would have to come first, and it needs a text. No test on a pair of frames separates
   this class from flashing: a net change in a box is what a flash is.
2. Motion that no single shift explains: several motions in one box, blur that changes with
   the speed, things that turn or change shape. A richer model of motion explains more of it
   and more of what flashes: a field of shifts explains lights lit in turn at any size.
3. Motion across a picture that repeats: lines of text, windows, railings, waves. An earlier
   picture comes back, which is also the only thing found that tells lights lit in turn from a
   pan.
4. Fast motion of things larger than a box, the class of the first candidate.

No test on one pair of frames separates classes 2 to 4 from flashing either: ADR 0140 showed it
for a pan against content that swaps places, and this attempt needed a second of frames to fail
such content again.

Where each failure that stays belongs, by the share of its boxes in each class:

| Failure that stays | Rule sets | Classes |
| --- | --- | --- |
| Street pan clip | ITU-R, Ofcom, ISO, NHK/JBA, WCAG, Trace | 2 (no shift explains 58% of the boxes the hold leaves), 3 (rows of windows, railings), 1 (28% held) |
| Tracking shot in Tears of Steel | ITU-R, Ofcom, ISO, WCAG, Trace | 4, as in the [first attempt](../research/motion-prototype.md#the-tracking-shot-and-what-passing-it-costs): its spans are identical with the reading, and its boxes were not counted |
| Credits of the whole film | WCAG | 3 (lines of text at an even distance) |
| Meadow | WCAG, Trace | 1 (58% held), 3 (a wing that beats) |
| Fade to black | WCAG, Trace | 1 (85% held) |
| Car park | WCAG | 1 (88% held) |
| Dark interior | WCAG | 1 (49% held), 2 (no shift explains 55% of the boxes the hold leaves) |
| Forest | Trace | 3 (a branch that swings), 1 (38% held) |

So a third attempt is worth it when one of these is true:

* a published method or a published number exists for telling motion from flashing (step 1);
* verdicts of Harding FPA, the analyser that broadcasters accept
  ([existing tools](../research/existing-tools.md)), are measured on the acceptance cases and on
  the harmless clips. If it passes lights lit in turn at some size, the acceptance cases change,
  and a size has a source;
* a text supports counting a flash on moving content in full, which removes the need for the
  hold.

Without one of them, the next reading would be a third set of numbers that the reference set
cannot fix.

### Consequences

* Good, because seizurecheck passes nothing it fails today, and no number without a source enters
  the analysis.
* Good, because the acceptance cases grow from two tests to seven, and the research page lists
  six more scenes with what each attacks.
* Bad, because [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) stays open with
  the same counts as in ADR 0140. Scrolling credits, which
  most programmes have, keep failing the broadcast rule sets.
* Bad, because the user learns that a failure may be motion only from a note in the report,
  once [issue 72](https://github.com/martinfrancois/seizurecheck/issues/72) is done, and has to look
  at the still frames.

### Confirmation

Five generated tests in `crates/seizurecheck-core/tests/flash/motion_acceptance.rs` pin the scenes
that a shift test passes unless it also tests for a return:
`small_lights_that_are_lit_in_turn_fail_every_rule_set`,
`lights_in_three_groups_that_are_lit_in_turn_fail_all_but_the_trace_proposal`,
`lights_that_are_lit_in_turn_with_a_pause_fail_every_rule_set`,
`lights_that_are_lit_in_turn_while_they_drift_fail` and
`a_texture_that_jumps_to_the_side_and_back_fails_every_rule_set`. With the shift test alone
switched on in the throwaway build all five fail, each at its first case, where all six rule
sets pass the scene.
A reading that is to pass any of them needs a decision record that supersedes this one and ADR
0140.

## Pros and Cons of the Options

### Keep motion in the count

Every transition the detector finds counts, as ADR 0140 decided.

* Good, because nothing that flashes pixel by pixel is missed, and the analysis keeps no number
  without a source.
* Bad, because credits and pans keep failing, which ITU-R BT.1702-3 Annex 3 calls spurious
  detection.

### Adopt the reading with its four conditions

A box of 128 pixels drops the transitions that a shift of the frame before explains, when no
net change happened in it or next to it within a second, its rises and falls balance, and no
frame of the last second shows its picture again within one shift. The research page
has the exact definition.

* Good, because every flash that was judged from frames keeps failing, with margins of 6.3 and
  7.6 points on the two thinnest, and no result on Trace's media moves.
* Good, because the credits crawl passes every rule set.
* Bad, because it changes one clip of 23 under the broadcast rule sets and two under WCAG.
* Bad, because four short spans of the film that fail WCAG today pass, and nobody judged from
  frames whether they are motion.
* Bad, because of its eleven chosen values none has a source and two rest on two clips.
* Bad, because of its cost in time, memory and state.

### Adopt the shift test without the return test

The same without the fourth condition.

* Good, because pans across pictures that repeat would lose fewer transitions to the return
  test. This option ran on the generated scenes only, so no number on footage stands for it.
* Bad, because lights lit in turn with squares up to 16 pixels at 1920 x 1080, lights in three
  groups, a reversing checkerboard of 4 and 16 pixels and a texture that shakes pass every rule
  set.

### Adopt the reading with a shorter history or a hold on the own box only

A history of 1/3 s in place of one second, or a hold that does not reach the neighbours.

* Good, because the crawl has more room: 4.2%, 6.4% and 11.6% with a history of 1/3 s against
  7.9%, 10.9% and 20.2%.
* Bad, because no measurement fixes the history: every generated scene has the same verdicts with
  both, and content whose picture comes back after more than 1/3 s was not generated.
* Bad, because with a hold on the own box the LED flash at 0.9 s keeps 30.2% of WCAG's window
  on 0.43 s where it has 31.2% on 0.67 s today.

## More Information

- [Motion, second attempt](../research/motion-second-attempt.md): the exact definition, every
  variant, the generated scenes, the footage and the cost.
- The numbers come from two throwaway builds that no longer exist, so none of them can be
  measured again: the reading behind a switch on top of `56331e0` and on top of `e7929cb`. The
  tests under "Confirmation" hold the verdicts of their scenes today.
- [Issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) stays open.
