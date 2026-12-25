---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A tile is changing when the edges of its neighbourhood turn

Narrowed by [ADR 0434](0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md):
the frame map reaches 65,535 samples to each end of a stripe, not 255, and holds periods up to
65,535.9375 pixels.

Narrowed by [ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md): a turn does not
count in a tile whose edges the sums of grey code values show in place.

Narrowed by [ADR 0274](0274-read-motion-evidence-in-its-observation-frame.md): read completed motion evidence in its observation
frame and date expiry from that observation, with the existing retention durations.

Narrowed by [ADR 0269](0269-retain-observed-turns-only-while-their-support-corresponds.md):
instantaneous turns retain their original date for up to one second only while their support
corresponds continuously from the earlier opposing observation.

Narrowed by [ADR 0207](0207-an-edge-lies-at-the-middle-between-its-two-stripes.md): the scan
puts an edge at the middle between its two stripes, so the edges this record reads stay in place
when compression only makes them sharper or softer.

Narrowed by [ADR 0218](0218-an-edge-counts-where-it-arrives-when-the-pixel-it-left-turns-across-the-line.md):
an edge also counts where it arrives when the pixel it left turns across the line, so parts of
a pattern that jump opposite ways in bands turn.

Narrowed by [ADR 0220](0220-a-tile-turns-when-the-way-its-edges-went-over-the-window-turns.md): a
tile also turns when the way its edges went over the window turns.

Narrowed by [ADR 0226](0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md): a
stationary tile is also changing when the level of each of its stripes, followed one stripe at a
time, steps one way and back within 0.5 s, so stripes that pulse in place are changing.

## Context and Problem Statement

Six issues were open against the motion stage, all on the lenient side: a pattern that changes
was stationary and met the limit of 40%, or it flowed and met none.

