---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pixel's last direction expires after the counting window

Narrowed by
[ADR 0173](0173-a-scene-change-failure-in-a-time-range-takes-its-area-from-its-frames-before-the-range-too.md):
a failure for scene changes that reaches into a time range takes its area from
its frames in the margin before the range too.

Narrowed by [ADR 0449](0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md): the pacing allowances of
ITU-R and Ofcom follow from the count only when the rises and the falls are both paced, and a
failure says when it rests on reading the allowance for either direction.

Narrowed by [ADR 0235](0235-wcag-luminance-transitions-follow-adjacent-extrema.md) and
[ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md):
every rule set but the Trace Center 2024 proposal now reads a time range from the start of the file,
because a turning point can lie any time before the range. The margins before a range below hold
only when the proposal is checked alone.

Narrowed by [ADR 0269](0269-retain-observed-turns-only-while-their-support-corresponds.md) and
[ADR 0274](0274-read-motion-evidence-in-its-observation-frame.md): a pattern rule needs its time on
screen plus one second before a range, not 0.5 s, because a turn of a pattern's motion can count for
up to one second after the frame that shows it. Under the notes above, every rule set with a pattern
rule reads from the start of the file, so this margin no longer decides where a check starts.

## Context and Problem Statement

[ADR 0044](0044-count-runs-of-transitions-in-a-half-open-second.md) counts runs: consecutive
transitions of a pixel in the same direction count once, at the first of them. To tell whether a
transition continues a run, the analysis kept the direction of each pixel's last transition, and
it kept it without a time limit. A pixel that rose at 1 s and then held its level did not count a
rise at 9 s, because that rise continued a run that began eight seconds earlier. The same rise
counted on a pixel that had never changed.

So a count at a frame depended on every frame before it.
[Issue 66](https://github.com/martinfrancois/seizurecheck/issues/66) shows what follows. A check of a
time range starts without a direction
([ADR 0153](0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md)), so it counted a run
where the check of the whole file continued one. On the real footage of
[Real footage](../reference-set/real-footage.md), 16 of 23 time ranges reported more than the
whole file did in the same span: a larger area, a failure one frame longer, or one more failure.

For how long does the direction of a pixel's last transition decide whether the next transition
starts a run?

## Decision Drivers

* An interpretation is decided by the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md).
* What ADR 0044 reproduces stays: Trace's lists, with 137 of 138 broadcast, 48 of 52 WCAG and 172
  of 176 Trace expectations met.
* A count depends on a bounded stretch of video, so that a time range can report the flash
  failures of the whole file.
* A limit has a source. A number picked for this purpose alone has none.

## Considered Options

* Keep the direction without a time limit
* Expire the direction once the pixel's last transition has left the counting window
* Expire the direction once the date of the pixel's newest run has left the counting window
* Count each counting window from its own transitions alone

## Decision Outcome

Chosen option: "Expire the direction once the pixel's last transition has left the counting window", because
step 2 of the four-step procedure picks it: no text gives a limit, the limit changes no verdict on
the reference set, and of two values that change none the stricter one wins.

The rule:

* A transition at time `t` continues the run before it only when the pixel's last transition has
  the same direction and lies in `(t - 1 s, t]`, the counting window that ends at the new
  transition. Times are compared exactly, as the count compares them. Every other transition
  starts a run, dated at itself.
* A last transition exactly one second older has left that window, so the new transition starts
  a run. One frame less than a second older, it continues the run.
* The limit is the counting window of the rule sets, `COUNTING_WINDOW`, and has no number of its
  own.
* It holds wherever runs are counted: for luminance and red transitions under every rule set, for
  the relaxed tier of the NHK/JBA guideline, and for the scene changes of its rule 2.
* The Trace Center proposal counts a frame once the frames 20 ms after it are known. The window
  is still the one that ends at the counted frame.

How the procedure decided it:

* Step 1. No text gives a time limit. The Trace proposal words its provision per span: no
  "one-second span" may hold more than 6 transitions that "alternate in direction". Read inside
  the span, a rise long before the span is no reason to leave out the span's first rise. The
  other texts count flashes within any one-second period and define a flash as a pair of opposing
  changes. Trace's lists need runs dated by their first member (ADR 0044), so a direction is
  carried across the start of a window. Neither the texts nor the lists say how far.
* Step 2. With the limit at the counting window, every test of Trace's sets keeps its result, the
  digest of the results on Trace's media does not move, the rebuilds of documented broadcasts
  keep their results, and no verdict on the real footage changes. The numbers are under More
  Information. "If none changes, take the stricter value": every transition that started a run
  without the limit still starts one with it, and a transition after a pause of a second or more
  now starts one too, so the limit is the stricter value.
