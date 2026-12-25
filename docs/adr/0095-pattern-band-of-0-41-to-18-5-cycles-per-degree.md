---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Stripes count between 0.41 and 18.5 cycles per degree

Narrowed by [ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md): without
a stated viewing condition the coarse end of the band is taken from 9 picture heights, so the
default periods in pixels below no longer hold at that end.

Narrowed by [ADR 0451](0451-pixels-between-shifted-rows-stay-in-their-stripes.md):
a pixel whose rows or columns read a chain finer than the band can still count where the other of
the two reads stripes inside the band and the picture around it shows those stripes without it.

Narrowed by [ADR 0431](0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md):
without a stated viewing condition the fine end of the band is taken from 3 picture heights, 3.06
pixels a pair at 1920 x 1080, not from 3.2 heights and 3.26 pixels.

## Context and Problem Statement

No pattern rule says how wide a stripe may be. A single dark-to-light edge across the frame is
no pattern, and stripes one pixel wide on a 4K screen merge into grey for a viewer at the design
distance. Pattern checks assume a viewing condition of 3.2 picture heights unless the user
states one ([ADR 0022](0022-pattern-viewing-distance-default.md)). Which stripe widths count,
and how do pixels become degrees?

Published values:

- Wilkins, Emmett and Harding (2005) give a risk curve for square-wave stripes. It is zero
  outside 0.41 to 18.5 cycles per degree, peaks at 2.25, and has at least half of the patients at
  risk from 0.63 to 9.8.
- NHK's detector of 1998 found patterns of 0.5 to 4 cycles per degree at 4 picture heights. It
  ran a 2D DFT on blocks of 16 x 16 pixels of a standard-definition picture, and its authors call
  their values in-house and empirical.
- EA IRIS has no limit in degrees. It drops shapes smaller than 0.155% of the frame.
- Harding FPA's current documents give no limit. Its maker's [explanatory notes of
  2004](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf),
  found on 2026-12-23, count stripes of 0.5 to 6 cycles per degree on a screen 10 degrees wide.

## Decision Drivers

* The order of sources in the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md).
* The same picture gets the same verdict at any resolution.
* Floating point only in the setup, integers after it
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).
* No stripe inside the band may be missed because of its orientation.

## Considered Options

* 0.41 to 18.5 cycles per degree, the range where the risk curve of Wilkins 2005 is above zero
* 0.5 to 4 cycles per degree, the range of NHK's detector
* 0.63 to 9.8 cycles per degree, where at least half of the patients are at risk
* No band: any period from 2 pixels to the frame

## Decision Outcome

Chosen option: "0.41 to 18.5 cycles per degree, the range where the risk curve of Wilkins 2005
is above zero", because it is the one published curve of risk by stripe width, and
it is the widest of the published ranges.

Deciding steps. Steps 1a and 1b have nothing: no standard and no test video states a width. Step 1c
gives no single value. Of the three tools with a published description, NHK's detector looked at 0.5
to 4 cycles per degree, IRIS has no range in degrees, and the maker of the Harding FPA gave 0.5 to 6
in 2004. Two tool makers that disagree are no answer, and NHK's authors call their values in-house
and empirical. Step 1d answers with the risk curve.

