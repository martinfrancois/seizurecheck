---
status: accepted
date: 2026-11-20
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers]
---

# Measure rows inside a held dot rectangle

## Context and Problem Statement

A 640 by 360 picture contains a stationary 512 by 288 panel of disks at a pitch of 20 pixels and an angle of 12 degrees. At 217be525 all four pattern rules pass. Turning the same panel upright yields a stationary failure. Ofcom Annex 1 paragraphs 5 and 5.1 and ITU-R BT.1702-3 Annex 1 Guideline 2 include rows of repeated elements in any orientation. ADR 0237 gives the corresponding NHK/JBA and provisional ISO readings. Which occupied area can a partial observation establish? [Issue 297](https://github.com/martinfrancois/seizurecheck/issues/297)

## Decision Drivers

* A single connected pattern must exceed the threshold against the whole frame.
* Separate panels retain their own areas at every tile origin.
* The original time on screen and evidence of motion still apply.

## Considered Options

* Project the ink bounding box
* Partition closed lattice cells by participating ink
* Verify a complete rectangular subregion

## Decision Outcome

Chosen option: "Verify a complete rectangular subregion", because a single phase and radius explain every sample in that region, and connected rows within it independently exceed the area limit.

The centre patch proposes a pitch. The extent of the foreground proposes the rectangle. Sample 17 by 17 positions to rank nearby pitches and rotations. Refine the best proposal against samples near the disk boundary using bounded integer arithmetic. Fold all pixels onto that square lattice. The largest foreground squared distance to a site must be smaller than the smallest background squared distance. A disk radius must be below a third of the pitch. The verified pitch must be in the original viewing band. Sampling and numerical search limit which positives the detector finds. Neither decides acceptance.

Leave seven quarters of a pitch inside every boundary. This exceeds a cell diagonal plus the largest accepted radius. Each counted pixel therefore lies in a cell whose four disks are entirely in the verified panel. Apply the existing row projection, scan chains, tile roles and connected-area count to that interior. Each rule uses its own pair threshold and the original frame size. Two smaller regions on opposite sides of a gap supply no single over-limit area. A native and a held stationary observation each stand on their own. Their largest qualifying area determines failure. Warnings count the union of their actual pixels. A cropped tile that overlaps a nonstationary native tile or a pixel claimed as changing on both axes leaves the held area. Recompute connectivity among the remaining tiles. All failing components contribute their bounds to the reported span.

Use the uninterrupted identical-frame observation of ADR 0283. The cache stores measured coverage and statistics once per hold. A changed picture ends its exposure. A mature stationary failure reports the reading under which dot rows are projected only when the whole frame qualifies.

### Consequences

* Good, because the original reproduction measures 95,931 connected pixels under ITU-R against a limit of 92,160. Provisional ISO measures 95,602 pixels at its pair threshold.
* Bad, because a near-threshold panel can lose too much area at the complete-cell margin. A tile pattern, shaded dots or a panel outside the centre probe can also escape this measurement.

### Confirmation

Run `cargo test -p seizurecheck-core --test pattern fine_dots`. The held panel and its opposite polarity fail. A displaced panel with an independently rounded basis fails. Panels separated by an eight-pixel gap with a mark inside it pass.

## Pros and Cons of the Options

### Project the ink bounding box

Scan projected rows throughout the foreground extent.

* Bad, because two panels on opposite sides of a four-pitch gap then measure 144,266 pixels as one pattern.

### Partition closed lattice cells by participating ink

Label tiles using only dots that belong to a closed cell with reciprocal neighbours. Count cell interiors in each partition.

* Good, because adding an isolated pixel leaves the two areas at 78,213 and 45,473 pixels at the original tile origin.
* Bad, because 56 of 64 tile origins join that straight gutter and 63 join the curved gutter.

### Verify a complete rectangular subregion

Date and scan only the independently verified part of the panel. An input-derived fit on the reported picture supplied a 110,418-pixel rectangle inside complete cells before the detector measurement.

* Good, because a translated panel and a disk rendered with another pitch precision can qualify under the same geometry.
* Bad, because a new qualifying hold needs a cropped scan and a per-pixel map of the measured pair counts.
