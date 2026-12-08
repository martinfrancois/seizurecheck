---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The frame after a placed repeated time may take its decoding time too

## Context and Problem Statement

[ADR 0171](0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md)
places a frame whose stored time repeats the time of the frame before one frame after that frame,
when FFmpeg's best-effort timestamp for it lies after the frame before and not more than one
frame after it. Like
[ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md) before
it, it requires the frame after a placed frame to carry the next frame time itself, and it ends
the decoding otherwise.

[Issue 124, the frame after a placed repeated time gets no verdict when it carries that
place](https://github.com/martinfrancois/seizurecheck/issues/124) reports a file that ends there. In
`times-early-frame-after-a-near-repeat.mp4`, 25 frames per second in ticks of 1/90,000 s, the
frames in the decoder's order are:

| Frame | Stored time | Best-effort timestamp | Time before the fault was written in |
|---|---|---|---|
| 7 | 25,200 | 25,200 | 25,200 |
| 8 | 25,200 | 25,201 | 28,800 |
| 9, a key frame | 28,800 | 32,400 | 32,400 |
| 10 | 36,000 | 36,000 | 36,000 |

ADR 0171 places frame 8 at 28,800. Frame 9 stores 28,800 too, so the decoding ends there and the
command exits with code 2
([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)),
although FFmpeg decodes every frame. When B-frames are shown between the repeated key frame and
the early frame, the early frame comes later in the decoder's order, after frames with their own
times, and ADR 0169 places it as a step back. The question is only what to do when it comes right
after the repeat.

Can the decoder place frame 9 without a guess, and which neighbouring shapes stay refused?

## Decision Drivers

* A frame is placed only where the decoding order and the decoding times fix its place, each frame
  one frame duration after the one before, and no other such reading fits the stored times as
  well. If two such readings put a flash at different times, the file stays refused: a verdict on
  frames in the wrong place is worse than no verdict.
* The analysis must never see less flashing than a player shows (ADR 0169).
* A file whose stored times lag behind for good must never be placed by a guessed amount.
* Every placed time is exact integer arithmetic and the same on every platform.

## Considered Options

* Place the frame after a placed repeat when its decoding time is exactly one frame on
* The same, and refuse a file that ends on that frame
* Place the frame after any placed frame, after a step back too
* Place frames by their decoding times until a stored time confirms them
* Keep refusing the shape

## Decision Outcome

Chosen option: "Place the frame after a placed repeat when its decoding time is exactly one frame
on", because only one reading of the times gives every frame one frame duration, and the stored
times on both sides of the two placed frames confirm it: frame 7 and frame 10 carry their own
times, three frames apart, and frames 8 and 9 fill the two slots between them in the decoder's
order. Every other reading shows a frame for no time or for two frame durations, which is what the
players do (More Information).

The rule of ADR 0171 stays, and one case is added. When the frame before was placed because its
own timestamp repeats the timestamp the frame before it carries, a frame is placed one frame after
it when:

* its time as [ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)
  gives it is not after the place the repeat got. ADR 0077 moves a stored time onto a grid point
  less than one stream tick away, except a time that rises onto the grid point the frame before
  holds: that one keeps its stored time. The repeat keeps its best-effort timestamp as its stored
  time, so a frame that stores a time after that timestamp but less than one stream tick after
  the place stays off the grid, after the place, and is refused;
* its best-effort timestamp differs from its stored time and lies, on the grid, exactly one frame
  duration after that place. The range of ADR 0171 does not apply: this frame does not repeat a
  timestamp the frame before carries.

The frame after these two must carry, as its own stored time, exactly one frame duration after the
second, or the decoding ends with `TimestampProblem::NotOneFrameAfterAPlacedFrame`, and with
`TimestampProblem::NoTimestampAfterAPlacedFrame` when it has no timestamp of its own. So at most
two frames in a row are placed. A frame after a placed step back gets nothing new: it must carry
the next frame time itself, as ADR 0169 says. So `times-out-of-order.mp4`, where a step back
after a gap is followed by a frame that would fit the new case, stays refused at that frame.

When the frame after a placed repeat fits neither the next frame time nor the new case, the error
is `NotOneFrameAfterAPlacedFrame`, as before: its message says that the frame before was placed
and this frame is not one frame after it. Both placed frames count in `Notes::placed_frames` and
in the interpretation `frame-times-from-the-decoding-times` of every verdict
([ADR 0111](0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md)), whose
sentence stays true for them.

A second placed frame that is the last frame of the file keeps its place, as a single placed last
frame does under ADR 0169. With the pinned FFmpeg 9.0.2 that case does not come up in a file: the
best-effort timestamp of the last frame is its stored time, since no later packet gives it a
decoding time, so `times-early-frame-after-a-near-repeat-at-the-end.mp4` stays refused at its
last frame.

No analysis version goes up: every file this places got no verdict before
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)). This follows step 2 of
[ADR 0015](0015-four-step-procedure-for-interpretations.md): no standard says where a frame with
contradicting times is shown, and no video in the reference set has this shape, so no verdict of
the reference set changes between the options.

### Consequences

* Good, because files of this shape get a verdict, and in the fixtures every frame gets the time
  it had before the fault was written in: `times-early-frame-after-a-near-repeat.mp4` pins the same
  digest as `times-step-back-after-key-frames.mp4`.
* Good, because the step that makes it safe is local: two frames at most, confirmed by the stored
  time after them. A stored time that stays behind its decoding time for a third frame in a row
  ends the decoding there.
* Bad, because the analysis shows the frame after the repeat one frame later than mpv does. mpv
  holds it for two frame durations from where it shows the repeat, so a one-second window that
  ends or starts at that frame can hold one transition more or fewer for an mpv viewer than in the
  analysis. A count exactly on a limit there can fall on either side. The interpretation in the
  report gives where the placed frames are.
