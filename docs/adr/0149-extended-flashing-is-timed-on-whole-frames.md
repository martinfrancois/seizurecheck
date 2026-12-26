---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Extended flashing is timed on whole frames

Narrowed by [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md):
the margin before a time range gets a second counting window for the warning's span. Narrowed by
[ADR 0214](0214-the-last-frame-lasts-as-long-as-the-file-says.md): the last frame lasts until the
end the file states, or after a time range until the end of the margin after it.

Narrowed by
[ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): the
three rule sets that give this warning now read a time range from the start of the file, so the
margin of five seconds below no longer decides what is read.

## Context and Problem Statement

[ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md) set the
level of the extended-flashing warning: `W >= 4` for at least 80% of the time of any five-second
span. It left the timing to the code. How long does a frame near the limit count, which spans are
judged, what does a video shorter than five seconds get, how do the warnings of overlapping spans
come out, and what does a time range read for them?

## Decision Drivers

* The count of a frame must not depend on where a span happens to start.
* A warning must never change a verdict ([ADR 0035](0035-extended-flashing-is-a-warning.md)).
* A time range must judge every span that ends inside it
  ([ADR 0153](0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md)).

## Considered Options

* Whole frames over five seconds of video
* Counting frames instead of time

## Decision Outcome

Chosen option: "Whole frames over five seconds of video", because it times the warning from the
timestamps, as every other limit is timed.

* A frame lasts until the next frame begins. The last frame lasts as long as the time between
  the last two, as the pattern check reads it.
* A span is the five seconds that end where a frame begins, or where the last frame ends. It holds
  the frames that lie wholly inside it, and it warns when the frames near the limit among them
  last 4 s or more.
* A video shorter than five seconds draws no warning: it has no five-second span.
* The warning runs from the first frame near the limit of the first span that warns to the last
  frame near the limit of the last one. Spans whose frames near the limit overlap or touch make
  one warning. Its area is the largest flash area of those frames, as a share of the region of
  the area limit.
* Under a time range the margin before is at least the five seconds of the span, plus the
  counting window and the intervals each frame of the span looked back over. A span is judged
  when its last frame lies in the range, and the warning holds the frames of the range only.

The reference set shows no change: no Trace video and no generated video draws the warning, so
the result digests and the analysis versions stay as they were
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)).

### Consequences

* Good, because a change of frame rate moves the warning by at most a frame.
* Good, because a time range warns of flashing near the limit that began before it.
* Bad, because a short clip with flashing near the limit all through gets no warning.
* Bad, because a time range under ITU-R BT.1702-3, Ofcom or ISO 9241-391 now reads about six
  seconds before it instead of about one.
* Bad, because a range that ends inside flashing near the limit can miss a warning that the whole
  file draws on the range's frames, when the span that warns ends after the range. The range note
  of every output says that the whole file can give another result in the range.

### Confirmation

Generated tests in `crates/seizurecheck-core/tests/flash/extended.rs` sit on both sides of 4 s near
the limit, of the five seconds of video, of the four runs and of the area limit, and check a
warning's span and area, spans more than five seconds apart and two separate warnings. Tests in
`crates/seizurecheck-core/tests/flash/time_range.rs` check the margins and a range that starts inside
the flashing and one after it. The digests in `crates/seizurecheck-core/tests/flash/result_digest.rs`
and `crates/seizurecheck-core/tests/flash/generated_digest.rs` are the same as before this change.

## Pros and Cons of the Options

### Whole frames over five seconds of video

Each frame near the limit counts for as long as it is shown, within spans of five seconds of
video, as the decision outcome lists.

* Good, because the time comes from the timestamps.
* Bad, because the length of the last frame is a guess.

### Counting frames instead of time

The span is the last `5 * fps` frames, and the warning needs `4 * fps` of them.

* Good, because it needs no timestamps.
* Bad, because the frame rate of a variable-rate file is not one number.
