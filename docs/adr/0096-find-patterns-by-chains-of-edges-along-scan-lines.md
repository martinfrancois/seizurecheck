---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Find regular patterns by chains of edges along scan lines in four directions

Narrowed by [ADR 0175](0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md):
a tile that fails the coherence test below keeps its pixels when it borders a kept tile, as an
edge tile whose pixels count toward that tile's pattern. Narrowed by
[ADR 0207](0207-an-edge-lies-at-the-middle-between-its-two-stripes.md): once found, an edge moves
to the first sample past the middle between the extremes of its two stripes. Narrowed by
[ADR 0219](0219-a-stripe-that-the-side-of-a-pattern-cuts-joins-its-chain-at-any-width.md): a
chain takes one stripe that the side of a pattern cuts at each end, whatever the tolerance says
of its period, when it is no wider than its neighbour of the same sense.

Narrowed by [ADR 0237](0237-follow-the-rows-of-a-turned-dot-lattice.md) for a frame of separated
dots whose rows follow a turned square lattice.

Narrowed by [ADR 0245](0245-follow-the-verified-dot-row-for-coherence.md) for the coherence
neighbour of a verified full-frame dot lattice.

Narrowed by [ADR 0247](0247-check-coherence-on-adjacent-diagonal-lines.md) for the two
ways to reach an adjacent diagonal scan line when checking coherence.

Narrowed by [ADR 0283](0283-measure-full-frame-textured-stripes-in-held-pictures.md) for
held full-frame stripes whose complete luminance ranges differ critically.

## Context and Problem Statement

The pattern rules count light-dark pairs of stripes, compare the luminance of dark and light
bars in cd/m2, and limit the share of the screen a pattern occupies (Ofcom Annex 1, paragraphs 5
and 5.1; ITU-R BT.1702-3, Attachment 1 to Annex 1; ISO 9241-391, 5.3.1). They cover stripes in
any orientation, straight or curved, parallel or radial, and rows of repeated elements such as
dots. No text says how regular a pattern must be, and none gives a method. The Harding FPA
manual mentions a regularity limit and does not publish its value.

seizurecheck needs a method that measures pairs, contrast and area in the texts' own terms, in
integer arithmetic ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md)),
and keeps text, noise, foliage and water out. Which method, how regular must stripes be, and is
any kind of picture exempt?

## Decision Drivers

* The measured quantities must be the texts': pairs, cd/m2 between neighbouring stripes, pixels
  occupied.
* Identical results on every platform, so integers after the lookup tables.
* Every orientation and curved stripes.
* Harmless footage of the reference set passes
  ([four-step procedure](0015-four-step-procedure-for-interpretations.md), step 3).
* A cost per frame that a one-pass core can pay
  ([ADR 0054](0054-one-pass-core-with-rule-sets-as-data.md)).

## Considered Options

* A Fourier transform of the whole frame, as in EA IRIS
* A Fourier transform per block, as in NHK's detector of 1998
* Chains of edges along scan lines in four directions on the luminance plane
* Chains of edges along scan lines in eight directions
* Chains of edges on smoothed copies of the luminance plane at several scales

## Decision Outcome

Chosen option: "Chains of edges along scan lines in four directions on the luminance plane",
because it measures what the texts limit, in exact integers, and the prototype got every test of
its set right with it.

The method, in short. The [pattern model](../architecture/pattern-model.md) has the full
definition.

1. Scan every row, every column and every diagonal of both senses.
2. Along a line, an edge is where the luminance leaves the running extreme of the current
   stripe by the critical difference
   ([ADR 0094](0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md)).
3. The frame's edge ends the stripes that touch it, so the first and the last sample of a line
   with edges are edges too.
4. A period is the distance between two edges of the same sense. A chain is a run of edges
   whose periods lie in the band
   ([ADR 0095](0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md)) and whose neighbouring
   periods differ by at most 3/8 of the longer one, or by one sample.
5. A chain of `len` edges holds `len div 2` stripe pairs. Its pixels, from the first edge to
   the last, are pattern pixels with that pair count. A pixel keeps the largest count of the
   chains through it.
