---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Checkerboards are not counted as regular patterns

Narrowed by
[ADR 0209](0209-a-pixel-takes-the-diagonal-chain-of-the-pixel-beside-it-in-the-checkerboard-test.md):
along a diagonal a pixel takes the chain of the pixel to its left or right when its own line has
none, so a checkerboard of squares of 2 pixels is not counted where its period lies in the band.

## Context and Problem Statement

Along any row or column a checkerboard is a perfect run of light and dark stripes, so a detector
that works on scan lines
([ADR 0096](0096-find-patterns-by-chains-of-edges-along-scan-lines.md)) counts it like stripes.
The sources say:

- ISO 9241-391 (2014 draft), 5.3.1, note 2: checkerboards do not provoke seizures, while text
  can when its spacing forms stripes.
- Ofcom Annex 1, paragraph 5, and ITU-R BT.1702-3, Guideline 2: stripes include rows of repeated
  elements such as polka dots. Neither mentions checkerboards.
- Wilkins, Darby and Binnie (1979): patterns that stimulate more than one orientation are less
  epileptogenic. Wilkins, Emmett and Harding (2005): energy in orthogonal orientations lowers the
  risk.
- The Harding FPA manual: structure across a pattern can split it and let it pass.

Does a checkerboard count, under which rule sets, and what test tells it from rows of dots,
which the texts do count?

## Decision Drivers

* A text's own statement decides for its rule set
  ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).
* The order of sources in the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md).
* Rows of dots must still count under Ofcom and ITU-R.
* Stripes at 45 degrees must still count: their rows and columns both show stripes.
* The test must use what the scan already produces.

## Considered Options

* Count checkerboards under every rule set
* Drop checkerboards under ISO only
* Drop, under every rule set, a tile whose chains cross with similar periods in both pairs of perpendicular directions
* Drop, under every rule set, any tile with chains in two crossing directions

## Decision Outcome

Chosen option: "Drop, under every rule set, a tile whose chains cross with similar periods in
both pairs of perpendicular directions", because ISO's note states it for ISO, step 1a carries
the statement to the three texts that are silent, and the test keeps dots and diagonal stripes.

The test, per tile, on the maps of the four scan directions:

```text
c    pattern pixels of the tile: pixels on a chain of 6 or more pairs in any direction
hv   pixels of c that lie on chains of 2 or more pairs in both the row and the column
     direction, with close mean periods
dd   the same for the two diagonal directions
close(a, b): |a - b| <= 16 or 4 * |a - b| <= max(a, b), on mean periods in 1/16 pixel

the tile is two-directional when 2 * hv >= c and 2 * dd >= c
```

A two-directional tile holds no pattern pixels. A checkerboard has chains of similar period in
both pairs. Stripes agree in one pair at most: upright stripes along the two diagonals, stripes
at 45 degrees along the row and the column.

Deciding steps. ISO: the text's own note. ITU-R, Ofcom and NHK/JBA: step 1a, ISO's statement on
the same thing, and the Harding FPA manual (step 1c) and Wilkins (step 1d) point the same way.

No source says how to tell a checkerboard from dots that count (steps 1a to 1d), so the two shares
of one half and the period tolerance of 1/4 are seizurecheck's own. The [explanatory notes of
2004](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf)
by the maker of the Harding FPA, found on 2026-12-23, accept any repeated elements on a square grid
(section 5). That would also pass small dots on such a grid, which Ofcom and ITU-R count, and the
text decides ([ADR 0008](0008-standards-text-decides-over-harding.md)). Step 2 ran the 90 generated tests
without motion with a smaller and a larger value of each. With shares of 1/4, two arrangements of dots pass that Ofcom and ITU-R count: round dots 10
pixels wide every 20 pixels, and the same arrangement at 45 degrees. With shares of 3/4, three
verdicts change to a failure: dots 16 pixels wide every 20 pixels, a grid of lines 3 pixels wide
every 24 pixels, and grey noise in cells of 12 pixels, which is a negative. With a period
tolerance of 1/8 the grid and the grey noise fail, and with 1/2 hexagonal dots pass, which the
texts count. One half and 1/4 are the only tested values that get every test of the set right
(step 3). The set is seizurecheck's own, so the values stay open points of the pattern model.

What the test does with other arrangements, measured at 1920 x 1080:

