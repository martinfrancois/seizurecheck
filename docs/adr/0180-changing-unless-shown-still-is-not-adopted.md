---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Changing unless shown still is not adopted

## Context and Problem Statement

Six issues were open against the motion stage, all on the lenient side:
[still stripes that flow under noise](https://github.com/martinfrancois/seizurecheck/issues/130),
[stripes at 45 degrees that oscillate by under 0.71 pixels](https://github.com/martinfrancois/seizurecheck/issues/132),
[oscillations of about a second by under a pixel](https://github.com/martinfrancois/seizurecheck/issues/137),
[stripes that change width in place](https://github.com/martinfrancois/seizurecheck/issues/138),
[stripes whose ends are more than 255 samples away](https://github.com/martinfrancois/seizurecheck/issues/139)
and [slow zooms of coarse stripes](https://github.com/martinfrancois/seizurecheck/issues/144). They
share one shape. A tile is changing only when seizurecheck finds evidence of change: flips
([ADR 0100](0100-pattern-motion-classes-from-polarity-flips.md)) or stripe moves both ways
within 0.5 s ([ADR 0179](0179-a-tile-whose-stripes-move-to-and-fro-is-changing.md)). Where the
evidence is too weak, the tile is stationary and meets the limit of 40%, or it flows and meets
none.

The texts give a changing pattern the limit of 25% (Ofcom Annex 1, paragraph 5.1; ITU-R
BT.1702-3, Attachment 1 to Annex 1; ISO 9241-391, 5.3.1), and the
[four-step procedure](0015-four-step-procedure-for-interpretations.md) takes the stricter reading
where a class cannot be told. Should the test be turned around, so that a tile is changing unless
seizurecheck can show that it is still?

## Decision Drivers

* A reading that fails an ordinary still pattern between 25% and 40% of the frame is wrong on a
  kind of picture broadcasters show every day: a still striped surface, encoded.
* The six issues are about moves of one sample. A test that sees only larger moves closes none of
  them.
* The measure of "still" must come from what the detector already has: the distances of each
  pattern pixel to the ends of its stripe, per frame.

## Considered Options

* Keep the default, and look for evidence of change that survives noise
* A tile is still when no end of its stripes moved within 0.5 s
* A tile is still when no end of its stripes ranged over two samples within 0.5 s

## Decision Outcome

Chosen option: "Keep the default, and look for evidence of change that survives noise", because
both ways of showing a tile still either fail ordinary still patterns or cannot see the moves the
issues are about.
[ADR 0167](0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md) has the evidence
that was adopted. It closes the same issues and costs still patterns too, but fewer: 20 of the
150 encoded stills below, and no drawn still at a noise of 1 or 2 code values that is not
changing today.

Measured on a scratch build of commit da92aff at 1920 x 1080 under ITU-R BT.1702-3, with the
videos encoded by FFmpeg 8.1.3. Each option replaced the test for a stationary tile and kept the
rest of the motion stage. The build is not part of the repository.

The still patterns, encoded. Ten still pictures of stripes over columns 100 to 687, 30.6% of the
frame, on grey: upright stripes with periods of 8, 20, 48 and 120 pixels, level stripes of 20,
and stripes at 45 degrees of 20 and 120, all between black and white, and upright stripes of 8,
20 and 120 pixels between code values 120 and 60. Each was blurred by a Gaussian of 0.8 pixels,
shown for 60 frames at 30 frames per second, given FFmpeg's temporal noise at strength 0, 2 or 4
(a standard deviation of 0, 1.2 and 2.5 code values, measured on the lossless files), and encoded
five ways: FFV1, H.264 at 8 and 1 Mb/s with an I-frame every 30 frames, and MPEG-2 at 15 and 3
Mb/s with one every 15. That makes 150 videos, each a still pattern that passes today: it is
stationary and under 40%. A video fails when at least 81.7% of its pattern is changing, because
that is 25% of the frame.

The still patterns, drawn. Upright stripes between code values 120 and 60 with periods of 8, 20,
48 and 120 pixels and edges that are ramps of 0, 2 or 4 pixels, and the same between 230 and 25,
under noise with a standard deviation of 1, 2 or 4 code values that is new in every frame and
pixel: 24 patterns per strength, over half of the frame. A pattern counts as changing here when
at least 81.7% of it is, as above.

| Option | Encoded stills that fail, of 150 | Drawn stills changing, noise 1 | noise 2 | noise 4 |
| --- | --- | --- | --- | --- |
| Today | 0 | 0 of 24 | 0 of 24 | 2 of 19 found |
| No end moved | 33 | 6 of 24 | 8 of 24 | 13 of 19 found |
| No end ranged over two samples | 4 | 0 of 24 | 1 of 24 | 9 of 19 found |

At a noise of 4, five of the 24 drawn patterns are no longer found, so the counts there are of
19. ADR 0167 counts the same 72 drawn patterns by their verdict, a changing failure, where this
table counts the patterns of which at least 81.7% is changing, so its numbers differ from
these.

Why "no end moved" fails. The scan puts an end of a stripe at the first sample that differs from
the stripe's extreme by the critical difference (`find_edges` in
`crates/seizurecheck-core/src/pattern/scan.rs`). On a soft edge that sample lies on the shoulder of
the edge, and one code value of noise moves it by a sample. Compression does the same without any
noise: at each I-frame of an MPEG-2 stream the edges get sharper, and the frames after it soften
them again, so the ends of every stripe of a tile move one sample out and back together. A still
pattern in ordinary footage therefore has ends that move in every tile within 0.5 s.

Why "no end ranged over two samples" does not help. It leaves 4 of 150 encoded stills failing,
and it cannot see a move of one sample by construction. The oscillations of issues 132 and 137
move each end by exactly one sample, and so do the changes of width of issue 138 at 1 pixel. It
would close none of the three.

### Consequences

* Good, because a still pattern between 25% and 40% keeps passing wherever seizurecheck finds no
  evidence of change, which is the reading the texts give a stationary pattern. The evidence of
  ADR 0167 is not free of error: it fails 20 of the 150 encoded stills, against 33.
* Good, because the next maintainer does not have to measure the turned test again: the two ways
  of showing a tile still that the frame map offers are both here with their counts.
* Bad, because the default stays on the lenient side. A change that seizurecheck has no evidence for
  is a stationary pattern. ADR 0167 lists what that still leaves.

### Confirmation

`a_still_pattern_under_noise_stays_stationary` in
`crates/seizurecheck-core/tests/pattern/oscillation.rs` holds still stripes with soft edges under
noise stationary. A change that makes a tile changing for want of evidence fails it.

## Pros and Cons of the Options

### Keep the default, and look for evidence of change that survives noise

A tile stays stationary unless its flips, its stripe moves or the evidence of ADR 0167 say
otherwise.

* Good, because no still pattern of the two sets above fails for want of evidence. Those that
  fail under ADR 0167 fail by evidence the scan gets wrong, which can be mended there.
* Bad, because each kind of change needs its own evidence, and a kind nobody thought of passes.

### A tile is still when no end of its stripes moved within 0.5 s

A stationary tile is changing when any of its pattern pixels saw an end of its stripe move within
the window.

* Good, because it closes every issue at once: any move of one sample makes the tile changing.
* Bad, because 33 of 150 ordinary encoded still patterns fail, where none fails today, and 6 of 24
  drawn ones are changing under noise of 1 code value.

### A tile is still when no end of its stripes ranged over two samples within 0.5 s

As above, but an end counts only once its position has ranged over two samples or more since the
pixel's last such event.

* Good, because noise of 1 code value moves no end that far: 0 of 24 drawn stills are changing.
* Bad, because 4 of 150 encoded stills still fail.
* Bad, because a to-and-fro of one sample is invisible to it, which is the floor that issues 132,
  137 and 138 ask for.

## More Information

The measurements ran on a build that read the rule from the environment, with the frames of
`seizurecheck-testgen` and FFmpeg's `gblur` and `noise` filters, `ffv1`, `libopenh264` and
`mpeg2video`. Each video ran under today's rule and under each option, and the comparison is of
the stationary, changing and flowing areas the analysis reports. The build is not part of the
repository.
