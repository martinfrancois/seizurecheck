---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent; martinfrancois settled on 2026-12-03 that evidence decides whether content fails"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The default pattern band reaches from 3.2 to 9 picture heights

Narrowed by [ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md):
the default takes the fine end of the band from 3 picture heights, not 3.2.

Narrowed by [ADR 0434](0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md): the frame
map reaches 65,535 samples to each end of a stripe, so the coarse stripes of issue 518 below are
stationary.

## Context and Problem Statement

The pattern rules count stripes between 0.41 and 18.5 cycles per degree
([ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)). A file gives stripe widths
in pixels, so the band needs a viewing distance.
[ADR 0022](0022-pattern-viewing-distance-default.md) chose one default, 3.2 picture heights, with
`--screen-mm` and `--viewing-distance-mm` to state another and a warning in the report. It chose
3.2 because it took the closest published distance to be the strictest.

[Issue 428](https://github.com/martinfrancois/seizurecheck/issues/428) shows that this holds for
one end of the band only. A closer viewer sees every stripe wider in degrees. Fine stripes move
into the band, and coarse stripes move out of it at the low end. At 1920 x 1080 the coarse end
was 147.1 pixels a pair. A still grating of 180 pixels a pair over the whole frame, black and
white, 11 pairs, passed ITU-R, Ofcom, ISO and NHK/JBA by default. It failed all of them with a
screen stated at 5 or at 9 picture heights. From 5 picture heights the same stripes are 0.52
cycles per degree, inside the band.

None of the four texts has a band of stripe widths. They limit the pairs, the area and the time
on screen. The band is seizurecheck's reading, taken from the risk curve of Wilkins, Emmett and
Harding (2005). A reading that passes what the words of the rule fail needs evidence that the
picture is harmless for the people who watch it, and those people sit at more than one distance.

Which viewing distances does the default assume for patterns?

## Decision Drivers

* A missed hazard is the worse error. No picture that is pinned as a failure may pass.
* Harmless material must not fail without evidence.
* A distance needs a published source. No number of our own.
* The report says what it assumed, and a stated viewing condition keeps its one distance.
* The same picture gets the same verdict at any resolution, as ADR 0022 and ADR 0095 decided.
* No second scan of every frame.

## Considered Options

* 3.2 picture heights alone
* The fine end from 3.2 picture heights and the coarse end from 9
* The fine end from 3.2 picture heights and the coarse end from 5 or 7
* A second pattern check from a longer distance, reported beside the first
* No coarse end without a stated viewing condition

## Decision Outcome

Chosen option: "The fine end from 3.2 picture heights and the coarse end from 9", because both
distances are published for television at home, every stripe pair that is in the band from any
distance between them counts, and from 9 picture heights the default no longer passes any
pattern that the words of the four texts fail for being coarse.

The published distances:

* ITU-R BT.500-15 (05/2023), Table 1-1: the design viewing distance for a 1920 x 1080 picture is
  3.2 picture heights. The fine end stays there, where ADR 0022 put it.
* ITU-R BT.500-13 (01/2012), section 2.1.2.1: the preferred viewing distance for moving pictures
  at home falls from 9 picture heights for a screen 0.18 m high to 5 for one 0.91 m high and to 3
  or 4 above 1.53 m. The text says the figures can serve standard and high definition alike.
* The ISO 9241-391 draft, informative Annex E, takes its range from that table: 160 cm for a
  screen of 18 cm and 450 cm for one of 90 cm, which are 9 and 5 picture heights
  ([digest](../standards/iso-9241-391-2016.md)). 2026-12-07: the published ISO 9241-391:2016 has
  the same numbers in its informative Annex D, names screen height for them, and cites ITU-R
  BT.500-13 in its bibliography ([ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md)).
* Wilkins, Emmett and Harding (2005) assumed 7 picture heights for the common screens of the time
  and 5 for large ones, and screens of about 10 degrees at the eye
  ([pattern hazards](../research/pattern-hazards.md), section 2). The limits of five and eight
  pairs in the texts come from that proposal.
* NHK's instrument of 1998 looked for patterns from 4 picture heights (the same page, section 3).

9 picture heights is the longest of them. From there the 1920 x 1080 display is 11.3 degrees
wide, which is the geometry the pair limits were written for. One pair at 0.41 cycles per degree
is 2.44 degrees, so 4.6 pairs fit the width and 5.3 the diagonal. A pattern with the six pairs
that ITU-R, Ofcom and NHK/JBA need is therefore always finer than the coarse end from 9 picture
heights. The scan takes the sides of the frame as edges, so eleven stripes across the frame are
six pairs. Upright gratings of 350 and 360 pixels a pair have eleven, the last one cut by the
side, and the scan measures 349.1 pixels a pair, twice the width over eleven stripes, as the
table under More Information shows. Without a stated viewing condition the number of pairs
bounds such gratings, as in the texts, and the band's coarse end takes nothing away from them.

The 3 picture heights that BT.500-13 gives for the largest screens are closer than 3.2. From
there the fine end would be 3.06 pixels a pair in place of 3.26. Issue 428 is about the coarse
end, and this record leaves the fine end as it was.
[Issue 519](https://github.com/martinfrancois/seizurecheck/issues/519) asks for that decision.

The band then is:

```text
default      the video fitted to a 1920 x 1080 display seen from 3.2 to 9 picture heights
k          = max(width / 1920, height / 1080)
ppd        = k / degrees(2 * atan(1 / 6912))            # 60.3186 * k, from 3.2 picture heights
ppd_far    = k / degrees(2 * atan(1 / 19440))           # 169.6460 * k, from 9 picture heights
pmin256    = floor(256 * ppd / 18.5 + 0.5)              # shortest period, in 1/256 pixel
pmax256    = floor(256 * ppd_far / 0.41 + 0.5)          # longest period
```

At 1920 x 1080 that is 3.26 to 413.8 pixels a pair, where it was 3.26 to 147.1. Under a stated
viewing condition `ppd_far` is `ppd` and nothing changes. The tile, the widening of the coarse
limit along a scan line and the fine end stay as ADR 0095 has them.

A report without a stated viewing condition names both distances. A pattern failure gives its
stripe period in cycles per degree from both, because a period can be in the band from one and
outside it from the other.

This replaces ADR 0022. Its default with an override and a warning stays. Its one distance and
the claim that 3.2 picture heights is the strict end are gone. It narrows ADR 0095: the band in
cycles per degree stays, and its default table of periods in pixels is replaced by the one in
the [pattern model](../architecture/pattern-model.md).

### Consequences

* Good, because coarse stripes over the whole frame fail by default when they have the pairs,
  the area, the contrast and the time on screen that the texts name. Gratings of 160, 180, 240
  and 320 pixels a pair at 1920 x 1080 passed and now fail.
* Good, because no picture that is pinned as a failure passes in what was run. The synthetic
  set, the Trace media and the real footage lose no failure, and 159 of the 167 pattern tests
  pass unchanged by default. The other eight come out with another area, span or motion class,
  as the next point says. At the comparison where each first differs, none has a pass in place
  of a failure.
* Bad, because the longer coarse limit changes more than coarse stripes. A scan line now finds
  stripes that it crosses at a slant, where their period along the line was past the old limit,
  and a gap between the old and the new limit no longer ends a chain of edges outright. So the
  area and the motion class of a pattern that was found before can come out a little
  different, in either direction. Measured in the pattern tests, at 640 x 360 the areas of two
  dot pictures move by 467 pixels up and 128 down, stripes of 120 pixels at 45 degrees that
  swing by half a pixel fail for longer, and of 60 turning spokes 51.6% of the frame is in
  stationary and changing tiles where it was 57.9%, with more of it in flowing ones. Those
  tests keep their numbers from a stated 3.2 picture heights, which gives the band this
  record replaces.
* Bad, because in frames wider than about 4,700 pixels the default band now holds stripes more
  than 510 pixels wide. The frame map reaches 255 samples to each end of a stripe, and a pixel
  with both ends out of reach counts as changing
  ([ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md)). Measured
  at 7680 x 4320: still gratings of 1,400 and 1,440 pixels a pair get a changing-pattern failure
  on 27.5% and 29.2% of the frame beside the stationary one, so ISO fails them where its nine
  pairs would pass six. Gratings of 1,280 and 1,360 pixels there, and of 960 and 1,040 pixels
  at 5760 x 3240, come out as the texts say. From 3.2 picture heights alone all of them are
  past the coarse end, 588 pixels a pair at 7680 x 4320, and count for nothing. A stated
  viewing condition with a long distance reaches the same limit, and this record does not
  change that path.
  [Issue 518](https://github.com/martinfrancois/seizurecheck/issues/518) has the numbers.
* Good, because it costs no second scan. The scan compares each period with one longer limit.
* Bad, because the default is no single viewer. A fine pattern can fail for the viewer at 3.2
  picture heights and a coarse one for the viewer at 9, and no one viewer sees both in the band.
  The report gives both figures, and a stated viewing condition gives one viewer's verdict.
* Bad, because coarse stripes in pictures that passed can now count. None of the 29 files of real
  footage has a pattern failure, before or after. Four of the Trace Center's test videos gain
  one, on a mask of seven bars at uneven distances, and two of them passed every broadcast rule
  set before. The tables under More Information have the numbers. Trace's definitions expect a
  pass for those two. Its expectations come from flashes, and no set of its media tests
  patterns.
* Bad, because the stripes of those four videos are weak cases by the numbers of published
  research, which no text took. Their bars stand 192 to 384 pixels apart, which the scan's
  test of neighbouring periods still takes as regular. On two videos the bars differ from the
  background by 20.06 cd/m2, a Michelson contrast of 0.06, and Wilkins, Darby and Binnie (1979)
  found the risk to rise between contrasts of 0.2 and 0.4. On a third the lightest stripe has
  31 cd/m2, below the 50 cd/m2 that Wilkins, Emmett and Harding (2005) proposed. The texts took
  neither number. Ofcom and the ISO draft count stripes that differ by 20 cd/m2 with the darker
  one below 160, and ITU-R takes the difference of a flash
  ([ADR 0094](0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md)). A
  verdict under a text follows the text's number
  ([ADR 0008](0008-standards-text-decides-over-harding.md)), and of the limits only the band
  passed these videos before. Neither the regularity test nor the critical difference changes
  here.
* Neutral, because the versions stay at 1 until the first release
  ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)). The pinned results move
  without a new number.

### Confirmation

`the_band_and_the_tile_are_those_of_the_pattern_model` in
`crates/seizurecheck-core/src/pattern/band.rs` pins the band of five frame sizes by default and
of two stated viewing conditions. `crates/seizurecheck-core/tests/pattern/default_viewing.rs`
holds the gratings: 160 and 180 pixels a pair fail by default and pass from a stated 3.2 picture
heights, 320 and 350 pixels fail with six pairs and 384 pass with five, ISO fails from nine
pairs, and the same holds at 640 x 360, in a portrait frame and at 25 frames per second. Each
test compares the kinds of the pattern failures and the verdict under each rule set. In the
synthetic
set, `band-period-160` now expects a failure, and `viewing-1.6h-period-79` and
`viewing-1.6h-period-80` keep the coarse end on both sides under a stated viewing condition.

## Pros and Cons of the Options

### 3.2 picture heights alone

ADR 0022 as it was.

* Good, because a report describes one viewer.
* Bad, because upright gratings from 160 pixels a pair up to the 349.1 that six pairs measure
  at 1920 x 1080 pass at any contrast and area, while the texts fail them and a viewer further
  away has them in the band: up to 229.9 pixels from 5 picture heights and all of them from 9.

### The fine end from 3.2 picture heights and the coarse end from 9

One band that holds every period that is inside 0.41 to 18.5 cycles per degree from some
distance between the two.

* Good, because both ends are the strict one for their kind of stripe.
* Good, because both distances have a published source, and 9 is the one the ISO draft names.
* Good, because for coarse stripes the default then follows the words of the texts.
* Bad, because the default describes a range of viewers and the report has to say so.

### The fine end from 3.2 picture heights and the coarse end from 5 or 7

The distances of Wilkins, Emmett and Harding (2005).

* Good, because they come from the paper the band comes from.
* Bad, because the coarse end would be 229.9 or 321.8 pixels a pair at 1920 x 1080, which is
  248.7 or 348.2 along a scan line. Of the gratings in the table under More Information, those
  of 300 pixels and more would still pass from 5 picture heights, and those of 350 and 360
  from 7, though the texts fail them and BT.500 and the ISO draft name a longer distance.
* Bad, because nothing published says that 5 or 7 is the longest distance people watch from.

### A second pattern check from a longer distance, reported beside the first

The issue's second proposal: keep 3.2 picture heights for the verdict and report when a pass
rests on it.

* Good, because the verdict keeps one viewer.
* Bad, because the coarse grating still passes, and a pass is what a user acts on.
* Bad, because it needs a second pattern check of every frame.

### No coarse end without a stated viewing condition

Count every period from the fine end up to the frame.

* Good, because it is the texts' rule without a reading.
* Neutral, because for even gratings it gives the same verdicts as the chosen option: fewer
  than six pairs of the coarsest period fit the display from 9 picture heights. It differs for
  stripes of uneven widths. With the chosen option one period past the limit along its scan
  line ends a chain, also when the mean of the chain is below it. Along a row of a 1920 x 1080
  frame the limit is 448 samples, the 447.7 pixels rounded up, so a period of 449 pixels ends
  the chain.
* Bad, because the default would then have no distance behind its coarse end, and the report
  could not say what it assumed.

## More Information

Measured on 2026-12-07 with the command built in the release profile from this change, on still
gratings over the whole 1920 x 1080 frame, 25 frames per second, 2 s, black at code 16 and white
at 235. "By default" has no viewing condition stated. "From 3.2 picture heights" states a
screen of 480 by 270 mm at 864 mm, which gives the band that `main` at af564a40 has by default,
where no period above 159.2 pixels along a scan line counts:

| Pixels a pair | Pairs | Cycles per degree from 3.2 and from 9 picture heights | From 3.2 picture heights | By default |
| --- | --- | --- | --- | --- |
| 140 | 14 | 0.44 and 1.24 | fail | fail |
| 160 | 12 | 0.377 and 1.06 | pass | fail |
| 180 | 11 | 0.346 and 0.97, measured as 174.5 pixels | pass | fail |
| 240 | 8 | 0.251 and 0.71 | pass | ITU-R, Ofcom and NHK/JBA fail, ISO passes with fewer than nine pairs |
| 300 | 7 | 0.204 and 0.57, measured as 295.4 pixels | pass | the same as 240 |
| 320 | 6 | 0.188 and 0.53 | pass | the same as 240 |
| 330 and 340 | 6 | measured as 320 pixels | pass | the same as 240 |
| 348, 350 and 360 | 6 | 0.173 and 0.49, 350 and 360 measured as 349.1 pixels | pass | the same as 240 |
| 384, 420 and 448 | 5 and fewer | 0.157 and 0.44 at 384 | pass | pass |

The real footage, each of the 29 files analysed whole with the same command: no verdict under
any rule set differs from the recorded results, and no file has a pattern failure.

The Trace Center's media, from `crates/seizurecheck-core/tests/flash/trace-reference-results.tsv`
before and after. Four videos change, 16 of 792 rows, all on the mask `f003` or `a003` of
`area_patterns/25pct_screen/`: seven bars over the height of the frame, 64 pixels wide, at 192,
384, 768, 1024, 1216, 1536 and 1792 pixels from the left. In the lower part of the frame, from
row 480 in `f003` and from near row 600 in `a003`, the sixth bar starts at 1472 and is 128
pixels wide. There the bars from the second on stand 384, 256, 192, 256 and 320 pixels apart, each
within 3/8 of its neighbour, and the scan finds one pattern between columns 384 and 1856. It
measures the same stripes in all four videos and under all four rule sets:

| | |
| --- | --- |
| Stripe pairs | 6, one more than the texts allow |
| Stripe period | 267.6 pixels, of which the bar is 64 |
| Cycles per degree | 0.225 from 3.2 picture heights, 0.35 from 5, 0.49 from 7, 0.634 from 9 |
| The curve of Wilkins, Emmett and Harding (2005) | below zero at 0.225 and 0.35, 0.24 at 0.49, 0.50 at 0.634; its peak is 1.06 at 2.25 |

The bars of a video all have one grey at a time. It stays at the darkest level for seven or
eight frames, then changes for two or three. Luminances are for a white of 200 cd/m2. The
pairs, the period and the areas are the same under all four rule sets.

| Video | Bars on background, cd/m2 | Difference, Michelson contrast | Pattern area | Before | After under ITU-R, Ofcom and NHK/JBA | After under ISO |
| --- | --- | --- | --- | --- | --- | --- |
| `30fps_alternating_01/f003c038` | 146.1 on 166.2 | 20.06, 0.064 | 883,200 pixels, 42.6% | pass | fail: stationary and changing pattern | fail: changing pattern |
| `broadcast_30fps_01/a003f031` | 10.3 on 31.2, for single frames 51.6 on 31.2 | 20.93, 0.505 and 20.45, 0.247 | 706,560 pixels, 34.1% | pass | fail: changing pattern | fail: changing pattern |
| `30fps_alternating_01/f003f033` | 49.2 on 69.3, for single frames 90.2 on 69.3 | 20.10, 0.170 and 20.82, 0.131 | 883,200 pixels, 42.6% | fail: luminance flash | fail: luminance flash, stationary and changing pattern | fail: luminance flash, changing pattern |
| `broadcast_30fps_inf01/f003y038_f005cs035` | 146.1 on 166.2, below a second layer that covers the bars above row 720 | 20.06, 0.064 | 529,920 pixels, 25.6% | fail: luminance flash | fail: luminance flash, changing pattern | the same |

What the published evidence says about each:

* `f003c038` breaks each number of the texts by little: six pairs where five may show, 42.6% of
  the frame where 40% may hold a still pattern and 25% a changing one, and a difference of 20.06
  cd/m2 where 20 counts. From 9 picture heights its stripes are where the curve of 2005 gives
  half of its peak. Its contrast of 0.064 is far below the 0.2 from which the study of 1979 saw
  the risk rise. That study did not measure this picture, and no text has a contrast below
  which stripes of 20 cd/m2 do not count.
* `a003f031` has a contrast of 0.5, above the 0.4 of the study of 1979, on 34.1% of the frame.
  Its lightest stripe has 31.2 cd/m2 and for single frames 51.6. The proposal of 2005 and the
  consensus of Harding and others (2005) apply from a lightest stripe of 50 cd/m2, and Ofcom,
  ITU-R and the ISO draft did not take that limit.
* `f003f033` has contrasts of 0.17 and 0.13, just below the 0.2 of 1979, with a lightest stripe
  of 69.3 cd/m2. It failed for a flash before.
* `f003y038_f005cs035` has the stripes of `f003c038` on 25.6% of the frame, 0.6 points above
  the limit for a changing pattern. It failed for a flash before.

Trace's definitions expect `f003c038` to pass every rule set and `a003f031` to pass ITU-R, Ofcom
and ISO. Those expectations come from an analysis of flashes, and no set of the media tests
regular patterns ([Trace test media](../research/trace-test-media.md)). The comparison with
Trace's lists takes the flash verdict, so its counts stay, and
[the page on disagreements](../reference-set/trace-disagreements.md) names the two videos. The
other videos on these masks, and those on the nine bars of `f004` and `a004`, have no pattern
failure.

Look at this decision again when a certifying body or an established analyser publishes the
viewing distance of its pattern check, or when a published study gives the risk of coarse stripes
on screens larger than those of 2005.
