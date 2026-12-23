---
status: accepted
date: 2026-11-29
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Turns and returned pixels do not count where the grey code values show the stripes unchanged

Narrowed by [ADR 0451](0451-pixels-between-shifted-rows-stay-in-their-stripes.md): single lines that
go a pixel opposite ways over four frames, or jump once late, fail as bands of 8 rows do. The
consequence below that says they pass gives the state before it.

## Context and Problem Statement

Four MPEG-2 encodes at 3 Mb/s show upright black and white stripes with a period of 20 pixels over 30.6% of a 1920 by 1080 frame, with noise of strength 2, 4, 8 and 16. The stripes never move. At 7e181e9b all four fail as changing patterns under ITU-R BT.1702-3 and NHK/JBA, and the one with noise 16 also under Ofcom and the provisional ISO rule set. The encode without noise passes. [Issue 205](https://github.com/martinfrancois/seizurecheck/issues/205) holds the commands that make them.

An instrumented build shows three causes, all at the I-frames, which come every 15 frames:

1. The sample beside an edge crosses the middle between its two stripes on many lines at once. The edge reads one sample further along, and at a later I-frame back. With noise 4 under ITU-R, 1,502 to 2,456 of the 2,521 tiles of the pattern read a turn that way ([ADR 0207](0207-an-edge-lies-at-the-middle-between-its-two-stripes.md), [ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md)).
2. Pattern pixels leave the frame map for a frame and return. Up to 697 tiles count as a flashing pattern by their returned pixels ([ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md)).
3. The critical difference of NHK/JBA has no ceiling for the darker state, so ripple of 20 cd/m2 inside the white stripes makes edges. Its frame map loses the whole pattern for one to three frames, and every tile counts returned pixels.

The limit for a changing pattern is 2,025 tiles of 16 pixels. Which measurement shows that such stripes stayed where they are, and still sees the same stripes move by an eighth of a pixel?

## Decision Drivers

* Missing a pattern that changes is worse than failing a stationary one. Every pinned changing pattern keeps failing, among them the encodes whose stripes move by an eighth of a pixel.
* The decision may only take evidence of change away: it turns a changing tile into a stationary one and does nothing else.
* The measurement rests on what compression keeps, and not on the samples it changes.
* Verdicts are the same on every platform and with any number of threads.

## Considered Options

* Keep the reading and list the four encodes as a known limit
* Judge each edge, stripe pair or tile by its own samples
* Follow the sum of luminance around the edges over a neighbourhood
* Follow the sum of grey code values around the edges over a neighbourhood

## Decision Outcome

Chosen option: "Follow the sum of grey code values around the edges over a neighbourhood", because it is the only measurement tried that separates the encodes. Over one second the place it gives for the stationary stripes stays within 57/1,024 of a sample, and for the stripes that moved an eighth of a pixel it travels at least 117/1,024.

A transform coder spends its bits on the fine detail of a block last. The single samples beside an edge change from picture to picture, and the sum of the code values over a few samples around the edge stays. The detector reads luminance, so the stage first turns every luminance back into the grey code value whose luminance is no brighter.

**Held pixels.** A pattern pixel holds the polarity of its stripe, light or dark. It keeps that polarity while the frame map misses it for no longer than the gap that keeps the time on screen.

**Windows.** Along every row and every column an edge lies where a run of held light pixels meets a run of held dark ones. Its window is the nearer half of both runs. The middle pixel of a run of odd length belongs to no window. A stripe that moves by a part of a sample changes the sum of the code values in the window by that part of the difference between the two stripes. The stage adds these changes up per tile, for rising and for falling edges, along rows and along columns, and divides by the contrast. The quotient is the step of the edges since the frame before.

**Series.** A tile keeps five series over the turn memory of one second: the place of its own falling edges, the place of its own rising edges, the difference between the mean luminance of its held light and its held dark pixels, each taken at its grey code value, and the mean place of both kinds of edge and that difference over its surroundings of 9 by 9 tiles. The surroundings give a place when at least 64 of their tiles hold rising edges and 64 hold falling ones. The edges are read along the axis the stripes of the surroundings cross more often. The axis changes only when the stripes cross the other one more than twice as often, and a change of axis within the memory shows nothing. A series begins anew after a frame at which the tile had nothing to measure for it.

**Jumps.** Lines that move opposite ways cancel in the sum of a tile, so the window of each edge is also read alone, against a reference frame. The reference frame is the first frame with a held pixel after one with none. A frame at which the reference has left the turn memory is read against it and then becomes the reference. An edge jumped when its window shows it half a sample or more from where it lay at the reference frame. The edges of one kind in a tile jumped when a quarter of them did, by contrast.

**In place.** The edges of a tile are in place when the mean place of its surroundings stayed within 1/16 of a sample, and each kind of edge of the tile and of each neighbour that holds a pattern stayed within half a sample and did not jump. In such a tile a turn does not count, whether the tile's own flips and moves give it or its pixels read it from the edges around them. This holds for a tile that is stationary by its own flips. A tile that flows by its flips turns as before: a flowing tile counts toward no limit, and the measurement must not make one.

**Unchanged.** The stripes of a tile are unchanged when its edges are in place and the difference between light and dark stayed within the least change of the critical difference, 20 cd/m2 for SDR, in the surroundings, in the tile and in each neighbour that holds a pattern. Returned pixels do not count in such a tile, unless the tile would flow without them.

Flips over half of a tile, pulses, stripes without an end in reach and the readings of a flowing tile count as before. A tile whose stripes pulse marks a turn that the pixels of other tiles read ([ADR 0226](0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md)). That mark now has a second one beside it for the pulse alone, which a tile reads whatever the grey code values show.

The numbers come from these measurements:

* 1/16 of a sample is half of an eighth of a pixel, the smallest movement a test pins.
* The mean of both kinds of edge, and not each kind, because chroma noise and clipping at black and white shift the level of whole stripes by about 1.4 code values at an I-frame. That moves the rising and the falling edges opposite ways by 0.06 to 0.087 of a sample, and leaves their mean.
* 9 by 9 tiles, because smaller surroundings do not separate. Read per kind on the decoded pictures over 0.5 s, the stationary encodes reach 0.128 of a sample with 3 by 3 tiles, 0.083 with 5 by 5, 0.053 with 7 by 7 and 0.039 with 9 by 9. The eighth of a pixel shows at least 0.102, 0.119, 0.119 and 0.119.
* Half a sample for a tile's own edges, because an edge that moved less did not pass the sample it lies on, which is the least movement the edge reading itself resolves.
* The least change of the critical difference, because a smaller change of the stripes is no transition under the rule set either.
* A quarter of the edges for a jump, because noise moves single windows and never a quarter of a tile's. Read on the decoded luma against a reference frame up to one second old, no tile inside the pattern has an edge half a sample away in the stationary encodes with noise 0 to 8, and with noise 16 at most 0.062 of a tile's edges are. Lines that jump a pixel show all of theirs.

### Consequences

* Good, because the four encodes pass under the four rule sets. At the worst frame the changing tiles under ITU-R, Ofcom with ISO, and NHK/JBA fall from 2,236, 1,577 and 2,521 to 860, 760 and 658 with noise 2, from 2,521, 1,224 and 2,521 to 658, 435 and 2,010 with noise 4, from 2,513, 1,851 and 2,521 to 662, 475 and 1,039 with noise 8, and from 2,484, 2,251 and 2,374 to 823, 643 and 1,154 with noise 16.
* Good, because the decision only turns changing tiles into stationary ones. Changing tiles already count toward the limit of a stationary pattern, so neither area limit fails a video by it that passed before.
* Bad, because two readings count stationary area only over stationary tiles: full-frame textured stripes in held pictures ([ADR 0283](0283-measure-full-frame-textured-stripes-in-held-pictures.md)) and the rows inside a held dot rectangle ([ADR 0285](0285-measure-rows-inside-a-held-dot-rectangle.md)). Where a tile turns from changing to stationary they can add stationary area, so a video that passed can fail there as a stationary pattern. That errs on the strict side. No test and no control shows it.
* Good, because the 13 encoded controls keep their verdicts: 52 comparisons, of which the 10 of the four encodes above turn from fail to pass and the other 42 stay. The encodes that move by an eighth of a pixel keep their failures with the same areas.
* Bad, because the margin on the stationary side is thin: 57 against a limit of 64. A harder encode can cross it and keeps failing as it does today.
* Bad, because the first second of a pattern can keep the old reading. Under NHK/JBA the frame map shows 1,552 of the 2,521 tiles of the encode with noise 4 at its first frame. The surroundings of most tiles give no place at that frame, and a frame of the memory that gives none shows nothing. Until that frame leaves the memory the encode keeps 2,010 changing tiles against the 2,025 of the limit, and at most 702 after it. A pattern that appears while other pixels are held is read against a reference frame from before it, and its edges can show as jumped until that frame is renewed and the jump has left the memory, about two seconds.
* Bad, because a full-frame fine pattern takes about 16% longer to analyse and 79 MB more memory at 1920 by 1080: 9.32 to 9.53 s against 8.11 to 8.31 s and 1,356 MB against 1,277 MB on the encode with noise 4, with six threads.
* Bad, because stripes that move to and fro by less than 1/16 of a sample, and stripes whose two edges move opposite ways by less than half a sample, are in place by this measurement. Where the edge reading saw such a change, it no longer counts. Stripes that grow a quarter of a pixel wider at each edge and back every 15 frames pass before and after.
* Bad, because the surroundings give the mean over 9 by 9 tiles, and bands narrower than that which move opposite ways by less than half a sample cancel in it. Stripes in bands of 64 rows that move an eighth of a pixel opposite ways, with edge samples that cross the middle every 15 frames, failed with 604,992 changing pixels at 7e181e9b and pass now. So do the same stripes when every other band moves and the bands between them stay. The same bands without the crossing edge samples passed at 7e181e9b too: the edge reading saw that movement only together with the crossing samples, which it also read as a turn in stripes that stay.
* Bad, because lines or bands thinner than a tile that move opposite ways cancel in the sum of a tile, and only the jumps show them. Such lines that stay within half a sample of where they lay at the reference frame are in place. Bands of 8 rows that go a pixel opposite ways in one frame or in four, and single lines that jump a pixel, keep their failures with the areas they had at 7e181e9b: 582,787, 583,263 and 583,138 changing pixels. Bands of 8 rows that jump once, at the frame at which the reference has left the memory, keep theirs with 578,892. Single lines that take four frames passed at 7e181e9b and pass now, and so do single lines that jump once at that frame ([issue 312](https://github.com/martinfrancois/seizurecheck/issues/312)).
* Neutral, because coarse stripes and small patterns keep the old reading. By the geometry of the windows, upright stripes with a period of about 48 pixels or more at 1920 by 1080 leave too many tiles without an edge of one kind, and so do patterns narrower than 8 tiles and the 3 tiles along the border of a pattern. In the four encodes 600 to 660 border tiles stay changing.
* Neutral, because the analysis versions of the four rule sets with a pattern rule rise, and the recorded results on real footage name the versions before.

### Confirmation

Run `cargo test -p seizurecheck-core --test pattern oscillation::still_stripes` and `oscillation::stripes_that_move_an_eighth`. Drawn stripes whose edge samples cross the middle every 15 frames pass, the same stripes moved by an eighth of a pixel fail, and stripes that ripple for a frame pass. `oscillation::bands_that_move_an_eighth_of_a_pixel_opposite_ways_are_not_seen` pins the miss in narrow bands, and fails when a later reading sees them. `oscillation::lines_that_go_a_pixel_opposite_ways_are_changing` draws the lines and thin bands that the jumps show. `cargo test -p seizurecheck-core --lib pattern::still` checks the measurement on its own. The encodes of issue 205 are made outside the repository; the commands in the issue give them, and the four must pass while the encodes that move must fail.

## Pros and Cons of the Options

### Keep the reading and list the four encodes as a known limit

Change nothing and keep the row in the known limits of the pattern model.

* Good, because no changing pattern can be lost.
* Bad, because broadcast video is compressed, and a stationary fine pattern in it can fail at the limit of a changing one, which is lower.

### Judge each edge, stripe pair or tile by its own samples

Decide per edge, per pair of edges or per tile whether a move is real: a guard band around the middle, a fit of the edge position, agreement of the two edges of a stripe, runs along a chain, mirror symmetry, positions that persist, or the phase of the profile.

* Bad, because issue 205 records each of these, and each either left an encode failing or passed a control that moves by an eighth of a pixel.
* Bad, because one tile does not hold enough samples. The place of a single tile from the code value sums swings by up to 0.41 of a sample in the stationary encode with noise 16, more than three times the movement to be seen.

### Follow the sum of luminance around the edges over a neighbourhood

Add up the change of luminance in the windows, which the detector has without a conversion.

* Good, because it needs no table of grey code values.
* Bad, because the coder keeps sums of code values, and the display curve bends them. Over the whole pattern the place swings by 0.11 to 0.15 of a sample in the stationary encodes, as much as the eighth of a pixel. With the square root of luminance and 9 by 9 tiles the stationary encodes reach 0.084 and the moving ones start at 0.115.

### Follow the sum of grey code values around the edges over a neighbourhood

Turn luminance back into grey code values and add up their change in the windows, as the decision describes.

* Good, because the sum over the whole pattern of the encode with noise 4 stays within 0.002 of a sample.
* Good, because the sums are whole numbers, which add up the same in any order on any platform.
* Bad, because luminance turned back into a grey code value is not the luma of the file. Chroma changes the luminance of a pixel, so the place of one kind of edge is not usable at 1/16 of a sample, and only the mean of both kinds is.
* Bad, because it adds a stage that reads every held pixel of every frame.

## More Information

Measured at 7e181e9b with encodes from FFmpeg 8.1.3, `mpeg2video` at 3 Mb/s with a group of 15 pictures, 60 frames at 30 frames per second. The controls are the five stationary encodes, four that alternate between two pictures an eighth of a pixel apart every 15 or 16 frames with noise 0 and 4, one that stops after 47 frames, the hold and the steady drift of [issue 137](https://github.com/martinfrancois/seizurecheck/issues/137), and a full-frame oscillation by up to three pixels. The limits were probed with lossless drawings of the same stripes: bands that move an eighth of a pixel opposite ways or beside bands that stay, stripes that grow wider and back, light stripes that dip by 23 to 50 code values for three frames, and lines and bands of 8 rows that go a pixel opposite ways. The pulsing drawings gave the same verdicts and areas at 7e181e9b and with the decision. The numbers per neighbourhood size are read from the decoded luma. The 57 and 117 are read inside the detector, from luminance turned back into grey code values, over the turn memory.

A later attempt that wants a wider margin has to explain the level shift of whole stripes at the I-frames, which is what limits the place of one kind of edge today.
