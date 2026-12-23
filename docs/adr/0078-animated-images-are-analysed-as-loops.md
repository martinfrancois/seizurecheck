---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Animated images are analysed as loops

Narrowed by [ADR 0205](0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md):
the play count a GIF, an APNG or an animated WebP states is read and named in the report, and the
image is still analysed as a loop.

Narrowed by [ADR 0224](0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md):
a frame delay that Chromium, Firefox and Safari all show for 100 ms is analysed for 100 ms, and a
loop whose tail would take more than 1,000 passes is refused, so the work of a loop has a limit
that no file can raise.

Narrowed by [ADR 0491](0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md):
the report gives the length of the file beside the length of the loop, and the pass a time lies in.

## Context and Problem Statement

A GIF, an APNG, an animated WebP or an AVIF sequence is shown in a loop. The viewer sees the last
frame followed by the first again, and sees a short animated image many times. The analysis counts
transitions inside one second and looks back up to five seconds for extended flashing
([ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)). A
two-frame GIF with a bright and a dark frame of 0.1 s each has one transition when it is decoded
once, and ten per second when it is watched. How many times does the decoder hand out the frames
of an animated image?

## Decision Drivers

* The verdict must match what a viewer of the looping image sees.
* The work must end, also for an image that loops for ever.
* The seam between the last and the first frame must be analysed.
* Every analysis window must be filled at least once with the looping image.

## Considered Options

* Repeat the frames until a fixed time after the end of the first pass
* Decode one pass only
* Follow the number of repetitions the file states
* Repeat a fixed number of times

## Decision Outcome

Chosen option: "Repeat the frames until a fixed time after the end of the first pass", because
after the first pass every further second of a loop looks like some second already seen once the
longest window has been filled, and five seconds fill the longest window the analysis has.

* An animated image is a file in the GIF, APNG or animated WebP container, or an AVIF file whose
  major brand marks a sequence, with at least two frames.
* After the last frame of a pass the decoder opens the file again and continues the timestamps
  where the pass ended. It stops at the first frame that would start at or after the end of the
  first pass plus the loop tail.
* The loop tail is `Options::loop_tail`, 5 s by default. A tail of zero decodes one pass.
* The last frame of a pass must state its duration. Without it the length of the loop is not
  known, and that is an error.
* The repetition count a file states is not read: every animated image is taken to loop for
  ever.
* `Notes::repeated_passes` counts the passes after the first, and `VideoInfo::animated_image`
  says that the rule applied.

### Consequences

* Good, because the two-frame GIF above fails as it should.
* Good, because the seam is analysed like any other pair of frames.
* Bad, because an image that states "play once" is analysed as a loop, which is stricter than
  what a browser shows. A browser that reloads the page plays it again.
* Bad, because a short image is decoded several times: a 0.2 s GIF is decoded 26 times.
* Neutral, because a video file never loops, although a web page can loop a video too.

### Confirmation

`an_animated_gif_repeats_for_five_seconds_after_its_first_pass`, `the_loop_tail_can_be_set`,
`every_kind_of_animated_image_loops` and `a_video_file_and_a_single_picture_do_not_loop` in
`crates/seizurecheck-decode/tests/decode/images.rs`.

## Pros and Cons of the Options

### Repeat the frames until a fixed time after the end of the first pass

The first pass is always whole, and the repetitions fill a tail of fixed length.

* Good, because the amount of extra work has a limit that does not depend on the file.
* Bad, because the tail is a number of this project, not of a standard.

### Decode one pass only

The frames would be handed out once, like a video.

* Good, because it is the least work.
* Bad, because the seam and the repetition, where a short animated image can break a limit,
  would never be analysed.

### Follow the number of repetitions the file states

A file that states three repetitions would be decoded three times, and one that states none or
"for ever" would need a second rule.

* Good, because it matches what a browser plays on one page load.
* Bad, because the most common case, "for ever", still needs the fixed tail, and viewers reload
  and replay images that play once.

### Repeat a fixed number of times

Every animated image would be decoded, say, three times.

* Good, because it is simple.
* Bad, because three passes of a 0.2 s image fill no one-second window, and three passes of a
  60 s image triple the work for nothing.
