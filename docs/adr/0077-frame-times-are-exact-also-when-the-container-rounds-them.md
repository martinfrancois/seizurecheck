---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Frame times are exact also when the container rounds them

Narrowed by [ADR 0169](0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md):
it keeps the stored times and the grid described here, and gives a frame whose time does not rise
its decoding time when that is one frame after the frame before. Narrowed by
[ADR 0170](0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md): an animated
PNG whose delays FFmpeg rounds gets a time base that holds every delay, each frame starts at the
sum of the delays before it, and no frame grid moves its times. Narrowed by
[ADR 0203](0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md):
the frames of an MPEG-1 elementary stream take no time from FFmpeg, and each starts one frame
period of the sequence header's rate after the one before.

## Context and Problem Statement

The analysis counts transitions inside one second, measured with the exact integer timestamps of
the frames, and it refuses a timestamp that does not rise. Containers store a timestamp as a
count of ticks. MP4 and MPEG transport streams have ticks fine enough for any frame rate.
Matroska and WebM usually have a tick of one millisecond, which cannot hold a frame time of
1001/30000 s: the stored times are 0, 33, 67, 100 ms. Some frames carry no timestamp at all. A
file with a variable frame rate has times that follow no grid. Which time does each frame get?

## Decision Drivers

* Two files with the same frames at the same rate must give the same times, whatever the
  container.
* A frame that is a millisecond early or late can fall on the other side of a one-second limit.
* A variable frame rate is real information and must survive.
* Nothing may be invented without being counted.

## Considered Options

* Stored times, moved onto the frame grid when the container cannot hold the grid
* Stored times as they are
* Times computed from the frame number and the stated frame rate

## Decision Outcome

Chosen option: "Stored times, moved onto the frame grid when the container cannot hold the grid",
because it repairs the rounding of a coarse time base without touching a file whose times are
exact or really variable.

* The time of a frame is its presentation timestamp. When that is missing, FFmpeg's best-effort
  timestamp is used. When that is missing too, the frame starts where the frame before ended, by
  that frame's duration or else by the stated frame duration, and the first frame starts at 0.
  `Notes::estimated_timestamps` counts the frames that were placed this way, a first frame
  placed at 0 among them. A best-effort timestamp is not counted: FFmpeg takes it from the
  decoding times the file stores, which is all an AVI file has. A frame that cannot be placed
  is an error.
* When the file states a frame rate whose frame duration is not a whole number of stream ticks
  and is at least two ticks long, the frames get a finer time base, in which both a stream tick
  and a frame duration are whole numbers. A stored time that is less than one stream tick away
  from the frame grid, counted from the first frame, moves onto the grid. Any other time stays as
  stored, in the finer time base. Two stored times can lie that close to one grid point, one
  below and one above it, in a file with a variable frame rate. The earlier frame gets the
  grid point and the later one keeps its stored time, so both stay in order. Only a stored time
  that is later than the stored time before it gets this second place.
* In every other case the stream's time base and the stored times are used unchanged.
* A time that is not later than the time before it is an error, and so is one that does not fit
  64 bits. Two frames with the same stored time are therefore an error on the grid too.
* The last frame ends after its stored duration. `VideoFile::end` gives that time, or nothing
  when the file does not state it.

### Consequences

* Good, because a Matroska file with a millisecond time base at 30000/1001 frames per second
  gets the same times as the MP4 file with the same frames.
* Good, because a variable-rate file keeps its times: a frame more than one tick off the grid is
  not moved.
* Bad, because a variable-rate file that states an average frame rate can have single frames
  moved by less than one stream tick when they happen to lie that close to the grid. One tick is
  the precision the container had to begin with.
* Bad, because the time base of the yielded frames can differ from the container's, which a
  report that prints raw timestamps must know. `VideoInfo::time_base` states it.

### Confirmation

`a_millisecond_time_base_at_30000_over_1001_gives_exact_frame_times`,
`the_same_video_in_mp4_has_the_same_times` and `variable_frame_times_are_kept_as_stored` in
`crates/seizurecheck-decode/tests/decode/times.rs`, and the unit tests in `src/timing.rs`, among them
`a_time_exactly_one_stream_tick_off_the_grid_stays_as_stored`,
`the_second_of_two_stored_times_at_one_grid_point_stays_as_stored` and
`a_stored_time_that_does_not_increase_is_still_refused_at_a_taken_grid_point`.

## Pros and Cons of the Options

### Stored times, moved onto the frame grid when the container cannot hold the grid

The decoder keeps what the file says and corrects only what the time base could not express.

* Good, because it needs no knowledge of the container, only the time base and the frame rate.
* Bad, because the rule has two conditions and a limit that need tests at their edges.

### Stored times as they are

Every frame would get its stored time in the stream's time base.

* Good, because nothing is changed.
* Bad, because the frame durations of a 29.97 Hz Matroska file would alternate between 33 and 34
  ms, and a run of frames could be counted in a second it does not belong to.

### Times computed from the frame number and the stated frame rate

Frame n would get n times the frame duration.

* Good, because the times are exact for a constant rate.
* Bad, because it destroys a variable frame rate and trusts a stated rate that is often an
  average.