| Picture, light on black over the whole frame | In two-directional tiles | Largest pattern | When stationary |
| --- | --- | --- | --- |
| Round dots 10 pixels wide every 20 pixels | 0.0% | 99.9% | fails |
| Round dots 13 pixels wide every 20 pixels | 16.0% | 84.0% | fails |
| Round dots 14 pixels wide every 20 pixels | 63.9% | 0.1% | passes |
| Round dots 16 pixels wide every 20 pixels | 99.9% | 0.0% | passes |
| Square dots 13 pixels wide every 20 pixels | 16.0% | 84.0% | fails |
| Square dots 16 pixels wide every 20 pixels | 40.2% | 1.4% | passes |
| Grid of lines 3 pixels wide every 24 pixels | 64.6% | 4.6% | passes |
| Grid of lines 6 pixels wide every 24 pixels | 0.0% | 99.9% | fails |
| Grid of lines 8 pixels wide every 60 pixels | 38.5% | 54.0% | fails |
| Bricks of 60 x 24 pixels, joints of 3 pixels | 0.0% | 100.0% | fails |
| Bricks of 30 x 30 pixels, joints of 3 pixels | 38.7% | 53.1% | fails |
| Checkerboard, squares of 20 pixels | 100.0% | 0.0% | passes |
| The same checkerboard turned by 10 degrees | 97.2% | 0.0% | passes |

A stationary pattern fails above 40% of the frame.

What is left (step 4): when the pixels in two-directional tiles, together with those the
coherence rule of ADR 0096 dropped, are more than 25% of the frame for 0.5 s or longer, the
result carries a warning with both shares. A reader then sees every case this record decided.

### Consequences

* Good, because checkerboards with squares of 2 to 73 pixels pass in the prototype, upright and
  turned by 45 degrees.
* Good, because rows of dots, hexagonal dots, bricks and stripes at every tested angle still
  count.
* Bad, because Ofcom and ITU-R do not exempt checkerboards in their text. A reader who takes a
  checkerboard for rows of repeated squares would fail it. The warning marks these cases.
* Bad, because a square arrangement of large dots and some square grids of lines read as
  two-directional, and where the line is drawn between them and small dots has no source. The
  table above shows that the line is not even: a grid passes or fails with the width of its
  lines.
* Bad, because a coarse checkerboard keeps some pattern pixels: with squares of 73 pixels the
  largest pattern is 1.24% of the frame, which is far under every limit.

### Confirmation

Tests the implementation generates, from the
[pattern model](../architecture/pattern-model.md#tests-seizurecheck-must-generate): checkerboards
with squares of 2, 3, 4, 8, 20, 60 and 73 pixels and one turned by 45 degrees pass, those with
squares of 3 pixels and more with the warning; round dots 10 pixels wide every 20 pixels fail;
round dots 16 pixels wide every 20 pixels pass with the warning; stripes at 45 degrees fail.

## Pros and Cons of the Options

### Count checkerboards under every rule set

A checkerboard over 40% of the frame would fail all four rule sets.

* Good, because it is the strictest reading of Ofcom and ITU-R.
* Bad, because it contradicts ISO's note under the ISO rule set.
* Bad, because the science the rules rest on finds checkerboards much less provocative than
  stripes.

### Drop checkerboards under ISO only

ISO would pass a checkerboard, and ITU-R, Ofcom and NHK/JBA would fail it.

* Good, because each rule set would follow its own words only.
* Bad, because the three texts are silent, not opposed, and the procedure fills silence from
  another standard first.

### Drop, under every rule set, a tile whose chains cross with similar periods in both pairs of perpendicular directions

The test above.

* Good, because it separates checkerboards from stripes at any angle with data the scan already
  has.
* Bad, because its two shares and its tolerance are seizurecheck's own.

### Drop, under every rule set, any tile with chains in two crossing directions

A tile would be dropped as soon as its rows and its columns both hold chains.

* Good, because it is one test less.
* Bad, because stripes at 45 degrees have chains in rows and columns and would pass.
* Bad, because every square arrangement of dots would pass, against Ofcom's and ITU-R's words.

## More Information

Squares of 2 and 3 pixels never reach this test at 1920 x 1080. Squares of 2 pixels have a
period of 2.83 pixels along the diagonals, which is below the band, so none of their pixels
counts and no warning is raised. Squares of 3 pixels fail the coherence rule of ADR 0096: only
2/3 of their pixels have a neighbour of the same polarity on the next row. The measurements are
in the [pattern prototype](../research/pattern-prototype.md).

martinfrancois was not asked about this decision and was not told before it was made. It is on
the list for his review in the pull request that added this record.
