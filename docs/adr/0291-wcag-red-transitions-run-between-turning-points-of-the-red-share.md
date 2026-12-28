---
status: accepted
date: 2026-11-29
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# WCAG red transitions run between turning points of the red share

Narrowed by [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): the ITU-R, Ofcom, ISO and NHK/JBA rule sets also count red transitions between turning points, so what this record says of them, that they keep their 66 ms and pass some videos, holds for the Trace Center 2024 proposal alone.

Narrowed by [ADR 0334](0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md): content in 625-line, P3 and BT.2020 primaries has a second red test, the share in BT.709 primaries, and the turning points are followed once under each test with the share of that test. Two saturated reds of the second test can be more than 0.2 apart in BT.2020 primaries, and ADR 0334 says what counts then.

Narrowed by [ADR 0500](0500-red-transitions-are-counted-a-second-time-without-starting-again.md): the transitions are counted a second time without starting the sequence again, and the larger count decides. The cycle whose share turns four times now fails.

## Context and Problem Statement

[ADR 0280](0280-count-synchronized-single-channel-red-excursions.md) made WCAG count a gradual
red flash whose legs change one linear-light RGB component. A gradual flash that changes two
components at once still passed. At 120 frames per second, take a full frame that goes from
sRGB (255, 0, 0) to (255, 60, 225) and back in legs of 16 frames, with green rising early and
blue late. The two colours are 0.2074 apart in CIE 1976 u'v', relative luminance changes by
0.0867, and the frame completes 3.75 flashes a second. No two samples within 66 ms on opposite
sides of the saturated-red test are more than 0.1073 apart, so the sampled reading counts
nothing. Both components change at every step, so the reading of ADR 0280 has no leg to
follow. WCAG analysis version 15 passes the video.
[Issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) asks which samples of such a
path are the two states of a red transition, and when two transitions oppose.

## Decision Drivers

* The WCAG text decides before a borrowed rule does
  ([ADR 0015](0015-four-step-procedure-for-interpretations.md), step 1).
* A gradual red flash on a curved path at 3.75 flashes a second or more must fail.
* A hold, one fade, six changes in a second, an excursion that stays within 0.2, and drifts
  that take a second each must pass.
* No flash that version 15 fails may pass.
* No pinned result on Trace's media may change without a reason per video.
* The state per pixel has a fixed size.
* The chromaticity difference is measured between two colours the pixel showed.
  [ADR 0252](0252-report-the-retained-wcag-red-trajectory-limits.md) rejected readings that
  replace it with the difference of a projected value.

## Considered Options

* Turning points of the red share, beside the single-component reading
* Turning points of the red share, in place of the single-component reading
* Every reversal of the red share is a turning point
* Compare every colour of one excursion with every colour of the next
* Keep the single-component reading alone

## Decision Outcome

Chosen option: "Turning points of the red share, beside the single-component reading", because
it follows from the two notes of the definition, fails the curved gradual flashes tested apart
from the two kinds of path under Consequences, keeps every control and every failure of
version 15, and changes no result on Trace's media.

### The reading and its basis in the text

Note 2 of the
[WCAG 2.2 threshold definition](https://www.w3.org/TR/WCAG22/#dfn-general-flash-and-red-flash-thresholds)
puts a transition "between adjacent peaks and valleys in a plot of relative luminance (or
relative luminance/color for red flashing) measurement against time". A plot against time has
one value per frame. Note 3 names one value of a single state, "R/(R + G + B)", and one value
of two states, "the difference between states" in the CIE 1976 UCS diagram. The
[Understanding page](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html)
calls the two "State 1" and "State 2". Neither page gives a transition a duration, and
neither says how to pick the two states of a gradual change.

