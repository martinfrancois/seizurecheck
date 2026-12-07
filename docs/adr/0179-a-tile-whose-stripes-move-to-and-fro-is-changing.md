---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A tile whose stripes move to and fro is changing

## Context and Problem Statement

[Issue 102](https://github.com/martinfrancois/seizurecheck/issues/102) found that an oscillating
pattern of coarse stripes between 25% and 40% of the frame passes. The motion stage sorts each
tile by the flips of its pixels
([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)), and a pixel flips only when an
edge of its stripe passes it. Stripes 60 pixels wide that move to and fro by up to 5 pixels
cross only the tiles at their edges. The tiles between see no flip and are stationary, so the
pattern is stationary, under 40%, and passes. The texts give a pattern that oscillates the 25%
limit (Ofcom Annex 1, paragraph 5.1; ITU-R BT.1702-3, Attachment 1 to Annex 1; ISO 9241-391,
5.3.1).

The same reaches fine stripes when they move by little. Stripes with a period of 20 pixels that
move by 1 pixel flip 6 of the 16 pixels of a tile that holds one edge per line within 0.5 s,
fewer than half, so up to a fifth of the pattern was left out of the changing area.

A still pattern under camera noise and compression has edges that move by a pixel here and there,
and a slow drift moves every edge one way. Neither is an oscillation. How is a tile sorted whose
stripes move but whose pixels mostly keep their polarity?

## Decision Drivers

* An oscillating pattern over 25% fails whatever the width of its stripes and the amplitude of
  its motion, down to the least movement the detector can see.
* A still pattern stays stationary under realistic camera noise and compression, and a drift
  stays as it was: the drift tests of the synthetic set, `rings-flowing-out`, slow drifts and a
  drift that speeds up.
* Where the class cannot be told, the stricter reading, changing
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md), step 2).
* As few new numbers as possible, and the result does not depend on the order of the tiles or
  the number of threads
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).

## Considered Options

* Count the moves of a stripe whose ends both moved the same way, unless its stripes change width
  as often
* Count the moves of a stripe whose ends both moved the same way
* Count every move of an end of a stripe
* Count a move only when the pixels of a tile move together in the same frame
* A stationary tile is changing when the ends of its stripes lie in changing tiles
* A smaller share of pixels that must flip

## Decision Outcome

Chosen option: "Count the moves of a stripe whose ends both moved the same way, unless its
stripes change width as often", because it is the only option measured that closes the hole down
to the least movement the detector sees and leaves still patterns under noise exactly as they
were.

The rule. The frame map gives each pattern pixel the distance to the start and to the end of
its stripe along the scan line. For a pixel that keeps its polarity and primary direction from
one frame to the next, the change of those distances says how far the start and the end of its
stripe moved. The pixel adds them up until both are non-zero:

* both moved the same way: the stripe moved, and the pixel counts one stripe move with the side
  a flip of that move would have, back when the stripe moved forward;
* they moved opposite ways: the stripe changed width, and the pixel counts that;
* only one moved, and the sample past the other end is outside the frame or no pattern pixel:
  that end is the end of the pattern, and the stripe moved.

The sums go back to 0 after each of these, and when the pixel flips, changes direction or leaves
the pattern. They have no time limit of their own, unlike the last direction of a pixel in
[ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md): a move of one end
and a later move of the other make one stripe move. Noise moves each end on its own, so a
late pair is as likely a change of width as a move, and the third condition below holds it
back as it holds back an early one. A time limit would be one more number. A tile is changing when,
over the window of 0.5 s,

* its flips and stripe moves together are at least half of its pattern pixels, the share a tile
  must flip to move ([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)),
* the flips and stripe moves with a side in the direction with the most of them go against that
  direction by more than a quarter, the share a flowing tile's flips may not pass, and
* its stripes changed width at most a quarter as often as they moved, the same share.

A stripe move never makes a tile flow. A tile that is stationary or flowing by its flips is
changing when the rule holds.

Why it tells the cases apart. Every pixel of a stripe sees both its ends move, so a tile between
the edges of oscillating stripes counts as many moves as it has pattern pixels at every turn, in
both directions. A drift moves every stripe one way, so its moves go with its flips and the rule
reads nothing against them; a slow drift stays stationary. Noise and compression move one end of
a stripe at a time, each end on its own: two such moves are as likely to go opposite ways as the
same way, so noise changes the width of stripes about as often as it moves them, and the third
condition holds back a tile whose moves come from noise. A tile at the end of a pattern where a
rectangle cuts a stripe narrower than the next one is flowing by its flips when the pattern
oscillates, because the edge between the two flips pixels with a side only when the wider stripe
gives way. Its stripe moves show both ways, so the rule reads flowing tiles too.

