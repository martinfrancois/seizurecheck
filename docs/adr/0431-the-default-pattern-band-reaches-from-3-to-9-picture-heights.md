---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on martinfrancois's behalf under his rule of 2026-12-20 to take the reading that misses fewer hazards when a question is his to decide; not yet confirmed by him"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The default pattern band reaches from 3 to 9 picture heights

## Context and Problem Statement

The pattern rules count stripes between 0.41 and 18.5 cycles per degree
([ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)). Without a stated viewing
condition the band takes its coarse end from 9 picture heights and its fine end from 3.2
([ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)). A closer
viewer sees every stripe wider in degrees, so the fine end comes from the closest distance the
default assumes.

3.2 picture heights is the design viewing distance that ITU-R BT.500-15 (05/2023), Table 1-1,
gives for a 1920 x 1080 picture. [ADR 0022](0022-pattern-viewing-distance-default.md) took it to
be the closest published distance. ITU-R BT.500-13 (01/2012), section 2.1.2.1, is the source of
the coarse end, and its table of preferred viewing distances for moving pictures at home ends
at 3 or 4 picture heights for screens 1.53 m high and more. ADR 0339 noted that 3 is closer than
3.2 and left the fine end as it was.

From 3 picture heights the fine end at 1920 x 1080 is 3.06 pixels a pair, from 3.2 it is 3.26.
Still stripes of 3.06 to 3.26 pixels a pair over the whole frame could pass by default
([issue 519](https://github.com/martinfrancois/seizurecheck/issues/519)).

Which distance does the default take the fine end of the band from?

## Decision Drivers

* A missed hazard is the worse error. When a question is martinfrancois's to decide and he has
  not, the reading that misses fewer hazards is taken and recorded.
* A distance needs a published source. No number of our own.
* Both ends of the default band should rest on sources that agree with each other.
* The same picture gets the same verdict at any resolution, as ADR 0022 and ADR 0095 decided.
* The report says what it assumed.

## Considered Options

* 3.2 picture heights, the design viewing distance of BT.500-15 for 1920 x 1080
* 3 picture heights, the closest preferred viewing distance of BT.500-13
* The design viewing distance of BT.500-15 for the video's own resolution

## Decision Outcome

Chosen option: "3 picture heights, the closest preferred viewing distance of BT.500-13", because
it is the closest distance published for television at home, it comes from the same table as
the coarse end of 9 picture heights, and from it every stripe that counted before still counts.
martinfrancois has not decided this question. The implementing agent took the option that misses
fewer hazards, as his rule for such questions says, and he can reverse it.

The band then is:

```text
default      the video fitted to a 1920 x 1080 display seen from 3 to 9 picture heights
k          = max(width / 1920, height / 1080)
ppd        = k / degrees(2 * atan(1 / 6480))            # 56.5487 * k, from 3 picture heights
ppd_far    = k / degrees(2 * atan(1 / 19440))           # 169.6460 * k, from 9 picture heights
pmin256    = floor(256 * ppd / 18.5 + 0.5)              # shortest period, in 1/256 pixel
```

At 1920 x 1080 `pmin256` is 783 in place of 835, and the band reaches from 3.06 to 413.8 pixels a
pair. Under a stated viewing condition nothing changes. A size shown at takes its fine end from
3,240 CSS pixels in place of 3,456, which narrows
[ADR 0370](0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md) in that number alone.
The coarse end, the tile and the widening of the band's ends stay as ADR 0339 and ADR 0095 have
them.

This narrows ADR 0339: its coarse end and its reasons stay, and its fine end moves from 3.2 to
3 picture heights.

### Consequences

* Good, because stripes of 3.06 to 3.26 pixels a pair at 1920 x 1080 now count. A still grating
  whose pairs are 3.14 pixels wide on average, 18.0 cycles per degree from 3 picture heights,
  fails ITU-R, Ofcom, ISO and NHK/JBA by default, and passes them from a stated 3.2 picture
  heights.
* Good, because both ends of the default band now come from one table of BT.500-13, the table
  the ISO 9241-391:2016 text takes its own distances from.
* Bad, because the band widens its fine end for the rounding of the period: a chain's mean
  period is kept in 1/16 pixel, rounded down, and counts when its upper end is inside the band
  (ADR 0095). With a fine end of 3.06 pixels, a chain of exactly 3 pixels a pair now counts at
  1920 x 1080, 18.8 cycles per degree from 3 picture heights, 1.9% past the band, and so does a
  chain of exactly 2 pixels a pair at 1280 x 720. With a fine end of 3.26 pixels the same
  rounding let chains of 3.25 pixels count, 0.4% past it. With the factor of 1.082 for stripes
  at an angle to the scan lines, ADR 0095 gives stripes up to 8.6% past the fine end at
  1920 x 1080. From 3 picture heights that worst case is 10.3%, up to 20.4 cycles per degree.
  This is the stricter reading that ADR 0095 chose, and the interpretation
  `pattern-band-ends-widened` names it. That interpretation no longer gives a percentage,
  which depends on the frame size.
* Bad, because a pattern failure under the default reports its stripe period in cycles per
  degree from 3 picture heights, 6.25% lower than from 3.2, so the pinned results of every
  failure that gives a period change while its verdict stays.
* Neutral, because the stripes that move into the band are at the fine end, where the risk curve
  of Wilkins, Emmett and Harding (2005), the source of the band, is lowest.

### Confirmation

`the_band_and_the_tile_are_those_of_the_pattern_model` in
`crates/seizurecheck-core/src/pattern/band.rs` pins the band of five frame sizes by default, of
five sizes shown at and of two stated viewing conditions.
`crates/seizurecheck-core/tests/pattern/default_viewing.rs` holds the two tests of this record:
`stripes_finer_than_3_2_picture_heights_allow_fail_without_a_stated_viewing_condition`, bars of
2 and 1 pixels six times and of 2 and 2 pixels once, which fail by default and pass from a
stated 3.2 picture heights, and
`the_default_fine_end_counts_a_chain_from_a_mean_period_of_3_pixels`, stripes of 3 pixels a
pair, which fail by default, and bars whose mean period is 47/16 pixels, which pass.
`the_default_pattern_viewing_distance_is_3_picture_heights` pins the constant.

## Pros and Cons of the Options

### 3.2 picture heights, the design viewing distance of BT.500-15 for 1920 x 1080

ADR 0339 and ADR 0022 as they were.

* Good, because it is the distance at which BT.500-15 says a 1920 x 1080 picture's detail
  is just resolved.
* Bad, because it is not the closest published distance. BT.500-13 has viewers of the largest
  screens at 3 picture heights, and from there stripes of 3.06 to 3.26 pixels a pair are inside
  the band.
* Bad, because the coarse end then comes from BT.500-13 and the fine end from another table.

### 3 picture heights, the closest preferred viewing distance of BT.500-13

The table of BT.500-13 that gives the coarse end of 9 picture heights for the smallest screens
gives 3 picture heights for the largest, and the fine end is taken from there.

* Good, because no published distance for television at home is closer, so the fine end is the
  strict one for fine stripes, as ADR 0339 takes the strict end for each kind of stripe.
* Good, because the band's two ends come from one table.
* Bad, because the rounding allowance of the fine end then reaches chains of exactly 3 pixels a
  pair at 1920 x 1080, which are just outside the band.

### The design viewing distance of BT.500-15 for the video's own resolution

Table 1-1 of BT.500-15 gives a shorter design distance for a picture with more lines, so a
3840 x 2160 video would be seen from closer than a 1920 x 1080 one.

* Good, because each resolution gets the distance its own detail is designed for.
* Bad, because the default fits every video to one 1920 x 1080 display, as ADR 0022 and ADR 0095
  decided, so that the same picture gets the same verdict at any resolution. A distance that
  follows the resolution breaks that.
* Bad, because it describes a viewer of a studio test, not a viewer at home.

## More Information

The synthetic pattern set, run by `every_test_of_the_set_gives_its_expected_verdicts_and_warnings`
before and after: two of its tests change, both from pass to fail under the four rule sets with a
pattern rule.

| Test | Stripes | Cycles per degree from 3.2 and from 3 picture heights | Before | After |
| --- | --- | --- | --- | --- |
| `band-period-3` | 3 pixels a pair at 1920 x 1080 | 20.1 and 18.8 | pass | fail |
| `hd720-period-2` | 2 pixels a pair at 1280 x 720 | 20.1 and 18.8 | pass | fail |

Both are just past the fine end of the band and count by the rounding allowance named under
Consequences. `uhd-period-6`, 6 pixels a pair at 3840 x 2160, keeps its pass: there the fine end
is 1,565/256 pixels and a chain needs a mean of 6.06 pixels or more.

On the Trace media every verdict stays. Each pattern finding there keeps its frames, area and
period, and only its cycles per degree from the nearest distance changes, from 0.225 to 0.211,
the ratio of 3 to 3.2. That alone changes the Trace result digests of ITU-R, Ofcom, ISO and
NHK/JBA. On the 55 real-footage clips of
`docs/reference-set/real-footage-results.toml` none of the 330 verdicts changes. The 29 report
digests change because a report records the analysis versions and the nearest viewing
distance, now 3 picture heights.

Look at this decision again when a certifying body or an established analyser publishes the
viewing distance of its pattern check, or when martinfrancois decides the question.
