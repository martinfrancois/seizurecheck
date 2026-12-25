---
status: accepted
date: 2026-12-08
decision-makers: ["implementing coding agent, on the proposal of [issue 578](https://github.com/martinfrancois/seizurecheck/issues/578), written in an audit martinfrancois asked for"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An interlaced file is measured as frames and as fields

Narrowed by [ADR 0631](0631-the-report-says-one-thing-in-one-way.md): a report measured once has `found_in` with null.

## Context and Problem Statement

[ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) added a field
model, spatial-bob-repeat, behind `--presentation spatial-bob-repeat`. Without the option the
command measured each frame as decoded, both fields woven into one picture, and
[ADR 0159](0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md) named
flashes between the two fields as not checked. A strobe of 24 flashes a second shot on a 1080i25
camera passes ITU-R BT.1702-3 and Ofcom that way and fails them as fields
([issue 439](https://github.com/martinfrancois/seizurecheck/issues/439)). The option had one value,
and nothing in the output led a user to it
([issue 578](https://github.com/martinfrancois/seizurecheck/issues/578)). What should the command
measure for an interlaced file, without an option?

## Decision Drivers

* A missed hazard is the worse error. A pass must not hide what one of the two measurements
  finds.
* The model is an assumption about the player. The report must not claim more, and a file the
  model cannot prove gets no claim that its fields were checked (ADR 0264).
* A progressive file keeps its report byte for byte.
* The stills replay the samples the analysis measured.

## Considered Options

* Measure the frames and the fields, and fail a rule set when either fails
* Measure the fields only
* Keep the option, renamed to `--interlaced both|frames|fields`
* Keep the opt-in

## Decision Outcome

Chosen option: "Measure the frames and the fields, and fail a rule set when either fails",
because each measurement finds failures the other misses, on generated interlaced files and on
the existing flash tests, and it needs no option a user must know about.

* A file with a frame flagged interlaced, or whose stream says it is interlaced, is opened a
  second time with the field model. When the model admits its first picture and that picture
  has two fields, the command analyses the fields as well. Otherwise it measures the frames only,
  as before, and keeps the not-checked note.
* Each rule set gets one result. It fails when either measurement fails. Its failures and
  warnings are those of the frames, then those of the fields, each with `found_in`. The
  transition counts are the higher of the two at each time. An interpretation or evidence note
  both measurements rest on appears once.
* `found_in` is left out of a report measured once, so a progressive file's report keeps every
  byte. The `presentation` object maps each failure found in the fields to its source picture and
  field.
* When the model stops part way through, for example at a picture without a timestamp, the
  failures the fields found before it stay, `presentation.stopped` gives the time and the
  reason, and the note on flashes between the fields stays.
* When the fields would not fit in memory at twice the frame rate, or the model stopped before
  a time range starts, the frames keep their verdict and the summary says the fields were not
  measured and why.
* `--presentation` goes, with no alias
  ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)). The library keeps
  `Presentation` and `PresentedVideo`.

This narrows ADR 0264: the field model runs without an option, next to the frames instead of in
their place. It narrows ADR 0159: a report whose fields were measured to the end does not name
flashes between the two fields as not checked.

### Consequences

* Good, because a generated strobe like the one filmed in issue 439, and the field flash of
  [issue 264](https://github.com/martinfrancois/seizurecheck/issues/264), fail without an option.
* Good, because a failure says which measurement found it, so a reader can weigh a failure found
  only in the fields against the player it will be shown on.
* Bad, because an interlaced file the model admits takes two decoding and analysis passes: 16.1 s
  instead of 4.9 s on a 4 s clip of standard definition (see More Information).
* Bad, because the fields fail some still detail one row high, which the frames pass. On the
  existing flash tests read as interlaced, 21 to 189 analyses per rule set failed in the fields
  only.

### Confirmation

* `an_interlaced_ffv1_tff_avi_fails_a_flash_between_its_fields_without_an_option` and the tests beside
  it for other formats and field orders,
  `each_failure_of_an_interlaced_file_names_the_measurement_that_found_it`,
  `a_progressive_file_is_measured_once_and_names_no_measurement`,
  `the_summary_and_the_reports_name_the_condition_the_field_model_finds_unmet`
  and `fields_measured_up_to_where_the_model_stops_keep_what_they_found` in
  `crates/seizurecheck-cli/tests/cli.rs`.
* `a_rule_set_fails_when_either_measurement_fails_and_each_failure_names_its_measurement` and
  `the_transition_count_of_both_measurements_is_the_higher_one_at_each_time` in
  `crates/seizurecheck-report/tests/presentation.rs`.
* Before measuring the fields only, rerun the comparison under More Information and show that
  no frame failure is lost.

## Pros and Cons of the Options

### Measure the frames and the fields, and fail a rule set when either fails

Two passes over an interlaced file the model admits, one result per rule set.

* Good, because it misses nothing either measurement finds.
* Good, because a progressive file and a file outside the model's domain are measured as before.
* Bad, because it costs a second pass and some failures on still detail one row high.

### Measure the fields only

One pass over the fields of a file the model admits, the frames only for the others.

* Good, because it saves the second pass.
* Bad, because the fields miss failures the frames find, under every rule set but the Trace
  proposal (see More Information).

### Keep the option, renamed to `--interlaced both|frames|fields`

The same measurements, with a default of `both` and a way to choose one.

* Good, because a user could drop the fields for content they know is progressive.
* Bad, because no tested case needs the choice, and "frames" alone brings back the miss of issue
  439.

### Keep the opt-in

`--presentation spatial-bob-repeat` as before.

* Good, because nothing changes.
* Bad, because everyone who does not know the option gets the pass of issue 439.

## More Information

The command runs compare the command built from `main` at `bed6da1f`, with and without
`--presentation spatial-bob-repeat`, with the command of this change, under every rule set and
the default viewing condition. Its decoder is FFmpeg 9.0.3 from `ffmpeg-decode-static` `v9.0.3-3`.

**Generated interlaced files.** 1920 by 1080 MPEG-2 4:2:0 in an MPEG transport stream at 25
interlaced frames a second, top and bottom field first, made with FFmpeg 8.1.3's `lavfi`,
`tinterlace` and `drawtext`, and the 100 by 64 field patch fixtures of issue 264. Both field
orders give the same verdicts:

| File | Frames | Fields |
| --- | --- | --- |
| A strobe of 24 flashes a second from 1 s to 5 s, filmed at 50 pictures a second | pass | fail, luminance flash; NHK/JBA also scene changes |
| Six camera flashes, each in one field | pass | fail, luminance flash; NHK/JBA also scene changes |
| White lines one row high on every fourth row, still | fail, stationary pattern, under ISO, ITU-R, Ofcom and NHK/JBA; WCAG and Trace pass | fail, luminance flash under all six; also stationary and changing pattern under those four |
| A still lower third: two rules one row high, a 36 px headline and 20 px text | pass | pass |
| A still page of 41 lines of 18 px text | pass | pass |
| `mpeg2-field-patch-tff.ts`, `-bff.ts` and their FFV1 copies | fail, stationary pattern, under those four | fail, luminance flash, under all six |

Under ITU-R BT.1702-3 the field patch fails as frames on a stationary pattern from 12/25 s and
as fields on a luminance flash from 7/50 s: each measurement finds a failure the other does not.

**The flash tests read as interlaced.** A [hook](../research/interlaced-presentation/README.md#fields-beside-frames)
in the flash tests of the core crate gave each
analysis's frames, unchanged but flagged top field first, to spatial-bob-repeat and compared the
two verdicts. It left out analyses with frames of uneven length (312), with an odd height, fewer
than four rows or no RGB pixels (119), and those in PQ or HLG, which the model refuses. The tests
of the Trace proposal's own module were not run, for time. 17,294 verdicts by rule set:

| Rule set | Both fail | Frames only | Fields only | Both fail, a kind only in the frames |
| --- | --- | --- | --- | --- |
| WCAG 2.3.1 | 1052 | 13 | 189 | 0 |
| Trace 2024 proposal | 873 | 0 | 151 | 0 |
| ISO 9241-391 | 878 | 0 | 25 | 4 |
| ITU-R BT.1702-3 | 936 | 0 | 25 | 4 |
| Ofcom | 904 | 0 | 25 | 4 |
| NHK/JBA | 1097 | 9 | 21 | 4 |

The frames-only fails under WCAG are checkerboards of 4 and 5 pixel squares and a checkerboard
of grey and red at 1920 by 1080, which the row repetition of each field turns into another
pattern, and red flashes in seven overlapping groups at 192 by 108. Under NHK/JBA they are scene
changes on a 10 by 10 picture. In the four analyses with a kind only in the frames, the fields
lose a stationary pattern. So the fields do not catch everything the frames catch, and the
second pass stays.

**Real material.** `iss-lab-interlaced-sd.mpg` of the
[real-footage set](../reference-set/real-footage.md), 120 top-field-first MPEG-2 frames of 720 by
512 at 30000/1001 a second, is an MPEG program stream, which the model does not admit: its
report is the same, byte for byte, before and after this change. Its video copied into a
transport stream with `ffmpeg -map 0:v -c copy` is admitted, 240 fields, and every rule set
passes both ways. The field measurement adds no fail there. The same copy took, over five runs
each on 8 threads of a shared host: 4.87 to 4.90 s as frames, 11.40 to 11.67 s as fields and
16.01 to 16.13 s both ways.
