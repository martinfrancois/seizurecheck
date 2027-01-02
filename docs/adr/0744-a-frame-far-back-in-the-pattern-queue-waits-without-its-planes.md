---
status: "accepted"
date: 2027-01-02
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# A frame far back in the pattern queue waits without its planes

## Context and Problem Statement

The first pass measures the luminance of each frame under both photometric models. The pattern check reads it from two
planes of 16-bit values, 8 MiB for a frame at 1080p, where the decoded frame itself takes 3 MiB. A frame keeps its
planes from its flash measurement until a worker of the pattern check has scanned it, and longer:

* A whole batch goes to the workers at once, so most of its frames wait.
* A frame that has been scanned waits until the frames before it have been applied.
* A detector keeps the luminance of its last 32 frames, for a proof that few frames need
  ([ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md) kept the planes there
  too, unless every stage had proven the frame to hold no pattern).

On a ten-minute passage of a film on 24 threads these planes were the largest part of the memory of the first pass, 886
of its 3,500 MiB. The detectors alone held 253 MiB all the time. Which frames should keep their planes?

## Decision Drivers

* A long check in HD holds less memory at its highest point.
* The check takes no longer.
* The reports stay the same.

## Considered Options

* Keep the planes for one batch of waiting frames and make the others again
* Make the planes of every frame on the worker that scans it
* Keep the planes of every frame until it is applied
* Let fewer frames wait

## Decision Outcome

Chosen option: "Keep the planes for one batch of waiting frames and make the others again", because it frees most of
the memory and few frames are measured twice.

* A frame that is handed over while 20 or more frames wait for a worker, as many as the longest batch has, gives its
  planes back to their pool at once. The worker makes them again from the decoded frame just before the scan, both in
  one go and two rows at a time, so that they come out in the cache.
* A worker gives the planes back after the scan of every frame, whatever it found.
* Whoever needs the 16-bit values after that makes them from the decoded frame: the proof about a plateau, a scan that
  was left out and is done later. Readers of exact values read the frame, as before.

Only a frame of 8 bits whose luminance fits 16 bits under both models waits without planes. One that is checked under a
single model keeps its plane until it is scanned. Planes of 32-bit values, for the other formats, stay as before.

### Consequences

* Good, because a whole check of one minute at 1080p holds 412 to 538 MiB less at its highest point on 4 threads, and the
  first pass over ten minutes 393 MiB less on 24 threads.
* Good, because the frames that wait to be applied count nothing in the limit on the bytes of the pattern check, so the
  next batch can start earlier.
* Good, because one rule replaces the one that looked at the result of each stage.
* Bad, because the luminance of some frames is worked out twice, of up to 14% of them on the passages below.
* Bad, because there is a second form of the conversion to 16-bit values, one for whole planes without the ranges of
  blocks that the first measurement needs.

### Confirmation

`short_forms_are_those_of_the_luminance_of_each_pixel` and
`named_instructions_shorten_8_pixels_like_the_plain_loop` in `crates/seizurecheck-core/src/photometry.rs` compare the planes
that are made again with the definition.
`frames_that_wait_to_be_applied_hold_no_planes_and_leave_room_for_the_next_batch` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` fails when a scanned frame keeps its planes. The tests that draw
the way of each search let every frame wait without planes in half of their runs and compare the results with the
plain analysis.

## Pros and Cons of the Options

### Keep the planes for one batch of waiting frames and make the others again

A frame behind 20 waiting ones gives its planes up, and the worker that scans it makes them again.

* Good, because on most frames nothing is done twice.
* Neutral, because how many frames are measured twice depends on how the threads are scheduled. The values don't.

### Make the planes of every frame on the worker that scans it

The flash measurement writes no 16-bit plane for the pattern check.

* Good, because only as many planes exist as workers scan.
* Bad, because every frame is converted twice, in the busiest part of the first pass.

### Keep the planes of every frame until it is applied

As before this decision, except for frames without a pattern.

* Good, because every frame is measured once.
* Bad, because the planes take a quarter of the memory of the first pass.

### Let fewer frames wait

The queue of the pattern check holds fewer frames, each with its planes.

* Good, because nothing is made again.
* Bad, because a pattern check that holds little more than one batch makes the next one wait. ADR 0685 measured 19% more
  time for it.

## More Information

Measured on an Intel Core Ultra 9 285 with two passages of one minute of a film at 1080p and 24 frames a second, all six
rule sets, both reports written, 4 threads on 4 processors, 14 GB allowed, two runs each in turn. All reports were the
same byte for byte.

| | Much flashing | Little flashing |
| --- | ---: | ---: |
| Instructions in user space | +0.9% | 0.0% |
| Cycles in user space | +0.1% | -0.9% |
| Time in the kernel | -0.4 s of 3.2 s | -0.4 s of 2.5 s |
| Highest memory of the check | -538 MiB of 2,498 MiB | -412 MiB of 2,232 MiB |
| Frames whose planes were made again | 171 and 204 of 1,502 | 2 and 10 of 1,502 |

A passage of ten minutes, 24 threads on 16 processors, 20 GB allowed, one run each:

| First pass | Planes kept until applied | Given back |
| --- | ---: | ---: |
| Highest memory | 3,522 MiB | 3,129 MiB |
| Time | 102.7 s | 103.8 s |
| Processor time | 1,415 s | 1,435 s |
| Of it in the kernel | 42.3 s | 38.4 s |
| Page faults | 15.5 million | 13.3 million |

Other runs with the planes kept took up to 1,457 s of processor time. The planes of 591 of 14,502 frames were made again
for their scan, and 530 times a detector made one for a scan that had been left out at first. The detailed search after it
doesn't change.

Look at it again when the conversion gets dearer, or when the pattern check no longer reads 16-bit planes.