* The value. A shorter limit would count two changes in the same direction inside one counted
  second as two runs, against alternation inside the span and against ADR 0044. A longer one has
  no source.

This record replaces ADR 0044 and ADR 0153. What they decided stays, apart from the direction and
the margin before a range:

* A run counts once and is dated by the frame where the critical difference was first reached. A
  pixel exceeds the limit at time `t` when more than 6 runs are dated in `(t - 1 s, t]`. Seven
  runs spanning exactly one second pass. The pacing allowances of ITU-R and Ofcom follow from the
  count and have no test of their own, and Ofcom's 9 frames are read as 360 ms. The deciding steps
  were step 1b for alternation, the date of a run and the half-open second, and step 1a for
  Ofcom's 9 frames.
* An analysis of a time range gives exactly the result an analysis of a video gives when that
  video holds only the frames the range read, from the frame on screen when the margin before
  begins to the end of the margin after the range, with its frames and times counted in the whole
  file. A range holds the frames whose time is at least `from` and at most `to`. A range without
  `to` runs to the end of the file, a range that ends where it starts or before is refused, and a
  range in which no frame starts has no verdict.
* Only frames in the range are reported. A failure or a warning that starts in the margin before
  is reported from the range's first frame, one that goes on after the range ends at its last
  frame, and its area, bounds and counts are taken over the frames in the range. The same holds
  for a pattern failure or warning. The analysis decides whether a span of pattern frames raises
  a warning over all the frames read.
* The margin after is the largest synchrony interval: 20 ms with the Trace proposal, else none.
  For a rule set with a pattern rule the margin before is at least the time on screen plus the
  0.5 s window of the pattern's motion.

The margin before a range changes. Whether a transition starts a run now depends on the second
before it, so what a counted frame looks back over holds two counting windows: one for the runs
the frame counts, and one more for the last transition each of those runs began against. The
intervals that the transitions at the start looked back over come on top, as before: the
lookback, the merge interval and the synchrony interval. A rule set with a relaxed tier adds the
longest the tier allows flashing and one more counting window, and a rule set that warns of
extended flashing adds the five seconds of the warning's span
([ADR 0149](0149-extended-flashing-is-timed-on-whole-frames.md)), each to what a counted frame
looks back over. That gives 2.066 s for WCAG 2.3.1, 2.101 s for the Trace proposal, 5.066 s for
NHK/JBA, 7.066 s for ITU-R BT.1702-3 and Ofcom, and 7.066 s plus 1/65 s, about 7.081 s, for
ISO 9241-391 and for all six together. `Margins::for_rule_sets` in
`crates/seizurecheck-core/src/time_range.rs` computes it. Of ADR 0149 this changes only the margin
for the warning's span, which gets the second counting window like every counted frame; how the
warning is timed stays as that record decided.

With that margin a range reports the flash failures the whole file has on the range's frames. A
count at a frame needs the runs dated in the second before it. Whether a transition in that second
starts a run needs the pixel's transitions in the second before the transition. Each transition
needs the frames of its lookback, a merge the runs of the merge interval, and the gate the frames
of the synchrony interval. The margin covers all of it, so the range's count is the whole
file's. What can still differ between a range and the whole file:

* A failure that crosses an edge of the range is cut there, and its area, bounds and counts are
  taken over the frames in the range. A failure for the duration of the relaxed tier names the
  range's first frame as the start of the flashing when it began before the range.
* A use of the relaxed tier that is still going on at the end of the range draws its warning in
  the range, where the whole file can break a limit of the tier later in the same use.
* A warning of extended flashing whose five-second span ends after the range is missing from the
  range, as ADR 0149 records.
* A pattern that appears less than 0.5 s before the end of the frames read draws a short-pattern
  warning in the range, where the whole file, which shows it for longer, fails it after the
  range. An uncounted pattern that appears there draws no warning in the range, where the whole
  file warns once it has lasted 0.5 s.
* The interpretations a rule set lists come from every frame the analysis read, the margins
  included.

The limit does not make the count the reading that knows only the span. Rises at 0 s and 0.8 s
followed by six alternating transitions up to 1.4 s give six runs in `(0.5 s, 1.5 s]`, because the
rise at 0.8 s continues the run of the rise at 0 s. A count that knows only the span gives seven.
Dating a run by its first member is what Trace's lists need, so that stays.

Every rule set's results can change, so each analysis version goes up
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): ITU-R BT.1702-3, Ofcom and
ISO 9241-391 to 5, WCAG 2.3.1, the Trace proposal and NHK/JBA to 3.

### Consequences

* Good, because a count at a frame depends on a bounded stretch of video before it: two seconds
  and the intervals above.
* Good, because a time range reports the flash failures of the whole file. On the real footage
  all 23 ranges report every failure and warning of the whole file on their frames with every
  value equal, where 16 of them found more without the limit.
