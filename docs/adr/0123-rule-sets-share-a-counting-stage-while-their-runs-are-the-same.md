---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Rule sets share a counting stage while their runs are the same

## Context and Problem Statement

Rule sets with equal detection, transition limit, ring size, merge interval and admission rule
share one counting stage ([ADR 0065](0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md)).
Two pairs counted apart although their runs are the same for much or all of a video:

* ISO 9241-391 merges fast flashes within 1/65 s and otherwise counts like ITU-R and Ofcom. A run
  can only merge into a run of a frame inside that interval, so in a video below 65 frames per
  second with steady timing no run ever merges. ISO still kept its own rings, 29 bytes per pixel
  for luminance and as many for red, and wrote every run twice.
* On PQ and HLG content NHK/JBA finds the transitions of ITU-R, with the same transition limit.
  Its relaxed tier asks about ten transitions, so it kept rings of eleven places of its own next
  to the seven of ITU-R.

[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) asks for 2160p within 2 GB, and the counting stages are most of the memory and most of
the time on flashing content. Which counting stages can serve more than one rule set without
changing a result?

## Decision Drivers

* No verdict, failure or interpretation may change.
* Memory per pixel at 2160p.
* The time spent writing runs, which is most of the time on flashing content.
* Code that decides a verdict must be easy to check by reading.

## Considered Options

* A stand-in stage until a run can merge, and one ring for the highest limit
* Keep one counting stage per distinct parameter set
* Count every rule set in one stage and undo merges per rule set

## Decision Outcome

Chosen option: "A stand-in stage until a run can merge, and one ring for the highest limit",
because both parts follow from what a ring holds and change no result, as the digests show.

* A counting stage with a merge interval and an admission rule that decides a frame as it arrives
  has a stand-in when a stage exists that is the same without a merge interval. While no earlier
  frame is within the merge interval of the newest frame, no run can merge, so the two stages
  record the same runs. The stand-in counts for both. At the first frame that has an earlier frame
  within the merge interval, the stage copies the rings and the admission state of its stand-in,
  which has counted every frame before, and counts on its own from that frame on. It does not go
  back.
* Stages that differ only in their highest limit share one ring with the places of the highest.
  The first places of a larger ring hold the same runs as a smaller ring, because a new run moves
  every place on by one and a merge drops a run among the first two places. The place each limit
  reads and the newest frame that reached it are the same. Only a relaxed tier reads the places
  past its limit, through `flashing_since`, and only the rule set of that tier asks about its own
  higher limit.
* The Trace Center 2024 proposal keeps its own stage: its synchrony gate holds frames back, so no
  other stage has counted the frames before the one at which a run first can merge.

### Consequences

* Good, because sRGB content under all six rule sets at 30 frames per second counts luminance in
  six stages instead of eight and red in nine instead of ten, and ITU-R, Ofcom and NHK/JBA share
  one ring under each reading on PQ and HLG content once a pixel went above 200 cd/m2.
* Good, because a stage still counts on its own as soon as its results could differ, so a video
  at 144 frames per second or one whose frames come closer together in places gets the results it
  got before.
* Bad, because the number of counting stages now depends on the timing of the frames, and a
  stage that parts from its stand-in late copies all its rings at once, which briefly holds them
  twice.
* Neutral, because the shared ring of ITU-R and NHK/JBA on PQ and HLG content has eleven places,
  so ITU-R writes four more places per new run there than alone.

### Confirmation

`crates/seizurecheck-core/tests/flash/analyzer.rs` has
`iso_counts_apart_from_the_first_frame_that_comes_within_its_merge_interval` and
`iso_finds_what_it_finds_alone_also_when_it_starts_to_count_apart_late`, and
`tests/flash/nhk_jba/hdr.rs` has
`on_hdr_content_the_rule_set_detects_and_counts_transitions_together_with_itu_r`.
`tests/flash/generated_digest.rs` pins the results of all six rule sets at 30, 144 and changing
frame rates, and on sRGB, SDR video, PQ and HLG content, and `tests/flash/result_digest.rs` pins
them on Trace's test media.

## Pros and Cons of the Options

### A stand-in stage until a run can merge, and one ring for the highest limit

The two sharing rules above, set up once all stages exist so that the order of the rule sets
doesn't matter.

* Good, because the shared stages save memory and time on the content most videos are.
* Bad, because a reader has to know when a stage counts through its stand-in.

### Keep one counting stage per distinct parameter set

The rule of ADR 0065 as it was.

* Good, because the number of stages is fixed when the analysis starts.
* Bad, because ISO's rings cost memory and time and never hold anything other than ITU-R's below
  65 frames per second.

### Count every rule set in one stage and undo merges per rule set

One ring per pixel for all rule sets, with a record of which runs merged under which rule.

* Good, because it would share at every frame rate.
* Bad, because a merge changes which runs the ring holds, so the record would have to carry a
  second ring's worth of runs, and the code that decides a verdict would be much harder to check.

## More Information

[docs/performance.md](../performance.md) holds the measurements before and after, taken with the
`analysis_speed` example.
