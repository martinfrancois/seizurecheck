---
status: accepted
date: 2026-11-16
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Frame slots that hold no frame are named in the report

Narrowed by [ADR 0208](0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md): for an
H.264, HEVC or MPEG-4 Part 2 elementary stream whose headers state a frame rate, the grid is that
rate instead of `r_frame_rate`.

Narrowed by [ADR 0308](0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md): the
first frame of each edit of an MP4 edit list, and the frame after one that an edit shows in part,
start the grid again, so the step to it is no empty slot.

## Context and Problem Statement

A stream that lost a frame no other frame depends on decodes without an error, and seizurecheck
analyses the frames it has ([issue 12](https://github.com/martinfrancois/seizurecheck/issues/12)).
A lost frame takes its flash with it, so the side where such a file can be judged wrong is a pass.
Until now only the page of what a pass does not cover told the reader to compare the duration and
the frame count with what they expect.

Where a file has a constant frame rate, a lost frame shows in the times: the step from the frame
before to the frame after is two frame durations. To say so, seizurecheck needs to know that the
rate is constant, and FFmpeg 9.0.2 has no field that says so for any container. It gives two
rates per stream:

* `avg_frame_rate`, the frame count over the duration, which `VideoInfo::frame_rate` uses. A
  missing frame moves it: an MP4 file of 25 frames per second without one frame gives 49/2.
* `r_frame_rate`, "the lowest framerate with which all timestamps can be represented accurately",
  taken from what the container or the codec states, or guessed from the first timestamps. A
  missing frame leaves it at 25. Frames at 24 and at 30 frames per second in one file give 120.

A trial wrote one file of 25 frames per second in MP4, Matroska, MPEG-TS, AVI, FLV, NUT, MOV and
WebM with FFmpeg's `select` filter, with and without frame 10. Every file without frame 10 shows a
step of two frame durations and every other step of one, and the files with every frame show only
steps of one. Variable rates gave other steps: 33 and 34 ms with 41 and 42 ms in a mix of 30 and 24
frames per second (`r_frame_rate` 120), steps 7 and 14 ms off the grid of 25 in files whose times
were moved, and steps of one, two and three frame durations at 30 frames per second in a file that
holds a frame for several durations, as a screen recording that leaves out repeated frames does.
Of 10 clips of real footage in MP4, MOV, Matroska, WebM and MPEG program streams, read through
seizurecheck's decoder, `sintel-cave-dark.mkv` steps once by two frame durations at 24 frames per
second, and `Lightningblackout1.webm` once by two at 57/4; the other 8 step by one only.

Should seizurecheck name such slots, and how does it tell a constant rate from a variable one without
a field that says which it is?

## Decision Drivers

* A pass must not be read as covering frames the file lacks.
* A note that comes up on files that lack no frame teaches readers to skip it.
* The verdicts rest on the frames the file has; a guess about a frame it lacks is no measurement.
* Times are compared exactly, as everywhere in the decoder
  ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)).

## Considered Options

* Name the empty slots of the grid of `r_frame_rate` when the frames sit on that grid
* Name steps longer than one frame duration of `avg_frame_rate`
* Read a stated constant rate from each container
* Refuse the file, or fail it, when a slot is empty

## Decision Outcome

Chosen option: "Name the empty slots of the grid of `r_frame_rate` when the frames sit on that
grid", because it finds the lost frame in every container of the trial, gives no note on any of the
variable rates tried, and leaves the verdicts on the frames the file has.

* The decoder takes the grid of the stream's `r_frame_rate`. Each step from one yielded frame to
  the next is rounded to the nearest whole number of frame durations of that grid. A step is on the
  grid when it differs from that number by less than one tick of the stream, the rounding a stored
  time can carry; the comparison is exact.
* The slots are named only when every step is on the grid, at least one step spans two frame
  durations or more, and more than half of the steps are exactly one. A file whose frames step by
  two durations or more as often as by one has another rate than the one FFmpeg gives, and a step
  off the grid shows a variable rate.
* `Notes::empty_frame_slots` gives the count, the rate, and where the first and the last empty
  slot start. Animated images are left out: each of their frames states how long it lasts.