The floor. A stripe moves when its ends move by a sample along the scan line it was found on.
Upright and level stripes are found along rows and columns, a step of one pixel: an oscillation by
half a pixel each way moves every edge by one pixel at each turn. Stripes at 45 degrees are found
along a diagonal, a step of 1.41 pixels, and need 0.71 pixels each way. An oscillation below that
moves the ends of some lines and leaves others where they are. Stripes whose ends never move are a
still pattern by any reading, and the tests of the floor sit on it. The floor holds when the two
moves of a turn fall within 0.5 s: with a cycle of 2 to 10 frames at 30 frames per second. With a
cycle of 28 or 30 frames, upright stripes moving by 1 pixel each way were changing, and upright
stripes moving by 0.71 pixels and stripes at 45 degrees moving by 1 pixel were not; a zoom of coarse
stripes with that cycle can miss it too, see What is left.

Measured worst case, before and after. Black and white stripes in all four orientations over 75%
x 67% of the frame on grey, at 4 to 15 offsets against the tiles on each side, with periods from
the finest in the band to the coarsest, up to 120 pixels at 3840 x 2160, amplitudes from 0.5
pixels to half a period, and cycles of 2, 4 and 10 frames at 30 frames per second. The loss is
the largest share of the frame that the stationary limit counts in the oscillating video and its
changing area leaves out:

| Frame | Periods | Before | After, from the floor | After, 45 degrees below the floor |
| --- | --- | --- | --- | --- |
| 640 x 360 | 4 to 50 pixels | 52.2%, the whole pattern | 0.0035%, 8 pixels | 0.0069% |
| 1920 x 1080 | 4 to 144 pixels | 51.3%, the whole pattern | 0 | 15.8% |
| 3840 x 2160 | 8 to 120 pixels | 50.8%, the whole pattern | 0 | 19.7% |

The other side. Still stripes with soft edges, a ramp of 2 to 4 pixels between the light of code
value 120 and the dark of 60, on a grey of 128 over half of a 1920 x 1080 frame, with noise of a
standard deviation of 2 to 8 code values, new in every frame and pixel: at a strength of 2 every
result was the same as before, for periods of 8, 20, 48 and 120 pixels. This record takes noise of 1
to 2 code values as realistic for camera footage after compression; no source in the repository
measures it. The first strength at which the result changed is 3, for one case of 12: stripes of 20
pixels with ramps of 3 that had lost so much of their area to flowing tiles that they no longer
failed the 40% limit, and fail it again because the rule makes those tiles changing. Before and
after, stripes of 8 pixels with ramps of 2 flow from a strength of 3, from the flips that noise
causes at soft edges, which this rule does not touch (see What is left), and stripes of 8 and 20
pixels with ramps of 4 are changing from 2. Encoded, the same kind of still stripes with periods of
20 and 120 pixels, a Gaussian blur of 0.8 pixels for the edges, contrasts of 120 to 60 and 200 to
40, and FFmpeg's temporal noise filter at strengths 0, 4, 8 and 16, as H.264 at 8 Mb/s with an
I-frame every 30 frames and as MPEG-2 at 15 Mb/s with one every 15: at strengths 0 and 4 all 16
videos gave the same results as before. At 8 and 16, 8 of the 16 had failures larger than before by
up to 2.6% of the frame, the most in changing failures that the noise had caused before too, and no
verdict and no kind of failure changed.

Drifts. Stripes with periods of 20, 120 and 150 pixels drifting both ways at three or four speeds
from a quarter of a period a second to the fast end, in all four orientations at two offsets against
the tiles, gave the same stationary, changing and flowing areas as before in all 264 cases: 96
with a period of 20 pixels, 96 with 120 and 72 with 150. So did a drift that speeds up from a
tenth of a pixel a frame by 0.04 pixels a frame each frame for 60 frames, a slow drift of 0.17
pixels a frame under noise up to 3 code values, and a drift at two thirds of a pixel a frame under
noise up to 3 code values. Under noise of 4 and 6 code values the slow drift has a little more
changing area than before, up to 1.9% of the frame where it already had 27% to 30%. Three of its
cases at a strength of 6 now fail the 40% limit: tiles that the noise made flowing are changing
now and count toward it. A slow drift is a stationary pattern by ADR 0100, so these verdicts move
to the one ADR 0100 gives without noise.

