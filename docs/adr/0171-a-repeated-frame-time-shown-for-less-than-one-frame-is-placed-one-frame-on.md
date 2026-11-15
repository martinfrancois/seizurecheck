---
status: superseded by [ADR 0168](0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md)
date: 2026-11-15
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A repeated frame time shown for less than one frame is placed one frame on

[ADR 0168](0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md)
replaces this decision: it keeps the rule described here and also places the frame after a placed
repeat when that frame stores the repeat's place and its decoding time is one frame on.

## Context and Problem Statement

[ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md) places a
frame whose stored time does not rise one frame after the frame before, when FFmpeg's best-effort
timestamp for it, which FFmpeg works out from the decoding times, is exactly there. It left one
shape refused: a frame whose stored time repeats the time of the frame before and whose
best-effort timestamp is one tick after that frame.
[Issue 86, a repeated frame time whose decoding time is one tick later gets no
verdict](https://github.com/martinfrancois/psecheck/issues/86) asks what to do with it. The
command exits with code 2 on such a file
([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)),
although FFmpeg decodes every frame of it.

In `times-near-repeat-before-a-key-frame.mp4`, 25 frames per second in ticks of 1/90,000 s, frame
8 repeats the stored time 25,200 of frame 7. Its best-effort timestamp is 25,201, because the key
frame after it repeats the decoding time before it and the ffmpeg program moves that decoding time
on by one tick when it writes the file. Frame 9 is at 32,400, two frame durations after frame 7.
Both players tested show frame 7 for one tick and frame 8 for two frame durations. Before the
fault was written in, frame 8 was at 28,800.

Where does the decoder put such a frame, and which neighbouring shapes stay refused?

## Decision Drivers

* The analysis must never see less flashing than a player shows. Where players and the source
  differ, the analysis takes the reading under which no decoded frame goes unseen (ADR 0169).
* One rule for a repeated time, whether its decoding time is one frame on or less, is easier to
  keep right than two rules with different outcomes.
* A file whose times leave a frame's place open stays refused, and a damaged file never gets a
  verdict.
* Every placed time is exact integer arithmetic and the same on every platform.

## Considered Options

* Place the frame one frame on when the frame after it is two frames after the frame before
* Keep refusing the shape
* Take the players' times

## Decision Outcome

Chosen option: "Place the frame one frame on when the frame after it is two frames after the frame
before", because it is the rule ADR 0169 already applies to an exact repeat whose decoding time is
one frame on: every decoded frame is analysed for one frame duration, so the analysis sees every
picture a player shows, and also the one a player shows for one tick.

The rule of ADR 0169 stays as it is, and one case is added. When a frame's stored time is not
later than the time of the frame before, the decoder places it one frame after the frame before
when the file states a frame rate whose frame duration is a whole number of ticks of the time base
of the yielded frames, its best-effort timestamp differs from its stored time, and, moved onto the
frame grid of ADR 0077 as ADR 0169 does, either of these holds:

* the best-effort timestamp is exactly one frame duration after the frame before (ADR 0169);
* the frame carries a timestamp of its own that repeats the timestamp the frame before carries
  itself, to the tick of the stream, and the best-effort timestamp is after the frame before and
  less than one frame duration after it.

The frame after a placed frame must carry, as its own stored time, exactly one frame duration
after the placed frame, which for this shape is two frame durations after the frame before. A
frame after it that does not gives `TimestampProblem::NotOneFrameAfterAPlacedFrame`, and one
without a timestamp of its own gives `TimestampProblem::NoTimestampAfterAPlacedFrame`, as ADR 0169
says. The placed frame keeps its best-effort timestamp as the stored time the next frame is
compared with.

What stays refused, with `TimestampProblem::NotIncreasing`:

* a repeated time whose best-effort timestamp is the stored time itself, before the frame before,
  or more than one frame duration after it, other than exactly one frame on;
* a stored time that steps back, earlier than the frame before, with a best-effort timestamp less
  than one frame after the frame before, also when both land on one grid point. Nothing in the
  file confirms that such a frame is a repeat of a frame shown for a moment, and
  [issue 86](https://github.com/martinfrancois/psecheck/issues/86) only asked about the repeat;
* a repeat of a time the frame before does not carry itself, because FFmpeg or the clock worked
  it out: the file then stores no repeat;
* every other shape that ADR 0169 refuses.

The placed frames of both kinds are counted together in `Notes::placed_frames`, and
`crates/psecheck-cli/src/decoder.rs` lists them in every rule set's interpretation
`frame-times-from-the-decoding-times`. Its sentence now says that the decoder placed the frames one
frame after the frame before by the decoding times the file gives, which is true for both kinds.

No analysis version goes up: every file that this rule places got no verdict before, so no verdict
that existed changes
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)). The sentence of the
interpretation changes for files that ADR 0169 already placed; it is not part of a verdict.

This follows step 2 of
[ADR 0015](0015-four-step-procedure-for-interpretations.md): no standard says where a frame with
contradicting times is shown, and no video in the reference set has this shape, so no verdict of
the reference set changes between the options. Of the two readings that give a verdict, this one
analyses the frame that players show for one tick for a whole frame duration, so its flash is
counted.

### Consequences

* Good, because files of this shape get a verdict, and in the fixture each frame gets the time it
  had before the fault was written in: `times-near-repeat-before-a-key-frame.mp4` pins the same
  digest as `times-step-back-after-key-frames.mp4` and `times-repeat-at-a-key-frame.mp4`.
