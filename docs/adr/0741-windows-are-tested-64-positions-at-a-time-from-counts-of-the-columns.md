---
status: accepted
date: 2027-01-02
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The windows of the synchrony gate are tested 64 positions at a time from counts of the columns

## Context and Problem Statement

The synchrony gate of Trace 2024 ([ADR 0046](0046-trace-2024-admits-transitions-through-a-synchrony-gate.md))
admits a transition when a window that holds its pixel has enough pixels of the frames in step. Coarse tiles
decide most of the picture without a window. For the rest, the gate unpacked the pixels from bits into a table of
sums with 32 bits for each pixel, read four sums for each position of the window, and wrote a second table of sums
of the positions that passed. Then it asked that table about each pixel that was still open. In three passages of a
feature film the windows are needed for 25% to 45% of the frames and directions. Only 1% to 3% of the tiles are open
there, but the windows that reach them cover about 70% of the picture. Can the windows be tested without the two
tables?

## Decision Drivers

* The reports stay byte-identical.
* The set of pixels is already there as bits, 64 to a word.
* Film grain sets pixels all over the picture, so a way that is fast only on empty rows gains little.

## Considered Options

* Counts of the columns while the window slides down
* The tables of sums as before, with AVX2
* More levels of coarse tiles before the windows

## Decision Outcome

Chosen option: "Counts of the columns while the window slides down", because it keeps one row of counts in place of
two tables as large as the picture, and decides most positions 64 at a time.

* For each column the gate counts the pixels of the set between the top and the bottom of the window. When the window
  slides down by a row, a word of pixels comes in and one leaves. A word that is the same in both changes nothing.
* The 64 windows that start in one word share the columns between the last start and the first end. If these
  columns hold enough pixels, all 64 pass. If all columns that one of them reaches hold too few, none passes.
  Only otherwise are the 64 counts worked out.
* The windows that passed are noted as bits of the columns they cover, one row for each place of the top edge. Two
  running ORs, one up and one down between every two multiples of the height, spread these rows over the height
  of the window. The result is a set of pixels in words, so the open pixels are kept with one AND for 64 of them.
* The test of the share has to pass for every count above one that passes. So the smallest count that passes is
  searched once for each call, and the counts are compared with it.
* With AVX2 the counts of the columns have 16 bits. A window of more than 65,535 rows, and a processor without AVX2,
  take the plain form of the same loops with 32 bits.

### Consequences

* Good, because on made-up sets of 1920 by 1080 pixels the test of one direction takes 0.27 to 0.51 ms in place
  of 1.3 to 2.0 ms. The plain form takes 3% to 27% less time than the tables.
* Good, because the whole gate takes 24% to 30% fewer processor cycles in three passages of a feature film. The
  reports are the same byte for byte.
* Good, because the gate needs room for two bits for each pixel and a row of counts in place of 8 bytes for each pixel.
* Bad, because windows are now tested in two ways. The other callers, which hold no packed set, keep the tables of sums.

### Confirmation

All tests are in `crates/seizurecheck-core/src/flash/window/packed.rs`.
`the_windows_of_a_packed_set_cover_what_those_of_its_sums_cover` compares the plain form and the one for AVX2 with the
tables of sums on random sets, windows and limits. `a_window_of_over_65535_rows_counts_all_of_them` tests a window whose
counts do not fit 16 bits.

## Pros and Cons of the Options

### Counts of the columns while the window slides down

One row of counts says how many pixels of the set each column holds between the top and the bottom of the window,
and is corrected for each row that the window moves down.

* Good, because it reads the set as it is stored.
* Good, because its cost falls where the picture is still or where a window is far from the limit.
* Bad, because 64 positions near the limit need a sum over 64 columns.

### The tables of sums as before, with AVX2

The two tables stay, and vector instructions fill them and compare the sums of several positions at once.

* Good, because every caller could use it.
* Bad, because each sum needs the one to its left, and the tables take 8 MB each for a picture of 1920 by 1080, more
  than the second cache of a processor core holds.

### More levels of coarse tiles before the windows

Tiles of smaller sizes decide more of the picture before a window is tested.

* Good, because fewer pixels would be open.
* Bad, because few tiles are open already. The cost lies in the windows around them, and smaller tiles leave these
  nearly as they are.