* Bad, because the rule trusts FFmpeg's best-effort timestamp. A later FFmpeg version that works it
  out differently can turn the placed frames into a refusal, which the pinned digests would show.

### Confirmation

In `crates/seizurecheck-decode/src/timing.rs`, the unit tests
`a_frame_after_a_placed_repeat_that_stores_its_place_takes_its_decoding_time`,
`a_frame_after_a_placed_repeat_takes_only_a_decoding_time_exactly_one_frame_later`,
`a_frame_after_a_placed_step_back_must_carry_the_next_frame_time`,
`three_frames_in_a_row_that_need_their_decoding_time_are_an_error`,
`the_frame_after_two_placed_frames_must_carry_the_next_frame_time_itself`,
`a_frame_after_a_placed_repeat_at_the_start_and_twice_in_a_row`,
`a_frame_placed_after_a_placed_repeat_as_the_last_frame_keeps_its_place`,
`a_frame_after_a_placed_repeat_just_after_its_place_on_a_coarse_grid_stays_an_error` and
`a_frame_after_a_placed_repeat_at_other_frame_rates_and_time_bases` hold the edges. In
`crates/seizurecheck-decode/tests/decode/`,
`a_frame_after_a_near_repeat_that_carries_its_place_takes_its_decoding_time`,
`near_repeats_at_the_start_and_later_with_early_frames_after_them_are_placed`,
`an_early_frame_after_a_near_repeat_at_the_end_is_refused` and
`frame_times_out_of_the_decoders_order_are_refused` decode the fixtures, and
`crates/seizurecheck-decode/tests/fixtures/digests.txt` pins them.

## Pros and Cons of the Options

### Place the frame after a placed repeat when its decoding time is exactly one frame on

After a frame placed because it repeats a time, the next frame may take its best-effort timestamp
when that is exactly one frame after the repeat's place and its own stored time is not after that
place. The frame after it must confirm with its own stored time.

* Good, because the place of both frames follows from the decoding order, the frame duration and
  the stored times before and after them, with nothing left to choose.
* Good, because two frames at most are placed in a row, and a stored time confirms them.
* Bad, because the analysis times differ from mpv's at the frame after the repeat, by one frame
  (Consequences).

### The same, and refuse a file that ends on that frame

A file whose last frame is the second of two placed frames would get no verdict, because no frame
after it confirms the place.

* Good, because no placed frame would ever go unconfirmed.
* Bad, because a single placed last frame keeps its place under ADR 0169, so the two rules would
  differ for no reason a reader can see.
* Bad, because it needs a check at the end of the decoding that no file made with the pinned
  FFmpeg reaches, so no test of a real file could show it working.

### Place the frame after any placed frame, after a step back too

A frame after a placed step back would also take its decoding time when that is one frame on.

* Good, because one rule would cover both kinds of placed frame.
* Bad, because it widens the rule to a shape that no fixture and no report has.
* Bad, because in `times-out-of-order.mp4` it would place a second frame one frame later than it
  belongs, after a gap the stored times put there, and only the stored time after it would still
  stop the decoding. Keeping the rule to the reported shape keeps that refusal at the frame where
  the times first disagree.

### Place frames by their decoding times until a stored time confirms them

Any number of frames in a row would take their best-effort timestamps, as long as each is one frame
after the one before.

* Good, because a longer run of early frames would get a verdict too.
* Bad, because a file whose stored times lag one frame behind from some point on would be placed
  by its decoding times to its end, with no stored time to confirm a single place. ADR 0169
  refused this for that reason.

### Keep refusing the shape

The decoder would stay as ADR 0171 left it.

* Good, because nothing new is placed.
* Bad, because a file whose times are fixed by its decoding order gets no verdict, and
  martinfrancois's goal is a tool that works with any kind of content.

## More Information

Measured on 2026-11-15 with the Alpine 3.24.4 packages `ffmpeg` 8.1.3, `ffplay` 8.1.3 and
`mpv` 0.41.0, from the frame times each player's filter receives, on
`times-early-frame-after-a-near-repeat.mp4`, frames 7 to 10:

* ffplay with SDL's dummy video and audio drivers and `-vf showinfo`: 25,200, 25,201, 32,400 and
  36,000 ticks. It shows frame 7 for one tick and frame 8 for two frame durations, and frame 9
  where the decoder places it.
* mpv with `--vo=null --ao=null --untimed --vf=lavfi=[showinfo]`: 0.28, 0.28, 0.32 and 0.40 s, and
  it logs `Invalid video timestamp: 0.280000 -> 0.280000`. It shows frame 7 for no time, frame 8
  from 0.28 s and frame 9 for two frame durations.

The decoder places them at 25,200, 28,800, 32,400 and 36,000. Every frame either player shows is
analysed. `times-early-frames-after-near-repeats-at-the-start-and-later.mp4` gives the same
picture at frames 0 to 3 and 9 to 12 for both players.

The fixtures are made by `crates/seizurecheck-decode/tests/fixtures/generate.sh` with the `setts`
bitstream filter. FFmpeg's best-effort timestamp follows the decoding times once a stored time
has failed to rise more often than a decoding time, and a decoder that holds a frame back for its
B-frames gives each frame the decoding time of a later packet. That is how a frame stores a time
one frame earlier than its best-effort timestamp. In
`times-early-frames-after-near-repeats-at-the-start-and-later.mp4` the file has no edit list:
with one, FFmpeg's MP4 reader leaves out the first frame, whose time the second repeats.

Look at this again when FFmpeg's pinned version changes, and when a file turns up with three or
more frames in a row whose stored times lag behind their decoding times.