* Good, because a flash on the frame that players show for one tick is counted:
  `times-flash-before-a-near-repeat.mp4` fails ITU-R BT.1702-3 with 7 transitions in one second,
  and without that frame the second would hold 5, so the failure rests on it.
* Good, because a step back, a repeat with no second time, and a frame after the placed one that
  does not follow two frame durations after the frame before still get no verdict.
* Bad, because both players tested show other times here than the analysis. At the repeat the
  analysis starts frame 8 one frame later than the players do, so a one-second window that ends
  between those times holds one transition fewer for the analysis than for a viewer, and one that
  starts there holds one more. A count that sits exactly on a limit at that place can fall on
  either side. The interpretation in the report gives the place, so a user can look there.
* Bad, because the rule trusts FFmpeg's best-effort timestamp to say that the repeated frame comes
  after the frame before. A later FFmpeg version that works it out differently can turn a placed
  frame into a refusal, which the fixtures and their pinned digests would show.

### Confirmation

In `crates/psecheck-decode/src/timing.rs`, the unit tests
`a_repeated_time_with_a_decoding_time_less_than_one_frame_later_is_placed_one_frame_on` (one tick
after and one tick short of one frame),
`a_repeated_time_takes_a_decoding_time_one_frame_later` (exactly one frame, ADR 0169's case),
`a_repeated_time_whose_decoding_time_is_not_after_the_frame_before_stays_an_error`,
`a_repeated_time_with_a_decoding_time_one_tick_past_one_frame_later_stays_an_error`,
`a_time_that_steps_back_takes_only_a_decoding_time_exactly_one_frame_later` (a step back of one
tick, and one on the grid point of the frame before),
`a_repeat_of_a_time_the_frame_before_does_not_store_places_nothing`,
`the_frame_after_a_near_repeat_must_be_two_frames_after_the_frame_before` and
`a_near_repeat_at_other_frame_rates_and_time_bases` hold the edges. In
`crates/psecheck-decode/tests/decode/times.rs`,
`a_repeated_time_whose_decoding_time_is_one_tick_later_is_placed_one_frame_on` decodes the fixture,
and the command's test `a_flash_on_the_frame_before_a_near_repeat_is_counted` in
`crates/psecheck-cli/tests/reports.rs` checks the flash and the listed frames.

## Pros and Cons of the Options

### Place the frame one frame on when the frame after it is two frames after the frame before

A repeated stored time whose best-effort timestamp lies between the frame before and one frame
after it is placed one frame after the frame before, and the next frame confirms the place.

* Good, because it is ADR 0169's rule for an exact repeat, with a wider range for the best-effort
  timestamp: one rule decides both shapes, and the frame after the placed one checks both alike.
* Good, because every decoded frame is analysed for one frame duration, so no picture a player
  shows goes unanalysed.
* Bad, because the times differ from what both tested players show at the repeat (Consequences).

### Keep refusing the shape

The decoder stays as ADR 0169 left it.

* Good, because the analysis never uses times that both tested players contradict.
* Bad, because a file that FFmpeg decodes in full gets no verdict, and the owner's goal is a tool
  that works with any kind of content.
* Bad, because the exact repeat, where ffplay agrees with the place and mpv does not, is placed,
  while this shape, one tick away from it, is not. Two rules for nearly the same file are harder to
  explain and to keep right.

### Take the players' times

The frame would keep its best-effort timestamp, 25,201 in the fixture: the frame before is
analysed for one tick and the repeated frame for two frame durations.

* Good, because the analysis would see the times both tested players show.
* Bad, because the frame before is analysed for one tick. Whether a flash on it counts would
  depend on how the analysis treats a frame that short, and a viewer can see a picture shown that
  briefly where a display holds it for a refresh. Skipping it can miss a flash a viewer sees.
* Bad, because ADR 0169 already analyses an exact repeat one frame on, so the two shapes would get
  different readings.

## More Information

Measured on 2026-11-15 with the Alpine 3.24.4 packages `ffmpeg` 8.1.3, `ffplay` 8.1.3 and
`mpv` 0.41.0, from the frame times each player's filter receives, on
`times-near-repeat-before-a-key-frame.mp4`:

* ffplay with SDL's dummy video and audio drivers and `-vf showinfo`: frames 7, 8 and 9 at 25,200,
  25,201 and 32,400 ticks.
* mpv with `--vo=null --ao=null --untimed --vf=lavfi=[showinfo]`: 0.280000 s, 0.280011 s and
  0.360000 s.

Both players show frame 7 for one tick and frame 8 for two frame durations. Neither shows frame 8
at 28,800, where the source had it. FFmpeg's best-effort timestamps, from `ffprobe`, are the same:
25,200 for frame 7 and 25,201 for frame 8. The decoder links FFmpeg 9.0.2, whose best-effort
timestamps give the same placed frames, which the pinned digests show.

The fixtures are made by `crates/psecheck-decode/tests/fixtures/generate.sh` with the `setts`
bitstream filter. `times-flash-before-a-near-repeat.mp4` has the times of
`times-near-repeat-before-a-key-frame.mp4` in pictures that FFmpeg's `geq` filter turns black or
white by frame number: frames 0, 2, 4 and 7 are black.

Look at this again when FFmpeg's pinned version changes, and when a file turns up whose repeated
frame has a best-effort timestamp off the frame grid that the frame after it does not confirm.