* The JSON report gives them in `video.empty_frame_slots`, null when there are none, so the
  schema goes from 2.5 to 2.6
  ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)). The summary
  and the HTML report say: "The frames sit on the grid of 25 frames per second, and one slot of that
  grid holds no frame, at 0:00.20. Each such slot lost its frame, or shows the frame before it for
  longer. A file can lose a frame and still decode without an error, and a lost frame can be one
  that flashes, so a pass says nothing about these slots." The sentence comes with every verdict:
  it matters on a pass, and a fail can hold passing rule sets.
* With a time range, the note covers the frames the run read, as the other notes of the decoder
  do: the margins before and after the range, and the step to the frame after the last one the
  analysis took. The note gives the time of each slot it names, so a slot outside the range reads
  as such.
* No verdict, interpretation or analysis version changes.

### Consequences

* Good, because a pass on a file of a constant rate that lost frames inside it now says so.
* Good, because the variable rates of the trial and 8 of the 10 clips of real footage get no note.
* Bad, because a file whose encoder leaves out repeated frames on a constant grid gets the note
  too: the times do not tell an empty slot from a frame held longer. The sentence names both
  causes.
* Bad, because a frame lost from a variable rate, or at either end of the file, still goes
  unnamed. The page of what a pass does not cover keeps that row.
* Neutral, because a file whose times FFmpeg's `r_frame_rate` misreads gets no note rather than a
  wrong one: its steps are then off the grid, or as often long as single.

### Confirmation

`crates/seizurecheck-decode/src/frame_slots.rs` holds unit tests of the grid: a step rounded to a
tick, a step off the grid, a rate whose single steps are not the most, and a clock finer than the
stream's ticks. `crates/seizurecheck-decode/tests/decode/frame_slots.rs` reads the fixture
`h264-missing-frame.mkv`, checks that `h264-vfr.mkv` and a fixture of variable frame times get no
note, and fails when any other fixture than the three that lack a frame gets one.
`a_frame_missing_from_a_constant_rate_is_named_and_the_verdict_stands` in
`crates/seizurecheck-cli/tests/cli.rs` checks the sentence and the JSON field, and the report crate's
tests check the field, the schema and the HTML note.

## Pros and Cons of the Options

### Name the empty slots of the grid of `r_frame_rate` when the frames sit on that grid

The decoder rounds each step between two frames to whole frame durations of `r_frame_rate`, and
names the empty slots when every step is on that grid and most are one frame duration.

* Good, because `r_frame_rate` stays nominal where a missing frame moves `avg_frame_rate`.
* Good, because the grid and the share of single steps keep the note off the variable rates tried.
* Bad, because a held frame on a constant grid looks like a lost one.

### Name steps longer than one frame duration of `avg_frame_rate`

The decoder names each step between two frames that is longer than one frame duration of the
rate `VideoInfo` gives.

* Good, because `VideoInfo` has the rate already.
* Bad, because a missing frame moves the rate it is measured against: 49/2 for the MP4 file of the
  trial.
* Bad, because every step of a variable rate that is longer than the average would get a note.

### Read a stated constant rate from each container

Matroska's `DefaultDuration`, an MP4 `stts` box with one entry, or the frame rate of an MPEG
sequence header would each say the rate is meant to be constant.

* Good, because the file would state it.
* Bad, because FFmpeg hands none of these on as a flag, so seizurecheck would read each container a
  second time, as it reads the delays of an APNG
  ([ADR 0170](0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md)).
* Bad, because a stated rate is no proof: an MP4 with one `stts` entry has no empty slot by
  construction, and an MPEG-TS file states no frame duration at all.

### Refuse the file, or fail it, when a slot is empty

The decoder would end with an error, or the analysis would count the empty slot as a failure.

* Good, because no pass would rest on a file that lacks frames.
* Bad, because a held frame would make a sound file unusable.
* Bad, because a fail would claim a flash seizurecheck never saw.

## More Information

The trial files and the scripts that made them were scratch files and are not in the repository.
`times-gap-at-a-join.mp4` and `cut-at-both-ends.ts` among the decoder's fixtures lack frames inside
them too: the first joins two HLS segments without the one between them, and the second holds no
packet for one frame. Both get the note.
