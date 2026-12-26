---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The red check leaves out a proof that can spare little

## Context and Problem Statement

[ADR 0403](0403-lazy-red-share-certification-for-whole-frame-cohorts.md) puts off the exact red
count of Ofcom and ISO 9241-391. Cheap checks clear nearly every frame. A frame they can't clear
goes to a quick proof (Level 1). What the proof leaves open goes to a longer one, which can settle a
single frame from memory (Level 1.5,
[ADR 0650](0650-the-red-check-looks-back-a-limited-way.md)). The rest goes to the exact measurement
(Level 2), which follows every pixel from the first frame on.

The quick proof was meant to be the cheap step. On strong red flashing it is not: at 1920 by 1080
it took 0.3 to 1.4 s of processor time for a frame, and the exact measurement 0.03 to 0.13 s. On a
picture that flickers red it clears nothing, so the exact measurement follows anyway. How does the
red check avoid a proof that costs more than what it can spare
([issue 1071](https://github.com/martinfrancois/seizurecheck/issues/1071))?

## Decision Drivers

* The verdicts and reports stay the same.
* A video without strong red flashing takes no more time than before.
* The proof stays where it can spare much, above all late in a long film.

## Considered Options

* Leave the proof out where it reads at least a quarter as many frames as the exact measurement
* Leave it out up to a much smaller share, such as a twentieth
* Measure red at once in every video
* Keep the proof everywhere

## Decision Outcome

Chosen option: "Leave the proof out where it reads at least a quarter as many frames as the exact
measurement", because it makes red flicker early in a video or all through it much cheaper, and
keeps the proof wherever it can spare a long reading.

Compared are the frames that the proof would read with those that the exact measurement would read
in addition. That one reads every frame up to the last one in question. The frames that it has to
read anyway, for an earlier frame, don't count.

The proof also stays where all its frames are in memory, while the exact measurement would have to
read the file and nothing else needs that yet. There the proof can spare a whole reading.

**After an exact measurement in memory.** It now also starts for frames that the proof would have
cleared. Once the frame it would need next has left memory, it can't go on. Then it gives back what it
kept for each pixel, which it held until the end of the video before. Its results stay, also for a later
proof that has to read the file: once that has cleared the rest, nothing more is read. Before, the exact
measurement then started again at the first frame.
Later proofs run on the thread that analyses the frames, as they did before after such a measurement.
In the background they wouldn't hold it up, but their queue holds frames, and a clip drawn for this then
needed 8 to 9% more memory.

**Why a quarter.** On seven clips with strong red flicker, a frame of the proof cost 3.5 to 16 times as
much as a frame of the exact measurement, and on six of them at least 6 times. So with four frames of the
exact measurement for each one of the proof, the exact measurement still costs less on those six. The
seventh flickers in every frame, and there both would read the same frames. Where the
proof clears the red, a frame of it is cheaper and can cost less than a frame of the exact measurement.
There the rule can lose time. It is taken all the same, because it loses much less there than it gains on
strong red flicker, which seizurecheck looks for.

**What a wrong limit costs** is only time and memory. The exact measurement is the step that decides every
frame the proof can't clear, so leaving the proof out can't change a result.

### Consequences

* Good, because one second of red flicker at the start of 30 seconds of film takes half the processor time
  on 4 threads and 30% less on 24. Three drawn clips that flicker red all through take 25 to 51% less on 4
  threads and 27 to 49% less on 24. The elapsed time falls by nearly as much.
* Good, because the small parallel pass of
  [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) gains as much.
* Bad, because at 30 frames per second the drawn clips still take 2.1 to 2.5 times the processor time of the
  single pass. [Issue 1084](https://github.com/martinfrancois/seizurecheck/issues/1084) and
  [issue 1106](https://github.com/martinfrancois/seizurecheck/issues/1106) are about another cause.
* Neutral, because red flicker near the end of a video costs what it did. There the exact
  measurement reads all frames from the first one on, which
  [issue 1104](https://github.com/martinfrancois/seizurecheck/issues/1104) is about.
* Good, because after red flicker at the start of a video, at least 28 bytes per pixel are given back
  soon after it.
* Bad, because later proofs hold up the analysis also after red at the start that the proof would have
  cleared. Before, only red that it couldn't clear had that effect.
* Bad, because a video whose frames the proof would have cleared is now measured exactly up to the
  last of them. Where the frames have to come from the file, that reads up to four times as many of
  them as the proof. On clips drawn for that, processor time went from 15% less on 4 threads to 12% more on
  24, where the elapsed time grew by 11% and the instructions by 20%.
* Bad, because the exact measurement then needs its memory for each pixel. Three of the same clips needed
  2.2 to 2.4% more in all with 24 threads.

### Confirmation

In `crates/seizurecheck-core/src/analysis/lazy_red_share.rs`,
`red_flicker_is_measured_without_the_proof_where_that_reads_as_many_frames` and
`red_flicker_late_in_a_video_is_proved_first` check on which side of the limit a clip falls, and
compare each result with the plain analysis.
`the_proof_is_left_out_from_a_quarter_of_the_exact_frames_on` checks the limit itself.
`red_after_an_early_flicker_is_proved_in_memory` checks that no frame is read from the file again where
memory is enough, and that the memory is given back.
`a_later_proof_from_the_file_does_not_read_the_start_twice` checks that the results of the measurement in
memory last until the end of a replay.

## Pros and Cons of the Options

### Leave the proof out where it reads at least a quarter as many frames as the exact measurement

Go to the exact measurement at once where that reads at most four frames for each one of the proof.

* Good, because the rule compares two numbers that are known before either step starts.
* Bad, because it takes the cost of a frame as fixed, although it depends on the picture.

### Leave it out up to a much smaller share, such as a twentieth

Go to the exact measurement at once also where that reads up to 20 frames for each one of the proof.

* Good, because it would also cover red flicker at the end of a clip of 30 seconds.
* Bad, because where the proof clears the frames, the exact measurement could cost 20 times as much as the
  proof or more. Even at the cost of a frame on strong red flicker it could be nearly six times on one of the
  seven clips.
* Bad, because it would not reach the end of a whole film, where the share is far smaller still.

### Measure red at once in every video

Follow the red of every pixel in the first pass, without cheap checks or a proof.

* Good, because there is no proof, and no second reading for red.
* Bad, because it costs about a tenth more on film without red flashing, which is nearly every video.

### Keep the proof everywhere

Run the quick proof for every frame that the cheap checks can't clear, as before.

* Good, because nothing changes.
* Bad, because the strong flashing that seizurecheck looks for is where it is slowest.

## More Information

[Performance measurements](../performance.md#red-flicker-without-the-needless-proof) has the
measurements.