6. A tile of pattern pixels is dropped when fewer than 7/10 of them have a neighbour of the same
   polarity on the next parallel line. This is the coherence rule. Stripes continue across
   lines, and noise does not.

Pairs. `k` light stripes on a dark surround give `2 k` edges and count as `k` pairs: the
surround after the last stripe is its dark partner. This is the stricter reading. Curved
stripes are counted along a straight line, so three concentric rings are six pairs along a
diameter. Duty cycle and profile have no limit: thin lines on a wide ground and a sine profile
count like square stripes of equal width, because no source gives a limit. Data read on
2026-12-07 agree: in four patients, stripes with a light share of 20% to 80% all provoked
epileptiform activity, most at 35% to 50% (Wilkins 1995, *Visual Stress*, ISBN 0 19 852174 X,
p. 16, Fig. 2.9), and sine stripes provoke too (p. 14).

The frame's edge. A stripe that the frame cuts is a stripe: six light stripes of which the
first touches the frame's edge are six pairs, as they are in the middle of the frame. No text
or other source speaks of the frame's edge (steps 1a to 1d). The 23 clips pass in full runs
with this rule and, before it was added, without it. No verdict changes, so step 2 takes the
stricter reading. A line that a pattern fills from
edge to edge with `k` stripes counts `ceil(k / 2)` pairs. The stripe at the frame's edge may
not be wider than the next stripe of its sense, which keeps a wide margin of surround from
counting as a stripe. A margin that is no wider than the next
stripe of its sense, with a period similar to the next one, does count as one and adds its
pixels to the pattern.

No kind of picture is exempt. The texts name no exception for photographed patterns, so a
fence, blinds, a brick wall or striped cloth count when they have more than five pairs that
differ critically, lie in the band, cover more than the area limit and stay for 0.5 s. A brick
wall over the whole frame fails in the prototype. Text, foliage, water and grain have no rule of
their own either. They stay out because their periods are not similar over six pairs or do not
continue on the next line, and the pattern model gives the measured area for each.

Regularity. No source gives a value (steps 1a to 1d). Step 2 measured tolerances from 1/8 to
5/8 on the 23 clips of the reference media that could be decoded and on the prototype's
synthetic set. Verdicts change, so step 3 takes the strictest value that gets every video
right. A wider tolerance finds more patterns and is the stricter one, and 3/8 is the widest
that keeps every negative passing. At 4/8, still binary noise in cells of 8 and of 16 pixels
fails with 45.5% and 67.6% of the frame in one pattern, and bars of unlike widths fail. At 5/8
a clip of sea waves has 45.1% of a sampled frame in one pattern and fails in a full run with
40.3%.

| Tolerance | Largest pattern in any sampled frame of the 23 clips | Synthetic negatives that fail |
| --- | --- | --- |
| 1/8 | 0.77% | none |
| 2/8 | 0.91% | none |
| 3/8 | 1.17% | none |
| 4/8 | 10.79% | binary noise in cells of 8 and of 16 pixels, bars of unlike widths |
| 5/8 | 45.12% | binary noise in cells of 2 and of 4 pixels, pages of text-like blocks at two sizes, bars of unlike widths |

Coherence. No source gives a measure (steps 1a to 1d). Step 2 ran the 90 generated tests
without motion with each candidate. Without the rule, eight tests fail that should pass: seven noise tests, with up to 60% of the
frame in one pattern, and a checkerboard with squares of 3 pixels. With 5/10 three of them
still fail. With 6/10 one does: grey noise in cells of 12 pixels, with 50.9% of the frame in
one pattern. With 7/10 and with 8/10 every test is right. With 9/10 five positives pass: three
arrangements of dots, dots in a square arrangement at 45 degrees, and stripes with a period of
5 pixels at 30 degrees. Verdicts change, so step 3 takes the strictest
value that gets every test right. A lower share drops fewer tiles and is the stricter one, and
7/10 is the lowest tenth that keeps every negative passing.

What is left (step 4). A failure states, for the pattern that failed, the share of its area on
chains whose neighbouring periods all agree within 1/8. A reader sees whether a failure rests on
even stripes or on stripes near the tolerance. When the coherence rule or the checkerboard rule
of [ADR 0097](0097-checkerboards-are-not-counted.md) drops more than 25% of the frame for 0.5 s
or longer, the result carries a warning.

