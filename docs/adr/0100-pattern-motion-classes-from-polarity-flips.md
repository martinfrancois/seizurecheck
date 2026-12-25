---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pattern is stationary, changing or flowing by the polarity flips of its pixels

Narrowed by [ADR 0176](0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md),
[ADR 0177](0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md),
[ADR 0179](0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md) and
[ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md): a flip that
keeps both ends of its stripe is deep, a flowing tile is judged once more with the tile its
stripes continue into, and a tile that is stationary or flowing by its flips is changing when
its stripes or the edges around them turn or its stripes have no end in reach, and flows only
when edges move with its flips.

Narrowed by [ADR 0226](0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md): a stationary
tile is also changing when its stripes get brighter and darker again, or the other way round, within
0.5 s, in place or while they drift, so stripes that pulse count toward the limit of 25%.

Narrowed by [ADR 0281](0281-count-observed-turns-of-bounded-flat-stripes.md): in stripes of two
flat levels, a pixel counts as changing area on its own, also in a stationary tile, where the ends
of its stripe were seen to turn both along its row and along its column.

Narrowed by
[ADR 0292](0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md): in a tile
that is stationary by its flips, a turn of the edges does not count where the sums of grey code values
show the edges in place. Pixels that come back after an absence do not count where those sums show
the stripes unchanged, unless the tile would flow without those pixels.

## Context and Problem Statement

The texts treat a pattern by how it moves (Ofcom Annex 1, paragraphs 5 and 5.1; ITU-R
BT.1702-3, Attachment 1 to Annex 1; ISO 9241-391, 5.3.1 and its note 1):

- stationary stripes: more than 40% of the screen;
- stripes that change direction, oscillate, flash or reverse in contrast: more than 25%;
- patterns that "obviously flow smoothly across, into, or out of the screen in one direction"
  (Ofcom, paragraph 5; ITU-R, Attachment 1 to Annex 1): exempt. ISO's note 1 calls the same
  motion not harmful, in its own words.

No text says how slow a drift is still stationary, how smooth a flow must be, or over what time
to judge. NHK/JBA says nothing about motion. The Harding FPA manual reports stationary patterns
only and calls a pattern under a camera pan exempt. EA IRIS has no motion classes and applies
25% to every pattern. How does seizurecheck sort a pattern into one of the three classes?

## Decision Drivers

* Each class of the texts must exist, with its own limit.
* The exemption must not swallow a pattern that shakes or reverses.
* Integer arithmetic on what the detector already has
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* Where no source gives a value, the stricter reading that keeps the harmless footage of the
  reference set passing
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md)).

## Considered Options

* No classes: 25% for every pattern
* Stationary and changing only, with no exemption for flow
* Three classes from the polarity flips of the pattern's pixels over half a second
* Three classes from an optical-flow estimate of the pattern's motion

## Decision Outcome

Chosen option: "Three classes from the polarity flips of the pattern's pixels over half a
second", because it gives each class of the texts a test in integers, on data the detector
already holds.

