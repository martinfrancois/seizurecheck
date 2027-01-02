---
status: accepted
date: 2027-01-02
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A colour near the last red is told from the code values

## Context and Problem Statement

[ADR 0690](0690-a-rising-red-share-is-told-from-the-code-values.md) tells from the code values that the
red share of a pixel stays above its lowest one. That settles a pixel that has shown no saturated red.
A pixel that has shown one asks a second question in each frame: is its colour still within 1/5 of that red
on the CIE 1976 diagram? The check looked up the light of the three codes of such a pixel, in two tables of
two sizes, and worked out the distance for eight pixels at a time. In a feature film these pixels are in
most blocks of many scenes, and the two questions together were the largest part of the red check. Can one
pass over a block answer both, without a table of light?

## Decision Drivers

* The reports stay byte-identical. A quick test may miss a pixel, but may never settle one whose state
  changes.
* The proof covers every colour of both ranges, with the rounded light tables that the program uses.
* A processor without AVX2 takes the way it takes today and is not slower.
* The state of a pixel does not grow.

## Considered Options

* Three straight lines over the ratios of the codes, for each cell of the diagram
* Work out the light from the codes in 16 bits, and the distance from it
* Limits on the ratios of the codes, kept for each pixel
* One limit for a block or a quarter of it
* The tables of light as before, read with AVX2

## Decision Outcome

Chosen option: "Three straight lines over the ratios of the codes, for each cell of the diagram", because it
settles 99% of the pixels near their red with byte arithmetic on 32 pixels at a time.

* The place of a colour on the diagram depends only on the ratios of its three lights. The light of BT.1886 is
  a power of the code above black, so the place depends only on the ratios `g / r` and `b / r` of these codes.
  The colours near one red fill an area of the two ratios that holds pure red, the point (0, 0), and that
  straight lines follow closely.
* The stored word of a pixel after a red holds a cell of the diagram of 38 by 26 parts of 4,096 (8 bits, 9
  before) and an upper bound of the lowest share (6 bits, 5 before). A colour is near every red of the cell when
  `m * g + n * b < 64 * r` holds for the three pairs `m` and `n` of the cell.
* Each `m` and `n` is a number for the column of the cell plus one for its row, so they come out of two byte
  shuffles of 16 entries. A search by simulated annealing found them: it kept every area inside of the true one
  and made the three hold as many of the near colours of a feature film as it could. It looked at each edge once
  in every degree. In one cell a corner between two degrees let colours pass that are 0.2001 from a red, so one
  number was raised by 1 afterwards. Nothing rests on the search, because a test goes through every colour and
  every red.
* The bounds are steps of the ratio of code values, fine from 0.5 to 0.95 and coarse above. So the test of
  ADR 0690 works on a pixel after a red too, and one pass answers both questions.
* The pass writes masks for 64 blocks. The pixels it leaves open are looked at one by one afterwards.
* The changes of a single channel, which two detectors share, get masks for 64 blocks in the same way. Straight
  lines over the tables of limits tell most changes that cannot become a red transition, before the tables
  are read.
* The straight lines over the tables of limits need bounds that fit 8 bits. A curve whose bounds don't fit gets
  no lines, and its changes go to the tables.
* This form runs on processors with AVX2, for 8-bit video with the primaries of BT.709 under BT.1886, at a
  distance of 1/5. Everything else, such as the primaries of BT.601, BT.2020 and P3, takes the loops it took
  before, which read the new word.

### Consequences

* Good, because on recorded pictures of three passages of a feature film the red share of one detector takes
  46% to 60% of the time it took, and the changes of a single channel take 56% to 66%.
  In whole checks of two of them the red check takes 24% and 35% fewer processor cycles.
* Good, because the reports are the same byte for byte.
* Bad, because the red share of one detector now exists in two forms, and a change of its rules has to be
  made in both.
* Bad, because the numbers of the lines hold for BT.1886, BT.709 and a distance of 1/5 only. Another cell size or
  another distance needs a new search.

### Confirmation

All tests are in `crates/seizurecheck-core/src/flash/red/`.
`a_near_colour_is_within_a_fifth_of_every_red_of_the_cell` goes through every saturated red and every colour of
both ranges with the real tables. It measures the distance of each colour that the lines let pass with the exact
matrix of BT.709, which the distance rule itself uses. Two functions store the cell of a red, one with rounded
coefficients and one with the exact matrix, and they choose different cells for some reds. The test counts such a
red in both. The farthest colour is 0.19986 from a red in narrow range and 0.19989 in full range.
`a_saturated_red_lies_in_its_cell` goes through the saturated reds.
`a_bound_is_never_below_the_ratio_it_is_made_from` covers every ratio.
`a_block_is_settled_as_its_pixels_are` compares the vector test with its scalar form on random blocks.
`only_doomed_changes_are_dropped_and_few_are_left` goes through every colour on six curves, and
`a_bound_over_the_last_code_gives_no_lines` takes two curves whose bounds don't fit 8 bits.
`share_single_with_tables_soa_matches_legacy_bit_for_bit` in `flash/red.rs` compares the whole state machine
with the other form, and checks every stored bound against the state of its pixel.

## Pros and Cons of the Options

### Three straight lines over the ratios of the codes, for each cell of the diagram

Each cell of a grid over the diagram holds three straight lines, and a pixel whose ratios of green to red
and of blue to red lie on the near side of all three is near the red before.

* Good, because 32 pixels need two shuffles, three multiplications and three comparisons each way.
* Good, because whether a scene is noisy or still hardly changes its cost.
* Neutral, because two lines hold 97.8% of the near colours and three hold 99.0%. Numbers of their own for
  each cell would bring 99.4%, but need a table read for each pixel.
* Bad, because the numbers can't be worked out by hand.

### Work out the light from the codes in 16 bits, and the distance from it

One factor brings the largest code of a pixel near the top of 16 bits, and a polynomial of the third degree
gives the three lights.

* Good, because its constants follow from the curve, and it settles 99.5% of the near pixels.
* Bad, because it was built first and took 1.5 times the processor time of the lines for the whole pass over
  the blocks.

### Limits on the ratios of the codes, kept for each pixel

Each pixel keeps the ratio of green to red and of blue to red up to which it is known to be near its red.

* Good, because the test is two comparisons.
* Bad, because one limit on a weighted sum settles at most 60% of the near pixels of a passage of a feature
  film, and the better of two limits 47% to 64%. Nearly every block still needs the whole test.
* Bad, because limits that follow the picture leave 4% to 9% of the pixels open, and every one of these has
  to write its new limits.

### One limit for a block or a quarter of it

The 64 pixels of a block, or 16 of them, share the ratio up to which all of them are known to be near
their reds.

* Good, because a whole block can be passed over after one comparison.
* Bad, because it only serves pixels before a red. There it settles 24% to 53% of the blocks of three
  passages, and the rest pay for both tests.

### The tables of light as before, read with AVX2

The light of each channel still comes from the tables, with instructions that read eight entries at once.

* Good, because it needs no new proof.
* Bad, because AVX2 reads a table entry of 32 bits for each pixel and channel. That is slower than the
  multiplications, and the tables take room in the first cache.
