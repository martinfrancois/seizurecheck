# Fixing a failure

What to change in a video so each kind of failure or warning that seizurecheck reports goes away.
seizurecheck finds hazards and writes no corrected copy of a video
([ADR 0026](adr/0026-version-1-scope-files-in-verdicts-out.md),
[ADR 0366](adr/0366-seizurecheck-finds-hazards-and-writes-no-corrected-copy-of-a-video.md)), so
these are edits for your editor, motion tool or game engine.

Two things stay true after every edit:

- **A changed file needs a new check.** seizurecheck analyses the file you give it. The report of
  the old file says nothing about the new one, so check it again
  ([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)).
- **A pass is no promise.** A pass means the new file meets that rule set's limits as
  seizurecheck measures them. Some people react to video that passes every standard
  ([What a pass does not cover](what-a-pass-does-not-cover.md)).

[Reading the output](reading-the-output.md) explains each number in the summary and the reports.
Two transitions make one flash, so "24 transitions a second (max 6)" is twelve flashes where three
are allowed. A count marked with a plus, such as "7+", is a lower bound: the true count can be
higher.

## Luminance flashes

**What the limit measures.** A pixel has a transition when a change in its luminance reaches
the rule set's critical difference. Only the Trace Center 2024 proposal requires the change to
reach that difference within 66 ms. The other five rule sets count such a change between
adjacent turning points in luminance, however long it takes.