Oscillation under noise. The same soft stripes moving to and fro by 1 pixel each way along a sine
of 10 frames, under noise of 0 to 6 code values: with periods of 48 and 120 pixels there was no
changing failure before at any strength up to 4. After, the changing area falls short of the area
the stationary limit counts by at most 0.56% of the frame up to a strength of 4, and 1.6% at 6.

What is left (step 4). An oscillation by less than half a sample each way leaves the ends of some
lines where they are: stripes at 45 degrees moving by 0.5 pixels each way lost up to 15.8% of a
1920 x 1080 frame, 37.5% of the pattern
([issue 132](https://github.com/martinfrancois/seizurecheck/issues/132)). An oscillation with a cycle of
about a second by less than one sample each way moves each end once forward and once back about 15
frames later, never both in one window of 0.5 s, so its tiles look like a slow drift and stay
stationary, as they did before: with a cycle of 28 or 30 frames, upright stripes moving by 0.71
pixels each way and stripes at 45 degrees moving by 1 pixel lost the whole pattern
([issue 137](https://github.com/martinfrancois/seizurecheck/issues/137)). A still pattern of fine
stripes with soft edges can flow under noise, before and after, because the flips noise causes at
the edges have a side more often at one end of a stripe than at the other:
[issue 130](https://github.com/martinfrancois/seizurecheck/issues/130). Stripes that get wider and
narrower in place, each edge moving against its neighbour, change their width and never move, so the
tiles between their edges stay stationary, as they did before
([issue 138](https://github.com/martinfrancois/seizurecheck/issues/138)). A pixel stores the distance to
each end of its stripe up to 255 samples, so in stripes wider than that some pixels never see an end
move ([issue 139](https://github.com/martinfrancois/seizurecheck/issues/139)). Stripes of 120 pixels
that zoom in and out by 10 pixels at their sides with a cycle of 30 frames are not changing, though
the same with 5 pixels are ([issue 144](https://github.com/martinfrancois/seizurecheck/issues/144)).
Coarse stripes that drift slowly stay part stationary, as the known limit "Motion per tile" says,
which errs on the strict side.

Deciding steps. No text or tool says how far a pattern must move to oscillate (steps 1a to 1d). The
rule adds no number: it reuses the shares 1/2 and 1/4 of ADR 0100, so step 2 measured no other value
of its own. On the synthetic set all 118 tests kept their stationary, changing and flowing areas. On
the 49 clips of the real footage no verdict moved. No verdict of the reference set changes, so step
3 does not apply, and the stricter reading stands.

### Consequences

* Good, because an oscillating pattern over 25% fails whatever the width of its stripes, down to
  one sample of movement, at 640 x 360, 1920 x 1080 and 3840 x 2160, where its stripes move as a
  whole, are at most 255 samples wide and turn within 0.5 s (issues 137, 138, 139 and 144), and
  under noise up to 4 code values loses at most 0.56% of the frame.
* Good, because still patterns under realistic noise, and drifts and flowing patterns under noise
  up to 3 code values, keep their areas, and no number was added.
* Bad, because a still pattern whose camera shakes by a pixel is changing even where the shake flips
  few of its pixels, so it meets the 25% limit, not the 40% one. The texts count an oscillating
  pattern as changing, and camera shake moves the stripes to and fro, so this is the stricter
  reading the four-step procedure asks for. For stripes of 20 pixels a shake of one pixel already
  did that by its flips, as `camera_shake_of_one_pixel_makes_a_stationary_pattern_changing` in the
  core's pattern tests shows; the rule carries it to stripes wider than a tile.
* Bad, because the motion stage keeps 2 bytes per pixel and reads every pattern pixel's map in
  both frames: 4 MB more per pattern detector at 1920 x 1080 and ten more counters per tile and
  frame of the window. `cargo xtask benchmark` put the head at 96% to 110% of the time of the
  base, three rounds on a machine shared with other builds, under the limit of 125%: 105% for a
  still picture and 103% for a pan on one thread, 110% for the pan on four, and 96% for the
  pattern scan of stripes of 20 pixels.

### Confirmation

`a_stripe_moves_once_both_its_ends_have_moved_the_same_way`,
`a_stripe_at_the_end_of_a_pattern_moves_with_its_one_end_inside_it`,
`a_stationary_tile_whose_stripes_move_to_and_fro_is_changing`,
`a_flowing_tile_whose_stripes_move_to_and_fro_is_changing`,
`stripes_that_change_width_as_often_as_they_move_are_noise` and
`stripe_moves_never_make_a_tile_flow` in `crates/seizurecheck-core/src/pattern/motion.rs` test the
rule, and `crates/seizurecheck-core/tests/pattern/oscillation.rs` tests both sides through the
analysis: the coarse stripes of the issue, stripes that move by 1 pixel and by the floor over
just over 25%, the same under 25%, every orientation over half of the frame, and a still and an
oscillating pattern under noise. The drift tests of the synthetic set and
`a_drifting_pattern_whose_end_tiles_hold_two_lines_of_a_stripe_flows` hold the drifts.

## Pros and Cons of the Options

### Count the moves of a stripe whose ends both moved the same way, unless its stripes change width as often

The rule above.

* Good, because it closes the hole down to one sample of movement, for coarse and fine stripes,
  in all four orientations, and under noise.
* Good, because every still pattern under noise up to 2 code values kept its areas, and so did
  every drift and every flowing pattern measured without noise or under noise up to 3 code
  values, and it reuses the shares 1/2 and 1/4.
* Bad, because each pixel keeps two numbers from frame to frame, 2 bytes, and the motion stage
  reads both frames' map of every pattern pixel, not only of those that flip: 96% to 110% of
  the time before in the benchmark.

### Count the moves of a stripe whose ends both moved the same way

As the chosen option, without the test on changes of width.

* Good, because it closes the hole as far as the chosen option.
* Bad, because noise moves both ends of a stripe the same way as often as opposite ways. Still
  stripes with a period of 120 pixels, ramps of 4 pixels and noise of 2 code values, which are
  stationary before, were changing in 949,466 pixels of a 1920 x 1080 frame, 45.8%, against none
  before.

### Count every move of an end of a stripe

A stripe moves when either of its ends moves, in the frame it moves.

* Good, because it needs no state from frame to frame.
* Bad, because noise moves one end at a time: still stripes with periods of 20 and 120 pixels,
  with ramps of 1 to 3 pixels, turned changing at a strength of 2 code values, where none did
  before.

### Count a move only when the pixels of a tile move together in the same frame

The stripe moves of a tile count in a frame only where most of them go the same way, either over
the tile's pixels or over the lines of its stripes.

* Good, because an oscillation moves every line of a tile in the same frame.
* Bad, because all the pixels of one stripe on one line share its ends, so one end that noise
  moves looks like agreement. The still stripes with a period of 120 pixels and ramps of 4 were
  changing in 824,655 and 812,879 pixels under noise of 2 code values, the two variants measured.

### A stationary tile is changing when the ends of its stripes lie in changing tiles

A stationary tile takes the class of the tiles that hold the edges of its stripes when those are
changing.

* Good, because it needs no new count per pixel.
* Bad, because it closes nothing where the tiles at the edges are stationary too: stripes moving
  by 1 pixel flip 6 of the 16 pixels of such a tile within 0.5 s, so no tile of the pattern is
  changing, and the floor of the issue stays open.
* Bad, because it turned still stripes with a period of 20 pixels and ramps of 3 changing under
  noise of 4 code values, where they were stationary before.

### A smaller share of pixels that must flip

The share of pattern pixels that must flip within 0.5 s for a tile to move goes below 1/2.

* Good, because it is one number.
* Bad, because a tile that lies between the edges of oscillating stripes flips no pixel at all, so
  no share above 0 makes it changing, and a share of 0 makes every still tile changing.


## More Information

The reading is the interpretation `a-tile-whose-stripes-move-to-and-fro-is-changing` of
[ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md), under ITU-R, Ofcom, ISO
and NHK/JBA. Its lenient side, each tile by its own flips alone, would need a second pattern
check, so a failure says that it rests on the reading and does not say whether the lenient side
passes.

The same change gives the reading of
[ADR 0175](0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md) its
entry, `an-edge-tile-counts-toward-the-pattern-next-to-it`. The texts give the area of a pattern,
but the tiles and their coherence test are seizurecheck's own, and without the edge rule a pattern
loses its last lines and fails less often. Like every reading on the strict side of an open
choice, it belongs in the list a failure names. It had no entry because ADR 0175 came before the
list did, and it joins here because both entries move the analysis versions together.

The measurements above come from generated videos: the stripes of `seizurecheck-testgen` with its
oscillating motion, or stripes drawn with linear ramps at their edges and noise from a hash of
frame, row and column, and for the encoded cases FFmpeg's `noise` filter with `libx264` and
`mpeg2video`. Each case ran with the rule and without it on the same frames, and the comparison
is of the stationary, changing and flowing areas the analysis reports.