### Consequences

* Good, because pairs, contrast and area are measured as the texts state them.
* Good, because the method is integer arithmetic on the luminance plane the flash check already
  has.
* Good, because stripes at any angle, rings, spokes and spirals are found: all four scan
  directions together see a stripe within 22.5 degrees of its normal.
* Good, because text is kept out without a text detector: lines of text do not make chains of
  six pairs with even periods over much area. The largest pattern on a page of text-like blocks
  is 0.99% of the frame.
* Bad, because rows of repeated elements are found only when the rows run within about 4
  degrees of horizontal, vertical or a diagonal. A square arrangement of dots turned by 12
  degrees passes. The pattern model lists it as a known limit with a test.
* Bad, because the tolerance of 3/8 rests on 23 clips and a synthetic set. It is in the open
  points of the pattern model.
* Bad, because the scan is the most expensive stage of the analysis. The measured cost is in
  the pattern model.
* Neutral, because bars of unlike widths can count when their periods happen to stay within the
  tolerance for six pairs. Ofcom's wording counts light-dark pairs of stripes and does not ask
  for equal widths.

### Confirmation

The implementation's tests generate the synthetic set of the
[pattern prototype](../research/pattern-prototype.md) and must give the expected verdict of
every test in it, among them periods that alternate between 20 and 32 pixels (counted) and
between 20 and 33 pixels (not counted), six pairs that start at the frame's edge and six that
end at it (counted), and five that start at it (not counted). Every reference clip that the
implementation's decoder reads must pass.

## Pros and Cons of the Options

### A Fourier transform of the whole frame, as in EA IRIS

IRIS transforms the frame, keeps the strong peaks of the spectrum, transforms back, and groups
the shapes of the result. The size of the largest group is its stripe count, and the smallest
rotated rectangle around the group its area.

* Good, because one transform finds a pattern at any angle.
* Bad, because the spectrum gives no pair count and no difference in cd/m2. IRIS reads both
  from shapes after thresholding, with thresholds that have no source.
* Bad, because a pattern that fills a part of the frame spreads over the spectrum, so area and
  position come from a second step.
* Bad, because identical results across platforms need a fixed-point transform.
* Neutral, because this option was judged from IRIS's source and not measured.

### A Fourier transform per block, as in NHK's detector of 1998

The frame is cut into blocks of 16 x 16 pixels. A block is periodic when its spectrum has a
dominant peak, and the frame fails on the share of periodic blocks.

* Good, because area is local and cheap.
* Bad, because a block of 16 pixels can't hold six pairs of stripes wider than 2.7 pixels, so
  pairs are not counted at all.
* Bad, because contrast in cd/m2 and the 160 cd/m2 limit of the darker stripe are not in a
  spectrum.
* Neutral, because this option was judged from the paper and not measured.

### Chains of edges along scan lines in four directions on the luminance plane

The method above.

* Good, because each of the texts' quantities is counted directly.
* Good, because it is exact: additions, comparisons and one cross-multiplication per period.
* Bad, because a regular arrangement between the four directions is missed.

### Chains of edges along scan lines in eight directions

Lines at 26.6 and 63.4 degrees would be added to the four.

* Good, because the worst angle between a stripe's normal and a scan line falls from 22.5 to
  about 13 degrees.
* Bad, because it doubles the cost, and turned arrangements of dots are still missed between
  the directions.

### Chains of edges on smoothed copies of the luminance plane at several scales

Each scale would blur away detail finer than its stripes before the scan.

* Good, because coarse stripes with fine texture on them would be found.
* Bad, because every scale is another full scan, and the blur changes the luminance difference
  that the texts state in cd/m2.

## More Information

The prototype is Python with compiled integer kernels. Its measurements, the candidate tables
and the definition of the synthetic set are in the
[pattern prototype](../research/pattern-prototype.md). The tolerance and the coherence share
should be measured again when the reference set holds real footage of water, foliage, fabric
and architecture.

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