* [Issue 130](https://github.com/martinfrancois/seizurecheck/issues/130): still fine stripes with soft
  edges flow under noise, from the flips that noise causes at their edges.
* [Issue 132](https://github.com/martinfrancois/seizurecheck/issues/132): stripes at 45 degrees that
  oscillate by under 0.71 pixels lose part of their changing area.
* [Issue 137](https://github.com/martinfrancois/seizurecheck/issues/137): a pattern that oscillates about
  once a second by under a pixel is stationary. Each edge moves once on the way out and once on
  the way back, and the two moves never fall into one window of 0.5 s.
* [Issue 138](https://github.com/martinfrancois/seizurecheck/issues/138): stripes that change width in
  place count as noise, because
  [ADR 0179](0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md) holds back a tile whose
  stripes change width.
* [Issue 139](https://github.com/martinfrancois/seizurecheck/issues/139): a pixel more than 255 samples
  from an end of its stripe does not see that end move.
* [Issue 144](https://github.com/martinfrancois/seizurecheck/issues/144): a pattern that zooms in and out
  once a second is stationary in part or in whole.

A seventh came up on the way,
[issue 149](https://github.com/martinfrancois/seizurecheck/issues/149): a still pattern whose light
stripes get lighter and darker in place moves no edge and flips no pixel. A rule for it was
built with this change and taken out again, and the issue stays open (The level of the stripes,
below).

[ADR 0180](0180-changing-unless-shown-still-is-not-adopted.md) records that turning the test
around, changing unless shown still, fails ordinary still patterns. So the question stays: which
evidence of change does the frame map hold that the flips of
[ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md) and the stripe moves of ADR 0179
miss, and that noise and compression do not produce?

## Decision Drivers

* The cases of the issues fail down to a move of one sample, whatever the time between the move
  one way and the move back.
* Where the class of a tile cannot be told, the stricter reading, changing
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md), step 2). A filter
  that errs on the lenient side stays only when it lets no moving pattern through.
* Still patterns keep passing as far as the scan allows, and the cost in still patterns that
  newly fail is counted and stated.
* As few new numbers as possible, each with its source or its measurement and the side it errs
  on.
* Integers only, no state per pixel, and the same result on any number of threads
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md),
  [ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).

## Considered Options

* The edges of a tile's neighbourhood agree on a way and turn, and a tile flows only with edges
  that went one way
* The same, and a tile is changing when the level of its stripes steps and steps back
* The same, counting a move of an edge only when the sample across it stepped by 20 cd/m2
  between the two frames
* The same, with a time limit on the way a tile remembers
* The same, without the edges of the tile alone
* The same, with the edges agreeing from two or from four standard deviations
* Changing unless shown still

## Decision Outcome

Chosen option: "The edges of a tile's neighbourhood agree on a way and turn, and a tile flows
only with edges that went one way", because it makes the scenes of the six issues and the
attacks below changing, all but the slow moves of slanted stripes that keep issue 137 open and
two scenes of bands that jump opposite ways (issue 158), and every filter measured that fails
fewer still patterns lets a moving pattern through.

### The rule

What a pixel sees. The frame map gives each pattern pixel the distance to the first and to the
last sample of its stripe along the scan line. A pixel that keeps its polarity and direction,
was the first sample of its stripe and no longer is, saw the edge before it move back. One that
was the last and no longer is saw the edge after it move forward. The edge is rising when it
leads from a dark to a light stripe along the line, and falling otherwise. Each tile counts, per
frame and per scan direction, its rising and its falling edges that moved forward and back.

The four directions count apart because their forward points to different sides of the
screen: forward along the rows points right, and forward along the diagonal from the top right
to the bottom left points down and left. Stripes turned by about 22.5 degrees lie halfway
between the two, their pixels take either as their primary direction, and a pan across them
moves the edges forward along one and back along the other. Counted together, those cancel.

What a tile does. The rising edges of a tile and of its neighbours inside the frame, up to nine
tiles, agree on a way when those that moved one way outnumber the others by more than three
standard deviations of chance:

```text
agree = (forward - back)^2 > 9 * (forward + back)
```

The falling edges are tested the same way, apart from the rising ones, and each direction apart
from the others. Where the edges of the neighbourhood do not agree, those of the tile alone are
tested. A tile remembers the way its rising and its falling edges last agreed on along each
direction for as long as it holds a pattern pixel. When they agree on the opposite way along
the same direction, the tile turned at that frame.

A flow is judged over the window. The moves of the edges of the neighbourhood, rising and
falling together, are also added up over the frames of the window of 0.5 s, per direction. They
went one way over the window when, along the direction that holds the most of them, they pass
the same test and those that moved against the way are at most a quarter of those that moved
with it, and where they did not, the moves of the tile alone are tested the same way. The flips
that make a tile flow are counted over that window, so the edges that must move with them are
too: a slow pan across slanted stripes moves the edge on a few scan lines per frame, fewer than
agree at one frame, and all of them one way. The two kinds count together because a pan moves
both the same way, and stripes that change width move them opposite ways. The quarter is there
because a window holds many moves: under noise of 4 code values the edges of still stripes pass
the sign test over a window by a small majority.

What a pixel reads. A pattern pixel reads from the tiles that hold the first sample of its
stripe, the sample before it, the last sample and the sample after it: a turn, for as long as
the frame after the turn lies in the window of 0.5 s, and whether the edges went one way over
the window of the frame before. A pixel that is 255 samples or more from both ends of its
stripe, the farthest the frame map can state, reads that its stripe has no end in reach.

The class. A tile keeps the class its flips and stripe moves give it by ADR 0100 and ADR 0179,
except that

* a stationary or flowing tile is changing when at least half of its pattern pixels read a
  turn;
* a stationary tile is changing when at least half of its pattern pixels have no end in reach;
* a flowing tile is changing unless at least half of its pattern pixels read edges that went
  one way over the window.

### Why it tells the cases apart

A pattern that moves moves all its edges the same way, so the rising and the falling edges of a
neighbourhood each agree, and when it moves back they agree the other way. That needs no second
move within 0.5 s (issue 137), and it holds on every scan line whose edge moved, so stripes at
45 degrees turn below 0.71 pixels where enough of their lines move (issue 132). Stripes that
change width move their rising edges one way and their falling edges the other, and each kind
turns on its own (issue 138). A zoom moves the stripes left of its centre one way and those right
of it the other, and each neighbourhood turns with its own stripes (issue 144). A pixel far from
the ends of its stripe reads the tiles that hold them, where the moves are counted, up to 255
samples away, and past that it is changing because nothing can show it still (issue 139). Noise
moves the end of a stripe here and there, each on its own, and edges that each move either way
with equal chance rarely agree. The flips that noise causes at soft edges can all have one side,
and no edge moves with them, so a tile that flows by such flips reads no agreement (issue 130).
A pan moves every edge one way: the edges agree and never turn, and the pan flows as before.

### The numbers

One number is seizurecheck's own, the three standard deviations of the sign test. The other four
are numbers the pattern check already has.

| Number | Value | Source or measurement | Side it errs on |
| --- | --- | --- | --- |
| Edges agree | more than 3 standard deviations of chance | seizurecheck's own. Measured against 2 and 4, below | lenient toward moves that reach few edges: fewer than 10 that move one way along one scan direction at a frame make no turn, and fewer than 10 within 0.5 s no flow. Where the pixels of slanted stripes split between two directions, each direction holds about half of the edges. Strict toward noise that happens to line up |
| Share of a tile's pixels that must read a turn, an agreement or no end | 1/2 | the share of pixels that must flip for a tile to move in ADR 0100, and that must move in ADR 0179 | lenient for a turn and stripes without an end: a tile where fewer read one keeps its class. Strict for an agreement: a flowing tile where fewer read one is changing |
| Edges of a flow that may move against its way | a quarter of those that move with it | the share of a flowing tile's flips that may go against its direction in ADR 0100 (`AGAINST_SHARE`). Measured without it, below | strict: a pan under noise that moves more of its edges back is changing. Lenient toward noise whose moves have a side of four to one or more |
| The time over which the edges of a flow are counted, and how long a turn is read | 0.5 s | the window of ADR 0100 | none of its own for the flow: the flips that make a tile flow are counted over the same frames. Strict for the reading: a tile is changing for 0.5 s after a turn |
| Reach of the frame map | 255 samples | the frame map holds the distance to an end of a stripe in one byte (`OUT_OF_REACH` in `crates/seizurecheck-core/src/pattern/scan.rs`) | strict: a pixel with both ends out of reach is changing, also in a still pattern. Stripes that wide are in the band only on frames larger than 1920 x 1080 or under a stated viewing condition |

The sign test. With `n` edges that each move forward or back with equal chance, the difference
between the two counts has a standard deviation of `sqrt(n)`. Three of them is the usual bound
for "not chance", and its square keeps the test in integers. Measured on a build of commit
da92aff that reads the number from the environment, at 1920 x 1080 under ITU-R BT.1702-3. That
build read a flow from an agreement at one frame and had the level of the stripes (below), so
its counts at three differ from those of the code:

| Edges agree from | Encoded stills that fail, strength 0 to 4, of 150 | Strength 8, of 50 | Strength 16, of 50 | Drawn stills with a changing failure, noise of 1, 2 and 4 | Drawn stills that flow in more than a quarter of the pattern | Oscillations of issues 132 and 137 that fail, of 36 |
| --- | --- | --- | --- | --- | --- | --- |
| 2 standard deviations | 35 | 16 | 20 | 1, 6 and 8 | 4, of which 2 pass | 36, all with the whole pattern changing |
| 3 | 21 | 9 | 14 | 0, 2 and 6 | 0 | 36, 35 whole |
| 4 | 14 | 5 | 13 | 0, 2 and 7 | 0 | 35 |

The sets are those of the two sections below. The code of this change counts 20 encoded stills
at strengths 0 to 4 and 0, 2 and 7 drawn stills.

Four lets a moving pattern through that three fails: stripes of 20 pixels at 30 degrees that move
by 0.5 pixels each way once a second are changing in 32% of their area with four and in 58% with
three, and over half of the frame that is 16% against 29% of it. Two fails 14 more encoded stills
than three, and it is not the stricter number throughout: edges that noise moves agree by chance
often enough for 4 drawn stills to flow again, and 2 of them pass. So three stays.

The edges of a flow. Three forms, measured on the code of this change on 72 slow pans (stripes
with a period of 12 pixels at 0, 30 and 45 degrees over the whole frame, 0.6 to 1.2 periods a
second, at 30 and 60 frames per second, on frames of 640 x 360, 960 x 540 and 1920 x 1080) and
on the 72 drawn stills of the next section:

| A tile flows when its pixels read | Slow pans that fail as changing, of 72 | Drawn stills that flow in more than a quarter of the pattern, of 72 | Largest share of a drawn still that flows |
| --- | --- | --- | --- |
| edges of one kind that agreed at one frame within 0.5 s | 4 | 0 | 23.8% |
| edges of one kind that agree over the moves of the window | 0 | 3, all at a noise of 4, and all 3 pass | 75% |
| edges of both kinds together that agree over the window, at most a quarter as many against the way as with it | 0 | 0 | 9.2% |

The four pans are stripes at 30 degrees that move 0.6 and 0.7 periods a second at 60 frames
per second on the two smaller frames, which the rule before this change lets flow. The third
form is the rule.

### The other side: still patterns

"Still" says what is on screen, a pattern that does not move or change; stationary, changing and
flowing are the classes seizurecheck gives.

The same sets as in ADR 0180, with FFmpeg 8.1.3. The 250 encoded videos are still stripes over
30.6% of the frame, 150 at noise strengths 0, 2 and 4, which all pass today as stationary, and
50 each at 8 and 16, of which 10 fail today. The 72 drawn patterns cover half of the frame, so
one that is found fails the limit of 40% unless part of it flows; a changing failure there is a
wrong class. At a noise of 4, 5 of the 24 are not found and one is found in 167 pixels only.

| | Today | This rule | With the luminance step |
| --- | --- | --- | --- |
| Encoded stills that fail, strength 0 to 4, of 150 | 0 | 20 | 9 |
| Strength 8, of 50 | 2 | 9 | 5 |
| Strength 16, of 50 | 8 | 14 | 9 |
| Drawn stills with a changing failure, noise of 1 code value, of 24 | 0 | 0 | 0 |
| Noise of 2, of 24 | 2 | 2 | 2 |
| Noise of 4, of 24 | 3 | 7 | 7 |
| Drawn stills that flow in more than a quarter of the pattern, of 72 | 5, of which 4 pass | 0 | 0 |
| The 29 clips of the reference set and of the performance tables, under ITU-R BT.1702-3 | | no summary line differs | no summary line differs |

The counts of today and of this rule are from the code, the drawn ones with counters added to
the detector for the measurement. The column of the luminance step is from the build that reads
the rule from the environment, which also had the level of the stripes.

The 20 encoded stills at strengths 0 to 4 that newly fail:

| Picture | Videos that fail |
| --- | --- |
| upright, period 20, code values 120 and 60 | noise 0: H.264 at 8 Mb/s, MPEG-2 at 15 and 3 Mb/s; noise 2 and 4: MPEG-2 at 15 and 3 Mb/s |
| upright, period 8, code values 120 and 60 | noise 2: FFV1, MPEG-2 at 15 and 3 Mb/s; noise 4: FFV1, MPEG-2 at 15 and 3 Mb/s |
| upright, period 8, black and white | noise 2: MPEG-2 at 3 Mb/s; noise 4: MPEG-2 at 15 and 3 Mb/s |
| 45 degrees, period 20, black and white | noise 0 and 4: MPEG-2 at 3 Mb/s; noise 2: MPEG-2 at 15 and 3 Mb/s |

None of the 30 FFV1 videos fails but those two, 1 of the 60 H.264 videos does, and 17 of the 60
MPEG-2 videos do.

Why they fail. The scan puts an end of a stripe at the first sample that differs from the
stripe's extreme by the critical difference, so on the shoulder of a soft edge. Compression
makes every edge of a picture a little sharper at each I-frame and softer in the frames after
it, and the shoulder moves by a sample with it, on every line of a tile and in the same frame.
To the motion stage that is every edge of the neighbourhood moving one way, and at the next
I-frame back. The stripes of the 120 to 60 pictures differ by 26.6 cd/m2, just over the critical
difference of 20, so their ends sit where a change of a few cd/m2 moves them.
[Issue 156](https://github.com/martinfrancois/seizurecheck/issues/156) has the measurements on
frames of the MPEG-2 files. In the upright black and white ones the edges stay within 0.016
pixels over 60 frames and only their steepness changes, so those failures are wrong, on the
strict side. In those at 45 degrees and 3 Mb/s the edges do move on screen, by a third of a
pixel for one frame at every I-frame, twice a second.

Three of the 20 are not of that kind: the stripes of period 8 between code values 120 and 60 at
noise 2 and 4 as FFV1, and at noise 4 as MPEG-2 at 15 Mb/s. They flow today, by the flips that
noise causes at their edges, which is the defect of issue 130, and their pass was right only
because the pattern covers less than 40%. Under the rule a tile that flows by its flips and has
no edges that agree is changing, the stricter of the two classes it could get, where stationary
would be right ([issue 157](https://github.com/martinfrancois/seizurecheck/issues/157)).

### The luminance step that was not adopted

The second option counts a move of an edge only when the sample across the edge changed by 20
cd/m2, the least change of the critical difference, between the two frames. It keeps 11 of the 20
stills above from failing, 10 of them 120 to 60 pictures. It was built and then taken
out, because it lets moving patterns through. An edge drawn to a fraction of a pixel that moves
slowly changes its samples by little per frame, and in stripes that differ by 26.6 cd/m2 no
sample can change by 20 unless the edge jumps. The twelve zooms of issue 144, drawn with such
edges:

| Period | At the sides | Every 10 frames | Every 30 frames |
| --- | --- | --- | --- |
| 20 px | 5 px | fails with and without the step | fails only without it |
| 20 px | 10 px | fails with and without | fails with and without |
| 48 px | 5 px | fails only without it | fails only without it |
| 48 px | 10 px | fails with and without | fails with and without |
| 120 px | 5 px | fails with and without | fails with and without |
| 120 px | 10 px | fails with and without | fails only without it |

The four that the step lets through are the four that pass today. The step is a filter on the
lenient side in a rule that guards against a wrong pass, what it protects is a still pattern
that the scan misreads, and the place to mend that is the scan (see What is left). It also
needed the luminance of the frame before in the pattern check.

### The level of the stripes that was not adopted

The second option adds a rule for issue 149. A tile takes, at the centre of each stripe along
its scan line, the lightest sample of a light stripe or the darkest of a dark one, among the
one or two samples at the centre and the one on either side. The level of a neighbourhood's
light stripes is the mean of those samples, and the same for the dark ones. The level steps
when it changes by the critical difference of the rule set within 0.5 s, and a stationary tile
is changing when at least half of its pattern pixels have the centre of their stripe in a tile
whose level stepped one way and later the other.

It was built and reviewed with this change, and then taken out. It made fine stripes that pulse
changing: light stripes that go between 115.5 and 94.7 cd/m2 every 5 frames over 30.6% of the
frame failed, and with 95.9 cd/m2 they passed. But it failed scenes in which nothing pulses.
All have stripes over 30.6% of a 1920 x 1080 frame at 30 frames per second, and all pass
before this change and with the rule as adopted:

| Scene | Why the level stepped and stepped back |
| --- | --- |
| Still stripes with a period of 20 pixels that fade in from black over a second, stay for 2 s and fade out over a second | a step up at the fade in and a step down at the fade out. Like the way of the edges, the way of the level had no time limit |
| A cut from upright stripes at 115.5 cd/m2 to level stripes at 37.6 cd/m2 in the same place, and back a second later | the tile holds a pattern on both sides of the cut, and their levels are compared |
| Stripes of 8 pixels at 115.5 and at 37.6 cd/m2 in turn, with a period of 32, that drift one way by a pixel every 5 frames | the mean over a neighbourhood of 48 pixels changes when a stripe of the other level enters it |
| Stripes 2 to 2.5 pixels wide between code values 255 and 0 or 200 and 40, with edges 2 pixels soft, that drift by 0.02 to 0.1 pixels a frame, 10 of 12 | no sample stays at the level of the stripe, and the lightest goes between 200 and 107 cd/m2 as the stripe moves by a fraction of a pixel |

The first form called one step a pulse and read the level at the centre sample alone. It
failed a change of exposure and drifting stripes of 3 pixels with soft edges, and each mend
left another scene. The rule also missed scenes that do pulse: with a period of 120
pixels only the light stripes were changing, 53% of the pattern, so such a pattern passed
between 25% and 40% of the frame; neighbouring light stripes that pulse in opposite phase keep
the mean level; and a flowing tile is not judged by its level at all.

The fault is in the measure. A mean over a place cannot tell a stripe that changes from a
stripe that another one replaces, by a move or by a cut. A fade in and out of a still picture
is ordinary, and failing it costs more than the pulse that the rule finds: the rule before
this change passes stripes that pulse in place, and so does this one. The scenes above are
what a rule for [issue 149](https://github.com/martinfrancois/seizurecheck/issues/149) must pass.

### Attacks

All at 1920 x 1080 under ITU-R BT.1702-3 unless stated, 45 frames at 30 frames per second, on
the code of this change with counters added to the detector for the measurement. The counts
"without the edges of the tile alone" are from the build that reads the rule from the
environment. "Fails" is a changing failure. "Today" is the rule before this change.

| Attack | Scenes | Fail today | Fail under the rule | What is left |
| --- | --- | --- | --- | --- |
| Oscillations by 0.5, 0.71 and 1 pixel each way: periods 20 and 120, at 0, 45 and 30 degrees, cycles of 10 and 30 frames, over half of the frame (issues 132 and 137) | 36 | 29, of them 27 with the whole pattern changing | 36, of them 35 whole | period 20 at 30 degrees, 0.5 pixels, cycle of 30: 58% of the pattern |
| The same by 0.5 and 1 pixel with the pattern 3, 5, 8, 11 and 13 pixels off the tiles | 120 | 98, 90 whole | 120, 115 whole | the same scene at each offset, 57% to 58% |
| Cycles of 60 and 90 frames, 120 frames long, at 0 and 45 degrees | 16 | 5, 4 whole | 16, 14 whole | period 120 at 45 degrees, 0.5 pixels: 86% and 64% |
| Light stripes that grow by 1, 2 and 5 pixels on each side and shrink back (issue 138) | 6 | 2, 1 whole | 6, all whole | |
| Zooms with hard edges, periods 20 and 120 (issue 144) | 8 | 6 | 8 | |
| Zooms with edges drawn to a fraction of a pixel, periods 20, 48 and 120, on the code of this change | 12 | 8 | 12 | |
| Neighbouring light stripes that move opposite ways, along a triangle | 12 | 1 | 12 | |
| The same in jumps of whole pixels, so that as many edges move each way in every tile | 8 | 0 | 8; 5 without the edges of the tile alone | |
| Level bands of 8 to 540 rows that move opposite ways, along a triangle | 32 | 25 | 32 | |
| The same in jumps of whole pixels | 16 | 10 | 14; 13 without the edges of the tile alone | period 120, bands of 24 and 48 rows, cycle of 30 ([issue 158](https://github.com/martinfrancois/seizurecheck/issues/158)) |
| A pattern in the corner of the frame, so that its tiles have fewer neighbours | 8 | 8 | 8 | |
| Frames of 96 x 54 and 160 x 90 pixels, where a pattern fills few tiles | 8 with a pattern | 8 | 8 | a frame of 48 x 32 holds no pattern |
| 3840 x 2160, periods 40 and 240, 0 and 45 degrees | 16 | 14 with 99% or more of the pattern changing | 16 | |
| One pixel forward and, 20, 45, 300 or 1,800 frames later, back, at 640 x 360 | 8 | 0 | 8 | |
| The path of a handheld camera, scaled to at most 38, 3.8, 0.76 and 0.19 pixels a frame, on still stripes | 14 | 12 | 14 | the two that are new move by at most 0.19 pixels a frame |
| Still stripes shaken by up to 1 pixel in every frame | 2 | 1 | 2 | |
| Spokes that turn, pans across fences, drifts | 11 | 3 | the same 3, with the same shares | |
| Pans across stripes with a period of 12 pixels at 24 angles, every 7.5 degrees, by 1 and 0.4 pixels a frame over the whole frame | 48 | 0 | 0, all flow | |
| Oscillations by 0.5 pixels each way, cycle of 30 frames, at the same 24 angles, period 20, over half of the frame | 24 | 18 | 24 | at 30 and 60 degrees each way: 52% to 56% of the pattern (issue 137) |
| Drifts of stripes with soft edges under noise | 16 | 2 | the same 2 | |
| Still stripes for 30 s under noise of 2 code values | 3 | 0 | 0 | at most 4% of a pattern changing |
| Light stripes that pulse by 91 cd/m2 three times a second (issue 149) | 4 | 0 | 0 | all four: no edge moves |

No time limit. A tile keeps the way of its edges until it holds no pattern pixel. Two moves of
one pixel, forward and back, 20, 45, 300 and 1,800 frames apart each make the pattern changing
for 0.5 s after the second. A limit of `T` misses every oscillation with a cycle of more than
`2 T`: with a limit of 30 frames, 2 of 16 oscillations with cycles of 60 and 90 frames were lost.
Without a limit, a pattern that moved and moves back a minute later is changing for 0.5 s, which
is the stricter reading and right by the words of the texts: it changed direction. What stops
two unrelated moves from making a turn is only that the tile held a pattern pixel in every frame
between them: a cut to another picture without a pattern there forgets the way.

### Scenes lost and stills gained

No scene that fails today passes under the rule: it only adds changing tiles. Of the 330 scenes
of the table that move to and fro, zoom or change width, at 1920 x 1080 or smaller, 231 have a
changing failure today and 328 under the rule; the two that are left are bands of issue 158.
The 4 scenes whose light stripes pulse pass, today and under the rule. Still patterns that
newly fail: 20 of 150 encoded at strengths 0 to 4, 7 of 50 at 8 and 6 of 50 at 16. Of the 72
drawn stills, 4 more have a changing failure, all at a noise of 4 code values, and the 4 that
flowed and passed today fail the limit of 40% again. Of the patterns that drift or pan, none
newly fails: the 11 turning, panning and drifting scenes and the 16 drifts under noise of the
table, the 72 slow pans, the 48 pans at 24 angles, and 12 slow drifts of stripes 2 to 2.5
pixels wide with soft edges give the verdicts and warnings of today, each run on `main` and on
the code of this change.

### Consequences

* Good, because issues 130, 138, 139 and 144 are closed on every scene they name, and 132 from
  0.5 pixels on at 1920 x 1080. Issue 137 is closed for upright and level stripes and stays open
  for slow moves of slanted ones (What is left).
* Good, because a flowing tile now needs positive evidence of flow, edges that move one way, and
  no still pattern of the drawn set flows any more.
* Good, because the motion stage reads the frame map alone, no luminance.
* Bad, because 20 of 150 ordinary encoded still patterns between 25% and 40% of the frame fail
  where none failed, 13 of them stripes that differ by 26.6 cd/m2. A broadcaster with such a
  picture gets a failure for a pattern that does not change, until the scan is mended.
* Bad, because the three standard deviations are seizurecheck's own number and rest on the
  measurements here.
* Bad, because a pattern that moves over the whole frame takes about a tenth longer to analyse
  on one thread, and real footage 7% to 18% longer on 24 threads (Cost, below).
* Bad, because the motion stage keeps more per tile: 19 counts of the newest frame and
  their sums over the neighbourhood, 16 sums of edge moves over the window, eight ways, two
  marks, and 16 edge moves for each frame of the window.
* Bad, because stripes that get lighter and darker in place still pass as a stationary
  pattern (issue 149).

### Confirmation

`crates/seizurecheck-core/tests/pattern/oscillation.rs` holds the scenes of the issues:
`a_pattern_that_oscillates_once_a_second_over_a_quarter_fails`,
`every_tile_of_a_pattern_that_oscillates_once_a_second_is_changing`,
`stripes_that_change_width_in_place_are_changing`,
`a_pattern_that_zooms_in_and_out_over_a_quarter_fails`,
`a_pattern_whose_halves_move_opposite_ways_over_a_quarter_fails`,
`two_moves_of_a_pixel_more_than_a_window_apart_are_a_change_of_direction`,
`stripes_wider_than_the_frame_map_reaches_are_changing_when_they_oscillate`, which also holds
that such stripes are stationary when they stay, and
`still_fine_stripes_with_soft_edges_never_flow_under_noise`, beside
`a_still_pattern_under_noise_stays_stationary`. In `frame_rates.rs`,
`a_pattern_that_oscillates_once_a_second_fails_over_a_quarter_at_every_rate` puts the limit of
25% on both sides at every frame rate, `a_supported_turn_remains_read_at_half_a_second_at_every_rate`,
`a_supported_turn_expires_at_one_second_at_every_rate` and their twins at variable frame times hold
how long a turn is read since ADR 0269, and
`a_slow_pan_across_slanted_stripes_flows_at_every_rate` and its twin hold the flow of a pan
that moves few edges per frame. The unit tests of
`crates/seizurecheck-core/src/pattern/motion.rs` pin the sign test at its limit, the quarter that
may move against a flow on both sides, each class rule at its share, the reach of the frame
map on both sides, how long a turn is read, the way without a time limit, and the
tile that forgets.

## Pros and Cons of the Options

### The edges of a tile's neighbourhood agree on a way and turn, and a tile flows only with edges that went one way

The rule above: every move of a stripe end of one sample counts as a move of the edge there.

* Good, because it makes the scenes of the six issues changing, all but the slow moves of
  slanted stripes of issue 137.
* Good, because it reads no luminance and keeps no state per pixel.
* Bad, because 20 of 150 ordinary encoded stills newly fail.

### The same, and a tile is changing when the level of its stripes steps and steps back

The rule above, and a stationary tile is changing when the mean level of the light or of the
dark stripes of its neighbourhood steps by the critical difference one way and later the
other. "The level of the stripes that was not adopted" has the measurements.

* Good, because fine stripes whose light stripes pulse in place are changing (issue 149).
* Bad, because a still pattern that fades in and out, a cut between two patterns in one place,
  a slow drift of stripes of unequal level and a slow drift of stripes as narrow as their edges
  are soft fail as changing, where they pass before this change.
* Bad, because coarse stripes that pulse, neighbours that pulse in opposite phase and a pattern
  that pulses while it flows still pass.

### The same, counting a move of an edge only when the sample across it stepped by 20 cd/m2 between the two frames

A move of a stripe end counts only when the luminance of the sample the edge crossed changed by
the least critical difference from the frame before.

* Good, because 9 of 150 encoded stills newly fail in place of 20.
* Bad, because 4 of the 12 zooms of issue 144 pass, as today, and so does any slow move of
  stripes that differ by less than about 40 cd/m2 and are drawn or filmed with soft edges.
* Bad, because a flowing tile needs edges that agree, so a slow pan across such stripes would
  be changing: the step errs strict there.

### The same, with a time limit on the way a tile remembers

A tile forgets the way its edges agreed on after a time `T`, so only a move back within `T` is a
turn.

* Good, because two moves far apart no longer make a turn.
* Bad, because a limit of `T` misses oscillations with a cycle of more than `2 T`, which is
  issue 137 again at a longer cycle, and the limit is one more number.

### The same, without the edges of the tile alone

Only the edges of a tile and its neighbours together are tested, and a tile whose neighbourhood
does not agree has no way.

* Good, because 18 of 150 encoded stills newly fail in place of 20, and one fewer at each of
  the strengths 8 and 16.
* Bad, because 3 of the 8 scenes whose neighbouring stripes jump opposite ways pass, and one
  more of the bands: where as many edges move each way in every neighbourhood, nothing agrees.
  The stricter reading keeps the edges of the tile alone.

### The same, with the edges agreeing from two or from four standard deviations

The bound of the sign test is two or four standard deviations of chance in place of three. The
table under "The numbers" has the counts.

* Good, because four fails fewer encoded stills than three.
* Bad, because four lets a moving pattern through that three fails, and two fails more encoded
  stills and lets drawn stills flow again.

### Changing unless shown still

[ADR 0180](0180-changing-unless-shown-still-is-not-adopted.md): 33 of 150 encoded stills fail
with the form that sees a move of one sample, and the form that fails 4 cannot see such a move.

## More Information

### What is left

* Still patterns in compressed video. The scan reads an edge that gets sharper as an edge that
  moves, and 17 of 150 encoded stills fail by it
  ([issue 156](https://github.com/martinfrancois/seizurecheck/issues/156)). The mend is in the scan:
  an edge at the level halfway between its two stripes does not move when only its steepness
  changes.
* Still fine stripes just over the critical difference under noise are changing where
  stationary would be right, 3 of 150
  ([issue 157](https://github.com/martinfrancois/seizurecheck/issues/157)).
* Slow moves of slanted stripes by half a pixel. Half a pixel across stripes at 30 or 45 degrees
  moves the edge on some scan lines only, and on different lines in different frames, so fewer
  edges move together than the sign test asks for. Stripes of 20 pixels at 30 degrees that
  move by 0.5 pixels each way once a second are changing in 58% of their area, and stripes of
  120 pixels at 45 degrees with a cycle of 2 and of 3 seconds in 86% and 64%. At 22.5 and
  67.5 degrees each way, where the pixels split between two scan directions, stripes of 20
  pixels that move by 0.5 or 1 pixel each way with a cycle of 3 seconds have no changing tile at
  1920 x 1080, and at most 54% at 640 x 360, as before this change; with a cycle of a second
  their flips make 82% to 100% changing.
  [Issue 137](https://github.com/martinfrancois/seizurecheck/issues/137) stays open for them.
* Moves too slow for ten edges of a neighbourhood to cross a sample in one frame along one scan
  direction. The floor of the sign test is a speed, because a turn is read from the moves of one
  frame, and where the pixels of slanted stripes split between two directions each holds about
  half of the edges. Stripes of 120 pixels at 30 degrees over half of the frame that move 5
  pixels each way once in 15 seconds are stationary in whole, before and after this change, and
  with 1 pixel each way once in 3 seconds 54% of them are changing, before and after. The same
  two at 45 degrees are changing in whole now and were not at all, and upright stripes are
  changing in whole. Issue 137 stays open for these too. A flow is read over the window and a
  turn from one frame, so a pan that slow which stops and goes back flows both ways and never
  turns. Testing the way of a turn on the moves of the window was not measured: a window holds
  many moves, and the edges that noise moves at still stripes agree over them by a small
  majority, as the flow showed.
* Stripes that get lighter and darker in place move no edge and flip no pixel while both kinds
  stay critically different, and pass as a stationary pattern, or as a flowing one when they
  drift. [Issue 149](https://github.com/martinfrancois/seizurecheck/issues/149) stays open.
* Coarse stripes in bands of 24 to 48 rows that jump opposite ways
  ([issue 158](https://github.com/martinfrancois/seizurecheck/issues/158)).
* A stripe that the side of a pattern cuts to the least width a chain takes leaves the pattern
  when the stripes move it narrower, which is the scan's rule and not this one
  ([issue 159](https://github.com/martinfrancois/seizurecheck/issues/159)).
* A move that reaches too few edges to agree is no move to the motion stage.
* A tile keeps a way per scan direction. Stripes that rotate between a move and the move back,
  far enough that their pixels take another primary direction, show no turn by their edges.

### Cost

[docs/performance.md](../performance.md#the-motion-stage-reads-the-edges-of-each-tiles-neighbourhood)
has the measurements against `main`. A clip whose whole frame is stripes that pan costs 12% more
under one rule set on one thread, and one whose stripes move to and fro 10%: each pattern pixel
of a pattern that moves looks up four tiles. Still stripes over 30.6% of the frame cost nothing
more. Four clips of the real footage with all six rule sets on 24 threads take 2% to 8% more
CPU time and 7% to 18% more wall time, because the work per tile runs on one thread; counting
the edges per scan direction is about half of that. They hold no more memory than on `main`.
Reading once per stripe and scan line, and the work per tile on the threads, would take the cost
back ([issue 164](https://github.com/martinfrancois/seizurecheck/issues/164)).

The first build, which also read the level of the stripes, cost more: 218% of `main` on still
stripes in `cargo xtask benchmark`. A byte per tile for what a pixel reads, tables for the tile
of a sample, and sums over the neighbourhoods made once per frame brought it down without
changing a result.

The measurements ran on a build that read the rule from the environment, with the frames of
`seizurecheck-testgen` and FFmpeg's `gblur` and `noise` filters, `ffv1`, `libopenh264` and
`mpeg2video`, and the encoded stills and the clips ran again on the code of this change. The
build is not part of the repository.