* Good, because a pixel that changed long ago counts like a pixel that never changed.
* Good, because the limit adds at most one run to any counting window of a pixel, the first one:
  a transition it lets start a run has no transition of that pixel in the second before it.
* Bad, because results change though no text asked for it. No verdict of a whole file moved, but
  areas grow, some failures start or end a few frames earlier or later, and five failures are new
  on two files of the footage that flashes. One pinned verdict of a range moves: WCAG 2.3.1 now
  fails `DOD_100849516-720x406-800k.mp4` from 3:04 to 3:11, as the whole file now does at the same
  frames.
* Bad, because the margin before a range is one second longer, so a range analyses one second of
  video more: about 7.081 s before a range checked against all six rule sets, where it read about
  6.081 s.
* Bad, because each counting stage holds 3 bytes per pixel more: the frame of the last transition
  next to its direction, 4 bytes where the direction alone took 1. A stage with a ring of seven
  places holds 32 bytes per pixel in place of 29, and one with eleven places 48 in place of 45.
* Bad, because the count is still not the reading that knows only the span, as above.

### Confirmation

`crates/seizurecheck-core/tests/flash/transitions.rs`:
`a_rise_exactly_one_second_after_the_last_rise_starts_a_run`,
`a_rise_one_frame_less_than_a_second_after_the_last_rise_continues_its_run` and
`rises_less_than_a_second_apart_stay_one_run_however_long_they_go_on`.
`a_scene_change_a_second_after_the_last_one_in_its_direction_counts` in
`crates/seizurecheck-core/tests/flash/nhk_jba/scene_changes.rs` holds the same edge for scene changes.