Step 2 then compared the curve's band with NHK's. It ran on sampled frames of the 23 clips of the
reference media that could be decoded: every fourth frame, each on its own, without the time on
screen. The largest pattern is 1.17% of the frame with the curve's band and 1.07% with
NHK's, far below the lower area limit of 25%, so no verdict can differ. No full run was made
with NHK's band. With no difference in verdicts the stricter value applies, which is the wider
band. The numbers are in the [pattern prototype](../research/pattern-prototype.md#band). The band of
the 2004 notes was found later and was not run. It contains NHK's band and lies inside the curve's.

Pixels to degrees:

```text
default      the video fitted to a 1920 x 1080 display seen from 3.2 picture heights
k          = max(width / 1920, height / 1080)
ppd        = k / degrees(2 * atan(1 / (2 * 3.2 * 1080)))        # 60.32 * k pixels per degree
stated       a screen of w by h millimetres seen from d millimetres
s          = max(width / w, height / h)                        # pixels per millimetre
ppd        = 1 / degrees(2 * atan(1 / (2 * d * s)))
pmin256    = floor(256 * ppd / 18.5 + 0.5)  # shortest period, in 1/256 pixel
pmax256    = floor(256 * ppd / 0.41 + 0.5)  # longest period
pmaxw256   = ceil(pmax256 * 277 / 256)      # longest period measured along a scan line
```

The stated form is that of
[ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md).
At 1920 x 1080 under the default the band is 3.26 to 147.1 pixels per stripe pair, and
`pmaxw256` stands for 159.2 pixels. The limits are computed once per video in 64-bit floats and
rounded half up. Everything after them is integer arithmetic.

The detector measures a period along scan lines in four directions
([ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md)). Along the line closest
to the stripes' normal, a period measures up to `1 / cos(22.5 degrees)` = 1.082 times its true
length. `277 / 256` is that factor. The coarse limit is widened by it so that no stripe inside
the band is missed. The fine limit is tested on the shortest period that any of the four
directions measures at a pixel. That period is the mean over a chain, rounded down to 1/16
pixel, and it counts when `16 * (per16 + 1) > pmin256`, so that the rounding never drops a
period inside the band. Stripes outside the band can therefore count in the worst
orientation: up to 8.2% past the coarse end, down to 0.379 cycles per degree, and up to 8.6% past
the fine end, up to 20.1 cycles per degree, where the factor and the 1/16 pixel add up. This is the stricter
reading of an error the method can't avoid.

A picture height is the height of the 1920 x 1080 display that the video is fitted to. A
portrait video is seen from 3.2 heights of that display, not of its own picture.

One mapping serves the whole frame. It is the mapping at the centre of the screen.

### Consequences

* Good, because a 720p, a 1080p and a 4K file of the same picture get the same band in degrees.
* Good, because stripes too fine to see at the viewing condition never count. This is what
  "clearly discernible" means in size.
* Good, because the band also drops single edges and very coarse bars: at 1920 x 1080, six stripe
  pairs at the coarse limit are 882 pixels wide.
* Bad, because stripes of 4 to 18.5 cycles per degree fail that NHK's detector would not find.
* Bad, because the limit is a cut and the risk curve is not: a pattern at 18 cycles per degree
  counts in full, although few patients respond to it.
* Bad, because the result depends on a viewing condition the file does not state. The report
  prints the assumption (ADR 0022).

### Confirmation

Tests the implementation generates, from the
[pattern model](../architecture/pattern-model.md#tests-seizurecheck-must-generate): stripe periods of
3 and 4 pixels, a mean period of 23/7 pixels, and periods of 159 and 160 pixels at
1920 x 1080, 6 and 8 pixels at 3840 x 2160, 2 and 3 pixels at 1280 x 720, and the same picture
under two stated viewing conditions. A unit test pins
`pmin256`, `pmax256` and `pmaxw256` for these sizes.

## Pros and Cons of the Options

### 0.41 to 18.5 cycles per degree, the range where the risk curve of Wilkins 2005 is above zero

Every stripe pair between 1/18.5 and 1/0.41 degree wide counts in full.

* Good, because the curve comes from measurements on patients and is peer reviewed.
* Good, because it passes nothing that the curve calls a risk.
* Bad, because the ends of the band carry little risk and count like its middle.

### 0.5 to 4 cycles per degree, the range of NHK's detector

Only stripe pairs between 1/4 and 1/2 degree wide count.

* Good, because a broadcaster used it.
* Bad, because the range follows from the block size of that detector, and the paper calls the
  values in-house and empirical.
* Bad, because it passes stripes of 4 to 9.8 cycles per degree, where the curve still has half
  of the patients at risk.

### 0.63 to 9.8 cycles per degree, where at least half of the patients are at risk

The band would end where the curve falls below one half.

* Good, because it leaves out the low-risk ends.
* Bad, because no source names one half as the limit, so the number would be seizurecheck's.

### No band: any period from 2 pixels to the frame

Every repeated light and dark pair would count, whatever its size.

* Good, because it needs no viewing condition.
* Bad, because a verdict would change with the file's resolution for the same picture.
* Bad, because pixel-fine textures and film grain would count as patterns.

## More Information

`60.32` is `1 / degrees(2 * atan(1 / 6912))`: one pixel of a screen 1,080 pixels high seen from
3,456 pixel heights. The curve's zero crossings were evaluated during the research in
[pattern hazards](../research/pattern-hazards.md). The band should be looked at again when a
standard or a test video states a stripe width.

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
