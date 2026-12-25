---
status: accepted
date: 2026-12-25
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The red check looks back a limited way

## Context and Problem Statement

[ADR 0403](0403-lazy-red-share-certification-for-whole-frame-cohorts.md) puts off the exact red
count of Ofcom and ISO 9241-391. Quick checks clear most frames. For a frame they can't clear,
Level 1.5 (`run_level15_check_with` in
`crates/seizurecheck-core/src/analysis/lazy_red_share.rs`) walks every pixel that may count back
through the frames in memory, to one from which its state is certain, and then forward again. What
it can't settle goes to Level 2, which follows every pixel through all frames from the first one.

Level 1.5 keeps nothing for the next check. On a clip with coloured flashing in nearly every frame
it walked back through all kept frames for each frame. More memory keeps more frames, so such a
clip took many times longer with much memory than with little
([issue 956](https://github.com/martinfrancois/seizurecheck/issues/956)). How does more memory
never make the check do more work?

## Decision Drivers

* The verdicts and reports stay the same.
* More memory never means much more work.
* A clip that Level 1.5 settles today does not need a second reading of the file without a good
  reason. That reading is the most expensive way to settle a frame.

## Considered Options

* Skip Level 1.5 next to frames that Level 2 does anyway, and limit how far it looks back
* Only limit how far Level 1.5 looks back
* Only skip Level 1.5 next to frames that Level 2 does anyway
* Keep the state of each pixel from one check to the next

## Decision Outcome

Chosen option: "Skip Level 1.5 next to frames that Level 2 does anyway, and limit how far it looks
back", because each part alone leaves clips that need many times the work with more memory, and
both together do not.

* **Skip:** once Level 2 is needed up to some frame, a later frame whose counting window reaches
  back to it goes to Level 2 as well. Each such frame gives Level 2 at most one counting window of
  frames more, each read once. Level 1.5 would have walked through that window and the frames
  before it. Frames that follow each other closely can carry Level 2 on to the last of them. If
  Level 2 did not start while the first frame was in memory, those frames are decoded again too.
* **Limit:** Level 1.5 may walk back further than one counting window before the checked window
  until these walks have read as many pixels as all frames so far have. Level 2, which such a walk
  can spare, reads that many too. After that Level 1.5 sees one counting window before the checked
  one. The limit is not exact: the way forward again can read the same pixels a second time, each
  thread counts its own walks, and a check that has begun runs to its end. The extra work still
  stays at a few reads of each pixel, whatever the memory.

Neither part can change a result. Level 2 is exact. With fewer frames Level 1.5 has fewer pixels
with a certain state and counts what the others could be at most, as it already does when memory
is short.

### Consequences

* Good, because the generated clips of the test need at most 3 reads of each pixel, where they
  needed up to 510, with 60, 120 and 256 kept frames.
* Good, because such clips also become faster with little memory. Level 2 did their frames anyway.
* Bad, because a clip that Level 1.5 settled alone by many long walks can now need a second
  reading of the file. By then the walks have read about as many pixels as that reading does. This
  follows from the rule. No clip that was tried shows it.
* Neutral, because the limit counts pixels, not time. A slow machine gets the same limit as a fast
  one.

### Confirmation

`more_kept_frames_do_not_make_the_red_check_read_more` in
`crates/seizurecheck-core/src/analysis/lazy_red_share.rs` counts the reads on four generated clips
with 60, 120 and 256 kept frames and compares each result with the plain analysis. It fails when
either part is missing.

## Pros and Cons of the Options

### Skip Level 1.5 next to frames that Level 2 does anyway, and limit how far it looks back

A frame close behind one that Level 2 has to do goes to Level 2. For every other frame Level 1.5
reads far back only until it has read as much as one more reading of the clip.

* Good, because it covers clips that Level 2 has to do as well as clips that Level 1.5 settles.
* Bad, because there are two rules to understand.

### Only limit how far Level 1.5 looks back

Level 1.5 still checks every frame, but reads only a limited number of frames before it.

* Good, because it is one rule, and the work no longer grows with the kept frames.
* Bad, because a clip that Level 2 does anyway still needs up to 137 reads of each pixel for
  nothing.

### Only skip Level 1.5 next to frames that Level 2 does anyway

Level 1.5 leaves out the frames close behind one that Level 2 has to do, and otherwise still reads
as far back as the memory allows.

* Good, because it is one rule and brings most of the gain on flashing clips.
* Bad, because a clip with slow changes of colour still needs up to 234 reads of each pixel with
  256 kept frames, and 4 with 60. Level 1.5 settles many of its frames.

### Keep the state of each pixel from one check to the next

Level 1.5 would remember for each pixel the last frame from which its state is certain.

* Good, because no frame would be read twice.
* Bad, because it needs memory for every pixel and for each kept frame, and the check runs on
  another thread for part of the frames. Level 2 already is such a state, only from the first frame
  on.

## More Information

[Performance measurements](../performance.md#the-red-check-and-the-kept-frames) has the
measurements.
