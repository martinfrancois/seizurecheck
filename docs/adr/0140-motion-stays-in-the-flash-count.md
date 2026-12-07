---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Motion stays in the flash count until a reading keeps what flashes failing

Narrowed by [ADR 0158](0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md):
a failure for luminance flashes says how many of its transitions balance, and from one eighth on it
names the interpretation `motion-counts-as-flashing`.

## Context and Problem Statement

seizurecheck counts transitions per pixel
([ADR 0045](0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)). An edge that moves
across a pixel changes its luminance by more than the critical difference, the same as a flash
would. So a credits crawl fails ITU-R, Ofcom and ISO (provisional) with 35% to 38% of the frame,
a street pan with 27% to 32%, and six more harmless clips fail WCAG or the Trace proposal
([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37),
[real footage](../reference-set/real-footage.md)). ADR 0045 named this as its open cost. ITU-R
BT.1702-3 Annex 3 lists motion estimation and compensation as steps that "reduce spurious
detection due to panning and object motion" and gives no method.

Several ways to take motion out of the count were measured on the reference footage
([motion prototype](../research/motion-prototype.md)). One went far enough to be built: a test
that drops transitions which balance inside a box, with a join that gives a flashing patch the
pixels that moved with it. It passes every harmless clip under the broadcast rule sets. It also
passes two kinds of generated content that flash. Does seizurecheck adopt it?

## Decision Drivers

* seizurecheck exists to find flashing. Passing content that flashes is the worse of the two
  errors, and failing a pan is the lesser one.
* Every result on Trace's test media must stay as it is.
* Every flash that the frames of the open flashing footage show must still fail.
* The 24 harmless clips should pass ITU-R, Ofcom, ISO and NHK/JBA.
* Integer arithmetic in one pass
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md),
  [ADR 0054](0054-one-pass-core-with-rule-sets-as-data.md)).

## Considered Options

* Keep motion in the count
* Adopt the candidate: the motion test and the join
* Adopt the motion test without the join
* Adopt the candidate with a dense share of 1/2

## Decision Outcome