A pattern pixel is light or dark, and it knows its distance to both ends of its stripe along
the scan line. A flip is a pattern pixel whose polarity differs from the frame before, with the
same scan direction. A flip is sided when the stripe the pixel left was at least as wide as the
one it joined. A sided flip is deep when the pixel sat in the middle half of its stripe, and
forward or back by the stripe end it sat closer to. A drifting stripe flips pixels at one of
its ends. A contrast reversal flips every pixel, half of them deep. Flips are summed per tile
over the frames of the last 0.5 s. The [pattern model](../architecture/pattern-model.md#motion)
has the definition per pixel.

```text
present  pattern pixels of the tile in the current frame
with, against    forward and back flips of the scan direction with the most sided flips, in
         the window: the larger and the smaller of the two sums
moved    all flips of the tile in the window
deeps    deep flips in the window
flash    pixels that returned after an absence shorter than 0.5 s, in the window

enough   = present > 0 and 2 * moved >= present
flashing = present > 0 and 2 * flash >= present
flowing  = enough and not flashing and with > 0 and 4 * (with + against) >= moved
           and 4 * against <= with and 4 * deeps <= moved
changing = flashing or (enough and not flowing)
stationary otherwise
```

- A tile is flowing when at least half of its pattern pixels flipped within 0.5 s, at least a
  quarter of the flips have a side in the main direction, the flips against that direction are
  at most a quarter of those with it, and at most a quarter of all flips were deep. The classes exclude each other, and
  a tile that flashes is changing.
- The slow end. Stripes that drift by half a period per second flip half of their pixels within
  0.5 s, whatever the widths of the light and the dark stripes. A slower drift is stationary.
  This is the stricter reading: the pattern meets the 40% limit and is not exempt.
- Motion is judged per tile. Stripes wider than a tile are part flowing and part stationary
  until their edges cross every tile within 0.5 s, so the coarsest patterns flow as a whole only
  from about one period per second. This is the stricter reading too. No other reading was
  measured, and no reference clip holds a pattern large enough to decide.
- The fast end. A step of more than about a sixth of a period per frame flips pixels in the
  middle of a stripe, and the tile is changing. The number follows from the deep share and was
  measured at a period of 20 pixels only, where the limit is a fifth: 4 pixels a frame flow,
  with exactly a quarter of the flips deep, and 5 are changing. At seven frame rates from 20 to
  60 frames per second the test with 4 pixels passes with at most 21.7% of the frame in
  changing tiles, and the test with 5 pixels fails. No standard
  says where smooth flow ends. This end is where the flips
  stop telling a drift from a reversal. At 20 frames per second and above, a drift that fast is
  more than three periods per second, so each point of the pattern also goes light and dark
  more than three times a second, which the flash check judges on its own.
  - One study measured drifts past this end. Binnie, Findlay and Wilkins
    (1985, [doi 10.1016/0013-4694(85)91065-x](https://doi.org/10.1016/0013-4694(85)91065-x))
    found a probability of a response of 0.04 at steps of a quarter and of a third of a period per
    frame, against 0.38 for still stripes, in 10 patients on a 60 Hz display. This does not move
    the limit. The two halves of the pattern drifted toward the fixation point, and a drift of the
    whole field in one direction was not tested.
  - Two papers on television give no reason to relax it either. Harding et al.
    (2005, [doi 10.1111/j.1528-1167.2005.31305.x](https://doi.org/10.1111/j.1528-1167.2005.31305.x))
    say that drifting patterns on television seem about as risky as still ones. Wilkins, Emmett and
    Harding (2005,
    [doi 10.1111/j.1528-1167.2005.01405.x](https://doi.org/10.1111/j.1528-1167.2005.01405.x)) name
    two cases in which drifting patterns may have provoked seizures, though a short freeze of the
    picture may be the cause. They add that on a screen that redraws its picture a drift is hard to
    tell from a vibration.
- A flip tells a side only from the wider of the two stripes. A thin line that moves by more
  than its own width per frame leaves pixels that sat in its middle. Without this rule thin
  lines that drift fast are changing.
- A turn of direction makes the tile changing while both directions are inside the window.
- A pattern that turns about a point in one sense is flowing. The words "into, or out of the
  screen" in Ofcom's and ITU-R's exemption already cover motion whose direction differs across
  the frame, and at each tile a steady turn is the same motion as a drift. The rule does not
  give that class to 60 turning spokes, see
  [ADR 0117](0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md).
- A rule set fails when one pattern has changing tiles with more than 25% of the frame, or
  stationary and changing tiles together with more than 40%. Changing tiles count toward the
  40%, because a pattern that is part stationary and part changing is no less of a pattern.
  Flowing tiles count toward neither.
- NHK/JBA takes the classes and both limits from ITU-R
  ([ADR 0093](0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md)).

Deciding steps. The classes and limits are the texts' own. No source gives the speed, the window
or the shares (steps 1a to 1d), so they are seizurecheck's own. Step 2 ran the 20 generated motion
tests with a smaller and a larger value of each. The results:

- Share of the pattern pixels that must flip, 1/2. With 1/4, stripes three tiles wide that
  drift at half a period per second pass. With 1/1, a drift of one period per second and thin
  lines at 0.75 periods per second fail as stationary.
- Share of the flips with a side, 1/4. With 1/8 nothing changes. With 1/2 both tests with thin
  lines fail as changing.
- Deep share, 1/4. With 1/8 a drift of 4 pixels a frame at a period of 20 fails, and with 1/2 a
  drift of 5 pixels passes. These two tests are the definition of the fast end, so they pin the
  share by construction.
- Flips against the direction, 1/4 of those with it. With 1/8 and with 1/2 nothing changes. No
  generated test pins this share.
- Window, 0.5 s. With 1 s nothing changes. With 0.25 s three flowing tests fail as stationary.
- Without the rule that only the wider stripe gives a side, thin lines that drift 3 pixels a
  frame fail as changing.

The reference clips cannot decide between the values, because none holds a pattern large enough
for its class to matter. The window is the 0.5 s of
[ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md). The generated
tests are seizurecheck's own, so they show that the values do what this record says and not that
the values are right. The shares stay open points of the pattern model. What is left (step 4):
when a flowing pattern is larger than 25% of the frame, the verdict is a pass and the result
carries a warning with the area.

### Consequences

* Good, because a steady pan across a fence or a pattern that scrolls is exempt between the
  slow and the fast end, as the texts say and as Harding FPA does. A pan across boards much
  wider than the gaps is partly changing, see
  [ADR 0117](0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md).
* Good, because oscillation, reversal, a flashing pattern and a turn of direction each land in
  the changing class in the prototype.
* Bad, because the shares of 1/2 and 1/4 have no published source. They are in the open
  points of the pattern model.
* Bad, because a slow steady drift fails at 40% although a viewer may call it smooth flow.
* Bad, because a pan faster than about a sixth of a period per frame is a changing pattern and
  meets the 25% limit.
* Bad, because a drift that the 1985 study found low risk fails above 25% of the frame. Reopen
  this when a study tests a drift of the whole field in one direction at these steps.
* Bad, because coarse stripes need a faster drift than fine ones to flow as a whole.
* Bad, because a pattern that drifts and shakes at once can be flowing when the drift outweighs
  the shake. No test covers it, and it is in the open points of the pattern model.
* Neutral, because a pattern that reverses more than three times a second over a quarter of the
  frame also fails the flash rule. The two checks run on their own.

### Confirmation

Tests the implementation generates, from the
[pattern model](../architecture/pattern-model.md#tests-seizurecheck-must-generate): the whole frame
drifting at one and at three periods per second passes, and at a quarter of a period per second
fails; with a period of 20 pixels a drift of 4 pixels a frame passes and of 5 fails; thin lines
drifting at 0.75 and at 2.8 periods per second pass; stripes three tiles wide pass at one
period per second and fail at half a period per second; 30.6% of the frame oscillating,
reversing once and 7.5 times a second, flashing, and turning back after one second each fail,
and the same over 20.2% passes; rings that grow from the centre pass.

## Pros and Cons of the Options

### No classes: 25% for every pattern

Every pattern would meet the limit for changing patterns, as in IRIS.

* Good, because it is the strictest and the cheapest.
* Bad, because the texts allow a stationary pattern up to 40% and exempt smooth flow, so
  verdicts would fail on content the texts permit.

### Stationary and changing only, with no exemption for flow

A pattern that drifts would be changing.

* Good, because it needs no test of direction.
* Bad, because every pan across stripes would fail at 25%, against the texts' exemption.

### Three classes from the polarity flips of the pattern's pixels over half a second

The test above.

* Good, because it costs one comparison per pattern pixel and a few sums per tile.
* Good, because it needs no motion estimate, which stripes make unreliable: a stripe shifted by
  one period looks the same.
* Bad, because its shares are seizurecheck's own.

### Three classes from an optical-flow estimate of the pattern's motion

A block matcher would give each tile a motion vector per frame, and the class would follow from
the vectors over time.

* Good, because speed and direction would be measured directly.
* Bad, because a regular pattern matches itself at every multiple of its period, so the vectors
  are ambiguous exactly on the content in question.
* Bad, because block matching costs more than the detector itself.

## More Information

The prototype's results for the motion tests are in the
[pattern prototype](../research/pattern-prototype.md). A pattern that turns about a point was
not rendered there and is in the list of tests to generate.

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
