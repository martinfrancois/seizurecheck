---
status: superseded by [ADR 0171](0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md)
date: 2026-11-15
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A frame time that does not rise takes its decoding time one frame on

[ADR 0171](0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md)
replaces this decision: it keeps the rule described here and also places a repeated time whose
decoding time is less than one frame after the frame before.

## Context and Problem Statement

[ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md) gives every frame
its stored presentation time and ends the decoding at a time that is not later than the time of
the frame before. The analysis needs, for every frame, when it is shown and for how long, and a
file whose times do not say that gets no verdict and exit code 2
([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)).
[Issue 63, files whose frame times repeat or step back get no
verdict](https://github.com/martinfrancois/psecheck/issues/63) reports that ordinary MP4 files
made from HLS segments end this way, although FFmpeg decodes every frame of them. HLS is how a
large share of online video is delivered, so a common kind of file could not be checked at all.

Which frame times that repeat or step back can the decoder place without a guess, and which stay
refused?

## Decision Drivers

* The analysis must never see less flashing than a player shows. Where players place a frame
  differently, the analysis takes the reading under which no decoded frame goes unseen.
* Every placed time is exact integer arithmetic that gives the same times on every platform.
* A report says that frame times were placed, how many, and the times of the first and the last
  ([ADR 0111](0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md)).
* A file whose times leave a frame's place open stays refused, with a message that says what is
  wrong with the file.

## Considered Options

* Take the decoding time when it is one frame after the frame before, and refuse the rest
* The same, but an exact repeat only after a time has stepped back earlier in the file
* The same, but refuse every exact repeat
* Place every such frame one frame after the frame before, in the decoder's order
* Take FFmpeg's best-effort time whenever the stored time does not rise
* Keep refusing every such file

## Decision Outcome

Chosen option: "Take the decoding time when it is one frame after the frame before, and refuse
the rest", because in every fixture it places, each frame gets the time it had before the fault
was written in, and the analysis sees every frame a player shows.

A frame's stored time is the one of ADR 0077, on the frame grid where ADR 0077 moves it. When it
is not later than the time of the frame before, the decoder takes FFmpeg's best-effort timestamp
of the frame, which FFmpeg works out from the decoding times the file stores, and moves it onto
the grid in the same way. The frame gets that time when all of these hold:

* the file states a frame rate whose frame duration is a whole number of ticks of the time base
  of the yielded frames;
* the best-effort timestamp differs from the stored time, and it is exactly one frame duration
  after the time of the frame before, to the tick;
* the frame after it carries, as its own stored time, exactly one frame duration after the placed
  frame. A placed frame that is the last frame of the file keeps its place.

Otherwise the decoding ends. A stored time that does not rise and gets no place gives
`TimestampProblem::NotIncreasing`, whose message says that when the frame is shown is unclear. A
frame after a placed frame that is not one frame later, also when it would need a place itself,
gives `TimestampProblem::NotOneFrameAfterAPlacedFrame`. A frame after a placed frame that has no
timestamp of its own gives `TimestampProblem::NoTimestampAfterAPlacedFrame`: a time worked out
from the frame before would confirm the place by construction. `Notes::placed_frames` counts the
placed frames and gives the times of the first and the last.
`crates/psecheck-cli/src/decoder.rs` turns them into the interpretation
`frame-times-from-the-decoding-times`, with the count and the times, in every rule set's list.

What stays as it was:

* A gap, a stored time later than one frame after the frame before, keeps its stored time. A
  player holds the frame before until the next one starts, and the analysis does the same, as
  ADR 0077 says for a variable frame rate.
* A time one tick after the frame before rises and is kept. The ffmpeg program writes such times
  when it moves a repeated decoding time on by one tick. Players show the frame before for that
  one tick too.
* A repeated time whose best-effort timestamp is one tick after the frame before stays refused
  (`times-near-repeat-before-a-key-frame.mp4`). Both players show the frame before it for that
  one tick and the repeated frame for two frame durations, and nothing in the file says whether
  the repeated frame belongs one frame on.
  [Issue 86, a repeated frame time whose decoding time is one tick later gets no
  verdict](https://github.com/martinfrancois/psecheck/issues/86) holds the question.
* No analysis version goes up. Every file whose times this rule places got no verdict before, so
  no verdict that existed changes
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Where the players differ: a time that repeats exactly

For a time that repeats exactly, ffplay and mpv do not agree, and psecheck cannot match both.
ffplay shows the repeated frame one frame on, as psecheck places it. mpv, in the fixtures where no
time steps back before the repeat, gives the frame the repeated time: it shows the frame before
the repeat for no time and holds the repeated frame for two frame durations. psecheck takes the
first reading. It analyses every frame the decoder returns, in the decoding order, each for one
frame duration, which is what FFmpeg's own player shows. Every frame mpv shows is analysed too,
and the frame it leaves off the screen is analysed in addition. So psecheck can count a flash
that an mpv viewer does not see, and no frame that mpv shows goes unanalysed:
`times-flash-before-a-repeat.mp4` makes the frame before the repeat the only black frame between
white ones. psecheck counts 7 transitions in one second and fails the file under ITU-R
BT.1702-3, whose limit is 6. mpv leaves that frame off the screen, and without its two
transitions the second holds 5.

One thing does differ: the times shift by one frame at the repeat. Say the frame before the
repeat looks like the frame before it, at 25 frames per second, and the repeated frame starts at
0.36 s in the analysis. mpv shows the change to the repeated frame at 0.32 s, so a one-second
window that ends between 0.32 s and 0.36 s holds one transition more for an mpv viewer, and a
window that starts between those times holds one fewer. A count that sits exactly on a limit can
then fall on either side, depending on the player. The interpretation in the report says that
times were placed, how many frames and where, so a user can look at those places.

### Consequences

* Good, because files of the shape issue 63 reports get a verdict, and each placed frame gets
  the time it had before the fault was written in (More Information).
* Good, because the rule needs no look-ahead and no buffer: a frame is placed when it comes, and a
  frame after it that contradicts the place ends the decoding, which takes the verdict away.
* Good, because a file with frames out of order, a step back that lasts, or a container without
  decoding times, such as Matroska, still gets no verdict.
* Bad, because a file whose decoding times put a frame one tick after the frame before stays
  refused, although its frames may be in order: the times in the file do not say where the
  frame belongs.
* Bad, because at an exact repeat the times differ by one frame from what mpv shows, so a count
  exactly on a limit can differ from what an mpv viewer sees (the section above).
* Bad, because the rule trusts FFmpeg's best-effort timestamp. A later FFmpeg version that works
  it out differently can turn a placed frame into a refusal, which the fixtures and their pinned
  digests would show.

### Confirmation

In `crates/psecheck-decode/src/timing.rs`, the unit tests
`a_repeated_time_takes_a_decoding_time_one_frame_later`,
`a_time_that_steps_back_takes_a_decoding_time_one_frame_later`,
`a_decoding_time_one_tick_off_one_frame_later_places_nothing`,
`the_frame_after_a_placed_one_must_be_one_frame_later`,
`the_frame_after_a_placed_one_needs_a_timestamp_of_its_own`,
`two_frames_in_a_row_that_need_their_decoding_time_are_an_error`, `a_gap_is_kept_as_stored`,
`a_repeated_time_without_a_stated_frame_rate_stays_an_error`,
`a_repeated_time_without_a_decoding_time_stays_an_error`,
`a_frame_placed_on_the_finer_grid_of_a_coarse_time_base` and `a_placed_last_frame_keeps_its_place`
hold the edges. The fixtures `times-*` in `crates/psecheck-decode/tests/fixtures/media/`, made
by `tests/fixtures/generate.sh`, hold the shapes, tested in `tests/decode/times.rs` and
`tests/decode/refusals.rs`. `times-step-back-after-key-frames.mp4` and
`times-repeat-at-a-key-frame.mp4` pin the same digest in `tests/fixtures/digests.txt`: two files
with different faults give the same frames at the same times. The command's tests
`what_the_decoder_decided_is_listed_as_an_interpretation`,
`a_flash_on_the_frame_before_a_repeated_time_is_counted` and
`a_frame_time_that_steps_back_with_no_other_time_gets_no_verdict` in `crates/psecheck-cli/tests/`
check the report, the flash on the frame before a repeat and the exit code.

## Pros and Cons of the Options

### Take the decoding time when it is one frame after the frame before, and refuse the rest

A frame whose stored time does not rise gets FFmpeg's best-effort timestamp when that is exactly
one frame after the frame before, and the next frame confirms it.

* Good, because two sources of time and the stated frame rate must agree before a frame moves.
* Good, because in every fixture it places the time is the one ffplay shows and the one the
  frame had before the fault was written in.
* Bad, because a file whose decoding times do not put a frame one frame on stays refused, also
  when its frames are in order.
* Bad, because at an exact repeat mpv shows another sequence; the section on where the players
  differ says why the analysis still sees every frame mpv shows.

### The same, but an exact repeat only after a time has stepped back earlier in the file

A time that repeats exactly would be placed only once an earlier frame of the file has a stored
time that steps back, and refused before that.

* Good, because in every fixture both players then show the placed frames where psecheck places
  them: mpv gave the repeated time to the repeat in `times-repeat-at-a-key-frame.mp4`, which has
  no step back before it, and placed the frames of `times-step-back-after-key-frames.mp4` and of
  `times-near-repeat-before-a-key-frame.mp4`, where a step back comes first, by their decoding
  times.
* Bad, because the rule would rest on how mpv decides between stored and decoding times, which
  these observations suggest and nobody has checked in mpv's code. Another player, or another
  mpv version, can decide differently.
* Bad, because a file whose first fault is an exact repeat would get no verdict.

### The same, but refuse every exact repeat

Only a stored time strictly before the time of the frame before would be placed.

* Good, because both players then agree with every placed time in the fixtures.
* Bad, because a common kind of file is refused: issue 63 reports files whose first two video
  packets both carry the timestamp 0, an exact repeat.

### Place every such frame one frame after the frame before, in the decoder's order

A frame whose stored time does not rise would be put one frame after the frame before, and the
frames after it would follow one frame apart until a stored time agrees again.

* Good, because it gives the times the fixtures had before their faults were written in, also
  where the decoding times do not.
* Bad, because where the decoding times put a frame one tick after the frame before, players
  that follow them show another sequence: one picture for one tick and a later one for two
  frames. Taking a frame away or holding one longer can add a flash a viewer sees and the
  analysis would not count.
* Bad, because a step back that lasts, as at a join of two segments that overlap, would shift
  every later frame by a guessed amount.

### Take FFmpeg's best-effort time whenever the stored time does not rise

The decoder would take what FFmpeg's best-effort timestamp says, as ffplay does, with no further
check.

* Good, because the analysis would see what an FFmpeg-based player shows.
* Bad, because it accepts a frame shown for one tick when the decoding times put it there.
* Bad, because in `times-out-of-order.mp4`, whose decoding times are one frame later than its
  presentation times from the third frame on, it moves every later frame by one frame.

### Keep refusing every such file

The decoder would stay as ADR 0077 left it.

* Good, because nothing is placed.
* Bad, because a common kind of file can't be checked at all, which the owner's goal for the
  tool, that it works with any kind of content, does not allow.

## More Information

Measurements with FFmpeg 8.1.3, ffplay 8.1.3 and mpv 0.41.0, the Alpine 3.24.4 packages
`ffmpeg`, `ffplay` and `mpv`, on 2026-11-15, on the fixtures below.

The shape: issue 63 reports MP4 files made
from HLS segments whose frame times repeat or step back. In such a file, the frame after a key
frame in the decoding order carries its decoding time as its presentation time, which is the key
frame's time or earlier. In the decoder's order that frame sits between two frames that are two
frame durations apart, and FFmpeg's best-effort timestamp gives it the time between them. The
fixtures rebuild the shape with the `setts` bitstream filter.

What the players do, read from the frame times their filters receive: ffplay with SDL's dummy
video and audio drivers and `-vf showinfo`, and mpv with
`--vo=null --ao=null --untimed --vf=lavfi=[showinfo]`. No other player was tried, and the
browsers that play HLS segments directly were not.

* `times-step-back-after-key-frames.mp4`: both players show every frame one frame after the
  frame before, as the decoder places them.
* `times-repeat-at-a-key-frame.mp4` and `times-flash-before-a-repeat.mp4`: ffplay shows the
  repeated frame one frame on, as the decoder places it. mpv gives it the repeated time and logs
  `Invalid video timestamp: 0.320000 -> 0.320000`.
* `times-near-repeat-before-a-key-frame.mp4`: both players show frame 7 at 0.28 s and frame 8 one
  tick later, then frame 9 at 0.36 s. The decoder refuses frame 8.
* `times-one-tick-apart-at-a-join.mp4`: both players show the frame before for one tick, as the
  decoder does.
* `times-gap-at-a-join.mp4`: both players hold the frame before the gap until the next frame, as
  the decoder does.

The fixtures, all 25 frames per second in a time base of 1/90,000 s except the Matroska one. The
first four come from one source whose times rise by one frame everywhere:

* `times-step-back-after-key-frames.mp4`: the shape of issue 63 at two key frames. Placed.
* `times-repeat-at-a-key-frame.mp4`: a key frame with the time of the frame before. Its
  best-effort timestamp is one frame on. Placed.
* `times-near-repeat-before-a-key-frame.mp4`: after a step back at the second packet, frame 8
  repeats the time of frame 7, and the key frame after it repeats the decoding time before it,
  which the ffmpeg program moves on by one tick. FFmpeg's best-effort timestamp of frame 8 is
  then one tick after frame 7. Refused.
* `times-flash-before-a-repeat.mp4`: the repeat of `times-repeat-at-a-key-frame.mp4` in pictures
  that FFmpeg's `geq` filter makes black or white by frame number. Frame 8 is black between
  white frames. Placed, and it fails ITU-R BT.1702-3 with 7 transitions in one second.
* `times-out-of-order.mp4`: two frames nothing depends on swap their times. The second is
  placed, and the frame after it carries the placed time again. Refused.
* `times-step-back-at-a-join.mkv`: from frame 9 on every time is one frame early, as when two
  segments that overlap by one frame are joined. Matroska stores no decoding times. Refused.
* `times-one-tick-apart-at-a-join.mp4`: two segments made on their own that overlap by one
  frame, joined byte for byte and written to MP4 by the ffmpeg program, which moves the repeated
  time on by one tick. Kept as stored. Joined as a transport stream without that step, the same
  segments are refused before their times count: the second segment's continuity counters
  start again, and FFmpeg marks the packet as corrupt
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* `times-gap-at-a-join.mp4`: three HLS segments of one stream written by the ffmpeg program,
  joined without the middle one. Kept as stored, with a gap of 10 frame durations.

Look at this again when FFmpeg's pinned version changes, and if a file with this shape whose
best-effort timestamps do not fall on the grid turns up.
