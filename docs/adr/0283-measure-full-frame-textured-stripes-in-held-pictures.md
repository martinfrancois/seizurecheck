---
status: accepted
date: 2026-11-20
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers]
---

# Measure full-frame textured stripes in held pictures

## Context and Problem Statement

At 466626c8, three identical 640 by 360 frames at two frames per second pass all four pattern rules. The frames show 32 pairs of ten-pixel stripes. Random grain selects 190 or 255 in the light stripes and 0 or 100 in the dark stripes. The closest levels across each boundary differ by about 77.5 cd/m² on the 200 cd/m² sRGB display. Uniform stripes at those closest levels fail over all 230,400 pixels. How should the pattern check measure the textured picture?
[Issue 298](https://github.com/martinfrancois/seizurecheck/issues/298)

## Decision Drivers

* Test the luminance difference at every stripe, including samples far from its boundaries.
* Preserve independent motion inside the stripes and the exemption for a flowing pattern.
* Use the rule's existing time on screen, pair count and viewing condition.

## Considered Options

* Use scan chains alone
* Replace the luminance plane with a two-tone projection
* Count a full-frame stationary observation from whole-stripe ranges

## Decision Outcome

Chosen option: "Count a full-frame stationary observation from whole-stripe ranges", because the range includes every measured sample of the stripe and leaves the native motion evidence available.

Step 1 of the [interpretation procedure](0015-four-step-procedure-for-interpretations.md) decides the stationary observation. Ofcom Annex 1 paragraphs 5 and 5.1 and provisional ISO/DIS 9241-391 clause 5.3.1 judge stripe pairs by their luminance difference, number and occupied area. The rule sets already apply those measurements under [ADR 0094](0094-stripes-count-when-they-differ-by-the-flash-critical-difference.md). In this picture even the least favourable samples meet the contrast rule. The equal spacing and exact repetition establish the pair count and stationary exposure directly.

Compare each new photometric plane with its predecessor. The first repeat proves a hold that includes the pending first picture. Measure both axes once per hold. A row or column contributes its minimum and maximum. Critical steps between adjacent ranges locate possible boundaries, including steps inside a stripe. Try the in-band periods that divide the frame span. For each period, test the offsets whose first boundary falls at a critical step. Use the finest pattern whose whole stripes pass. Merge ranges across each stripe's interior, including any outer stripe that the frame clips. Every neighbouring pair of merged ranges must differ critically with alternating polarity. When dark samples straddle the bright-state cutoff, test the brightest observed dark sample below the cutoff against the absolute difference, and the brightest one above or at it against the bright-state rule. A single interior outlier in the reproduction preserves all 63 candidate boundaries and invalidates the full-frame observation.

Require equal widths between interior boundaries and a whole number of periods across the frame. Each outside stripe must fit within that width. Require texture in at least one stripe and a period inside the band's limits for a known direction. When native tile motion is present, keep its classification. Otherwise the repeated picture supplies a separate stationary area. For each reported failure, evaluate the reading that uses the scan chains alone. Combine overlapping observations at the stationary limit by their largest area.

### Consequences

* Good, because a checkerboard whose rows are in opposite phase has overlapping column ranges.
* Bad, because partial patterns, slanted stripes and texture that changes between pictures rely on native scans.
* Bad, because a repeated plane needs an equality comparison over the frame. A new hold also needs one pass over the pixels. For each eligible period, prefix and suffix ranges give every stripe's extrema in two reads. Testing all offsets costs linear time per axis and period. Scratch space grows with width plus height.

### Confirmation

Run `cargo test -p seizurecheck-core --test pattern textured`. The original geometry and its transpose fail from the first picture with 32 pairs. Grain in either range alone, the checker and the interior outlier supply no stationary failure. Pair and exposure controls exercise the rule set supplied by the caller.

## Pros and Cons of the Options

### Use scan chains alone

Count a pattern only when its edges continue along the native scan lines.

* Good, because the same scans detect any orientation and local motion.
* Bad, because the grain breaks the chains through 32 full-height pairs despite their critical separation.

### Replace the luminance plane with a two-tone projection

Collapse each stripe to a single level before scanning. A video with 10-pixel upright stripes can also carry reversing horizontal stripes inside them.

* Good, because the existing scan reads the clean stripes.
* Bad, because projection removed the native changing failure from 5/12 to 23/12 seconds on the crossing-pattern control.

### Count a full-frame stationary observation from whole-stripe ranges

Check every dark sample against the dimmest sample in each neighbouring light stripe and track their uninterrupted exposure.

* Good, because the actual extrema prove the contrast without estimating a noise level.
* Bad, because one crossed sample invalidates the whole observation.