seizurecheck plots the red share R/(R + G + B) of each pixel in linear light. The colours at its
peaks and valleys are the states of Note 3. The change between two of them is a red
transition when exactly one has a share of 0.8 or more and the two are more than 0.2 apart in
u'v'. Two saturated reds are never that far apart: for every set of primaries seizurecheck
supports, the saturated reds span at most 0.1832 ([issue 181](https://github.com/martinfrancois/seizurecheck/issues/181)). The share only finds the states.
The difference is still the distance between their chromaticities, which answers the objection
of ADR 0252 to scalar extrema. That record also found no source that selects an axis. Note 3
selects this one, because the share is the only value it gives for one state.

A reversal of the share makes a turning point only when the reversal is a red transition. A
smaller dip inside a rise leaves the rise in place, as
[ADR 0235](0235-wcag-luminance-transitions-follow-adjacent-extrema.md) reads luminance.

A luminance that reverses by less than the threshold cannot hide a larger change, because the
difference grows with the luminance. A red share can. The colour of highest share may lie
nearer to the colours after a reversal than a later red does. So the colour farthest back
since the extreme, which has the lowest share since a peak or the highest since a valley, is a
turning point as well once a later colour is a red transition from it. That transition has the
direction of the one before it. The reversal between the two was no red transition, so the two
do not oppose, and the sequence of transitions starts again at the later one.

### The tracker

Each pixel keeps two colours and the last frame that showed each. One is the extreme: the
colour of highest share since a rise began, or of lowest share since a fall began. The other is
the colour farthest back from the extreme since the pixel showed it. A sample at or beyond the
extreme becomes the extreme. A sample back from it is a red transition when it lies on the
other side of the saturated-red test from the extreme and more than 0.2 from it. The extreme is
then the turning point the transition is measured from, the transition is dated at that sample,
and the sample starts the next extreme. A sample that is a red transition from the colour
farthest back, and not from the extreme, starts the sequence again as the section above
describes. No comparison has a limit of time. Before its first transition a pixel keeps the
colour of its lowest share and the saturated red of its highest share. It compares a red sample
with the first and any other sample with the second.

A frame without light has no red share and no chromaticity. The pixel starts over there, so a
red against black stays with the sampled reading and with luminance.

### The count

The reading of ADR 0280 stays as it is and keeps its count. The new reading has a count of the
same kind. Pixels count together when they share the origins and dates of seven successive
transitions, the first origin lies inside the counting second, a solid block of WCAG's coarse
size changes with them, and their area exceeds WCAG's limit inside one window. The sampled
count runs beside both. Each frame reports the largest of the three counts, and no count adds
to another. Where both gradual readings measure an area over the limit, the failure reports
the area of the single-component reading.

The single-component reading stays because a leg along one component is not always a path
between two turning points of the share. Such a leg can start where the share does not turn,
and a red of higher share can sit before it. Take one frame of blue, 20 frames of
(96, 30, 0), share 0.900, and then legs of 16 frames along green between (96, 0, 33), share
0.885, and (96, 98, 33) at 120 frames per second. The ends of a leg are 0.2244 apart, and
(96, 98, 33) is 0.1665 from (96, 30, 0). Version 15 fails the video on seven legs. A tracker
that follows the share alone and keeps only its extreme holds (96, 30, 0) as the peak for good
and passes the video.

This record narrows ADR 0280, whose limits on legs along different components and on a frame
that changes two components no longer decide a WCAG result alone. It narrows ADR 0252, whose
open trajectory decision it settles for paths whose share turns only at the two colours that
lie farthest apart.

### Consequences

* Good, because the curved flash above fails for red alone. With its last colour at
  (255, 60, 218), which is 0.1999 from the red, it passes, and at (255, 60, 219), 0.2010, it
  fails.
* Good, because seven legs that fit inside a second fail at every frame rate from 23.976 to
  120 and at variable frame times, and legs one frame longer pass.
* Good, because every flash that version 15 fails still fails. Its reading and its count run
  unchanged.
* Good, because the result digest of the 52 WCAG videos of Trace's media is the one of
  version 15, and all 792 pinned verdicts stand.
* Neutral, because five synthetic expectations of version 15 turn from pass to fail under
  WCAG. Four legs along blue and three along green from the same red are seven red
  transitions. A single frame of (255, 1, 1) between legs no longer breaks the sequence. A
  change from red to cyan through a colour 0.1115 from the red counts however long that
  colour is held: at 30 frames per second with two frames of it, at every frame rate with one
  frame more than 66 ms allows, and at variable frame times with 67 ms. The other five rule
  sets keep their 66 ms and pass these.
* Neutral, because an abrupt red flash between two colours with light is now counted by the
  sampled reading and by the reading of the red share. Its failure then rests on pixels that
  changed together, so it no longer lists
  `wcag-concurrent-flash-area` among the readings that were not evaluated. A red against black
  has no red share at the black frame and stays with the sampled reading and that caveat.
* Bad, because a gradual flash whose farthest colour is not a turning point of the share
  still passes. The dark yellow (59, 52, 0) has a share of 0.560. A path from it to
  (128, 0, 64), share 0.808 and 0.2028 away, on to (96, 32, 0), share 0.890 and 0.1418 away,
  and back the same way passes at 3.75 flashes a second. The peak of the share is the red that
  is too close to the yellow, so each rise counts and no fall does, and rises alone do not add
  up. One frame of each of the first two colours in turn fails.
* Bad, because a flash whose share turns more than twice a cycle can still pass. Take the red
  (255, 0, 90), share 0.907, the magenta (255, 0, 248), 0.1876 away, the red (255, 93, 0),
  share 0.901 and 0.2060 from the magenta, and the yellow (143, 143, 0), 0.1650 from the second
  red and 0.2287 from the first. A cycle through the four in legs of 8 frames at 120 frames per
  second passes at 3.75 cycles a second. The rise from the magenta counts and makes the second
  red the peak to measure from, so the fall from the first red to the yellow is not measured,
  and rises alone do not add up. Version 15 passes the cycle as well.
* Bad, because the first leg of a curved flash does not count where the pixel showed a red of
  higher share before and the leg ends less than 0.2 from that red. After (96, 30, 0), a flash
  between (96, 0, 31) and (96, 94, 51) fails from eight legs on, and seven pass.
* Bad, because the limits of ADR 0280 on the count stay. Pixels whose transitions start or
  cross on different dates do not add up, and a first leg that starts before the counting
  second does not count.
* Bad, because WCAG keeps 29 bytes more per pixel for the second tracker, and the storage of a
  second count once an area has a gradual red change. The section on cost has the figures.
* Bad, because WCAG's analysis version rises to 16. The WCAG part of the real-footage
  recordings and the report digests of the 29 whole files
  ([ADR 0290](0290-pin-the-report-digest-of-each-whole-footage-file.md)) are out of date until
  someone records them again.

### Confirmation

Run `cargo test -p seizurecheck-core --test flash -- red`. The tests named
`a_gradual_red_flash_*`, among them `a_gradual_red_flash_along_a_curved_path_counts_without_the_66_ms`,
`a_gradual_red_excursion_must_end_more_than_0_2_from_its_turning_point` and
`one_gradual_red_fade_and_six_gradual_red_changes_pass` hold the reading through the public
Analyzer. `a_flash_along_one_component_counts_after_a_red_of_higher_share` holds the failure
that the share alone loses. `a_gradual_red_flash_whose_farthest_red_is_not_its_share_peak_passes`
pins the limit that stays. `result_digest` holds the results on Trace's media.

## Pros and Cons of the Options

### Turning points of the red share, beside the single-component reading

Plot the red share of each pixel, take the colours at its turning points as the two states,
and keep the reading and the count of ADR 0280 running next to it.

* Good, because both of its tests are the ones Note 3 states, applied to the states Note 2
  describes.
* Good, because no failure of version 15 can be lost: what decided it still runs.
* Bad, because a pixel carries two trackers and an area with gradual red changes two counts.
* Bad, because it does not compare a colour passed on the way to a turning point with the
  colours after that turning point.

### Turning points of the red share, in place of the single-component reading

The same plot and the same turning points, with the tracker of ADR 0280 removed.

* Good, because a pixel carries one tracker of 28 bytes where version 15 had one of 16.
* Bad, because flashes that version 15 fails pass, as the example in the section on the count
  shows. In the offline model, of 6,496 random flashes along one component that follow another
  red and that version 15 counts seven legs on, the share alone counted fewer than seven on 9,
  each with exactly seven legs.

### Every reversal of the red share is a turning point

The same plot, with a turning point at every frame where the share changes direction.

* Good, because it needs no test at a reversal.
* Bad, because a dip of one code value splits a leg in two. On the offline cases it counted 0
  on five gradual flashes with a dip of 0.005 to 0.19 inside each leg, where the chosen
  reading counted 7.

### Compare every colour of one excursion with every colour of the next

Keep every colour a pixel showed while saturated red and compare each with every colour of
the following excursion away from red, and the other way round.

* Good, because it finds the yellow and red example above. No other option compares as many
  colours.
* Bad, because the colours to keep have no fixed bound.
  [ADR 0252](0252-report-the-retained-wcag-red-trajectory-limits.md) records that a convex
  hull has none either, and an earlier experiment with eight kept colours per pixel could not
  decide some paths.
* Bad, because it needs its own rule for when an old colour stops counting.

### Keep the single-component reading alone

Leave ADR 0280 as it is and report curved paths as not evaluated.

* Good, because nothing changes.
* Bad, because the curved flash above passes although Note 3's two tests hold for its two
  colours and seven changes fit in a second.

## More Information

### Offline test before the change

A model of one pixel compared four readings on 73 colour sequences and on the 176 colour lists
of Trace's media that use one mask. The sequences were the 45 trajectories of the earlier
investigation in [issue 181](https://github.com/martinfrancois/seizurecheck/issues/181), arcs at 0.199 and 0.201, and new curved flashes through two legs
or along a diagonal at 30, 50, 60 and 120 frames per second with their controls. The chosen
reading counted 7 on every gradual flash at 3.75 flashes a second or more, apart from three
sequences built like the yellow and red example. It differed from the comparison of every
colour on four such sequences, where it counted 1 against 2 on one and 1 against 7 on three. It counted 0 on a hold, on an
excursion below 0.2 and on drifts of two seconds a leg, 1 on a fade and 6 on six changes.
Showing each frame twice at twice the frame rate changed no count. On the 176 colour lists it
never counted 7 where the sampled reading counted fewer.

A second model has three trackers: one of the share that keeps only its extreme, the one of
this record with the colour farthest back, and version 15's. On 71 of the 73 sequences and on
all 176 colour lists the tracker of this record counted what the one with only the extreme
counted. On the other two, built like the yellow and red example, it counted 5 where the other
counted 1, and the sampled reading counts 7 on both. On the video of the section on the count
with 14 legs, the tracker with only the extreme counted 1 and the other two 7. With curved legs
after the same red, the tracker with only the extreme counted 1, version 15's tracker 0, and
the tracker of this record 7 from eight legs on. On the cycle of four colours in the
consequences, the tracker with only the extreme counted 7, the tracker of this record 1,
version 15's 0 and the sampled reading 1. One bounded tracker did not count both that cycle
and the curved flash after a red of higher share.

### Real footage

The commands of version 15 and version 16 analysed the 29 files of the
[real-footage list](../reference-set/real-footage.md) whole, and the two time ranges whose
pinned WCAG verdict is a pass, with WCAG alone. That is 31 of the 55 pinned cases, with all 18
pinned WCAG passes among them. Every verdict and every failure is the same. 29 reports are
equal apart from the version and the words of the interpretation. On
`DOD_100849516-720x406-800k.mp4`, whole and from 1:00 to 1:10, version 16 counts one red
transition from 63.03 to 63.86 s that version 15 did not, and a stretch with a count of one
ends a frame later, at 61.29 s. The 24 other time ranges, all pinned as WCAG failures, were
not run.

### Cost

A pixel keeps the 16 bytes of the single-component tracker, as in version 15, 28 bytes for
the new one and one more byte for its transition at the newest frame. That is 29 bytes more
per pixel: 60.1 MB at 1920 by 1080 and 240.5 MB at 3840 by 2160. Once an area has a gradual
red change, each count also keeps seven origin and date pairs per pixel, 56 bytes.

Measured with `analysis_speed "WCAG" --content sRGB --frames 60 --repeat 3` on one thread at
1920 by 1080, version 15 and version 16 in turn, three rounds, in the CI container on a
machine shared with other work. The load average fell from 12 to 1 during the run. Each time
is the fastest of the three rounds, and the last column is the difference inside each round:

| Picture | Version 15 | Version 16 | Version 16 less version 15, per round | Peak memory, version 15 | Peak memory, version 16 |
| --- | ---: | ---: | ---: | ---: | ---: |
| still | 14.3 ms | 16.0 ms | 0.0 to 2.2 ms | 181 MiB | 238 MiB |
| flashing | 38.8 ms | 48.1 ms | 2.6 to 12.9 ms | 246 MiB | 301 MiB |
| flashing red | 87.2 ms | 96.3 ms | -1.9 to 9.1 ms | 317 MiB | 367 MiB |
| noise | 187.4 ms | 236.3 ms | 19.3 to 54.1 ms | 333 MiB | 386 MiB |
| pan | 40.4 ms | 49.1 ms | 0.7 to 9.2 ms | 264 MiB | 317 MiB |

The rounds of version 15 alone differed by 20% to 28%, so only the larger differences are
resolved. Noise, where every pixel changes in every frame and both trackers run on each, was
9% to 26% slower. Flashing was 6% to 27% slower. Peak memory rose by 50 to 57 MiB.
