---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A failure reports its highest count

## Context and Problem Statement

A pixel keeps no more runs than a verdict needs, so its count stops at one more than the limit
([ADR 0065](0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md),
[ADR 0066](0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md)). Every flash
failure therefore reads "7+ transitions a second (max 6)", be it four flashes a second or twelve.

[Issue 431](https://github.com/martinfrancois/seizurecheck/issues/431) asks for the real number. A
person who has to repair a passage needs to know whether to take out one flash or to slow the whole
passage down. How does the analysis find that number without slowing down every video?

## Decision Drivers

* The verdict and its counting must not change.
* A video that stays far below the limit must not pay for the number.
* A number that is not certain must say so.
* All ways through the counting stage must give the same number.

## Considered Options

* Tally the starts of runs while a pixel is near the limit
* Keep more runs per pixel
* Count the failing passages again in a second pass
* Count the changes of the whole frame's mean

## Decision Outcome

Chosen option: "Tally the starts of runs while a pixel is near the limit", because it reads what the
counting stage keeps already and leaves the counting itself alone.

* A tally counts, for each pixel, the runs that started inside the counting window. It adds the
  starts of each new frame and takes away those that leave the window. It works on 64 pixels at a
  time.
* A tally can begin when a pixel's ring has dropped starts of the window already. A counter with
  unpacked rings therefore writes down the starts it drops while they are inside the window. So the
  count does not depend on the frame at which the tally begins, nor on which rule sets run together
  or whether frames come in batches.
* A tally runs only while the count of a rule set is at the limit or over it, and only for the bands
  of rows with a pixel that near the limit. It also runs in the frames read before a time range.
* Bit slices, which batches use, hold the whole count of up to 63 runs of each pixel already, as it
  stands at the last frame of the batch. A tally that begins there takes these counts over and then
  steps them from frame to frame. It keeps no starts of its own. It can't miss a run by beginning
  later, so it begins only once the count is over the limit, in the bands with a pixel over it.
* The count is the largest number of runs that enough pixels have, in the area or the window the
  rule set asks for. That is the reading the count over the whole video has already
  ([ADR 0248](0248-whole-video-counts-require-the-rules-area.md)).
* `transitions` of a failure is the highest count of any of its frames. `transitions_lower_bound`
  says whether the real number can be higher.
* A batch of frames in which the ring keeps only one counting window ends with the first frame that
  can need the tally, because later frames overwrite what that frame reads. This concerns mainly
  videos below 24 frames a second whose width is not a multiple of 64 pixels.
* The verdict still comes from the ring. The tally decides nothing.
* The marked picture of a failure ([ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md))
  still says "each with at least 7 transitions", because its pixels are the ones over the limit, not
  the ones with the highest count.

A count stays a lower bound in these cases:

* The count of slow red changes in step
  ([ADR 0280](0280-count-synchronized-single-channel-red-excursions.md)) went over the limit. That
  count still stops at one more than the limit. A failure gives the larger of it and the count of
  sampled red transitions.
* A pixel has more than 255 runs within one second.

This narrows ADR 0066, whose `transitions` was always the limit plus one, and
[ADR 0110](0110-the-report-says-where-the-cores-result-is-incomplete.md), which marked every count of
a failure as a lower bound.

### Consequences

* Good, because twelve flashes a second read "24 transitions a second (max 6)".
* Good, because the chart of the HTML report shows how the count rises and falls above the limit.
* Bad, because frames near the limit take longer. A tally that counts for itself keeps one bit per
  pixel for each frame with a start in the window, and one that takes the counts of bit slices keeps
  6 bits per pixel. On stripes that flash over the whole frame, in 10 bits at 60 frames a second,
  all six rule sets peaked at 1,506 bytes per pixel with this and the other flash changes of 0.6.0,
  and at 1,266 without them. [ADR 0534](0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md)
  raises the memory estimates for it.
* Bad, because the batches named above have at most 6 frames instead of 20, also in a video that
  never comes near the limit. How much time that takes was not measured.
* Bad, because the red failures named above still say "at least".

### Confirmation

`crates/seizurecheck-core/tests/flash/highest_count.rs` checks three rates of flashing at three frame
rates for the six rule sets. The unit tests of
`crates/seizurecheck-core/src/flash/counting/tally.rs` compare the tally with a counter whose rings
are deep enough for every run, from whichever frame it begins.
`a_tally_takes_its_counts_from_bit_slices_at_every_frame_of_a_batch` there compares a tally of bit
slices with a count made pixel by pixel.
`a_count_over_the_limit_does_not_depend_on_when_the_area_reaches_it` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` compares the ways of analysing a clip whose
areas reach the limit one after the other. `all6_batches_count_past_the_limit_like_single_frames` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` checks the batched analysis, and
`all6_batches_count_past_the_limit_below_24_frames_a_second` the shorter batches.

## Pros and Cons of the Options

### Tally the starts of runs while a pixel is near the limit

A second count goes on where the ring stops, from the starts the ring records.

* Good, because a video far from the limit does no work for it.
* Bad, because the ring must hand on the starts it drops before the tally begins.

### Keep more runs per pixel

Rings with 30 or 60 places instead of seven.

* Good, because the count is exact without a second structure.
* Bad, because every pixel of every video pays the memory, about four times that of today at 30
  places, and every frame the time to move it.

### Count the failing passages again in a second pass

The analysis finds the failures as before, and another run over their frames counts without a cap.

* Good, because the first pass stays as it is.
* Bad, because the passage must be decoded again, which a pipe cannot do, and the state before it
  must be rebuilt.

### Count the changes of the whole frame's mean

The report gives the rate at which the mean luminance of the frame goes up and down.

* Good, because it costs next to nothing.
* Bad, because it is another quantity than the one the limit is about. Two halves that flash against
  each other have no changing mean.