The critical difference is 20 cd/m2 or more with the darker state below 160 cd/m2,
or for HDR content with the darker state at 160 cd/m2 or more a Michelson contrast above 1/17
(1/17 or more under WCAG and the Trace proposal). The
[analysis model](architecture/analysis-model.md#rule-sets) has each rule set's numbers. A pixel
fails when more transitions count in the last second than the rule set allows: more than 6, which
is 3 flashes. A frame fails when the pixels over that count, the flash area, cover more than 25%
of the frame under ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA, more than 25% of WCAG's 341
by 256 CSS-pixel window, or 25% or more of the Trace proposal's 416 by 416 window. NHK/JBA has a
relaxed tier for 7 to 10 transitions, with limits of 40 cd/m2 per run and 2 s. A single
[red transition](#red-flashes) in that second on any pixel in the luminance flash area
rules out the tier.

A failure for flashes that move across the picture counts the changes of an object instead of a
pixel: more than 6 in one second, each over the area limit and each
overlapping the last one by more than half, in place or where the object has moved to. No single pixel has to see them
all. The place is read on squares of 8 by 8 pixels, so rows or dots finer than that which light in turn count as one
area. Under NHK/JBA the relaxed tier applies here too, with the same limits: 7 to 10 changes pass while they are
gentle, last no more than 2 s and have no red transition in the same places.

**What to change.**

- Fewer changes a second: remove flashes, or hold each state longer, so no pixel sees more than 6
  transitions in any one second.
- A smaller change in brightness: lower the contrast, or lift the dark state, until the change
  stays below the critical difference.
- A smaller flashing area: shrink the part of the picture that changes, so the flash area covers
  no more than a quarter of the frame or of the window.
- Under NHK/JBA, stay within its relaxed tier: no more than 5 flashes in a second, runs of 40
  cd/m2 or less, and no more than 2 s of it. Remove red transitions on the flashing pixels or
  keep those pixels to 3 flashes per second.

**What the numbers point to.** A failure with 7 transitions in one second, or "7+", needs one
fewer in that second; one with 8 needs two fewer. A failure at 56.2% of the frame is more than
twice the 25% limit, so the flashing area has to shrink to less than half; one at 26% needs only a
little less. Under WCAG and the Trace proposal the share is of the viewing window, not the frame,
so a smaller flashing region inside the window helps directly. A count at the limit marked "at
least" can hide more transitions, so remove more than the figure suggests.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Red flashes

**What the limit measures.** A pixel has a red transition when it goes to or from a saturated red,
a colour whose red share of linear light is at least 0.8, and the colour moves far enough on the
CIE 1976 u'v' diagram. Only the Trace Center 2024 proposal requires a move of 0.2 or more within
66 ms. The other five rule sets count a move of more than 0.2 between turning points of the red
share, however long it takes.

Red transitions count apart from luminance ones, against the same count and area limits:
more than 6 in one second, over the area limit of the frame or window. Red flashes have no
relaxed tier under NHK/JBA.

A failure for red flashes that move across the picture, which the summary calls
`red flashes (moving)`, counts the changes to and from a saturated red of an object instead of a
pixel. It follows them [as it follows changes of luminance](#luminance-flashes).

**What to change.**

- A less saturated red: raise green and blue, or lower red, until the red share falls below 0.8.
- A smaller red area, or fewer alternations per second between red and the colour it changes to.

**What the numbers point to.** A failure at 7 transitions in one second needs one fewer. The area
in the report is the red-flashing area over the count, not every red pixel. If a small patch
flashes too often, shrink it or make it flash fewer times a second.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Scene changes

**What the limit measures.** Only NHK/JBA counts scene changes. A scene change is a frame where at
least 80% of the pixels change by more than 40 cd/m2, or for HDR content with the darker state at
160 cd/m2 or more by more than a quarter of the darker state. More than 3 scene changes in one
second fails. An inversion, where parts of the picture brighten while others darken and neither
part is 80% of the pixels, counts every time, while scene changes in one direction less than a
second apart count once.

**What to change.**

- Fewer cuts in a second: spread cuts out, or merge shots.
- A gentler cut: dissolve or fade over several frames, so no frame changes 80% of the frame by the
  scene-change strength.
- A smaller jump in brightness between the two pictures.
- Avoid inversions, such as a whole-picture negative or a polarity flip, which count every time. A
  dissolve from a picture to its inversion and back counts too, however long it takes.

**What the numbers point to.** A failure that gives 4 scene changes against a limit of 3 needs one
fewer. The area is the most pixels that took part in one scene change, and a scene change needs
80% of the frame, so the failure sits at the least 80%: a dissolve lowers the share in each frame
until no frame reaches it.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Stationary patterns

**What the limit measures.** A regular pattern of clearly discernible stripes that stays still, on
screen for 0.5 s or longer, with more than 5 stripe pairs (ISO 9241-391: more than 8), covering more
than 40% of the frame. ITU-R BT.1702-3, Ofcom, ISO and NHK/JBA have this rule; WCAG and the Trace
proposal have no pattern rule. Neighbouring stripes have to differ by the flash critical difference.

**What to change.**

- Fewer stripe pairs: wider stripes, or fewer of them. A chain of 12 edges is 6 pairs.
- Lower contrast between neighbouring stripes, below the critical difference.
- A smaller pattern, under 40% of the frame.
- Keep it on screen for less than 0.5 s, or make it flow smoothly in one direction, which the
  texts exempt.
- Do not make it change: a changing pattern has the lower area limit of 25%.

**What the numbers point to.** A failure with 42 stripe pairs against a limit of 6 needs at most 5
pairs (at most 8 under ISO). At 44.2% of the frame against 40%, a small reduction is enough. The
pattern area is one connected pattern, so splitting it can bring each part under the limit, but
the parts that together exceed it draw the "patterns that add up" warning below.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Changing patterns

**What the limit measures.** A regular pattern whose stripes change direction, oscillate, flash or
reverse their contrast, on screen for 0.5 s or longer, with more than 5 stripe pairs, covering more
than 25% of the frame. The area limit is lower than for a stationary pattern. ISO 9241-391 judges a
changing pattern as a recommendation and seizurecheck still reports it as a failure.

**What to change.**

- Let it stop changing, if it covers no more than 40% of the frame: a stationary pattern has the
  higher limit of 40%, and under ISO 9241-391 it fails only with more than 8 pairs.
- Fewer stripe pairs, lower contrast, or a smaller pattern under 25% of the frame.
- Remove the oscillation, flash or contrast reversal, or make it flow smoothly in one direction,
  which the texts exempt.
- Keep it on screen for less than 0.5 s.

**What the numbers point to.** A failure at 6 pairs needs one fewer. One at 30% of the frame needs
the pattern under a quarter of it. A pulse or a reversal that keeps the stripes in place counts as
changing, so stopping the motion alone does not make it stationary.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Extended flashing

**What the limit measures.** This is a warning, and it changes no verdict. A frame is near the
limit when the pixels with 4 or more runs in the last second cover more than the rule set's area
limit, or when the pixels with more than 6 runs, over the count limit, cover more than 1.5% of the
frame. Luminance flashes and red flashes count, each on its own. ITU-R BT.1702-3, Ofcom and
ISO 9241-391 warn when that holds for at least 80% of any five-second span. Their texts say that
flashing for more than five seconds may be a risk even within the limits, and set no limit.

**What to change.**

- Break the flashing with a pause: a five-second span needs 80% of its time near the limit, so keep
  flashing near the limit to less than four seconds in any five.
- Reduce the area or the count, so the pixels with 4 or more runs stay within the area limit and
  those with more than 6 within 1.5% of the frame. A small area flashing more than three times a
  second passes, but it still draws the warning when it lasts.
- Fix the failure first, if there is one: the warning sits beside flashing that is already close to
  a limit.

**What the numbers point to.** The warning gives its time span and the largest area among its
frames against the area limit. If that area is just over the limit, a small reduction helps. If it is
within the limit, flashing over the count limit on more than 1.5% of the frame drew the warning, so
flash less often there. A long span needs a longer pause, not a smaller flash.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Large flash within the area limit

**What the limit measures.** This is a warning, and it changes no verdict. A place in the picture
flashed more than three times within a second, on an area the rule set allows because it is at most a
quarter of the frame. On the screen and from the nearest distance the report assumes, that area covers more than
0.006 sr of the view, the area that a consensus of 2005 gives beside that quarter.

**What to change.**

- Slow the flashing to three flashes a second or fewer.
- Make the flashing area smaller.
- Reduce the difference between the bright and the dark state to less than the critical difference.
- If you know the screen, state it with `--screen` and `--distance`. A smaller or more distant screen
  can take the warning away, because the flash then covers less of the view.

**What the numbers point to.** The warning gives its time span, the largest area as a share of the
frame and the solid angle it covers. At twice the 0.006 sr, half the area or 1.4 times the distance
brings it to the limit.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Possible flash on a moving object

**What the limit measures.** This is a warning, and it changes no verdict. The lit area of the
picture went up and down more than six times within a second, each time by more than a quarter of
the frame, or a tenth under WCAG 2.3.1 and the Trace Center 2024 proposal. The places that flashed
that often themselves are too few to count, and the flashes overlap too little to be counted as one
object, so no flash limit is broken where seizurecheck measures it. An object can flash while it moves, or lights in different places can flash in turn.

**What to change.**

- Play the passage. If something flashes while it moves, treat it as a flash: a viewer whose eyes
  follow it sees every one.
- Slow the flashing to three flashes a second or fewer, or keep the object lit while it moves.
- Reduce the difference between the bright and the dark state to less than the critical difference.
- Make the object smaller.

**What the numbers point to.** The warning gives its time span and the most area that went bright or
dark at once, estimated from a sample of the pixels. It gives no place, because an object that moves
can be anywhere in the picture during the passage.

A changed file without the warning can still hold a smaller flash that moves, so look at the passage
again. A changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Relaxed tier

**What the limit measures.** This is a warning under NHK/JBA, and it changes no verdict. The
flashing in the warning's time span stays within the limits only under rule 1 (3): above 6
transitions, at most 10, which is 5 flashes in a second, runs of no more than 40 cd/m2, or a
quarter of the darker state for HDR content, and no more than 2 s. No pixel in the luminance
flash area has a red transition in the same second. Other flashing can still fail the video.

**What to change.**

- Bring the count to 6 transitions or fewer in each second.
- Reduce the runs' strength to 40 cd/m2 or less.
- Keep the flashing under 2 s.
- Or accept it: the tier is a pass for that span, and the warning does not change the verdict.

**What the numbers point to.** The count reads "(more than 6)" where the tier applies, and the
failure names the tier limit it breaks, such as runs of more than 40 cd/m2 on 50% of the frame
against a limit of 25%. The duration is given from the first transition to the latest one.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Patterns that add up

**What the limit measures.** This is a warning, and it changes no verdict. No single pattern is
over an area limit, but the patterns of one frame together are. seizurecheck measures each
connected pattern on its own.

**What to change.**

- Remove one of the patterns, or reduce the total striped area.
- Lower the contrast, so fewer stripes are counted.
- If the patterns are one pattern split in two, treat them as one: the total is what the
  warning is about.

**What the numbers point to.** The warning gives its time span and the area it is about against
  the limit that area is over. A total just over the limit needs only a small reduction.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Uncounted pattern

**What the limit measures.** This is a warning, and it changes no verdict. For 0.5 s or longer,
stripes over 25% of the frame were not counted, because they do not continue from one line to the
next or because they cross like a checkerboard. The pattern check could not judge them, so the
verdict says nothing about that pattern.

**What to change.**

- Make the stripes continue from one line to the next.
- Avoid checkerboard crossings, where the stripes change direction from line to line.
- Keep the pattern under a quarter of the frame, or on screen for less than 0.5 s.

**What the numbers point to.** The warning gives the share of the frame with stripes that do not
continue and the share that cross like a checkerboard. The larger share is what to fix first.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Flowing pattern

**What the limit measures.** This is a warning, and it changes no verdict. A pattern over 25% of the
frame flows smoothly in one direction, which the texts exempt from their pattern limits.

**What to change.**

- Nothing is needed for the verdict. To remove the warning, reduce the area under 25% of the frame
  or lower the contrast.
- Keep the flow smooth and in one direction. A reversal or an oscillation can make the pattern
  changing, which has a lower limit.

**What the numbers point to.** The warning gives its time span and the area it is about against
the limit that area is over.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).

## Short pattern

**What the limit measures.** This is a warning, and it changes no verdict. A pattern over 25% of the
frame left before it had been on screen for 0.5 s. The texts give no such time, and seizurecheck
counts a pattern from 0.5 s on, so it could not judge this one.

**What to change.**

- Remove it, or keep it under a quarter of the frame.
- Leave it on screen for 0.5 s or longer if you want it judged, and then expect the pattern check
  to give it a verdict, which can be a failure.

**What the numbers point to.** The warning's time span is shorter than half a second. The
pattern is short, not small, so its size is not what to change.

Check the changed file again: a changed file needs a new check
([issue 470](https://github.com/martinfrancois/seizurecheck/issues/470)), and a pass is still no
promise ([What a pass does not cover](what-a-pass-does-not-cover.md)).
