---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Reuse pattern measurements on repeated pictures

## Context and Problem Statement

A held picture has the same luminance in every frame. Its scan lines, stripe ends and tile
roles repeat, but a pattern can cross its time-on-screen limit or lose evidence of motion
while the picture is held. Which measurements can the detector carry into the next frame?

## Decision Drivers

* Count each frame at its own presentation time, including the last frame of a hold.
* Keep the same pixels, motion classes and connected components at every pair threshold.
* Keep the projected luminance buffer available to all detectors that scan turned dot rows.

## Considered Options

* Reuse each measurement while its inputs agree
* Scan and count every repeated picture
* Carry the entire result through a hold

## Decision Outcome

Chosen option: "Reuse each measurement while its inputs agree", because luminance equality
determines the frame map while the observation windows determine when its counts change.

On a repeat, the detector uses the same map for the current and preceding frame. For turned
dot rows it keeps the verified pitch, sample offsets and two luminance values. When motion
needs the projected plane, the detector rebuilds it in shared scratch space. A pixel that
leaves the map records the frame in which it last appeared. Its first frame and the length
of its absence decide whether it returns to the same pattern.

Motion history starts when a pattern pixel first reaches the map. The preceding frame then
dates the empty tiles. Bounded flat stripes still record their movements before the first
mapped pixel. During a hold, motion windows discard expired evidence. A settled frame adds
zero movement, and its completed marks keep their pixel counts until their readable bits
change. The stillness check retains the last frame of each stretch of equal tile readings.

Tile counts stay valid across a repeat while no mapped pixel reaches the time on screen and
no bounded stripe claimed pixels in the preceding frame. A change of motion class rebuilds
the connected-component counts from those tiles. Each pixel enters its highest qualifying
pair threshold once. Summing from the highest threshold down counts it at every lower one.

Stripe correspondence uses a search radius of two samples. A candidate can move both ends by
one sample, or translate both by two if its period permits the carry. Every candidate for a
stripe of at least five samples contains its middle sample. Since intervals on a scan line
are disjoint, a wide stripe has at most one matching interval. Matching bounds are symmetric,
so a wide target also identifies the original stripe in the reverse check. The scanner keeps
the round-trip search for narrow stripes where several intervals can match.

### Consequences

* Good, because processing a held picture can advance a time window without walking the
  pixels it contains.
* Good, because identical adjacent scan lines share their chains even when the rest of the
  picture changes.
* Bad, because the detector must invalidate each measurement when its own inputs change.
  Bounded stripe claims require a fresh count even when the map repeats.

### Confirmation

Run `cargo test -p seizurecheck-core --lib pattern::` for the scan, motion, stillness and
area rules. Run `cargo test -p seizurecheck-core --test pattern` for verdicts across timings,
moving patterns, turned dot rows, tile boundaries and different thread counts.

## Pros and Cons of the Options

### Reuse each measurement while its inputs agree

Map construction depends on the picture and the detector's spatial rules. Tile counts
also depend on pixel onset and stripe claims. Motion retains evidence across pictures.

* Good, because a stationary pattern still becomes measurable on its first eligible frame.
* Bad, because the next onset and the last readable motion marks take extra state.

### Scan and count every repeated picture

Each frame builds four planes of chains in succession and counts its pixels again.

* Good, because each frame gets its own spatial measurements.
* Bad, because scanning a held picture repeats the work for all four directions.

### Carry the entire result through a hold

The first frame of a hold supplies the area and motion class for every later frame.

* Bad, because the first frame can have no mature pattern and a later frame can fail.
* Bad, because movement recorded before the hold can expire during it.

## More Information

A column-gathering experiment on 2026-12-10 compared a loop that writes one sample per
column for each input row with one that writes 16 samples at a time to each column. A single thread copied all columns of a 1920 by 1080 plane of
32-bit luminance four times per measurement. Across four interleaved measurements, the
previous loop took 4.83 to 7.12 ms and the 16-row loop took 2.55 to 3.01 ms. The scanner and
bounded-stripe detector both gather columns this way. The diagonal scans keep their own loops.

On one efficiency core, the 300-frame tile-edge test for an oscillating pattern over a quarter
of a 1920 by 1080 frame used 808.1 billion user instructions before the correspondence changes
and 701.4 billion after them. User CPU time fell from 75.35 to 65.86 seconds, and wall time
from 77.08 to 66.96 seconds. Each run used the test profile and one test thread.

The bounded-stripe reader checks contrast after enough edges alternate between the same two
luminances to form a run. Five passes over 1920 by 1080 textured samples on one efficiency
core took 61.35 to 61.75 ms when each new pair triggered a contrast check, and 25.56 to
25.63 ms when the check waited for a run. Five passes over two-tone stripes took 8.26 to
11.22 ms across both readers and both contrast levels.