Chosen option: "Keep motion in the count", because the candidate passes lights that are lit in
turn and coarse noise, which the five rule sets of the command fail today and which no text
exempts. The one measured setting that fails the lights again, a dense share of 1/2, fails a
harmless clip again. The other settings were not run on the lights. By the rule the balance
limit changes nothing, because rises and falls are equal in a box, and every box at least twice
as wide as the squares passes them. The false alarms of
issue 37 stay until a reading passes the acceptance cases below.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md):
step 1 says that motion must not count (ITU-R Annex 3) and gives no method, so the candidates
were measured (step 2). Verdicts change, and step 3 takes the strictest value that still gets
every video of the reference set right. The reference set holds seizurecheck's own test videos, and
the two below are now among them. No measured value of the candidate gets them right together
with the harmless clips, so no value is taken. That leaves step 4: a report has to say when an
open gap affects a verdict. Today a failure that comes from motion carries no such note, and
[issue 72](https://github.com/martinfrancois/seizurecheck/issues/72) tracks it.

### The candidate, exactly

Two steps on the transitions of one frame, after detection and before the rule set's own
admission. With `k` the scale of the frame of
[ADR 0049](0049-flash-area-windows-scale-with-the-frame.md), the box has a side of
`b = max(1, floor(128 * k))` pixels, clipped to the frame, at every position inside the frame.

1. The motion test, for every rule set, on luminance and on red transitions. In one box
   `up` and `down` are the pixels with a rising and a falling transition. The box is dense when
   `4 * (up + down) >= 3 * pixels of the box`, and a dense box keeps both directions. Otherwise
   it keeps rising transitions when `up > down` and `4 * (up - down) > up + down`, and falling
   ones by the same rule. A transition is kept when some box that holds its pixel keeps its
   direction. Every other transition is dropped before runs are built.
2. The join, for ITU-R, Ofcom, ISO, NHK/JBA and WCAG, on luminance transitions. A box is a
   rising patch when `2 * (up - down) >= pixels of the box` on the kept transitions, and a
   falling patch by the same rule. A pixel without a kept transition whose luminance rose since
   the frame before gets a rising transition when a rising patch holds it, and the same for
   falling.

The three numbers of the motion test are the box side 128, the balance limit 1/4 and the dense
share 3/4. The join has a share of 1/2. Scene changes under NHK/JBA read the transitions as
detected. Nothing is kept between frames.

### What the candidate wins

Whole files, largest flash area. "Before" is seizurecheck as it is.

| Case | Before | Candidate |
| --- | --- | --- |
| Harmless clips that fail ITU-R, Ofcom, ISO, of 23 with a verdict | 2 | 0 |
| Harmless clips that fail NHK/JBA | 2 | 0 |
| Harmless clips that fail WCAG | 7 | 4 |
| Largest area of a harmless clip under Ofcom | 37.8% | 11.9% |
| Hologram at 308 s of Tears of Steel, a flash, ITU-R / Ofcom | 32.7% / 35.5% | 51.2% / 52.4% |
| LED flash at 0.9 s of the stroboscope file, WCAG | 31.2% | 48.2% |
| Trace's sets: broadcast, WCAG, Trace proposal | 137 of 138, 48 of 52, 172 of 176 | the same |

No verdict, failure, warning or area on Trace's media changes. Every span of the lightning, the
stroboscope and the night-vision files that fails before overlaps a span that fails under the
candidate, and so does every span of the film whose frames show a flash and nothing else. One
span at 496 s, where thin beams cross a fight under a moving camera, stops failing ITU-R and
still fails Ofcom and ISO.

### What the candidate loses

* Lights in two groups that are lit in turn pass. Generated squares on a dark ground, half
  of them lit at a time, 7.5 flashes a second, over 50% of the frame. The five rule sets of
  the command fail them with 50% before. The candidate passes them under all five with 0% while the squares are
  up to half as wide as the box (64 pixels at 1920 x 1080), and fails them from three quarters
  of the box. In every box as many pixels rise as fall and half of them change, which is what
  the test takes for motion. Each lit pixel flashes, and no text exempts this.
* Coarse noise passes. New noise in every frame in blocks of 4 and 8 pixels at 1920 x 1080
  (measured as 2 and 4 pixels at 960 x 540) fails the five rule sets before and passes all
  five under the candidate. Blocks of 16
  pixels and more still fail. The texts cover fine noise only: ITU-R Annex 3 has a step to
  "reduce spurious detection due to noise and fine patterns", and WCAG's exemption for fine
  balanced patterns ends at 0.1 degree, 3.41 pixels at this size.
* One pair of frames cannot tell these from motion. A texture that moves by one element a
  frame and a texture whose elements swap in place give the same two pictures.
* A false alarm stays. The fastest part of a tracking shot in the film still fails the
  broadcast rule sets with 37.3% and 39.3% (60.3% and 63.1% before), and four harmless clips
  still fail WCAG and four the Trace proposal: fast motion of things larger than the box leaves
  one direction in the box. Two settings pass the tracking shot on its excerpt and lose no
  measured flash. A balance limit of 3/8 passes it under Ofcom by 0.2 points and leaves a real
  flash 1.1 points over WCAG's limit, where 1/4 leaves it 16.8 points over. A box of 192 pixels
  with the join in a box of 64 pixels at 5/8 passes it by 4.3 points and leaves that flash 2.8
  points over. Both pass noise in blocks twice as coarse again.
* Margins under 2.3 points prove nothing. Candidates were compared on excerpts, and an
  excerpt differs from its whole file by up to 2.3 points of area, because a pixel's last
  transition before the excerpt decides whether its next one is an opposing change.
* Thin margins at the candidate's values. Two spans of the film that fail ITU-R before pass it
  with 24.6% and 24.9% and still fail Ofcom with 30.2% and 29.0%. One harmless clip fails WCAG
  with 25.6% of the window.
* The join adds area that no text supports. A pixel that brightens by less than the critical
  difference inside a flashing patch counts. Lightning goes from 78.6% to 88.4% under ITU-R,
  and muzzle flashes in night vision from 8.8% to 19.4% under Ofcom. Motion that the test
  leaves in gains area too: one whip of the camera in the film fails WCAG with 36.8% of the
  window where it passed before.

### Acceptance cases for a later reading

A reading that takes motion out of the count keeps these failing, under every rule set, the
NHK/JBA guideline among them:

1. lights in two groups that are lit in turn, with squares of 16, 32 and 64 pixels at 1920 x
   1080;
2. new noise in every frame in blocks of 4 and 8 pixels at 1920 x 1080, unless a published
   source exempts noise that coarse (step 1).

It also keeps what the candidate wins, and states its margins against the 2.3 points above.
[Issue 67](https://github.com/martinfrancois/seizurecheck/issues/67) holds the cases.

### Consequences

* Good, because seizurecheck passes nothing it fails today. No verdict changes.
* Good, because the measurements are kept: the research page has every candidate, every value
  that lost and the generated scenes, so a second design starts from them.
* Bad, because issue 37 stays open. Two of 23 harmless clips fail the broadcast rule sets, seven
  fail WCAG and four the Trace proposal, and none of them flashes.
* Bad, because a flash on moving content stays undercounted per pixel. The hologram fails by
  7.7 points with the transitions of motion in its count and by 2.3 points without them.

### Confirmation

Two generated tests assert that each of the six rule sets fails the acceptance cases for
luminance flashes, so that a failure of the pattern check or for scene changes cannot stand in:
`lights_in_two_groups_that_are_lit_in_turn_fail_every_rule_set` and
`new_noise_in_blocks_of_4_and_8_pixels_fails_every_rule_set`, in
`crates/seizurecheck-core/tests/flash/motion_acceptance.rs`. On the candidate's branch both fail at
their first case, squares of 16 pixels and blocks of 4 pixels at 1920 x 1080, where all six
rule sets pass. A reading that is to pass either needs a decision record that supersedes this
one.

## Pros and Cons of the Options

### Keep motion in the count

Every transition the detector finds counts, as before.

* Good, because it is the reading by the letter of ITU-R's and Ofcom's "a pair of opposing
  changes", and it misses
  nothing that flashes pixel by pixel.
* Bad, because it fails scrolling credits and pans, which ITU-R Annex 3 calls spurious
  detection.

### Adopt the candidate: the motion test and the join

Both steps as defined above, with the numbers 128, 1/4, 3/4 and 1/2.

* Good, because every harmless clip with a verdict passes ITU-R, Ofcom, ISO and NHK/JBA, and
  nothing on Trace's media changes.
* Good, because it keeps nothing between frames and costs one byte per pixel per stage.
* Bad, because lights lit in turn and noise in blocks of 4 and 8 pixels pass every rule set.

### Adopt the motion test without the join

Step 1 alone.

* Good, because it adds no area that the texts do not name.
* Bad, because it has the same two misses, and it loses a flash besides: the LED flash at 0.9 s
  drops to 18.0% of WCAG's window and passes, and the hologram keeps 27.3% and 29.7%, 2.3
  points over the limit.

### Adopt the candidate with a dense share of 1/2

A box keeps both directions as soon as half of its pixels change.

* Good, because the lights of the generated scenes fail again with 50%: half of every box
  changes.
* Bad, because a pan across fine texture changes half of a box too. The tracking shot has
  56.3% and 59.2% again, and the harmless car park clip fails WCAG with 56.0% of the window.
* Bad, because lights that cover less than half of a box would still balance and pass. That
  follows from the rule and was not measured.

## More Information

- [Motion prototype](../research/motion-prototype.md): the method, the candidates, the
  neighbours of every number, the footage span by span and the generated scenes.
- The numbers above come from a throwaway build with the candidate behind switches (branch
  `scratch/motion-proto`, commit `9c18ec9`). The candidate is also implemented in
  `seizurecheck-core` on the branch `feat/motion` (commit `39f8152`). Neither is merged, and once a
  branch is deleted its figures can't be measured again. The two tests under "Confirmation" hold
  what the decision rests on today.
- One direction that was not tried: inside a box that is balanced, test whether a shift of
  bounded size explains the change. A pan does, and lights lit in turn and new noise do not.
  ADR 0156 tried it later, and ADR 0178 one shift for the whole picture; neither was adopted.
- [Issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) stays open.
