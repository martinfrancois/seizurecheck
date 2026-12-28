---
status: "accepted"
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# The last frames of a batch stay in planes until a frame is measured alone

## Context and Problem Statement

The analysis of 8-bit video keeps the code values of the newest frames, because the next frame is compared
with them. It kept them pixel by pixel: red, green and blue of the first pixel, then of the second. A frame
that is measured alone reads and writes them like that.

A batch of all six rule sets reads each colour as a plane of its own. So every batch joined the planes of its
last two or three frames for the history, and the next batch split them again. It also measured the luminance
of these frames into a small buffer and copied it into the plane that is kept. In which form should the
history keep these frames?

## Decision Drivers

* A check of a long video in HD gets faster, with the same reports.
* The history holds hardly more memory than before.
* Code that expects one form can't read the other by mistake.

## Considered Options

* A form of the history for each way, with a change between them
* Planes for every frame of 8-bit video
* Keep joining and splitting

## Decision Outcome

Chosen option: "A form of the history for each way, with a change between them", because a
batch that follows a batch changes nothing, and the code for single frames stays as it is.

* `CodeValueHistory::Planes` holds the red, the green and the blue of a frame one after the other, in the
  same buffers that hold them pixel by pixel in `CodeValueHistory::Eight`.
* A batch of all rule sets begins with `split_into_planes`, and measuring a frame alone with `join_planes`.
  Each does nothing if the history already has the form. The batch of one rule set never meets planes, because
  it runs with one photometric model and the batch of all rule sets with two.
* The luminance of a kept frame is measured into the plane that is kept. The frames after it in the batch
  read it there.

### Consequences

* Good, because a batch copies planes where it joined and split pixels, and writes the luminance of the kept
  frames once.
* Good, because the check of ten one-minute passages of a film took 1.67% less processor time in the small parallel
  pass ([the measurement](../performance.md#the-last-frames-of-a-batch-in-planes)). The full pass was not measured.
* Neutral, because the first change of the form needs one more frame of code values, 6 MB at 1080p, which the
  history keeps and uses again.
* Bad, because where single frames and batches take turns, the kept frames still change their form each time.
* Bad, because code that reads the history of 8-bit video has to say which form it expects.

### Confirmation

`joined_planes_are_the_code_values_that_were_split` and
`a_rewrite_keeps_numbers_and_shared_planes_and_reuses_the_old_ones` test the change of the form. The tests of
`analysis::batch_all6` and `analysis::plain` compare batches with single frames and with a plain analysis. A
reader that measures or keeps a frame stops with a panic when it meets the wrong form, which these tests would
show. The plan of a batch for one rule set would only leave the frames to be measured alone.

## Pros and Cons of the Options

### A form of the history for each way, with a change between them

The history is either joined or in planes. The way the next frame is measured decides which.

* Good, because the common case, batch after batch, never changes the form.
* Good, because a reader that expects the other form stops with a panic instead of reading wrong values.
* Bad, because there is one more form to know.

### Planes for every frame of 8-bit video

Also the code that measures a single frame reads and writes planes.

* Good, because there is only one form.
* Bad, because the measuring, the red tests and the batch of one rule set all read pixels, so much more code
  would change only for the frames that are measured alone.

### Keep joining and splitting

Every batch joins its last frames, and the next one splits them.

* Good, because nothing changes.
* Bad, because each batch does work that the next one takes back.
