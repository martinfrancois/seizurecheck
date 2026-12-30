# Pattern model

How seizurecheck finds regular patterns and how a measurement becomes a verdict under each rule set
that restricts them. This page is the design of the pattern check in `seizurecheck-core`. A
maintainer can implement the check from it, or audit the code against it, with no other source
than the standards themselves.

Status: implemented. The page was written as the design before the code, and the `pattern`
module of `seizurecheck-core` implements it. Before the code, a throwaway prototype tested every
choice on this page that a generated video can test. It got 118 of 118 generated tests right, and
all 23 reference clips it could decode passed.
[Pattern prototype](../research/pattern-prototype.md) holds the measurements, the candidate
values that lost, and the definition of every generated test. Flashes are on the
[analysis model](analysis-model.md) page. The pattern check reads the luminance planes that page
defines and reports through the same result.

What each standard says is in the digests under [standards](../standards/). The published
science and the tools are in [pattern hazards](../research/pattern-hazards.md).

## How to read this page

- The terms are those of the [analysis model](analysis-model.md#how-to-read-this-page): rule
  set, photometric model, critical difference, interpretation, the steps 1a to 1d, 2, 3 and 4
  of the [four-step procedure](../adr/0015-four-step-procedure-for-interpretations.md).
- A stripe is a run of pixels along a scan line that is light or dark against its neighbours. A
  stripe pair is a light stripe and the dark stripe next to it. seizurecheck measures a regular
  pattern as a run of stripe pairs with similar periods that continues on the neighbouring scan
  lines. The sections below give each of those words a number.
- Stricter reading, as a deciding step: steps 1a to 1d give nothing. Every generated test
  that expects a pass and all 23 decoded clips pass under the reading that fails more content,
  so they pass under the other reading too, and none of their verdicts changes between the two.
  Step 2 then takes the stricter one. The other reading was run only where the page says so.
  Each such reading is a row of the [interpretations](#interpretations-and-what-decided-them),
  which a result lists when its verdict relied on it, and a row of the
  [open points](#open-points-for-measurement-on-real-footage) (step 4).
- A picture height is the height of the 1920 x 1080 display that the video is fitted to. A
  video of another shape, such as a portrait one, is seen from 3 to 9 heights of that display
  and not of its own picture.
- Luminance is an integer in units of 1/65,536 cd/m2 on the screen a rule set assumes, as
  photometry produces it. Lengths are in pixels of the video. Time is the exact rational
  timestamp of a frame.
- No public test video for patterns exists. Every expected result on this page is seizurecheck's
  own, derived from the texts and the interpretations named here.
- ISO 9241-391 is restated in our own words with clause numbers of the 2016 text and never
  quoted.

## Rule sets

Decision record:
[ADR 0093](../adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md).

| Item | ITU-R BT.1702-3 | Ofcom Annex 1 | ISO 9241-391:2016 | NHK/JBA 2020 |
| --- | --- | --- | --- | --- |
| Clause | Annex 1, Guideline 2; numbers in Attachment 1 to Annex 1 (informative) | paragraphs 5 and 5.1 | 5.3, a recommendation | rule 3, no numbers |
| Orientation and shape | any orientation, parallel or radial, curved or straight, and rows of repeated elements such as dots (Guideline 2) | the same (paragraph 5) | any direction, parallel or radial, curved or straight (5.3 a)) | stripes, spirals and concentric circles as examples (rule 3); otherwise as ITU-R (step 1a) |
| Stripe pairs, stationary pattern | more than 5 | more than 5 | more than 8 | more than 5 (step 1a) |
| Stripe pairs, changing pattern | more than 5 | more than 5 | more than 5 | more than 5 (step 1a) |
| Area, stationary pattern | more than 40% of the frame | more than 40% | more than 40% | more than 40% (step 1a) |
| Area, changing pattern | more than 25% | more than 25% | more than 25% | more than 25% (step 1a) |
| Smooth flow in one direction | exempt | exempt | not harmful (note 1) | exempt (step 1a) |
| Critical difference between stripes | as for a flash under Guideline 1 | darker below 160 cd/m2, 20 cd/m2 or more | darker below 160 cd/m2, 20 cd/m2 or more | as for a flash under rule 1 (2) (step 1a) |
| Time on screen | 0.5 s or longer (step 1a) | 0.5 s or longer (step 1a) | 0.5 s or longer | 0.5 s or longer (step 1a) |
| Checkerboards | not counted (step 1a) | not counted (step 1a) | not counted (note 2) | not counted (step 1a) |

WCAG 2.2 Success Criterion 2.3.1 and the Trace Center 2024 proposal have no pattern rule. A
result for either says so and runs no pattern check. WCAG's exemption for fine balanced patterns
belongs to its flash rule and is in the analysis model.

- ITU-R's Guideline 2 is the rule and has no numbers. The numbers of its informative attachment
  are the standard's own and apply.
- NHK/JBA asks that regular patterns not occupy most of the screen. Every number in its column
  is ITU-R's, by step 1a. NHK's own detector of 1998 used 30% of the screen, a value its authors
  call in-house and empirical, which ranks after a standard's number.
- A pattern over the limits of ISO 5.3 is a failure of the ISO rule set. The failure says that
  the clause is a recommendation.

### Critical difference

Decision record:
[ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md).

Two neighbouring stripes with luminance `lo` and `hi` differ critically when:

| Rule set | SDR content | HDR content (PQ, HLG) |
| --- | --- | --- |
| ITU-R | `lo < 160` and `hi - lo >= 20` | the same, or `lo >= 160` and `17 * (hi - lo) > hi + lo` |
| Ofcom, ISO | `lo < 160` and `hi - lo >= 20` | the same, or `lo >= 160` and `17 * (hi - lo) > hi + lo`, the limit taken from ITU-R ([ADR 0333](../adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md)) |
| NHK/JBA | `hi - lo >= 20` | `lo < 160` and `hi - lo >= 20`, or `lo >= 160` and `8 * (hi - lo) > lo` |

These are the flash critical differences of the
[analysis model](analysis-model.md#boundaries-as-encoded), in cd/m2. The luminance of a pixel
comes from the rule set's photometric model. The two HDR forms of ITU-R and NHK/JBA are the same
inequality.

"Clearly discernible" (Ofcom, paragraph 5; ITU-R, Attachment 1 to Annex 1) has no measure in any text. On
this page a stripe is clearly discernible when it differs critically from its neighbours and its
width lies in the band of the next section.

Contrast has no tolerance. Every edge of a chain must reach the critical difference on its own.
The stripes of one chain may differ among themselves in luminance: a chain of stripes at 60, 90
and 200 cd/m2 on black counts like one of equal stripes, because the texts limit the difference
between a dark bar and a light bar and ask for nothing more.

### Boundaries as encoded

| Wording | Encoded as |
| --- | --- |
| "more than five light-dark pairs of stripes" (Ofcom, paragraph 5); "more than five light and dark pairs" (ITU-R, Attachment 1 to Annex 1) | a chain of 12 or more edges: `pairs >= 6` |
| more than 8 pairs when stationary (ISO 5.3 b), restated) | a chain of 18 or more edges: `pairs >= 9` |
| "more than 40% of the displayed screen area" (Ofcom, paragraph 5.1 (i); ITU-R, Attachment 1 to Annex 1) | `5 * area > 2 * total` |
| "more than twenty five per cent of screen area" (Ofcom, paragraph 5.1 (ii)); "more than 25% of the displayed screen area" (ITU-R, Attachment 1 to Annex 1) | `4 * area > total` |
| "below 160 cd.m-2 and differs from the lighter bars by 20 cd.m-2 or more" (Ofcom, paragraph 5.1 (iii)) | `lo < 160` and `hi - lo >= 20` |
| lasting 0.5 s or longer (ISO 5.3 d), restated) | `2 * (end - first) >= 1 s` on rational time |

ISO 5.3 has the same pair wording for a changing pattern, the same two area limits and the
same luminance limit as Ofcom, restated here and encoded the same way.

## The check in one pass

Each frame goes through these stages once, after photometry.

```text
luminance plane (per photometric model)
  -> scan                 per direction: edges, chains, per-pixel maps
  -> frame map            per pixel: stripe pairs, period, polarity; band, coherence and
                          checkerboard tests per tile
  -> time on screen       per pixel: first and last frame as part of a pattern
  -> motion               per tile: stationary, changing or flowing over the last 0.5 s
  -> pattern area         per connected pattern and rule set: pixels per motion class
  -> events               per rule set: failures and warnings
```

A **pattern detector** is one combination of photometric model, critical difference and
viewing condition. Rule sets with equal parameters share one detector and all of its state.
ISO differs from Ofcom only in the pair counts of the last stage, so the two always share a
detector.

| Content | Detectors |
| --- | --- |
| sRGB | ITU-R, Ofcom and ISO share one; NHK/JBA has its own |
| SDR video | ITU-R (BT.1886); Ofcom and ISO (table model); NHK/JBA (BT.1886, its own difference) |
| PQ and HLG | ITU-R, Ofcom, ISO and NHK/JBA share one; until a pixel goes above 200 cd/m2, NHK/JBA also counts with its numbers for SDR content, in a detector of its own |

NHK/JBA's SDR difference finds an edge that ITU-R's does not only where the darker stripe is at
160 cd/m2 or above, so the lighter one is at 180 or above. On a frame whose largest luminance is
below 180 cd/m2 the two frame maps are identical. seizurecheck does not use that: rule sets share a
detector only when they read the same luminance plane with the same critical difference, the
same fewest pairs, the same reading of checkerboards and the same time on screen, so the NHK/JBA
detector scans every frame of SDR video itself.

## Viewing condition and band

Decision records:
[ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md) and
[ADR 0431](../adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md) for the default viewing condition,
[ADR 0070](../adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md)
for a stated one,
[ADR 0442](../adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md)
for a screen stated by its diagonal,
[ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) for the band.

A stripe pair counts when it is between 1/18.5 and 1/0.41 degree wide for the viewer: 0.41 to
18.5 cycles per degree. Outside that range the risk curve of Wilkins, Emmett and Harding (2005)
is zero (step 1d). The curve peaks at 2.25 cycles per degree. seizurecheck applies the band as a
cut and gives every stripe inside it the same weight.

```text
default      the video fitted to a 1920 x 1080 display seen from 3 to 9 picture heights
k          = max(width / 1920, height / 1080)
ppd        = k / degrees(2 * atan(1 / 6480))            # 56.5487 * k, from 3 picture heights
ppd_far    = k / degrees(2 * atan(1 / 19440))           # 169.6460 * k, from 9 picture heights
stated       a screen of w by h millimetres seen from d millimetres (ADR 0070)
s          = max(width / w, height / h)                 # pixels per millimetre
ppd        = 1 / degrees(2 * atan(1 / (2 * d * s)))
ppd_far    = ppd
diagonal     a screen of diagonal D seen from d millimetres (ADR 0369, ADR 0442)
w, h       = the picture of the frame's own shape at D, each side rounded up to a micrometre
ppd        = as for a stated screen of w by h
w', h'     = a 16:9 screen of diagonal D turned the other way from the frame, each side
             rounded down to a micrometre: 9 * D / sqrt(337) by 16 * D / sqrt(337) when
             width >= height, else 16 * D / sqrt(337) by 9 * D / sqrt(337)
ppd_far    = as for a stated screen of w' by h'
range      either screen seen from d to e millimetres (ADR 0590)
ppd        = as above from d
ppd_far    = as above from e
pmin256    = floor(256 * ppd / 18.5 + 0.5)              # shortest period, in 1/256 pixel
pmax256    = floor(256 * ppd_far / 0.41 + 0.5)          # longest period
pmaxw256   = ceil(pmax256 * 277 / 256)                  # longest period along a scan line
tile       = max(8, (2 * width + 120) div 240, (4 * height + 135) div 270)
```

| Frame | `ppd` | `ppd_far` | `pmin256` | `pmax256` | `pmaxw256` | Band in pixels | `tile` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1920 x 1080 | 56.55 | 169.65 | 783 | 105,925 | 114,615 | 3.06 to 413.8 | 16 |
| 3840 x 2160 | 113.10 | 339.29 | 1,565 | 211,851 | 229,230 | 6.11 to 827.5 | 32 |
| 1280 x 720 | 37.70 | 113.10 | 522 | 70,617 | 76,410 | 2.04 to 275.8 | 11 |
| 720 x 576 | 30.16 | 90.48 | 417 | 56,493 | 61,128 | 1.63 to 220.7 | 9 |
| 1080 x 1920 | 100.53 | 301.59 | 1,391 | 188,312 | 203,760 | 5.43 to 735.6 | 28 |
| 1920 x 1080 on a screen of 480 x 270 mm seen from 432 mm | 30.16 | 30.16 | 417 | 18,831 | 20,376 | 1.63 to 73.6 | 16 |
| 1920 x 1080 on the same screen seen from 1,728 mm | 120.64 | 120.64 | 1,669 | 75,325 | 81,505 | 6.52 to 294.2 | 16 |
| 1920 x 1080 on the same screen seen from 432 to 1,728 mm | 30.16 | 120.64 | 417 | 75,325 | 81,505 | 1.63 to 294.2 | 16 |
| 1080 x 1920 on a screen with a diagonal of 27 in seen from 700 mm | 39.24 | 69.77 | 543 | 43,562 | 47,136 | 2.12 to 170.2 | 28 |

- Without a stated viewing condition the fine end comes from 3 picture heights and the
  coarse end from 9, the closest and the longest distance published for television at home. A
  closer viewer sees every stripe wider in degrees, so each end is taken from the distance that
  puts the most stripes inside it. From 9 picture heights the display is 11.3 degrees wide and
  holds 4.6 pairs of 0.41 cycles per degree, fewer than the six pairs of the strictest
  pattern rule. By default the number of pairs therefore bounds coarse stripes, and the coarse
  end of the band takes no pattern away from the rules.
  [ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md) records
  the decision for the coarse end and [ADR 0431](../adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md) for the fine end.
- The last four numbers are the only floating-point results of the pattern check that a verdict
  depends on. They are computed once per video in 64-bit floats with the `libm` crate, as the
  lookup tables are. A failure also reports its periods in cycles per degree, computed from
  `ppd` in 64-bit floats, and from `ppd_far` as well where it differs. Those figures decide
  nothing.
- A scan line measures a stripe's period along the line. Among the four scan directions one is
  always within 22.5 degrees of the stripe's normal, and along it the period measures at most
  `1 / cos(22.5 degrees)` = 1.082 times its true length. `277 / 256` is that factor.
  `pmaxw256` widens the coarse limit by it, so that no stripe inside the band is missed. The
  fine limit is tested on the shortest period that any direction measures at the pixel, except
  for the masked pixels of the section "Frame map"
  ([ADR 0451](../adr/0451-pixels-between-shifted-rows-stay-in-their-stripes.md)). That
  period is a mean over a chain, rounded down to 1/16 pixel, so the test adds the 1/16 back:
  a period counts when `16 * (per16 + 1) > pmin256`. At 1920 x 1080 that is every chain with a
  mean period of 3 pixels or more, against a band end of 3.06.
  Stripes outside the band can count in the worst orientation: up to 8.2% past the coarse end,
  down to 0.379 cycles per degree, and up to 10.3% past the fine end, up to 20.4 cycles per
  degree, where the factor of 1.082 and the 1/16 pixel add up. This is the stricter reading.
- One mapping serves the whole frame, the one at the centre of the screen.
- `tile` is the side of the square tiles used for the tests per tile: 16 pixels scaled with the
  frame and rounded half up, at least 8. Tiles start at the top left corner. The tiles of the
  last row and column can be cut by the frame's edge. A tile depends on the frame's size only.
  It is not the window of the flash check, which stands for a 10 degree field.
- A result without a stated viewing condition lists the interpretation
  `pattern-default-viewing-distance` of ADR 0431, and the report names the assumed 3 to 9
  picture heights.
- A size shown at, `--shown-at WxHpx`, keeps those distances, 3,240 to 9,720 CSS pixels of a
  1920 x 1080 display, with the frame at W x H CSS pixels: the fine end of the band takes the
  smaller of the frame's pixels per CSS pixel across and down, and the coarse end the larger, so a
  stripe that is in the band in either direction of a stretched file counts. Its figures in
  cycles per degree are then bounds, not the figure of the stripe's orientation. The result lists
  `pattern-distance-at-a-size-shown-at`
  ([ADR 0370](../adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md)).
- A diagonal, `--screen 27in`, leaves the screen's shape open. The picture of the frame's own
  shape is the largest a screen of that diagonal shows, and the fine end comes from it. The
  coarse end comes from a 16:9 screen of the diagonal turned the other way, upright for a
  landscape or square frame and lying for a portrait one, which shows the frame smaller than any
  other 16:9 screen of that diagonal. A failure gives its periods in cycles per degree on both
  pictures, and the result lists `pattern-coarse-end-on-a-16-9-screen`
  ([ADR 0442](../adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md)).
- A range of distances, `--distance 50cm..150cm`, takes the fine end from the nearest and the
  coarse end from the farthest, as the default does. A failure gives its periods in cycles per
  degree from both, and the result lists `pattern-band-over-a-range-of-distances`
  ([ADR 0590](../adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md)).

## Scan

Decision record:
[ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md).

The scan runs over every line of four directions: rows left to right (H), columns top to
bottom (V), diagonals down and right (D1), and diagonals down and left (D2). One step along a
row or a column is 256 units of 1/256 pixel, one step along a diagonal 362. Every pixel lies on
exactly one line of each direction.

### Rows of separated dots

Before the scan, the detector looks for a turned square lattice in a 64 by 64 center patch.
The patch must have two luminances, with the less common one on less than a third of its pixels.
The detector tests integer displacements up to 32 pixels long. It shifts the patch by one pitch
along each lattice axis and counts foreground pixels in the overlapping parts of both copies.
For a shift whose larger absolute component is `s`, the allowed mismatch fraction is
`max(1/6, min(1/2, 2/s))`. This allows for rounding the pitch to whole pixels. At half a
pitch along either axis and at either diagonal midpoint, at least seven eighths must differ
at one of the equally near integer samples. A sparse grating also repeats along two
directions, but fails the diagonal gap test.

Among candidates within two pixels of the first matching component magnitudes, choose the
lowest combined mismatch on both axes, checking both slope signs. When the major-axis
component is at most ten pixels, fit a quarter-pixel displacement against one through four
periods. The estimated pitch must lie in the viewing band's limits. Every 64 by 64 patch
covering the frame must agree on the displacement and both luminances. An axis or diagonal
estimate skips projection only if its integer shift repeats the center patch exactly.

For a match between scan directions, a pixel takes the dot luminance if any of four samples
a quarter pitch apart along its row has that luminance. Each sample chooses the nearest pixel
center among equivalent sites up to two pitches away in either direction, breaking ties by
the shortest displacement. Otherwise it takes the background luminance. The scan and motion
stages read those rows on the original grid. ADR 0237 records the choice.

For a verified lattice, the frame map also checks one integer pitch along the dot row
when its ordinary coherence neighbour fails. A neighbour perpendicular to the chosen scan
direction crosses fine rows between scan directions and breaks their connected area. The neighbour still needs a strong
chain of the same polarity in the same scan direction. The coherence threshold and
checkerboard test apply as before. ADR 0245 records this use of the verified geometry.

In a repeated two-tone picture, the centre patch can supply a pitch for an enclosed panel.
A coarse sample proposes a square lattice. A common radius must separate every foreground
sample from every background sample in the ink bounds. The detector measures connected
rows inside a margin of seven quarters of the fitted pitch on each side. This leaves every
counted cell and its four disks inside the verified rectangle. Pair thresholds, the viewing
band and the denominator are the original frame's. [ADR 0285](../adr/0285-measure-rows-inside-a-held-dot-rectangle.md)

### Edges

Along a line with samples `v[0..n]`, edges come from tracking the extreme of the current stripe.
`crit(lo, hi)` is the rule set's critical difference.

```text
mode = none; lowest = highest = v[0]
for i in 1..n:
    if mode == none:
        lowest = min(lowest, v[i]); highest = max(highest, v[i])
        if crit(lowest, v[i]):        edge at i, rising;  mode = light; ext = v[i]
        else if crit(v[i], highest):  edge at i, falling; mode = dark;  ext = v[i]
    else if mode == light:
        if v[i] > ext:                ext = v[i]
        else if crit(v[i], ext):      edge at i, falling; mode = dark;  ext = v[i]
    else:
        if v[i] < ext:                ext = v[i]
        else if crit(ext, v[i]):      edge at i, rising;  mode = light; ext = v[i]
```

An edge at `i` means that sample `i` is the first of a new stripe. Edges alternate between
rising and falling. A stripe's luminance is its extreme, so a soft edge or a sine profile has an
edge once the luminance has left the peak by the critical difference.

Then every edge but the two the frame's edges add (see Chains) moves to the middle between the
extremes `a` of the stripe before and `b` of the stripe after
([ADR 0207](../adr/0207-an-edge-lies-at-the-middle-between-its-two-stripes.md)):

```text
past(i) = 2 * v[i] >= a + b   for a rising edge
          2 * v[i] <= a + b   for a falling edge
from the sample the scan found: while past(i - 1), i = i - 1; or else, until past(i), i = i + 1
```

The edge lands on the first sample of the run of samples past the middle that holds the sample
the scan found, or else on the first sample past the middle after it. A sample before that run
that noise lifts past the middle does not pull the edge back to it.

The sample that differs critically lies on the far shoulder of a soft edge. When compression
makes the edge sharper or softer, the shoulder moves and the middle stays, so an edge whose
steepness alone changes stays in place, and the light and dark stripes of an even pattern have
the same width.

### Chains

The frame's edge ends the stripes that touch it. On a line of `n` samples with at least one
edge, the scan adds an edge at sample 0 and one at `n`, each of the sense that alternates with
its neighbour. A line without an edge gets none. The list is then `e[0..M]` with `e[0] = 0` and
`e[M - 1] = n`.

The period at edge `i` is `T[i] = e[i] - e[i - 2]`, the distance between two edges of the same
sense, in steps. Two periods are similar when they differ by at most one step or by at most 3/8
of the longer one:

```text
similar(a, b) = |a - b| <= 1 or 8 * |a - b| <= 3 * max(a, b)
tlo = 2
thi = ceil(pmaxw256 / step)             # step is 256 or 362
```

A chain is a run of consecutive edges `e[s..=t]`, built from left to right:

```text
s = 0; t = 0; a = 0
while t + 1 < M:
    x = t + 1; restart = none; b = 0
    if x - s >= 2:
        if T[x] < tlo or T[x] > thi:           restart = x - 1
        else if x - s >= 3 and not joins(x):
            if x - s == 3 and cut first(s):    a = 1
            else:
                restart = x - 2
                if x - s >= 4 and cut last(x): b = 1
    if restart is none: t = x
    else: keep(s, t + b, a, b); s = restart; t = x; a = 0
keep(s, t, a, 0)

joins(x) = similar(T[x], T[x - 1])
           and not (x == 3 and T[2] > T[3])                # stripe cut by the start of the line
           and not (x == M - 1 and T[M - 1] > T[M - 2])    # stripe cut by its end
cut first(s) = s > 0 and T[s + 2] <= T[s + 3]  # first stripe cut by the side of a pattern
cut last(x)  = x + 1 < M and T[x] <= T[x - 1]  # last stripe cut by the side of a pattern
```

`T[2]` holds the stripe at the start of the line and `T[M - 1]` the one at its end. A stripe
that the frame cuts shows at most its whole width, so the period that holds it may be the
shorter of two neighbouring periods and not the longer. Without the two conditions a margin of
surround wider than the stripes would join a chain as one more stripe.

A stripe that the side of a pattern cuts shows any part of its width, between an edge to the
surround and the next stripe. So the first stripe of a chain that starts after another stripe
joins whenever it is no wider than the next stripe of its sense, and a chain whose next period
is too short for it takes the stripe that ends that period as its last when it is no wider than
the one before of its sense. Either way the chain takes one stripe more, whatever its width, for
its samples only: `keep` takes the pairs, the mean period and evenness from the other stripes.
Without this, a stripe cut to just under the share the tolerance allows, a quarter of the next
one for even stripes, leaves the pattern, and stripes that move it across that width take it in
and out ([issue 159](https://github.com/martinfrancois/seizurecheck/issues/159)).

`keep(s, t, a, b)` keeps a chain of `len = t - s + 1 - a - b` edges, those of `e[s + a..=t - b]`,
when it has at least 2 stripe pairs and its mean period is not above the coarse limit. `a` and
`b` leave out a first and a last stripe that the side of a pattern cuts:

```text
pairs = len div 2                                # at least 2
span  = e[t - b] - e[s + a]
2 * span * step <= pmaxw256 * (len - 1)
per16 = (2 * span * step) div (16 * (len - 1))   # mean period in 1/16 pixel, at most 1,048,575
even  = every pair of neighbouring periods of the chain is similar with 1/8 in place of 3/8
```

A kept chain writes to the samples from `e[s]` up to and not including `e[t]`, in the maps of
its direction: `pairs` (at most 255), `per16`, `even`, the polarity of the sample's stripe
(light after a rising edge), and the sample's distances `dl` and `dr` to the first and the last
sample of its stripe (at most 65,534 each, and 65,535 for an end out of reach). Where two chains
of one line overlap, the sample keeps the chain with more pairs, and on a tie the one that
started first.

- `k` light stripes on a dark surround give `2 k` edges and so `k` pairs. The surround after
  the last stripe is its dark partner. Six light stripes are more than five pairs and fail.
  This is the stricter reading.
- A pattern that starts or ends at the frame's edge counts like one in the middle of the frame:
  six light stripes of which the first touches the frame's edge are six pairs. A line that the
  pattern fills from edge to edge with `k` stripes has `k + 1` edges and so `ceil(k / 2)` pairs:
  six light and five dark stripes are six pairs, as six light stripes on a surround are.
- A strip of surround between a pattern and the frame's edge counts as one more stripe when it
  is no wider along the scan line than the next stripe of its sense and the period it forms is
  similar to the next one. It then adds its own pixels to the pattern. A strip of 10 pixels
  beside stripes of 50 does not count. The tests at an exact area limit keep their pattern 100 pixels from the frame's edge.
- Curved stripes are counted along the straight scan line. Three concentric rings are six pairs
  along a diameter.
- Stripes of unequal widths count while neighbouring periods stay similar. Ofcom's wording
  counts light-dark pairs and does not ask for equal widths.
- Duty cycle and profile have no limit. Thin lines on a wide ground are pairs like stripes of
  equal width, and a sine profile counts like a square one. No source gives a limit, so this is
  the stricter reading.
- The tolerance of 3/8 is the strictest value that keeps every negative of the prototype's set
  passing (step 3). The candidates are in the
  [pattern prototype](../research/pattern-prototype.md#regularity-tolerance).

## Frame map

The four directions are combined per pixel, then tested per tile. The analysis reads the
directions one after the other and keeps per pixel what these formulas need
([ADR 0326](../adr/0326-the-frame-map-is-built-one-direction-at-a-time.md)).

```text
strong[d] = pairs[d] >= 6            weak[d] = pairs[d] >= 2
any       = strong in at least one direction
pairs     = largest pairs[d] of the four directions
primary   = the direction with the smallest per16 among the strong ones; on a tie the first
            of H, V, D1, D2
period    = per16 of the primary direction
polarity, dl, dr, even = those of the primary direction
fine      = any and 16 * (period + 1) > pmin256
```

Per tile, with `c` the number of its `any` pixels:

```text
coherence
    across(d) = (0, 1) for H, (1, 0) for V, (1, -1) for D1, (1, 1) for D2     # (dx, dy)
    agree[k] = any pixels whose neighbour for choice k is inside the frame, is strong in
               the primary direction, and has the same polarity there
    choice 0 = across(primary), with the verified-dot-row fallback when available
    choice 1 = (dx, 0) for a diagonal primary of period below 4 pixels, else choice 0
    choice 2 = (0, dy) for a diagonal primary of period below 4 pixels, else choice 0
    coherent tile:  some k has 10 * agree[k] >= 7 * c

checkerboard
    close(a, b) = |a - b| <= 16 or 4 * |a - b| <= max(a, b)                    # per16 values
    hv = any pixels that are weak in H and in V with close(per16[H], per16[V])
    weak'(d, p) = weak in d at p, or else at the pixel left of p, or else at the pixel right
                  of p; per16' is the period there                              # d = D1 or D2
    dd = any pixels that are weak' in D1 and in D2 with close(per16'[D1], per16'[D2])
    two-directional tile:  2 * hv >= c and 2 * dd >= c

edge
    kept tile = a coherent tile that is not two-directional
    edge tile = a tile that is neither coherent nor two-directional, beside a kept tile n with
                a fine pixel, such that some k has 10 * (agree[k] + agree[k] of n) >= 7 * (c + c of n)
    owner     = of the tiles n that qualify, the one with the most pixels p of the edge tile
                whose neighbour across on the line before is strong in primary(p), has p's
                polarity and lies in n; on a tie the first of left, right, above, below, then
                the four corners

masked pixel
    inband(d)  = 16 * (per16[d] + 1) > pmin256
    masked(d)  = strong in H and in V, inband(d), and not inband(the other of H and V)
    alone(d)   = fine and primary = d
    shown(d)   = in the tile and the tile on each side of it along d, for the pixels with light
                 polarity in d and for those with dark polarity in d apart:
                 4 * (alone(d) pixels) >= alone(d) + masked(d) pixels
    returning  = masked(d) in a tile with a fine pixel where shown(d)

pattern pixel = fine or returning, and in a kept tile or an edge tile
```

A pattern pixel carries `pairs`, `primary`, `polarity`, `dl`, `dr` and `even`. Everything after
this section works on pattern pixels with 6 or more pairs, and for ISO's stationary limit on
those with 9 or more. A returning pixel carries the values of its direction `d` alone, `pairs`
included.

- Masked pixels ([ADR 0451](../adr/0451-pixels-between-shifted-rows-stay-in-their-stripes.md)).
  Where single rows of upright stripes lie a pixel or two apart, the pixels between the two
  places of an edge alternate light and dark down the column. That chain is finer than the band
  and shorter than the one along the row, so those pixels are not `fine`, and the stripes lost
  them. They return where the tile and the two beside it show the light and the dark stripes
  without them. A tile that lies inside one stripe shows the other kind only beside it. A tile whose
  strong pixels are all finer than the band is no pattern, and none return in it. In rows of
  dots half a pitch apart every pixel of a dot is masked, so none returns. The coherence and
  checkerboard counts take no notice of them.
- Coherence. Stripes continue on the neighbouring parallel line, and noise does not. For a
  diagonal direction the perpendicular neighbour is two lines over. At mean periods below
  four pixels, two extra counts use the horizontal and vertical steps to an adjacent line.
  One choice must meet the seven-tenths share over the whole tile. At measured periods above
  about 3.91 pixels the two-line displacement itself retains that share on ideal rows, so coarser
  chains keep the original comparison. ADR 0247 records the bound and the coarse-noise
  regression that the bound prevents. Without coherence eight tests of the prototype's set
  fail that should pass: seven noise tests, with up to 60% of the frame in one pattern, and a checkerboard with squares of 3
  pixels. A lower share drops fewer tiles and is the stricter value. With the original neighbour,
  7/10 is the lowest tenth that keeps every negative of the set passing (steps 2 and 3): with 6/10, grey noise in cells
  of 12 pixels fails with 50.9% of the frame in one pattern. With 9/10, five positives pass.
- Edges ([ADR 0175](../adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md)).
  The last line of a pattern has no stripe beyond it, so a tile that holds only its last one,
  two or three lines fails the coherence test on its own: 0/1, 1/2 or 2/3 of its pixels agree.
  Beside a full tile of the pattern it passes as one block, and its pixels count toward the
  pattern whose lines it continues, not a pattern that merely lies beside it. Without the
  edge rule a pattern lost up to 3 lines along its far side, 0.278% of a 1920 x 1080 frame for
  upright stripes as wide as the frame, and up to 0.567% for slanted stripes with a period of
  5 pixels, so a pattern just over a limit could pass. Measured on the synthetic set, the rule
  moves no verdict, and the largest noise pattern grows from 8.35% to 9.71% of the frame.
- Checkerboards
  ([ADR 0097](../adr/0097-checkerboards-are-not-counted.md)). A checkerboard has chains of
  similar period along rows and columns and along both diagonals. Stripes agree in one of the
  two pairs at most. Rows of dots have no chains on the lines between the dots, so `hv` stays
  below half of `c` until the dots fill about two thirds of their spacing. Along a diagonal a
  pixel takes the chain of the pixel to its left or right when its own line has none
  ([ADR 0209](../adr/0209-a-pixel-takes-the-diagonal-chain-of-the-pixel-beside-it-in-the-checkerboard-test.md)):
  the lines lie 0.71 pixels apart and the samples on them 1.41, so that chain passes the pixel
  closer than the scan's next sample. In a checkerboard of squares of 2 pixels each pixel has a
  chain along one diagonal only, and the other one passes through the pixel beside it.

## Full-frame textured stripes in a held picture

Two successive identical luminance planes establish a hold starting at the earlier picture. For each axis, take the range of luminance of every row or column. A critical step supplies a possible boundary. Try in-band periods that divide the span, starting with the shortest. At each possible phase check the entire stripe on either side of every boundary. Every dark sample must meet the contrast rule against the dimmest sample in each neighbouring light stripe. When the dark stripe crosses the bright-state cutoff, check the brightest observed dark sample on each side under its own contrast rule. The stripes must alternate in polarity at equal widths, with a whole number of periods across the frame. The frame may clip its outer stripes. At least one stripe must contain more than one level.

A held picture with stationary native tiles contributes one full-frame observation at the measured period and pair count. The rule applies its stationary pair limit and time on screen. This observation overlaps the native components, so only the larger area counts. The report evaluates the reading that relies on scan chains alone.
[ADR 0283](../adr/0283-measure-full-frame-textured-stripes-in-held-pictures.md)

The same hold dates an enclosed dot rectangle. A failure uses the largest single connected
area under each reading. For warnings, the detector counts native and held pixels once at
the requested pair threshold. Before the rectangle matures it adds only pixels absent
from the native immature and mature counts. At maturity it removes the native immature
pixels covered by those held rows. Native motion keeps its own classification.

## Text, fences, foliage, water and grain

No kind of picture has a rule of its own. Each is judged by pairs, critical difference, band,
regularity, coherence, area and time, and this table says which of them decides. The numbers
are the largest area of one pattern, as a share of the frame, in full runs of the prototype.

| Content | What happens | Measured |
| --- | --- | --- |
| Text | Glyphs and the gaps between them give periods that do not stay similar over six pairs, and a line of text does not continue on the next scan line the way a stripe does. Text passes unless its lines are themselves at least six even stripes in the band, which ISO's note 2 to 5.3 says can provoke | pages of text-like blocks at three sizes: at most 0.99%; the reference clip with a credits crawl: 0.18% |
| Fences, railings, blinds, shutters, brick, tiles, striped cloth | Nothing keeps them out. They are the regular patterns the texts mean. They count when they have more than five pairs that differ critically, lie in the band, cover more than the area limit and stay for 0.5 s. A smooth pan across boards and gaps of about equal width is a flowing pattern. Where the gaps are much narrower than the boards, part of the pan is changing, see the known limits | a brick wall over the whole frame fails with 100%; the same wall with joints under 20 cd/m2 from the bricks passes with 0%; the reference clip with a fence line across a prairie: 0.04% |
| Foliage, grass, fur, gravel | Their edges come at uneven distances, so most chains break before six pairs, and the band, coherence and checkerboard tests drop most of the rest. The prototype did not measure the share of each test | the reference clips named for a forest and a meadow, both from an animated film: 0.15% and 0.10%; the clip of a prairie: 0.04% |
| Water | Of the six clips that ran in full at wider tolerances, the sea is the first to fail, at 5/8. Generated negatives fail earlier, at 4/8, and they set the 3/8 | the reference clip of sea waves: 0.24% at a tolerance of 3/8, 9.56% at 4/8, and 40.28% at 5/8, which fails |
| Film grain and compression noise | A difference below the critical difference makes no edge, so grain on a plain ground does nothing. Noise that does cross it has no even period and fails the coherence test | binary and grey noise in cells of 1 to 16 pixels, still and new in every frame: at most 9.71% |

- A real fence, blind or brick wall that fails does so under the texts as written, which name
  no exception for photographed patterns. The result shows the pattern's bounds, pair count and
  period, so a reader can see what was found.
- Grain or texture that crosses the critical difference inside a stripe adds edges and can
  break a chain. The full-frame observation above checks the entire range of held upright
  and level stripes. Other geometries still rely on the scan chains.
- The reference set has no clip in which a fence, blinds or bricks fill a large part of the
  frame, and none with striped clothing. The open points name the footage that is missing.

## Time on screen

Decision record:
[ADR 0098](../adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md).

Per pixel the detector keeps `first` and `last`, the frame numbers at which the pixel became and
last was a pattern pixel with 6 or more pairs. `t[f]` is the timestamp of frame `f`, and a frame
ends at `t[f + 1]`. The last frame of a video ends where the file says, which the command passes
to `Analyzer::finish_at`, or after the time between the last two frames where it says nothing
([ADR 0214](../adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md)). After a time range
stopped the run, the last frame read ends at the end of the margin after the range, as in a video
that holds only the frames read.

```text
at frame f, for a pattern pixel:
    gap      = last exists and t[f] - t[last + 1] < 0.5 s
    returned = gap and last != f - 1
    if not gap: first = f
    last = f
    on screen = t[f + 1] - t[first] >= 0.5 s
```

- A pixel is counted from the frame at which it has been on screen for 0.5 s or longer: the
  15th frame in a row at 30 frames per second, the 13th at 25, the 30th at 60.
- An absence shorter than 0.5 s does not reset `first`. The pixel that returns is a `returned`
  pixel for the motion test, so a pattern shown in bursts is a flashing pattern. Returned
  pixels do not count in a tile whose
  [stripes the grey code values show unchanged](#stripes-that-the-grey-code-values-show-unchanged).
- The verdict of frame `f` needs `t[f + 1]`, so the check of a frame runs when the next frame
  arrives, as the flash check does.
- The analysis keeps the timestamp of every frame, 8 bytes a frame, in one timeline that every
  detector reads, because a failure reports the frame at which its pattern first showed
  (`onset`), however long ago.

## Motion

Decision records:
[ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md),
[ADR 0179](../adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md),
[ADR 0167](../adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md),
[ADR 0226](../adr/0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md) and
[ADR 0292](../adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md).

The texts name three kinds of pattern: stationary, changing (the stripes change direction,
oscillate, flash or reverse in contrast), and flowing smoothly in one direction, which is
exempt. seizurecheck sorts every tile into one of the three from the flips of its pixels, the
moves of their stripes' ends, the way the edges of its neighbourhood moved and the level of its
stripes. A stationary
pattern is one whose tiles are neither changing nor flowing.

Per frame and pixel, against the frame before:

```text
flip    = pattern pixel with 6 or more pairs in both frames, same primary direction,
          other polarity
left    = dl + dr of the frame before          # width of the stripe the pixel left, less one
joined  = dl + dr of this frame                # width of the stripe it joined, less one
sided   = flip and left >= joined
kept    = dl and dr are the same in both frames  # the stripe kept both its ends
deep    = sided and (kept or 4 * min(dl, dr) >= left)    # dl, dr of the frame before
back    = sided and not deep and dl < dr
forward = sided and not deep and dr < dl
```

A pixel that keeps its polarity tells how the ends of its stripe moved:

```text
same    = pattern pixel in both frames, same primary direction, same polarity
start  += dl of the frame before - dl of this frame   # how far the stripe's start moved forward
end    += dr of this frame - dr of the frame before   # and its end, in samples along the line
both    = same and start != 0 and end != 0 and they have the same sign
resized = same and start != 0 and end != 0 and they have opposite signs
one end = same and only one of start, end is not 0, and the sample past the other end of the
          stripe lies outside the frame or is no pattern pixel
moved back    = (both or one end) and the stripe moved forward
moved forward = (both or one end) and the stripe moved back
```

`start` and `end` add up per pixel from frame to frame, and go back to 0 after `both`, `resized`
or `one end`, and when a frame is not `same`. A stripe that moves forward makes back flips at
its start, so its move counts as back, with the sense of a flip.

A pixel follows the level of its stripe:

```text
level   = the mean luminance of the interior samples along the primary scan line;
          at width two, the mean of both unless their difference reaches the critical difference;
          none for one sample, a critically different pair or an end out of reach
held    = same, and dl and dr each changed by at most one sample
source  = the pixel at the same position if held; otherwise a unique match in the frame before
          two samples away along the same scan line, below half the period, with the same
          edge distances, primary direction and polarity. If neither matches, try the larger
          shift below.
step    = the level reaches the critical difference from the level the source's track keeps
pulsed  = step, the other way than the source's last step, and that step lies in the window
```

The pixel keeps the level and frame of its last step and the way it stepped. With a source and
a level in each frame, it takes the source's track and updates it when the level steps. A match
whose previous level is missing starts a new track at the current level, with no step. If there
is no source or no current level, the pixel clears the track.

`back` and `forward` are counted per tile and primary direction, `flip`, `deep`, `returned` and
`pulsed` per tile, and the same for `moved back`, `moved forward`, `both` and `resized`.

A pixel at an end of its stripe tells when the edge there moves away from it. Where the pixel
the edge left cannot tell, the pixel the edge arrived at does:

```text
edge back    = same and dl of the frame before == 0 and dl of this frame != 0
             or same and dr of the frame before = k, in reach, k != 0, and dr of this frame == 0,
                and the pixel L, k + 1 samples on along the line, is left behind
edge forward = same and dr of the frame before == 0 and dr of this frame != 0
             or same and dl of the frame before = k, in reach, k != 0, and dl of this frame == 0,
                and the pixel L, k + 1 samples back along the line, is left behind
left behind  = L is a pattern pixel in both frames, with this pixel's primary direction in the
               frame before and the direction at right angles to it in this frame: columns
               across rows, the one diagonal across the other
rising       = the edge leads from a dark to a light stripe along the line: the edge before a
               light stripe, the edge after a dark one
endless      = pattern pixel with neither dl nor dr in reach      # both 65,535 samples or more
```

The pixel an edge left is the last of the stripe that grew, and it stays in that stripe. Where
parts of a pattern jump opposite ways, the pixels between their edges form short stripes at
right angles to the line while the parts are apart, so the pixel the edge left is found along
that direction after one of the two moves and cannot tell it. The pixel the edge arrived at
counts the move then, and each move still counts once. A pixel left behind that leaves the
pattern or turns to any other direction is what compression does at a still edge, and no move
counts.

Per tile and frame: the rising and the falling edges that moved back and forward, per primary
direction, and the number of `endless` pixels.

Per tile `T` and frame `f`, with `N(T)` the tile and its neighbours inside the frame, up to
nine, and apart for each direction and for the rising and the falling edges:

```text
agree(b, f) = (f - b)^2 > 9 * (f + b)          # more than 3 standard deviations of chance
way         = forward or back where agree(sum of edge back, sum of edge forward) holds over
              N(T), else where it holds for T alone, else none
turned[T]   = f                                 when the way of a kind along a direction is the
                                                opposite of the way T remembers for that kind
                                                along that direction
T remembers the way of each kind along each direction, and forgets them all at a frame in which
it holds no pattern pixel.
one way(b, f) = agree(b, f) and 4 * min(b, f) <= max(b, f)
agreed[T]   = f     when one way holds for the edges of both kinds together that moved back and
                    forward, summed over the frames of the window, along the direction with the
                    most of them, over N(T), else for T alone
window way  = per direction, forward or back where one way holds for the edges of both kinds
              together summed over the window, over N(T), else for T alone, else none
turned[T]   = f     also when the window way along a direction is the opposite of the one T
                    remembers for it, unless the edges of one frame g turned to that way along
                    that direction and g lies in the window
T remembers the window way along each direction and forgets it with the others; while the window
holds a frame from before T forgot, T takes no window way.
```

An instantaneous turn has a separate retained observation under
[ADR 0269](../adr/0269-retain-observed-turns-only-while-their-support-corresponds.md).
For each direction it records the earlier and reversing observations, their evidence kind,
and whether their votes came from the tile or its neighbourhood. Both observations must use
the same kind and scope. Before each new observation or read, all relevant old and new admitted
support must have unique complete-interval counterparts and unique inverse counterparts.
Lookup may cross the vote boundary; the vote region stays the same. Lost support clears the
affected observations before the current frame votes, so replacement cannot inherit a turn.

The retained turn keeps its original observed date. It becomes readable in that frame, after
all current observations and marks are complete, and remains readable while its observation
is less than one second old. [ADR 0274](../adr/0274-read-motion-evidence-in-its-observation-frame.md)
records this ordering and observation-time expiry. This is an implementation
interpretation, not a duration from a standard. Aggregate turns and pulses still expire on the
half-second window above and cannot refresh the retained date. A pattern pixel reads this extra
turn only along its own primary direction. The finite context before a requested range includes
this longer retention plus the pattern exposure time. An earlier opposing observation can be
older still, so finite margins do not promise whole-video pattern equivalence at range edges.

For an exact two-level grating, the detector also reads observed plateau boundaries on
rows and columns. A line needs two complete stripe pairs at a common feasible pitch.
The run must keep its levels and have unique, same-polarity edge correspondence within
one sample. All nonzero displacements agree in direction. Once the direction reverses,
an interval can read the turn if both its edges moved on either leg. The intersection
of the row and column intervals counts as changing within the native admitted pattern.
The turn expires on the observation clock above. [ADR 0281](../adr/0281-count-observed-turns-of-bounded-flat-stripes.md)

After updating movement and pulse history once and completing the current marks, a separate
read pass counts these marks per pattern pixel. It does not update history:

```text
ends        = the tiles of the first sample of its stripe, the sample before it, its last
              sample and the sample after it, where dl and dr are in reach
reads turn  = turned[E] lies in the window for a tile E of ends
reads pulse = pulsing[E] lies in the window for a tile E of ends
reads agree = agreed[E] is the current frame, for a tile E of ends
```

These are counted per tile, with `endless`.

- A drifting stripe flips the pixels at one end of each stripe, all on the same side.
- A flip tells a side only from the wider of the two stripes. A thin line that moves by more
  than its own width leaves pixels that sat in its middle, and those say nothing about the
  direction. The pixels it enters sat at one end of the wide stripe next to it.
- A reversal of contrast flips every pixel and moves no end of a stripe, so every flip is deep.
  By the distance to the ends alone only the middle half would be, and a tile that holds only
  the pixels nearest one end of their stripes would see one side and no deep flip
  ([ADR 0176](../adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md)).
- A drift keeps both ends of a flipped pixel's stripe only when it moves by exactly the width
  of the stripe the pixel joined and that stripe is as wide as the one it left: half a period a
  frame, which looks the same as a reversal and lies far past the fast end below.

Per tile, over the window of frames `w` with `t[f] - t[w] < 0.5 s`:

```text
present = pattern pixels with 6 or more pairs in the tile at frame f
B[d], F[d] = sums of back and forward per direction d over the window
d*     = the direction with the largest B[d] + F[d]; on a tile with none, no direction
with   = max(F[d*], B[d*])              against = min(F[d*], B[d*])
moved  = sum of flip                    deeps = sum of deep
flash  = sum of returned + sum of pulsed; without the returned where the tile is unchanged
         and its flips do not make it flow without them

enough     = present > 0 and 2 * moved >= present
flashing   = present > 0 and 2 * flash >= present
ahead  = the next tile along d*: forward along the scan line when with is B[d*], back
         when it is F[d*]
with', against' = the sums of ahead on the same sides of d* as with and against

MB[d], MF[d] = sums of moved back and moved forward per direction d over the window
moves  = sum of MB[d] + MF[d] over the four directions
d**    = the direction with the largest B[d] + F[d] + MB[d] + MF[d]
with2  = max(B[d**] + MB[d**], F[d**] + MF[d**])   against2 = the other one
turns  = 4 * (sum of resized) <= sum of both and 2 * (moved + moves) >= present
         and with2 > 0 and 4 * against2 > with2

read(k)    = present > 0 and 2 * (pattern pixels of the tile that read k at frame f) >= present
turned     = turns or read(turn)

flowing    = enough and not flashing and with > 0 and 4 * (with + against) >= moved
             and 4 * against <= with and 4 * deeps <= moved
             and 4 * (against + against') <= with + with' and not turned
             and read(agree)
changing   = flashing or (turned and not in place) or read(pulse)
             or (enough and not flowing)
             or (not enough and read(endless))
stationary = neither
```

On a tie `d*` is the first of H, V, D1, D2. The three classes exclude each other: a tile that
flashes is changing, whatever its flips say. `ahead` is read with the sums of the frame judged,
from the tile's own flips before any tile's class is set, so the order of the tiles changes
nothing.

- A back flip sat at the start of its stripe, so the stripe goes on forward along the line, and
  `ahead` is the tile it goes on into. A tile at the start or the end of the scan lines that
  holds only the pixels nearest one end of their stripes sees flips on one side whatever the
  stripes do, because the end of the pattern is always nearer than the other end of the
  stripe. A drift and an oscillation look alike there. The tile ahead holds the rest of those
  stripes: it flips one way in a drift and both ways in an oscillation
  ([ADR 0177](../adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md)).
  A tile at the frame's edge whose tile ahead would lie outside the frame skips this test:
  `with'` and `against'` count as 0.
- A pixel flips only when an edge passes it. Stripes that move to and fro by less than their
  width flip the pixels near their edges, and a tile that lies between the edges sees no flip
  at all: stripes 60 pixels wide moving by 5 pixels over half of a 1920 x 1080 frame had no
  changing tile. Every pixel of a stripe sees both its ends move, so `turns` judges a tile by
  the moves of its stripes as well as its flips, at the shares a moving and a flowing tile
  already use. A tile whose stripes and flips together go both ways is changing
  ([ADR 0179](../adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md)).
- That holds for a tile that is flowing by its flips too. Where a rectangle cuts a stripe
  narrower than the next one, the edge between them flips pixels with a side only when the
  wider stripe gives way, so an oscillation flips the end tile with one side only, and its
  stripe moves show both.
- A move counts once both ends of the stripe have moved the same way, even in different frames,
  or the one end inside the pattern has. Noise and compression move the two ends of a stripe
  each on its own, so they resize a stripe about as often as they move it. A tile whose stripes
  changed width more than a quarter as often as they moved is not turned by them.
- A stripe move never makes a tile flow. A slow drift moves every stripe one way and stays
  stationary, as above.
- The least movement this sees is one sample along the line the stripes are found on, at every
  turn: half a pixel each way for upright and level stripes, and 0.71 pixels each way for
  stripes at 45 degrees, found along a diagonal whose step is 1.41 pixels. A smaller oscillation
  leaves the ends on some lines where they are, and stripes whose ends never move are a
  stationary pattern (known limits).
- Two moves of an end must fall within 0.5 s for `turns`. At the least movement an end moves
  once on the way out and once on the way back, which falls within 0.5 s with a cycle of up to
  10 frames at 30 frames per second. A slower oscillation is found by its edges.
- The edges of a tile and its neighbours agree on a way when those that moved one way outnumber
  the others by more than three standard deviations of chance. A pattern that moves moves them
  all one way, and when it moves back they agree the other way: the tile turned, however long
  the pattern rested between the two. Noise moves the end of a stripe here and there, each on
  its own, and rarely agrees.
- Half a pixel across slanted stripes moves the edge on some lines only, and a move of a few
  pixels every few seconds moves a few edges in a frame: no frame has enough to agree. Over the
  window they do, one way and later the other, and the window way turns the tile. A turn that
  one frame showed is not marked again while it is read, when the window sees it some frames
  later
  ([ADR 0220](../adr/0220-a-tile-turns-when-the-way-its-edges-went-over-the-window-turns.md)).
- Rising and falling edges are counted apart. Stripes that change width in place move the two
  kinds opposite ways, and each kind turns on its own.
- So are the four directions. Forward along the rows and forward along the diagonal from the top
  right to the bottom left point to opposite sides of the screen, so a pan across stripes
  turned by about 22.5 degrees, whose pixels take either as their primary direction, moves its
  edges forward along one and back along the other.
- Where the halves of a neighbourhood move opposite ways, their edges cancel, and the edges of
  the tile alone are tested.
- A pixel reads the tiles that hold the ends of its stripe, so a tile in the middle of a wide
  stripe turns with the edges of that stripe. A pixel that the frame map gives no end, more
  65,535 samples or more from both, is changing, because nothing can show it still.
- A tile flows only when its pixels read edges that went one way. The flips that noise causes at
  soft edges can all have one side, and no edge moves with them. The flips are counted over the
  window, so the edges are too: a slow pan across slanted stripes moves the edge on a few scan
  lines per frame, fewer than agree at one frame, and all of them one way. Rising and falling
  edges count together here, because a pan moves both the same way. Over the many moves of a
  window the edges that noise moves at still stripes agree by a small majority, so at most a
  quarter as many may move against the way as with it, the share of a flowing tile's flips.
- Stripes that get lighter and darker in place move no edge and flip no pixel while both kinds
  stay critically different. Each pixel follows the level of its own stripe, and a stripe whose
  level steps by the critical difference one way and back within 0.5 s pulses, as a pattern
  that goes and returns does: a tile whose pulses within the window, with its returns, reach
  half of its pattern pixels is flashing. The level is that of one stripe and not of a place, so a stripe of another level
  that drifts into a tile, or a cut to another pattern, starts the pixel over, and neighbouring
  stripes that pulse in opposite phase each pulse. One step, as at a change of exposure, and a
  fade in and out whose two steps lie more than 0.5 s apart do not pulse. For stripes of at least
  three samples, the mean leaves out the sample at each end to avoid the slopes of soft edges.
  A stripe of two samples uses their mean unless their difference reaches the rule set's
  critical difference. A moving soft edge can change one sample enough to give a false pulse.
  A critically different pair has no level and clears the pulse track. A single sample uses
  its own level only when both adjacent scan samples lie inside the frame and differ by less
  than the critical difference. Otherwise it clears the track. Its pulse contributes half
  the detected period in scan samples, rounded down and at least one, to the tile's pulse
  evidence. This gives the narrow line evidence for half the pair without enlarging the
  measured pattern area. [ADR 0244](../adr/0244-count-single-sample-pulses.md)
  [ADR 0226](../adr/0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md)
  and [ADR 0239](../adr/0239-follow-pulsing-stripes-two-samples.md)
- A pixel keeps its pulse track when both edges of the same stripe move by at most one sample.
  Otherwise it tries the previous frame two samples in each direction along its scan line. One
  candidate must match both edge distances, the polarity and the primary direction, and the
  shift must be less than half the stripe period. The matched pixel supplies the earlier track.
  [ADR 0239](../adr/0239-follow-pulsing-stripes-two-samples.md)
- If neither position matches, try the stripe at the current midpoint in the previous frame.
  Require equal width and more than half the stripe in common. Check the same edge distances,
  polarity, direction and half-period limit at the inferred source. In the current picture,
  the sample must agree in luminance with both ends. Two stripe widths in each direction
  there must be a sample of the same luminance, polarity, primary direction and distances to
  both ends. This lets a pulse count even when a pan could explain the change and return.
  [ADR 0455](../adr/0455-count-a-displayed-pulse-during-a-pan.md)
- A tile whose pulses within the window reach half of its pattern pixels marks a turn, so the pixels whose stripes end
  there read it: a tile inside a stripe wider than a tile is changing with its stripe. It sets `pulsing` at
  the same frame, which a tile reads whether or not its edges are shown in place.
- The scan puts an end at the middle between its two stripes, so compression that makes the
  edges of a still picture sharper and softer in turn moves no end. Where a sample of the edge
  lies at the middle itself, it can still cross it (known limits).

- A tile is flowing when at least half of its pattern pixels flipped within 0.5 s, at least a
  quarter of those flips have a side in the main direction, the flips against that direction
  are at most a quarter of those with it, and at most a quarter of all flips were deep.
- The slow end. Half of the pattern pixels flip within 0.5 s when the stripes drift by half a
  period per second, whatever the widths of the light and the dark stripes. A slower drift is
  stationary: it meets the 40% limit and is not exempt (stricter reading).
- Motion is judged per tile. A tile that lies inside one stripe sees a flip only when an edge
  crosses it. Stripes wider than a tile are therefore part flowing and part stationary until
  their edges cross every tile within 0.5 s. Stripes 48 pixels wide on tiles of 16 fail as
  stationary at half a period per second and flow at one period per second. This is the
  stricter reading. No other reading was measured, and it is in the open points.
- The fast end. A large step per frame flips pixels in the middle half of a stripe, and the
  tile is changing. The limit follows from the deep rule and was measured at one period only.
  A step of `j` pixels flips the `j` pixels at one end of each stripe of `width` pixels. The
  `ceil((width - 1) / 4)` pixels nearest the end are not deep. At most a quarter of the flips may
  be deep, so `j` can be up to 4/3 of that number: about a third of the stripe, a sixth of the
  period, and a fifth for a period of 20 pixels. There a step of 4 pixels a frame sits exactly
  on the limit, with one flip in four deep, and a step of 5 is changing. One study found a low
  risk for steps past this end, and
  [ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md) says why the limit stays.
- The test with 4 pixels a frame passes at each of seven frame rates from 20 to 60 frames per
  second, and the test with 5 pixels fails at each
  ([pattern prototype](../research/pattern-prototype.md#the-fast-end-of-flow-at-seven-frame-rates)).
  At 30 frames per second, 20.0% of the frame is in changing tiles at the first frame that
  counts, and none after it. At 24, 25 and 48 frames per second the drift does not cover a
  whole number of periods in 0.5 s, and about a fifth of the frame stays in changing tiles.
  The largest share at any rate is 21.7%. A whole-frame pattern at this exact step is close to
  the 25% limit.
- At 20 frames per second and above, a drift past the fast end is more than three periods per
  second, so every point of the pattern goes light and dark more than three times a second.
  The flash check judges that on its own ([patterns and flashes](#patterns-and-flashes)).
- A pattern that turns back is changing while flips of both directions are in the window.
- A pattern that turns about a point in one sense flows where the flips of a tile have a side
  in one direction. The words "into, or out of the screen" (Ofcom, paragraph 5; ITU-R,
  Attachment 1 to Annex 1) cover motion whose direction differs over the frame. The rules above
  do not make every such turn flow: 60 spokes turning at one period per second are changing in
  36.8% of the frame, and they fail (known limits).
- A flip has a side only when the pixel leaves the wider of the two stripes. Where the light and
  the dark stripes differ much in width, the flips at the edges where the wider stripe advances
  have none, and tiles that only those edges cross within 0.5 s are changing (known limits).
- The shares 1/2 and 1/4 and the window of 0.5 s are seizurecheck's own. No source gives a
  speed or a measure of smoothness (steps 1a to 1d). The
  [pattern prototype](../research/pattern-prototype.md#motion-constants) ran each with a
  smaller and a larger value (step 2). The tests of the set pin the share of pixels that
  must flip and the deep share, and they bound the share of flips with a side from above. They
  do not pin the share that may go against the direction, and they do not tell a window of 1 s from one of 0.5 s. The
  reference clips cannot decide either, because none holds a pattern large enough for its class
  to matter. The values stay in the
  [open points](#open-points-for-measurement-on-real-footage).

### Stripes that the grey code values show unchanged

Lossy compression changes the samples beside an edge from picture to picture. Where such a
sample lies near the middle between its two stripes, the edge reads one sample further along
and later back, and the tile reads a turn while the stripes stay where they are. Compression
can also hide a pattern from the frame map for a frame or two, and its pixels then return. A
transform coder keeps the sum of the code values over a few samples around an edge, so that sum
says whether the stripes moved ([ADR 0292](../adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md)).

```text
code(p)  = the largest code value whose grey is no brighter than L(p) under the detector's
           photometric model
held(p)  = p is a pattern pixel at frame f, or was one at a frame g with f - g no longer than
           the gap that keeps the time on screen; with the polarity of its last showing

along every row and every column:
edge     = where a run of held light pixels meets a run of held dark ones
window   = the nearer half of both runs; the middle pixel of an odd run is in no window
contrast = the code of the last pixel of the window less that of the first, signed so that it
           is positive when the picture agrees with the polarities
moved    = the sum over the window of code at f-1 less code at f, at a rising edge, and of
           code at f less code at f-1 at a falling one
reference = the first frame with a held pixel after one with none; then each frame at which
           the reference has left the turn memory, once that frame is read against the old one
jumped   = the sum over the window of code at f less code at the reference is half the
           contrast or more, either way

per tile, kind of edge (rising, falling) and axis (rows, columns):
step     = sum of moved / sum of contrast, each pixel of a window with an equal share of its
           contrast, in samples; nothing when the contrast is not positive
jumps    = the contrast of the jumped edges is a quarter or more of the contrast of all of them
per tile:
dstep    = change of the mean luminance of its held light pixels since f-1, less that of its
           held dark pixels, each pixel at the luminance of its code

around   = the tiles within 4 tiles of the tile each way, 9 by 9
axis     = the axis the edges around cross with more contrast; it changes only when the other
           one has more than twice as much
place_a  = the mean of the steps of the rising and the falling edges around, along the axis;
           nothing unless 64 tiles around hold rising edges and 64 hold falling ones

over the frames of the turn memory, back to the frame after the last one at which the tile had
nothing to measure for x:
range(x) = the largest less the smallest of the running sum of x

in place  = range(place_a) < 1/16 sample
            and range(step) < 1/2 sample and no jumps at any of those frames or at the
            frame before them, for both kinds, along the axis, in the tile and in each of its
            8 neighbours that holds a held pixel
unchanged = in place and range(dstep around) < least change of the critical difference
            and range(dstep) < that least change in the tile and each such neighbour
```

- A frame of the memory that gives no step, or one read along another axis, shows nothing: the
  tile is neither in place nor unchanged. A tile without edges of one kind has none that moved.
  A tile that holds light pixels only, or dark ones only, has no `dstep` and is never
  unchanged, so stripes wider than a tile keep their returned pixels.
- The mean of both kinds of edge is the movement of the stripes. A change of the level of whole
  stripes moves the rising and the falling edges opposite ways by the same amount and leaves the
  mean. Chroma noise and clipping at black and white cause such changes at the I-frames of an
  MPEG-2 encode, by about 1.4 code values, which is 0.06 to 0.087 of a sample for one kind.
- The floors are seizurecheck's own. 1/16 of a sample is half of the smallest movement a test pins,
  an eighth of a pixel. Over one second the four stationary encodes of
  [issue 205](https://github.com/martinfrancois/seizurecheck/issues/205) stay within 57/1,024 of a
  sample and the encodes that move by an eighth of a pixel travel at least 117/1,024. Half a
  sample is the least movement an edge reading resolves. The least change of the critical
  difference is the change below which the rule set sees no transition.
- Lines that move opposite ways cancel in the sum of a tile, so each window is also read alone.
  Noise moves single windows: in the stationary encodes at most 0.062 of the edges of a tile
  inside the pattern lie half a sample from the reference, and lines that jump a pixel show
  all of theirs.
- Only a turn and returned pixels depend on this. Flips over half of a tile, pulses, stripes
  without an end in reach and the readings of a flowing tile count as before. The reading only
  turns a changing tile into a stationary one: a tile that flows by its flips turns as before,
  and returned pixels count where the tile would flow without them. Changing tiles count
  toward the limit of a stationary pattern, so neither area limit fails a video by it that
  passed before. Held full-frame stripes and the rows of a held dot rectangle count only over
  stationary tiles, so they can add stationary area where a tile turns stationary.

## Pattern area and verdict

Decision record:
[ADR 0099](../adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md).

A pattern tile is a tile with at least one pattern pixel that has 6 or more pairs and is on
screen. Kept pattern tiles that share a side form one pattern. An edge tile counts toward the
pattern of the kept tile it is the edge of and joins no other tile, so that it never joins two
patterns into one: an edge tile that joined every pattern it continues joined grey noise in
cells of 12 pixels into one pattern of 54.4% of the frame
([ADR 0175](../adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md)). For each pattern and rule set, with
`ps` and `pc` the pairs a stationary and a changing pattern need (9 and 6 for ISO, 6 and 6 for
the others) and `total` the pixels of the frame:

```text
count(tile, p) = pixels of the tile that are pattern pixels with p or more pairs, on screen
S  = sum of count(tile, ps) over the stationary tiles of the pattern
Cs = sum of count(tile, ps) over its changing tiles
C  = sum of count(tile, pc) over its changing tiles
W  = sum of count(tile, pc) over its flowing tiles

changing failure:    4 * C > total
stationary failure:  5 * (S + Cs) > 2 * total
```

- The rule set fails at a frame when any pattern has a changing or a stationary failure.
- Changing tiles count toward the 40% limit too. A pattern that is part stationary and part
  changing is no less of a pattern.
- Flowing tiles count toward neither limit.
- An object in front of a pattern splits it when a whole row or column of tiles between the
  parts has no pattern pixel. Captions over a pattern take out the pixels they cover.
- Area is a share of the whole frame, with no border trimmed
  ([ADR 0036](../adr/0036-analyse-the-whole-frame.md)).

Worked example, 1920 x 1080, `total` = 2,073,600. Upright stripes with a period of 20 pixels
fill a rectangle on black from column 100 to column 1,123 and from row 100 to row 909. Each of
the 810 rows has its first rising edge at column 100 and its last falling edge at column 1,124,
so 1,024 pattern pixels. The area is 1,024 x 810 = 829,440 pixels: `5 * 829,440 = 4,147,200`,
which is not above `2 * total = 4,147,200`, pass. One column more gives 830,250 pixels:
`4,151,250 > 4,147,200`, fail.

## Failures and warnings

A failure is one unbroken span of frames at which a rule set has a stationary failure, or one
at which it has a changing failure, like a flash failure
([ADR 0066](../adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md)). The
two kinds break different limits and make separate failures. A failure holds:

- the clause, and for ISO the note that 5.3 is a recommendation;
- the kind, stationary or changing;
- `start` and `end`, the first and last frame of the span, and `onset`, the smallest `first` of
  the failing pattern's pixels at `start`;
- `area_pixels`, the largest `S + Cs` or `C` of a failing pattern in the span, with
  `region_pixels = total` and the limit;
- `bounds`, the smallest rectangle around the tiles of the failing patterns over the span;
- the largest pair count, the shortest and the longest `period` among the pattern's pixels at
  the frame of the largest area, in pixels and in cycles per degree;
- `even_pixels`, the number of those pixels with `even` set;
- `lenient`, the lenient readings the rule set evaluates that each remove the failure alone, and
  whether they remove it together ([lenient readings](#lenient-readings)).

Warnings never change a verdict. Each one shows a case that an interpretation on this page
decided (step 4):

| Warning | Raised when | Rule sets |
| --- | --- | --- |
| Patterns add up | no pattern fails at a frame, and the sums of `S + Cs` or of `C` over all patterns of the frame exceed the limit | all four |
| Uncounted pattern | for 0.5 s or longer without a break, the `fine` pixels in tiles that fail the coherence test and are not an edge tile, or are two-directional, are more than 25% of the frame, the lower of the two area limits. The warning gives both shares | all four |
| Flowing pattern | a pattern has `4 * W > total` at a frame | all four |
| Short pattern | pattern pixels with 6 or more pairs that are not yet on screen are more than 25% of the frame, no failure of the rule set starts within the next 0.5 s, and the pattern left: at the first frame after the span the pattern pixels on screen are 25% of the frame or less ([ADR 0116](../adr/0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md)) | ITU-R, Ofcom, NHK/JBA |

The prototype computed the first warning and, per frame, the numbers behind the other three. The
spans of 0.5 s in the second and fourth warning, `onset`, `even` and the period range first ran
in the implementation.

A result lists every interpretation that the pattern verdict of a rule set relied on. These are
the rows of the [table at the end of this page](#interpretations-and-what-decided-them), except
its last four, which no result lists: ADR 0180 and ADR 0293 record readings that were not
adopted, ADR 0117 a known limit of the motion rule, and ADR 0116 when the warning for a short
pattern is raised.
All of them apply to all four rule sets, with these exceptions:

- NHK/JBA's numbers taken from ITU-R: NHK/JBA only.
- A pattern over a recommendation counted as a failure: ISO only.
- The time on screen and the checkerboard rule are interpretations under ITU-R, Ofcom and
  NHK/JBA. Under ISO they are the text's own and are not listed.
- The default viewing condition is listed only when the user stated none.
- Bounded stripe turns are listed when they add mature changing pixels at a threshold used by the rule in a reported frame.

### Lenient readings

seizurecheck works out exactly, on the same frames, what these lenient readings of the pattern rule do
to each failure ([ADR 0165](../adr/0165-a-failure-says-which-interpretations-it-rests-on.md)):

| Lenient reading | Of the interpretation | Rule sets |
| --- | --- | --- |
| The rule set has no pattern rule | `four-rule-sets-judge-patterns` | ITU-R and NHK/JBA, whose texts give the rule without its numbers. Ofcom and ISO state the limits in the rule itself and have no such reading |
| A pattern fails only over more than half of the frame, whether it changes or stands still | `nhk-jba-pattern-numbers-from-itu-r` | NHK/JBA |
| A pattern over the limits of a recommendation is a warning, not a failure | `pattern-recommendation-is-a-failure` | ISO |
| Changing tiles do not count toward the limit of a stationary pattern | `changing-tiles-count-toward-the-stationary-limit` | all four |
| Each mature pixel keeps the motion class of its tile | `bounded-flat-stripe-turns` | all four |

- At each frame and for each kind of failure, seizurecheck counts every pattern over its limit once
  with its changing tiles and once without them, and holds each count against the limit and
  against more than half of the frame. It also makes these comparisons using the tile-only counts of the same connected pattern. A reading removes the frame when no pattern breaks the
  limit under it. The readings combine: under NHK/JBA, a stationary failure of a pattern over 40%
  of the frame without its changing tiles and over half of it only with them is removed by the
  two readings together and by neither alone.
- A failure rests on a reading when that reading alone removes every frame of its span. Whether
  the readings together remove every frame is a separate answer, which gives the verdict under
  the lenient readings.
- Of the other pattern interpretations, `checkerboards-are-not-counted` and
  `pattern-area-is-one-connected-pattern` already apply the lenient reading
  ([what a pass does not cover](../what-a-pass-does-not-cover.md)),
  `patterns-are-chains-of-edges` and `no-kind-of-picture-is-exempt` have none, and the rest
  would need the pattern check run again, which seizurecheck does not do.

## Patterns and flashes

The flash check and the pattern check run on the same luminance planes and know nothing of each
other. One piece of content can fail both.

- A pattern that reverses its contrast or flashes more than three times a second over more than
  a quarter of the frame fails the flash rule, whatever its stripe count.
- The pattern rule fails a changing pattern at any rate. A pattern over 30.6% of the frame that
  reverses once a second makes two transitions a second, which no flash rule counts, and fails
  the pattern rule.
- A pattern that is on screen for less than 0.5 s is no pattern failure. Shown again and again
  with short gaps it is a flashing pattern.
- A pattern that drifts faster than three periods per second makes every point it covers go
  light and dark more than three times a second. The pattern check calls it flowing up to about
  a sixth of a period per frame and changing above that. The flash check counts the transitions
  either way.
- Each failure names its own clause, so a report shows both.

## Numbers and determinism

The rules of the [analysis model](analysis-model.md#numbers-and-determinism) hold
([ADR 0053](../adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)).

- The band limits are the only floating-point results a verdict depends on. A unit test pins
  `pmin256`, `pmax256`, `pmaxw256` and `tile` for the rows of the table above. The cycles per
  degree that a failure reports are floating-point too and decide nothing.
- Luminance fits 32 bits. Every product on this page fits 64 bits. The largest is
  `17 * (hi - lo)` in ITU-R's HDR difference: PQ reaches 10,000 cd/m2, which is 655,360,000
  units, so the product stays below 1.2 x 10^10.
- Periods are steps, in whole samples. `per16` is in 1/16 pixel, rounded down.
- Areas are pixel counts in 32 bits.
- The lines of a direction are independent, and a pixel lies on one line per direction, so
  lines can be scanned in any order or in parallel. Tile sums are integers, minima and maxima.
  Each band of rows counts the tiles its rows reach, and the analysis thread adds the counts of
  the bands in band order
  ([ADR 0182](../adr/0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md)). Pattern
  sums are added in tile order. Tests compare the results on 1, 2, 3 and 16 threads.
- Patterns are found by a search over tiles in row order. Their numbering does not reach a
  result. A failure reports sums, extremes and rectangles.

## Cost

Measured on the prototype. Its scan is compiled integer code that does the same work per sample
as the Rust code does. Its other stages are array code in NumPy. One thread of an Intel Core
Ultra 9 285 that ran other work at the time, one 1920 x 1080 frame, one detector. The scan and
the frame map are medians of 7 runs. The whole prototype is one frame through every stage, scan,
frame map, time on screen, motion and area, as the median of 5 frames.

| Frame | Scan of all four directions | Frame map in NumPy | Whole prototype |
| --- | --- | --- | --- |
| Uniform grey | 22 ms | 136 ms | 249 ms |
| Stripes, period 20 pixels | 72 ms | 127 ms | 275 ms |
| Stripes at 30 degrees, period 5 pixels | 68 ms | 121 ms | 286 ms |
| Checkerboard, squares of 8 pixels | 61 ms | 122 ms | 282 ms |
| Text-like blocks | 64 ms | 127 ms | 274 ms |
| Binary noise per pixel | 124 ms | 134 ms | 348 ms |
| Three frames of reference clips | 33 to 71 ms | 112 to 116 ms | 243 to 285 ms |

- The scan reads every sample four times. Its cost grows with the number of edges: a flat frame
  is the cheapest, noise the dearest. The two diagonal directions take about half of the time
  or more.
- The machine was shared. A second run of the same frames gave scans up to 22 ms apart from
  these, 50 ms against 72 ms for the stripes, so the table is good to about a quarter.
- The prototype as a whole takes 0.25 to 0.35 s per frame and detector. Most of that is NumPy
  making many passes over whole arrays, which says little about Rust.
- For scale: the flash stages of all five rule sets, in Rust, take 27 ms for a still picture
  and 302 ms for new noise in every frame on one core of a shared machine
  ([analysis model](analysis-model.md#shape-of-the-core)).
- What the design asked of Rust, on one thread of the machine named above, for the whole pattern
  check of one 1920 x 1080 frame and one detector, every stage included: 30 ms for the flat
  frame, 100 ms for the stripes with a period of 20 pixels, and 165 ms for the noise frame. That
  is the measured scan plus a third for the stages after it, which read each map once where the
  scan reads the frame four times. The third was an estimate and was not measured.
- These numbers are the design's target and not a requirement in a spec
  ([ADR 0018](../adr/0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)). The
  benchmark has the flat frame, the stripes with a period of 20 pixels and the noise frame of
  this table as cases and fails on a clear slowdown
  ([ADR 0127](../adr/0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md)).
  [docs/performance.md](../performance.md#benchmark) has what Rust takes on these frames.
- A video needs up to three pattern detectors. The scan and the frame map run on the bands of
  rows of [ADR 0124](../adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md): rows in place, the
  other directions in groups of 16 lines through a staging plane
  ([ADR 0126](../adr/0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md)), so
  they scale with the cores, because lines are independent. The time on screen, the counts of
  motion per pixel and the tile sums of the pattern area run on the bands too
  ([ADR 0182](../adr/0182-the-pattern-detectors-per-pixel-steps-run-on-the-bands.md)), and so do
  the sums over each tile's neighbourhood, on bands of rows of tiles, and the reading of bounded
  flat stripes, its columns in groups of 16 and its rows by band
  ([ADR 0315](../adr/0315-the-reading-of-bounded-flat-stripes-runs-on-the-bands.md)). The sums over the window,
  the sign tests and the class of each tile, joining tiles into patterns and measuring each
  pattern run on the analysis thread alone.
- Memory per detector, from the types of its fields: 8 bytes per pixel for the frame map and 8
  for the map of the frame before; 8 for `first` and `last`; 2 for the moves of its stripe's
  ends; and 8 for its track, the level it follows and the frame of its last step, with that
  step's way in the frame's top bit. That is 34 bytes per pixel. Per tile and frame of the window
  it keeps 22 counters and 16 edge moves of 4 bytes each, 152 bytes. The readings, ways and marks
  per tile are kept for the newest frame only. At 1920 x 1080 and 30 frames per second, with
  8,160 tiles and 15 frames in the window, that is 71 MB for the pixels and 19 MB for the tiles.
  The detectors share the chains of one direction, 8 bytes per pixel, what each pixel keeps of
  the directions before, 4, the staging plane, 8, the two planes a detailed scan stages the
  diagonals in, 16, and the plane the motion window writes its new tracks into, 8. That is
  44 bytes per pixel, 91 MB at that size. Joined dot rows add 4 bytes per pixel where a lattice matches
  ([ADR 0302](../adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md),
  [ADR 0326](../adr/0326-the-frame-map-is-built-one-direction-at-a-time.md),
  [ADR 0434](../adr/0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md)). These figures come
  from the types. Only the track was measured, when it took 12 bytes: 24 MiB more at that size
  ([ADR 0226](../adr/0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md)).
- The stage for stripes that the grey code values show unchanged keeps 7 more bytes per pixel,
  1 for the held polarity and 6 for the grey code values of three frames, and 28 bytes per tile
  and frame of the turn memory: 15 MB and 7 MB per detector at that size. It reads every pixel
  of a frame that holds a held pixel, and nothing otherwise. Measured on a full-frame pattern
  of fine stripes at 1920 x 1080 with three detectors and six threads, the analysis took 9.32 to
  9.53 s against 8.11 to 8.31 s and 79 MB more
  ([ADR 0292](../adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md)).
- Each detector keeps one more byte per pixel for the axes a plateau claims. The planes listed
  here take 42 bytes per pixel (34 + 7 + 1). Spare maps, earlier pictures and scratch buffers
  come on top.

## Shape of the core

The pattern check fits the core of the analysis model
([ADR 0054](../adr/0054-one-pass-core-with-rule-sets-as-data.md)) without a change to the flash
stages.

```text
RuleSet          has an optional pattern rule:
                 clause references, pairs when stationary, pairs when changing,
                 area limits as fractions (2/5 and 1/4), time on screen (1/2 s),
                 critical difference (the rule set's own for flashes),
                 flow exemption, checkerboard exemption, whether the text states the time,
                 whether the text states the limits in the rule itself, interpretations
PatternDetector  photometric model + critical difference + band limits + tile;
                 owns the maps of the frame before, first and last per pixel, the window of
                 tile counters; shared by rule sets with equal parameters
Analyzer         new, push and finish, as for flashes; new takes the viewing condition
Analysis         failures of kind stationary pattern and changing pattern, and the four
                 warnings, next to the flash failures of each rule set
```

- A rule set without a pattern rule (WCAG, Trace 2024) creates no detector. Its result says
  that the text has no pattern rule.
- The constants of this page are data of the detector, not of a rule set: the tolerance 3/8,
  the coherence share 7/10, the checkerboard shares and period tolerance, the tile size, the
  motion shares and window. A rule set holds only what its text or its interpretation states.
- The analysis version of each of the four rule sets rose with the change that added the
  pattern check, and rises with any later change to a constant of this page.
- Tests come from the test generator. Its `pattern` module has the pattern layers the
  [pattern prototype](../research/pattern-prototype.md#definition-format) defines.

## Known limits

| Limit | What happens | Test |
| --- | --- | --- |
| Rows of repeated elements between the scan directions | The lattice test searches pitches up to 32 pixels in full-frame two-tone square arrangements on frames at least 64 pixels each way. At 640 by 360, both reported phases of 1.5-pixel dots spaced 3 pixels apart at -23 degrees now fail under all four pattern rule sets. All 196 sampled combinations of seven angles, fourteen pitches and two phases fail, as recorded in ADR 0245. A held rectangle of small disks also qualifies under ADR 0285. Extra luminances, irregular lattices and partial patterns outside both tests rely on the four scan directions | `dots-square-turned-12` now fails under all four pattern rule sets |
| Checkerboards turned by 10 to 30 degrees | They pass, as upright ones do. With squares of 4 to 40 pixels at most 2.1% of the frame counts: the checkerboard test or the coherence test drops the other tiles | none |
| Band ends | Stripes up to 8.2% past the coarse end and 10.3% past the fine end at 1920 x 1080 can count, depending on their angle. At the fine end a chain counts from a mean period of 3 pixels at 1920 x 1080, 1.9% below the band end, before the angle | `viewing-1.6h-period-79`, `band-period-23-over-7`, `band-period-3` |
| The frame's edge | A strip of surround between a pattern and the frame's edge counts as one more stripe when it is no wider along the scan line than the next stripe of its sense and its period is similar to the next one | `pairs-6-from-frame-edge`, `pairs-6-to-frame-edge` |
| Motion per tile | Stripes wider than a tile are part stationary until their edges cross every tile within 0.5 s, so a coarse pattern flows as a whole only from about one period per second | `drift-coarse-1-period-per-second`, `drift-coarse-half-period-per-second` |
| A fast drift | Past about a sixth of a period per frame, a fifth at a period of 20 pixels, a drift is a changing pattern, not a flowing one. At the limit itself part of the frame is changing, at most 21.7% at seven frame rates from 20 to 60 frames per second | `drift-4-of-20-per-frame`, `drift-5-of-20-per-frame` |
| Square arrangements of large dots, square grids of lines | Where the checkerboard test draws the line has no source. On a spacing of 20 pixels, round dots up to 13 pixels wide count and from 14 pixels they do not. A grid of lines 3 pixels wide every 24 pixels passes, with 4.6% of the frame in its largest pattern, and with lines 6 pixels wide it fails with 99.9%. A fine grid, 2 pixels every 12, passes because the chains along its diagonals fail the coherence test. Each pass carries the warning for an uncounted pattern. The [pattern prototype](../research/pattern-prototype.md#square-arrangements-and-the-checkerboard-rule) has the table | `dots-square-16-of-20`, `grid-3-of-24` |
| Turning patterns | A pattern that turns about a point flows only where the flips of a tile have a side in one direction. 60 spokes turning at one period per second are 36.8% changing and 58.0% changing or stationary, and fail both limits. The prototype gives 37.3% and 57.8% ([ADR 0117](../adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md)), because it drops the tiles at the border of the spokes in the frames where they fail the coherence test, and their return counts as flashing; the analysis keeps them as edge tiles ([ADR 0175](../adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md)) | `spokes_that_turn_at_one_period_a_second_are_partly_changing` in the core's pattern tests |
| Pans across stripes of unequal width | A flip has a side only when the pixel leaves the wider stripe. A smooth pan at one period per second across a fence of boards 24 pixels wide and gaps of 12 is changing in up to 34.2% of the frame and fails. With boards and gaps of 18 pixels it flows. The prototype gives the same shares ([ADR 0117](../adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md)) | `a_pan_across_a_fence_with_narrow_gaps_is_partly_changing` and `a_pan_across_a_fence_of_equal_boards_and_gaps_flows` in the core's pattern tests |
| Pans across an irregular fence | A pattern pixel that leaves the frame map and returns within half a second counts as a flash of the pattern, and a board that slides past leaves such pixels wherever the fence does not hold six pairs of stripes. A photographed picket fence that moves one pixel per frame is changing in up to 29.3% of a frame of 448 by 64 pixels and fails. Three readings that leave such pixels out where the picture moves one way were measured and not adopted ([ADR 0293](../adr/0293-returned-pixels-keep-counting-under-a-pan.md), [research page](../research/pan-returned-pixels.md)) | none: the clips come from a photograph outside the repository |
| Corners of slanted patterns at small tiles | A kept tile at the corner of a pattern whose only links to the rest are edge tiles is a pattern of its own. At 640 x 360, with tiles of 8 pixels, slanted stripes lose up to 0.286% of the frame that way; at 1920 x 1080 and 3840 x 2160 no loss was measured ([ADR 0175](../adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md)) | none |
| Oscillating slanted stripes at the ends of their scan lines | Where a rectangle cuts slanted stripes, a few end tiles of an oscillating pattern stay out of the changing area. A tile that holds the last 2 columns sees few flips in one scan direction and is stationary, and a tile whose primary direction differs from that of the tile ahead is judged by the flips of its own direction and can flow. With stripes at 45 degrees both sides together lost up to 0.021% of a 1920 x 1080 frame and 0.70% of a 640 x 360 frame. The moves of their stripes' ends now make those tiles changing: from the floor up, at most 8 pixels of a 640 x 360 frame stay out, and none at 1920 x 1080 or 3840 x 2160 ([ADR 0179](../adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md)). Reversing and flashing patterns lose nothing ([ADR 0177](../adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md)) | the oscillating patterns in `tile_edges.rs` test slanted stripes on tile edges only |
| Oscillations by less than half a pixel each way | An edge moves by whole samples along the scan line its stripes are found on. Stripes that move to and fro by less than half a pixel each way leave the edges on some lines where they are. Upright and level stripes are found along rows and columns and are changing from half a pixel each way. Stripes at 45 degrees are found along a diagonal, whose samples are 1.41 pixels apart: half a pixel moves the edge on some of those lines, and the edges that moved agree on a way, so with a cycle of up to a second they are changing from half a pixel each way too, where they lost up to 37.5% of their area ([issue 132](https://github.com/martinfrancois/seizurecheck/issues/132), [ADR 0167](../adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md)) | `a_pattern_whose_edges_move_by_one_pixel_over_a_quarter_fails` and the two tests of every tile in the core's pattern tests sit on the floor |
| Slow moves of slanted stripes by half a pixel | A tile turns when the edges of its neighbourhood, in one frame or over the window of 0.5 s, agree on a way and later on the other, more than three standard deviations of chance each time, and over the window with at most a quarter of them against the way. At revision 08a6608, the 35%-area patch of 45-degree stripes with period 120 pixels fails with two- and three-second cycles, but passes with a four-second cycle. Its mature pattern reaches 541,699 pixels while changing area reaches only 458,258, below the 518,400-pixel threshold. Removing only retained-turn age eligibility in a diagnostic build makes this witness fail, but does not establish correct behavior after motion stops. The bounded reading in [ADR 0281](../adr/0281-count-observed-turns-of-bounded-flat-stripes.md) reaches 522,144 mature changing pixels on the four-second drawing. Other offsets, shapes and smaller movements remain unqualified. See [issue 137 measurements](https://github.com/martinfrancois/seizurecheck/issues/137#issuecomment-7482531377) and [ADR 0269](../adr/0269-retain-observed-turns-only-while-their-support-corresponds.md). | `half_pixel_diagonal_oscillation_over_a_quarter_is_changing` covers the two-second witness; `four_second_half_pixel_diagonal_oscillation_is_changing` covers the four-second witness |
| Single-sample pulses with asymmetric neighbours | A single-sample stripe has no level when its adjacent scan samples differ by the critical difference. The hard one-pixel lines at spacings 4 to 20 and the symmetric softened reproduction are covered; arbitrary asymmetric waveforms are not established by those controls. [ADR 0244](../adr/0244-count-single-sample-pulses.md) | The `issue_241_` pulse tests |
| Pulsing stripes that slide | A shift of more than two samples breaks the pulse track, for example when half the stripe or less overlaps, or when the samples two stripe widths away differ at all in level or in their distances to the ends. That place is one pair away only where the stripe is as wide as its gap. Lossy encoding can change the levels enough. [Issue 1077](https://github.com/martinfrancois/seizurecheck/issues/1077), [ADR 0455](../adr/0455-count-a-displayed-pulse-during-a-pan.md) | The `issue_299_` tests cover both sides of the overlap limit and a three-pixel shift with matching neighbours |
| Stationary patterns in compressed video | The scan puts the end of a stripe at the first sample past the middle between its two stripes. Where a sample of the edge lies close to that middle, compression that steps the samples at each I-frame moves it across, on many lines at once, and the tile reads a turn. Such a turn does not count where the sums of grey code values show the edges in place ([ADR 0292](../adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md), [stripes that the grey code values show unchanged](#stripes-that-the-grey-code-values-show-unchanged)), and the four MPEG-2 encodes of [issue 205](https://github.com/martinfrancois/seizurecheck/issues/205) that failed by it pass. That measurement needs fine stripes over at least 8 by 8 tiles. By the geometry of its windows, upright stripes with a period of about 48 pixels or more at 1920 x 1080 leave too many tiles without an edge of one kind, and the 3 tiles along the border of a pattern have too few tiles around them: 600 to 660 border tiles of those encodes stay changing. A frame at which the surroundings give no place shows nothing while it is in the turn memory, so the first second of a pattern can keep the old reading: under NHK/JBA the encode with noise 4 keeps 2,010 changing tiles in its first second against the 2,025 of the limit. There the reading of [ADR 0207](../adr/0207-an-edge-lies-at-the-middle-between-its-two-stripes.md) stands, and a compressed stationary pattern can fail as a changing one. The margin is thin: the four encodes reach 57/1,024 of a sample against the floor of 64, so a harder encode can fail too | `still_stripes_whose_edge_samples_cross_the_middle_stay_stationary` and `still_stripes_that_ripple_for_a_frame_stay_stationary` draw the two mechanisms; the encodes are made outside the repository |
| Movements that the grey code values do not show | A turn counts in a tile of fine stripes only when the sums of grey code values show that its stripes moved. Stripes that move to and fro by less than 1/16 of a sample, stripes whose two edges move opposite ways by less than half a sample, and bands narrower than 9 tiles that move by less than half a sample opposite ways, or beside bands that stay, are in place by that measurement. So are lines and bands thinner than a tile that move opposite ways and stay within half a sample of where they lay at the reference frame. Where the edge reading saw a turn in them before [ADR 0292](../adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md), it no longer counts. Measured: stripes with a period of 20 pixels in bands of 64 rows that move an eighth of a pixel opposite ways, with edge samples that cross the middle every 15 frames, failed with 604,992 changing pixels and now pass. Without the crossing edge samples the same bands passed before too, and so did stripes that grow a quarter of a pixel wider at each edge and back | `stripes_that_move_an_eighth_of_a_pixel_while_their_edge_samples_cross_the_middle_are_changing` pins an eighth of a pixel over the whole pattern; `bands_that_move_an_eighth_of_a_pixel_opposite_ways_are_not_seen` pins the bands; `lines_that_go_a_pixel_opposite_ways_are_changing` pins the cases in which single lines and bands of 8 rows that go a whole pixel fail |
| Thin stripes whose single rows lie as far apart as they are wide | Where single rows or columns of stripes go a pixel opposite ways, the pixels between the two places of an edge return to the stripes only when a quarter of the light and of the dark pixels around the tile stay without them ([ADR 0451](../adr/0451-pixels-between-shifted-rows-stay-in-their-stripes.md)). Light or dark stripes of 2 pixels or less keep none once their rows lie 2 pixels apart, so those tiles lose them. Slanted stripes that the scan measures along a diagonal have no such rule | `single_rows_and_columns_of_thin_stripes_that_go_a_pixel_opposite_ways_are_changing` covers stripes from 3 pixels wide, upright and level |
| Stripes with fine texture or grain on them | Grain can break the scan chains. The separate held-picture observation covers equal-width upright or level stripes across the full frame with critically separated luminance ranges | 32 textured stripe pairs and their transpose |
| Interlaced video | Frames are analysed as decoded, both fields woven into one picture. A file the field model admits is also analysed as fields, each shown on its own, and fails when either fails ([ADR 0364](../adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md)). Combing on moving edges of a woven picture is a pattern with a period of 2 lines. At the default viewing condition it counts in frames of 16:9 or narrower with up to 728 lines, such as standard definition and 1280 by 720, and not in larger ones: the band ends at 707 lines, and the steps of its limits reach a little further. Such a file shows those lines on the screen, so it fails where they fill the area for half a second, whatever caused them. Nine clips made from the [public footage](../reference-set/real-footage.md), about 4 to 8 seconds each, had no pattern failure under the four rule sets with a pattern rule: eight woven with FFmpeg's `tinterlace=interleave_top` at 720 lines and one interlaced recording scaled to 720 lines. Their largest single pattern shown for half a second covered 2.2% of the frame, measured at revision f59658ce on 2026-12-25. Bars drawn to comb the whole frame failed. Weaving does two more things. A frame woven across a cut is lines over most of the picture for that one frame, which draws a warning of a short pattern. And combing can cut up what the progressive picture shows: a drawn texture that fails for its pattern when progressive got only the warning of an uncounted pattern once woven ([what a pass does not cover](../what-a-pass-does-not-cover.md#woven-patterns)) | the reference clip; `stripes_of_one_line_count_up_to_728_lines_by_default` holds the limit on both sides |

## Open points for measurement on real footage

None of these has a published source. Each has one place in the design, so settling it changes
one constant or one rule. They go to step 2 of the interpretation procedure when the reference
set holds real footage of water, foliage, fabric, architecture and broadcasts known to have
failed.

| Open point | Where it lives | State until measured |
| --- | --- | --- |
| Regularity tolerance | `similar` in the scan | 3/8, the strictest value that keeps every negative passing |
| Coherence share | frame map | 7/10 |
| The block test of an edge tile | frame map | the coherence share of the tile and one kept neighbour together |
| Checkerboard shares and period tolerance | frame map | 1/2, 1/2 and 1/4 |
| Tile size, which decides what splits a pattern | band setup | 16 pixels at 1920 x 1080 |
| Speed at which a drift becomes smooth flow | motion | half a period per second for stripes narrower than a tile, up to about one period per second for coarse ones |
| Step per frame at which a drift stops being smooth | motion | about a sixth of a period per frame; [ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md) says why a study that found a low risk past it does not move it |
| Shares of the flow test | motion | 1/4 of the flips with a side, flips against the direction at most 1/4 of those with it, 1/4 deep; the same 1/2 and 1/4 judge stripe moves and changes of width |
| Motion judged per tile and not per pattern | motion | per tile; a flowing tile is judged once more with the one tile ahead of it along the scan line, at the share of the flips against the direction |
| A stripe that the frame's edge cuts | scan | a stripe, when it is no wider than the next one of its sense and its period is similar to the next one |
| Stripes on a plain surround, curved stripes, duty cycle and profile | scan | `k` stripes are `k` pairs, curved stripes count along a straight line, and any duty cycle and profile count |
| Band ends widened for the scan directions and the rounding of the period | band setup and scan | counted up to 8.2% past the coarse end and 10.3% past the fine end at 1920 x 1080 |
| Real fences, blinds, brick walls and striped cloth that fill a large part of the frame | the whole check | no exemption. The reference set holds no such clip |
| A pattern that turns about a point | motion | flowing where the flips of a tile have a side; 60 spokes at one period per second are 36.8% changing and fail |
| A pan across stripes of unequal width | motion | tiles that only the edges where the wider stripe advances cross are changing; a fence of 24-pixel boards and 12-pixel gaps at one period per second is up to 34.2% changing and fails |
| Film grain and compression noise that add edges inside stripes | the spatial pre-filter stage of the analysis model | no filter |
| Whether separate patterns add up | pattern area | each on its own, with a warning |
| Camera shake on a stationary pattern | motion | changing when half of the pattern pixels flip within 0.5 s, or flip and see their stripes move, both ways |
| Camera shake on a drifting pattern | motion | flowing or changing by the shares of the flow test. No test covers it |
| An absence shorter than 0.5 s | time on screen | a flashing pattern, which is changing |
| Changing tiles and the 40% limit | pattern area | changing tiles count toward it together with stationary ones |

## Tests seizurecheck must generate

The implementation's tests render the synthetic set of the
[pattern prototype](../research/pattern-prototype.md#the-synthetic-set) with the test generator
and give the expected verdict of every test, per rule set
(`crates/seizurecheck-core/tests/pattern/synthetic.rs`). The set is data:
[`pattern-synthetic-set.json`](../research/data/pattern-synthetic-set.json). Its groups:

1. Stripe pairs: 5, 6, 8 and 9 light stripes on black and dark stripes on white, stationary and
   reversing. Six pairs fail ITU-R, Ofcom and NHK/JBA and pass ISO when stationary. Five and six
   pairs that start at the frame's edge, and six that end at it.
2. Area: stationary stripes over exactly 40% and over 40.04%; reversing stripes over exactly 25%
   and over 25.04%.
3. Critical difference: stripes 19.998 and 20.002 cd/m2 apart; a darker stripe of 159.82 and of
   161.39 cd/m2, where only NHK/JBA fails the second; a sine profile.
4. Band: periods of 3 and 4 pixels, a mean period of 23/7 pixels, and periods of 147, 159 and
   160 pixels at 1920 x 1080; 6 and 8 pixels at 3840 x 2160; 2 and 3 pixels at 1280 x 720; stated
   viewing conditions of 1.6 and 6.4 picture heights, with both sides of the coarse end from
   1.6. Coarse stripes without a stated viewing condition are in
   `crates/seizurecheck-core/tests/pattern/default_viewing.rs`.
5. Orientation: stripes at ten angles from 15 to 157.5 degrees, and a period of 5 pixels at 30
   degrees.
6. Curved and radial: concentric rings, 60 spokes, a spiral.
7. Rows of repeated elements: dots in square and hexagonal arrangement, rows of dots, a square
   arrangement at 45 degrees, bricks, a grid of lines.
8. Checkerboards: squares of 2 to 73 pixels and one turned by 45 degrees.
9. Time: a pattern shown for 14 and for 15 frames; shown once for 12 frames; shown 6 frames on
   and 6 off.
10. Motion: drifts of a quarter, one and three periods per second; steps of 4 and of 5 pixels a
    frame at a period of 20; thin lines at 0.75 and at 2.8 periods per second; stripes three
    tiles wide at half and at one period per second; rings that grow from the centre. Each
    changing kind over 30.6% of the frame, which fails, and over 20.2%, which passes:
    oscillation, contrast reversal once and 7.5 times a second, a pattern shown 6 frames on and
    6 off, and a turn of direction.
11. Several patterns and objects in front: two patterns of 22.3% each; one of 44.2%; a bar of 8
    and of 64 pixels across it; text-like blocks over stripes.
12. Regularity: periods that alternate between 20 and 32 pixels, and between 20 and 33; bars of
    unlike widths.
13. Negatives: binary noise in cells of 1 to 16 pixels, still and new every frame; grey noise;
    pages of text-like blocks at three sizes in both polarities; bricks below the critical
    difference; a ramp; a flat frame.

The prototype ran on sRGB content at 30 frames per second only. The implementation adds:

14. The time tests at 24, 24,000/1,001, 25, 30,000/1,001, 30, 50, 60,000/1,001, 60 and 120
    frames per second and at variable frame times: one frame short of 0.5 s and the first frame
    at or over it. The changing area and the pairs of a changing pattern are tested at the same
    rates. The pairs, the area and both ends of the band of a stationary pattern are tested at 25
    frames per second on sRGB, SDR video, PQ and HLG.
15. SDR video under ITU-R (BT.1886) and under Ofcom (table model) with code values on both sides
    of 20 and 160 cd/m2 between the stripes.
16. PQ and HLG content: stripes with the darker stripe at 160 cd/m2 or above on both sides of a
    Michelson contrast of 1/17, under ITU-R, Ofcom, ISO and NHK/JBA, and stripes below
    160 cd/m2 on both sides of 20 cd/m2.
17. A 4:3 and a portrait file, for the scaling of band and tile.
18. A pattern that turns about its centre, a pattern under camera shake of 1 and of 5 pixels,
    and a pan across a fence-like pattern at one period per second.
19. Each warning: patterns that add up, a checkerboard and binary noise over 25%, a flowing
    pattern over 25%, a pattern over 40% shown for 14 frames.
20. The reference clips: every clip of the reference media that the implementation's decoder
    reads passes all four rule sets. The prototype's decoder could not read
    `simple-animated-clock.webp`. seizurecheck reads it, and it passes every rule set
    ([real-footage results](../reference-set/real-footage-results.toml)).

## Interpretations and what decided them

| Interpretation | Decided by | Record |
| --- | --- | --- |
| ITU-R, Ofcom, ISO and NHK/JBA get a pattern verdict; WCAG and the Trace proposal do not | the texts | [ADR 0093](../adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md) |
| NHK/JBA's "most of the screen" is ITU-R's 40% and 25% with more than five pairs | step 1a | [ADR 0093](../adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md) |
| A pattern over ISO 5.3, a recommendation, is a failure | martinfrancois's decision that patterns are in the verdict (ADR 0012); agent choice for the wording | [ADR 0093](../adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md) |
| Stripes count when they differ by the rule set's flash critical difference | the texts; step 1a for NHK/JBA | [ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md) |
| Every edge needs the critical difference, and the stripes of a pattern need not match each other in luminance | the texts | [ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md) |
| "Clearly discernible" is the critical difference plus the band | the texts for the difference; step 1d for the band | [ADR 0094](../adr/0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md), [ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) |
| Stripe pairs count between 0.41 and 18.5 cycles per degree | step 1d (Wilkins 2005), after step 1c gave two tools that disagree; step 2 on sampled frames found no clip near a limit with either band | [ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) |
| Pixels become degrees on a 1920 x 1080 display at 3 picture heights for the fine end of the band and at 9 for the coarse end | the published viewing distances, ITU-R BT.500 and Annex D of ISO 9241-391:2016 (ADR 0339, ADR 0431) | [ADR 0339](../adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md), [ADR 0431](../adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md), [ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) |
| The band ends are widened for the scan directions and the rounding of the period | stricter reading | [ADR 0095](../adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md) |
| Patterns are chains of edges along scan lines in four directions | agent choice among methods; the texts' own quantities | [ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md) |
| Neighbouring periods may differ by 3/8 | steps 2 and 3 | [ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md) |
| `k` stripes on a plain surround are `k` pairs; curved stripes count along a straight line; any duty cycle and profile count | stricter reading | [ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md) |
| Stripes must continue on 7/10 of the neighbouring line | steps 2 and 3 | [ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md) |
| A tile that holds a pattern's last lines counts toward the pattern next to it and joins no other tile | the texts' area, which a pattern's last lines belong to; steps 2 and 3 for the block test | [ADR 0175](../adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md) |
| A stripe that the frame's edge cuts is a stripe | stricter reading: steps 1a to 1d give nothing, and the 23 clips pass in full runs with the rule and, before it was added, without it | [ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md) |
| No kind of picture is exempt: fences, blinds, brick and cloth count when they meet the limits | the texts, which name no exception | [ADR 0096](../adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md) |
| Checkerboards are not counted | ISO's note for ISO; step 1a for the others | [ADR 0097](../adr/0097-checkerboards-are-not-counted.md) |
| A checkerboard is a tile with chains of close period in both pairs of crossing directions, on half of its pixels | agent choice; step 2 measured a smaller and a larger value of each constant | [ADR 0097](../adr/0097-checkerboards-are-not-counted.md) |
| A pattern counts after 0.5 s on screen, under all four | ISO's text; step 1a for the others | [ADR 0098](../adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md) |
| An absence shorter than 0.5 s makes a flashing pattern | stricter reading | [ADR 0098](../adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md) |
| A turn does not count where the sums of grey code values show the edges of a tile and of its surroundings in place, and returned pixels do not count where they also show the difference between light and dark stripes unchanged | measured on four MPEG-2 encodes of stationary stripes and five whose stripes move by an eighth of a pixel; agent choice for 1/16 and 1/2 of a sample, 9 by 9 tiles and a quarter of a tile's edges for a jump, measured against smaller surroundings and against sums of luminance | [ADR 0292](../adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md) |
| Area is the pixels of one connected pattern as a share of the frame | the texts' wording; step 1c (Harding FPA, IRIS) | [ADR 0099](../adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md) |
| Patterns are one when their tiles of 16 pixels touch | agent choice; step 2 measured tiles of 8 and of 32 pixels | [ADR 0099](../adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md) |
| Stationary, changing and flowing come from polarity flips over 0.5 s | the texts for the classes; stricter reading for slow drift and for coarse stripes, where steps 1a to 1d give nothing and no clip holds a pattern large enough to decide; agent choice for the shares, with step 2 on a smaller and a larger value of each | [ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md) |
| Changing tiles count toward the 40% limit | stricter reading | [ADR 0100](../adr/0100-pattern-motion-classes-from-polarity-flips.md) |
| A flip that keeps both ends of its stripe is deep: a reversal | agent choice; no drift slower than half a period a frame keeps them, and step 2 found no verdict that changes on the synthetic set or the real footage | [ADR 0176](../adr/0176-a-flip-that-keeps-its-stripe-s-ends-is-a-reversal.md) |
| A flowing tile is changing when its flips and those of the tile ahead together go against its direction more than a quarter | stricter reading where a drift and an oscillation look the same from the tile; step 2 found no verdict that changes on the synthetic set or the real footage | [ADR 0177](../adr/0177-an-end-tile-of-a-pattern-is-judged-with-the-tile-its-stripes-continue-into.md) |
| A tile is changing when its flips and the moves of its stripes' ends reach half of its pattern pixels and go against their direction more than a quarter, unless its stripes changed width more than a quarter as often as both ends moved | stricter reading for oscillations of any amplitude down to one sample; agent choice for reusing the shares of a moving and a flowing tile; step 2 found no verdict that changes on the synthetic set or the real footage | [ADR 0179](../adr/0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md) |
| A tile is changing when at least half of its pattern pixels read that the edges of their stripes agreed on a way and then on the other, each time by more than three standard deviations of chance over the tile and its neighbours or over the tile alone, or have no end of their stripe in reach; and a tile flows only when half of its pattern pixels read edges that agree | stricter reading for oscillations slower than the window, zooms, stripes that change width, and still stripes that flowed by the flips of noise; agent choice for three standard deviations, measured against two and four; step 2 found no summary line that changes on the real footage, and 20 of 150 encoded still patterns between 25% and 40% of the frame that newly fail | [ADR 0167](../adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md) |
| A bounded flat stripe reads as changing where its own edges moved on both axes and the corresponding runs turned within the observation window | measured on the four-second half-pixel oscillation, the partly held patterns and the reversal into steady drift | [ADR 0281](../adr/0281-count-observed-turns-of-bounded-flat-stripes.md) |
| Calling a tile changing unless it is shown still is not adopted | measured: 33 of 150 encoded still patterns fail with the form that sees a move of one sample | [ADR 0180](../adr/0180-changing-unless-shown-still-is-not-adopted.md) |
| A turning pattern and a pan across unequal stripes stay partly changing | stricter reading; no footage decides a change of the motion rule | [ADR 0117](../adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md) |
| Returned pixels keep counting under a pan | measured: leaving them out where the edges step one way loses changing failures beside light that changes, a floor on the levels of each tile does not clear the pan, and a comparison with the pixel each one came from misses light that changes by less than 20 cd/m2 from one frame to the next | [ADR 0293](../adr/0293-returned-pixels-keep-counting-under-a-pan.md) |
| A short pattern is one that left before its time on screen | agent choice: the warning marks what the time on screen decided | [ADR 0116](../adr/0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md) |