`crates/seizurecheck-core/tests/flash/time_range.rs`:
`a_rise_long_after_the_last_rise_starts_a_run_in_the_whole_video_as_in_a_range` is the case of
[issue 66](https://github.com/martinfrancois/seizurecheck/issues/66), and `a_range_gets_what_the_whole_video_gets_after_a_change_long_before_it` compares
ranges of that video with the whole video.
`a_rise_long_after_the_last_rise_starts_a_run_on_any_number_of_threads` holds the case on a frame
of three bands of rows
([ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).
`a_range_of_bursts_gets_what_its_frames_get_as_a_video_of_their_own`,
`a_range_of_long_flashing_gets_what_its_frames_get_as_a_video_of_their_own` and
`a_range_of_a_pattern_gets_what_its_frames_get_as_a_video_of_their_own` cut the frames each range
read out as a video of their own and compare the complete results, at seven frame rates from 24 to
120 frames per second, for each rule set alone and all together, and compare each range with the
whole video. `the_margins_come_from_the_rule_sets` pins the margins,
`the_synchrony_gate_reads_past_the_end_of_a_range` the margin after, and
`a_range_skips_the_frames_before_its_margin_and_ends_after_it` the frames read.

What ADR 0044 named still holds: `30fps_alternating_01` agrees in all 16 videos for the five
standards it names, tests hold seven runs spanning 29 and 30 frames at 30 and at 30,000/1,001
frames per second, and
[Analysis model](../architecture/analysis-model.md#pacing-allowances-are-consequences) has the
table of frame rates.

## Pros and Cons of the Options

### Keep the direction without a time limit

A transition in the direction of the pixel's last one continues that run, however long ago the
last one was. This is ADR 0044 as it stood.

* Good, because it needs one byte per pixel and counting stage.
* Bad, because a change minutes earlier decides whether a transition counts, which no text asks
  for.
* Bad, because a time range can't give the whole file's count, whatever its margin.

### Expire the direction once the pixel's last transition has left the counting window

A transition continues a run only when the pixel's last transition has its direction and is less
than one second old.

* Good, because whether a transition starts a run depends on the second before it and on nothing
  older.
* Good, because the measurement changes no verdict and no result on Trace's media.
* Good, because the value is the rule sets' own counting window.
* Bad, because it costs 3 bytes per pixel and counting stage.

### Expire the direction once the date of the pixel's newest run has left the counting window

A transition continues the pixel's newest run only when that run is dated less than one second
ago. The date of the newest run is already kept, so this needs no new state. It was not run over
the reference set: the reasons against it below hold whatever it would find there.

* Good, because it costs no memory.
* Bad, because the dependence on old frames stays. Rises at 0 s, 0.9 s, 1.8 s and 2.7 s give runs
  dated 0 s and 1.8 s when the analysis starts at the first of them, and runs dated 0.9 s and
  2.7 s when it starts at 0.5 s, and so on for as long as the rises go on. No margin makes a range
  agree with the whole file.
* Bad, because it splits a chain of changes in one direction that are each less than a second
  apart, which the chosen option keeps as one run.

### Count each counting window from its own transitions alone

A window counts the alternations among the transitions inside it and knows nothing older. That is
the option "Count alternating runs, each for as long as any of its members is in the window" of
ADR 0044, since a run then counts while any member is inside the window.

* Good, because it is the plainest reading of a provision worded per span.
* Bad, because Trace expects `30fps_alternating_01/f001c037` to pass, whose runs' first members
  span 30 frames and whose other members span 29. ADR 0044 measured this option at 126 of 138
  broadcast expectations.

## More Information

Measured on 15 November 2026 in the project's container on an x86-64 Linux machine with 24 cores
that ran other work at the time, on `main` at 8980434 and on the branch of this change on top of
it. The first measurement, which led to the decision, used a switch in a throwaway build, which no
longer exists, on top of `main` at e7929cb and gave the same results.

Tests. With the limit, the flash test binary passes all 387 tests, among them the agreement with
Trace's lists, which names every expectation the analysis misses, so 137 of 138 broadcast, 48 of 52
WCAG and 172 of 176 Trace expectations are still met, and the digests of the results on Trace's
media and of the generated videos, which keep their values and take the new analysis versions.
The rebuilds of documented broadcasts keep their results: `documented_cases` passes its 13 tests. On `main`,
`a_rise_exactly_one_second_after_the_last_rise_starts_a_run` and
`a_scene_change_a_second_after_the_last_one_in_its_direction_counts` fail, with all rule sets
passing where the limit fails them and no scene change where the limit finds one.

Real footage, whole files. Every file of the list was analysed whole with all six rule sets by
both builds and the reports compared failure by failure. Of 28 files with a verdict, 17 give
identical reports. No verdict moves. The 23 harmless clips fail ITU-R BT.1702-3, Ofcom, ISO
9241-391 and NHK/JBA twice each, WCAG 2.3.1 seven times and the Trace proposal four times, before
and after. No failure disappears or shrinks: of 199 failures, 163 cover more pixels, 46 start earlier,
most by one to three frames and the Trace failure of the stroboscope at 6.1 s by 0.3 s, and 16 end
up to two frames later. Two WCAG failures of Tears of Steel, at 480.33 s and 481.0 s, join
into one. Five failures are new: WCAG at 187.05 to 187.42 s of
`DOD_100849516-720x406-800k.mp4` on 4,975 pixels, the failure that the range 3:04 to 3:11 found
without the limit, and in `tears_of_steel_720p.mov` one frame each under WCAG at 54.62 s and
451.46 s and under Ofcom and ISO 9241-391 at 500.50 s. The largest growth is the Trace failure on
the hologram at 308.42 s of Tears of Steel, from 105,885 to 151,056 pixels, the area its range
found. `Lightningstorm01.webm` at 194.32 s goes from 723,953 to 733,406 pixels under ITU-R
BT.1702-3. The warnings of extended flashing keep their number, with areas at most 0.31% larger, and
some start up to 1.125 s earlier.

Real footage, time ranges. The 23 ranges of the three long files that flash were analysed with
all six rule sets and compared with the whole files of the same build. 163 failures and warnings
of the whole files reach into a range, and all 163 are in the range's report with every value
equal. None crosses an edge of its range. `cargo xtask real-footage --offline --record` and
`--whole-file --record` recorded the pins again: the only verdict that moves is WCAG 2.3.1 on
`DOD_100849516-720x406-800k.mp4` from 3:04 to 3:11, from a pass to a fail.

Memory and time. The speed example at 1920 by 1080, flashing red on sRGB content, peaked at
297 MB before and 310 MB after with ITU-R BT.1702-3, 6 bytes per pixel more for its two counting
stages. With all six rule sets it peaked at 784 and 827 MB, 21 bytes per pixel more, and on SDR
video at 1,027 and 1,084 MB, 27 bytes per pixel more. `cargo xtask benchmark` against the base
passed, with the head between 88% and 124% of the base's time on its ten measurements, on 24
processors that ran other work at the same time. The 124% was all six rule sets on 10-bit PQ
content flashing red. Five more rounds of that one measurement, at load averages of 21 to 27,
took 386.6 to 442.7 ms per frame before and 388.6 to 432.1 ms after, so the fastest times differ
by 1%.

The estimate the flash tests use to limit their memory
([ADR 0118](0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md)) goes
from 60 to 63 bytes per pixel and rule set. It stays above every figure measured: the largest is
the 59 that NHK/JBA adds to the five others, and its counting stage now holds 3 more. Two
analyses of Trace's broadcast videos, 896 MB each by the estimate, still fit together under the
limit of 1.8 GB. An estimate of 66, for two counting stages of a rule set's own, would make them
921 MB each, and they would run one at a time.

Look at this record again when a rule set gains a counting window other than one second, or an
interval that looks back or ahead.
