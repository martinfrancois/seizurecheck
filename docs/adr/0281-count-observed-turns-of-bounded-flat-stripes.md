---
status: accepted
date: 2026-11-20
decision-makers: [implementing coding agent]
consulted: [martinfrancois]
informed: [Future maintainers]
---

# Count observed turns of bounded flat stripes

## Context and Problem Statement

At 217be525 all four pattern rule sets pass a 1008 by 720 grating which oscillates
by half a pixel each way in four seconds. Its 120-pixel period and diagonal orientation
leave few edges crossing sample positions in any given frame. Its peak mature
six-pair changing area is 458,258 pixels. The limit is 518,400.
Which pixels independently show that their own stripes belong to the oscillation?
[Issue 137](https://github.com/martinfrancois/seizurecheck/issues/137)

## Decision Drivers

* Preserve the native pair counts, component boundaries, time on screen and area limits.
* Require evidence at the reading stripe even where a scan line crosses a moving surround.
* Date motion from an observed displacement. Preserve the existing stop and replacement guards.
* Bound the cost for a sharp grating with hundreds of edges along a line.

## Considered Options

* Attribute a common turn to the whole scan line
* Read local stripe ends from the native pattern map
* Count locally moving intervals between flat plateaus on both axes

## Decision Outcome

Chosen option: "Count locally moving intervals between flat plateaus on both axes", because
the native photometric plane retained both critical boundaries of all 937 affected stripe intervals in
the frame-90 audit. The stripe test recovers 20,879 of the 24,008 missing mature pixels
on that frame. Its peak six-pair area reaches 522,144. All four rule sets fail.

A scan line supplies evidence between observed critical steps that alternate between the
same two luminance levels. For edges i and j, distance d in samples and n = j − i stripe
intervals, the true pitch lies strictly between (d − 1)/n and (d + 1)/n. Intersect the
bounds. A third plateau level or an empty intersection ends the run. At least two complete
pairs must lie between observed boundaries. Stripes cut by the image edge provide no
reading past the last observed boundary.

Track runs with the same polarity order, levels, boundary count and compatible pitches.
Each same-polarity edge must correspond uniquely in both directions within one sample.
Conflicting displacement signs discard the history. An observed reversal dates the line
turn. Each end of the reading stripe must itself have moved on the incoming or outgoing
leg. Count the intersection of qualifying row and column intervals. Repeated identical
pictures preserve the observation date. Missing correspondence breaks the track. A displacement after a long hold starts a fresh leg at the time it is seen. A turn
expires at one second, using the observation clock of ADR 0274.

Collect these pixels inside the native area calculation. The remaining pixels keep the
tile's own motion classification. Keep the counts under tile motion alone in the same pass.
A report lists the interpretation when it changes a mature pixel’s class at a threshold
used by the rule on a reported frame. Each failure states whether it disappears under
the tile-only reading, alone or together with the other evaluated readings. Raise ITU-R, Ofcom and ISO analysis versions from 30
to 31 and NHK/JBA from 29 to 30.

### Consequences

* Good, because adjacent held stripes supply no local motion even when the same line turns.
* Bad, because two additional scans, run histories and a byte of ownership per pixel add work.
* Bad, because soft edges, changing levels and ambiguous matches can leave genuine motion unread.

### Confirmation

On the 1120 by 720 stop drawing, the tile-only Changing spans at 217be525 are frames
89–92, 95–96, 99 and 101–104, indexed from zero. A separate geometry calculation followed
physical boundary indices through the sampled rows and columns. After native admission it
counted 558,037 mature changing pixels on frame 64, including 397,781 outside the tile
reading. The raster reading counted 546,879 including 386,623 outside the tile reading.
All additional pixels on frames 64–88 were inside the independent ownership mask and the
independent area exceeded the limit on each frame. The additional interval adjoins the
original first span. The last failure ends at frame 104, before the stop at frame 120.

When that same prefix instead reverses into steady drift at frame 120, the additional
Changing span lasts from frame 124 through 152. The independent model supported every
added pixel in that span and its mature changing area reached at least 544,287 pixels.
The supplement contributes zero raw pixels from frame 153 onward. Both builds report
the same subsequent tile-only failure at frames 161–162.

Run the four-second oscillation, moving ring, half-held, unequal-width neighbour,
stopped oscillation and support-replacement tests in the pattern suite. The ring holds
the middle two thirds of each axis. The supplemental mask counted zero pixels inside its
held center and inside the held half of the split drawing. Peak six-pair changing areas
were 237,226 and 258,588 respectively. Both drew four Pass verdicts.

## Pros and Cons of the Options

### Attribute a common turn to the whole scan line

A reversal anywhere on a row and a column lets their entire intersection read it.

* Good, because all 725,760 pixels of the fully moving source can read the raw turn.
* Bad, because this attributed up to 17,922 held pixels to the moving surround.

### Read local stripe ends from the native pattern map

Observe the endpoints recovered by the map and its stripe chains.

* Good, because the bounded read kept the held center out of the measurement.
* Bad, because missing boundary spans limited the peak mature area to 501,265 pixels.

### Count locally moving intervals between flat plateaus on both axes

Infer spacing and direction from the samples. Apply the native map at area admission.

* Good, because a bounded pixel can read locally supported motion across a gap in the map's edge history.
* Bad, because the extra scans also run on frames with no usable two-level grating.

## More Information

For a run of E edges, checking every pair takes quadratic time. On a uniform run the extreme
edges give both tight bounds in linear time. For nonuniform gaps the implementation keeps
the upper and lower convex hulls of (index, position) and finds the two limiting slopes by
binary search at each new edge. This takes O(E log E) time and O(E) scratch space.
The lattice test compares the bounds and first infeasible edge with direct enumeration.

[ADR 0269 on corresponding support](0269-retain-observed-turns-only-while-their-support-corresponds.md)
and [ADR 0274 on observation-time expiry](0274-read-motion-evidence-in-its-observation-frame.md)
describe the existing tile evidence.
