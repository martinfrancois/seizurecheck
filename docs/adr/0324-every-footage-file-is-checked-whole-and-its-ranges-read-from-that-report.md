---
status: accepted
date: 2026-12-01
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Every footage file is checked whole, and its ranges read their verdicts from that report

## Context and Problem Statement

`cargo xtask real-footage` checked the three long files that flash in 26 time ranges
([ADR 0155](0155-the-real-footage-check-reads-time-ranges-side-by-side.md)), each with a run of
`seizurecheck --from --to`, and checked them whole only with `--whole-file`. The task selects all six
rule sets, and WCAG's luminance analysis keeps turning points without an age limit
([ADR 0235](0235-wcag-luminance-transitions-follow-adjacent-extrema.md)), so every range run
analyses its file from the start up to the end of the range. The 19 ranges of
`tears_of_steel_720p.mov` end at times that add up to 6,964 s of a 734 s film. A full record
needed both kinds of run, so it analysed the 26 files without ranges twice as well. martinfrancois
questioned the hours a record took, and
[issue 275](https://github.com/martinfrancois/seizurecheck/issues/275) proposed sharing the analysis
between ranges without changing any range report. What a record keeps of a range is the verdict
and the analysis version of each rule set, while the report digest of each whole file pins every
failure's times, area and counts
([ADR 0290](0290-pin-the-report-digest-of-each-whole-footage-file.md)). How does the task keep
everything the ranges pin at a fraction of the cost?

## Decision Drivers

* Every value the results file pins for a range stays pinned and compared.
* A full record takes far less than the 6 to 7 hours of analysis it took on 4 processors, by
  the estimate below.
* The `--from` and `--to` option of the command keeps a check on real footage.
* No change to seizurecheck itself and no report that differs from an independent run.

## Considered Options

* Every file whole, range verdicts derived from the whole file's failures, one short range still run
* Share the analysis between the ranges of a file, as issue 275 proposed
* Keep the ranges as runs of their own

## Decision Outcome

Chosen option: "Every file whole, range verdicts derived from the whole file's failures, one short
range still run", because it keeps every pinned range value and cuts a full record from an
estimated 22,600 to 24,000 s of analysis to 4,225 s on the same 4 processors, without a change to
the analysis.

* Every run of the task checks every file whole. The `--whole-file` option is gone, and
  `--record` writes the results of every whole file and its digest.
* Each time range in `docs/reference-set/real-footage.toml` keeps its row in the results file.
  Its verdict under a rule set is a fail when one of the whole file's failures under that rule
  set reaches into the range, and a pass otherwise, at the whole file's analysis version. A
  failure's start and end are the times of its first and last frame (`Failure` in
  `crates/seizurecheck-core/src/analysis/result.rs`), and a range reports the frames shown from its
  start to its end, both included (`TimeRange::holds` in `crates/seizurecheck-core/src/time_range.rs`).
  So a failure reaches in when it starts by the end of the range and ends at or after its start.
  The core's time-range tests count the failures that reach into a range the same way. A whole
  file without a verdict gives its ranges the same lack of one.
* A range that seizurecheck would refuse for the file gets no verdicts and is an error: a time the
  task cannot read, an empty or reversed range, and one that starts or ends after the end of the
  file the report gives. The task does not know the times of the frames, so it cannot refuse a
  range that holds no frame, as seizurecheck does. Every range of the list is seconds long.
* A fail of the report lists at least one failure, and a pass none (`RuleSetResult::check` in
  `crates/seizurecheck-report/src/model.rs`). A run of the range reports each failure that reaches
  into it, cut to the range at its edges, and none else, as the core's time-range tests require.
  So the derived verdict is the one a run of the range gives, where those tests hold.
* A range with `own_run = true` is also checked by a run of its own. Tears of Steel from 0:08 to
  0:17 is the one such range, chosen because it ends early and its run took 31 s. Its run must
  give the verdicts, or the lack of one, that the whole file gives the range. A difference is an
  error of the run, beside the comparison with its pinned verdicts. Its failures and warnings are
  not compared with the whole file's: a range run can cut one that crosses an edge, with other
  times, area and counts, and give a warning at an edge that the whole file lacks, as
  `crates/seizurecheck-core/tests/flash/time_range.rs` allows. Comparing those details here would
  repeat the core's rules for each cut, where those tests check them on generated video.
* A record that gives an error writes nothing, so that no range is left with verdicts from an
  older whole file next to a newly recorded one.
* The scheduling of [ADR 0229](0229-the-real-footage-check-starts-the-longest-runs-first.md) and
  [ADR 0271](0271-order-footage-ranges-by-estimated-prefix-work.md) stays as it is, for the whole
  files and the range with a run of its own.

### Consequences

* Good, because a full record is one run of `cargo xtask real-footage --record` and takes about a
  fifth of the analysis time it took.
* Good, because a failure that moves inside a range, or a whole file that fails outside every
  range, now changes the pinned report digest of that file on every run, not only before a
  release.
* Good, because the results of the long files can no longer lag behind those of their ranges.
* Bad, because only one range checks the time-range option on real footage. The other paths of
  the option rely on the tests in `crates/seizurecheck-cli/tests/time_range.rs` and the core's
  time-range tests, which use generated video.
* Bad, because a range's verdicts no longer come from a run of that range alone. They agree
  with one where the core's time-range tests hold. The run of 0:08 to 0:17 checks that on real
  footage whenever the run includes Tears of Steel, for one range.
* Neutral, because a run of the footage that flashes now analyses the three long files whole:
  about 42 minutes on 4 processors, 30 of them for Tears of Steel. Their ranges took longer.
* Neutral, because `release-reference-results` still copies each range's recorded verdict under
  its own key. The verdict now comes from the whole file.

### Confirmation

The unit tests in `xtask/src/footage.rs`:
`every_clip_is_checked_whole_and_a_range_only_when_it_has_a_run_of_its_own`,
`a_range_fails_a_rule_set_exactly_when_a_whole_file_failure_reaches_into_it`,
`a_derived_range_verdict_that_differs_from_the_pinned_one_fails_the_check`,
`a_whole_file_without_a_verdict_gives_none_to_the_ranges_without_a_run`,
`a_range_seizurecheck_would_refuse_gets_no_derived_verdict` and
`a_range_run_must_give_the_verdicts_or_the_lack_of_one_the_whole_file_gives_its_range`, and in
`xtask/src/main.rs`
`a_whole_file_gives_its_ranges_their_verdicts_and_a_range_run_must_agree_with_it`. With the
footage, `SEIZURECHECK_FOOTAGE=/path/to/footage ci/run cargo xtask real-footage --offline` ends with
every file checked, every range but Tears of Steel from 0:08 to 0:17 derived, that range's run
in agreement with its whole file, and no change.

## Pros and Cons of the Options

### Every file whole, range verdicts derived from the whole file's failures, one short range still run

The task checks each file whole once, reads each range's verdicts from that report, and runs one
short range with `--from` and `--to`.

* Good, because it costs no analysis beyond the whole files and one 31 s range.
* Good, because a range's verdicts can no longer come from an older whole file than its own.
* Good, because the measured comparison below found every pinned range verdict equal to the one
  the whole file gives it.
* Bad, because the range rows become a reading of the whole file rather than an independent run.

### Share the analysis between the ranges of a file, as issue 275 proposed

One analysis of a file feeds a separate collector and finalization for each range, so that each
range report equals that of a run of its own.

* Good, because each range keeps a report identical to an independent run.
* Bad, because it changes the analysis code at the places issue 275 lists (range gate, rule
  state, pattern events, delayed flushes), for reports that no record keeps: the results pin only
  each range's verdicts.
* Bad, because it still analyses each file up to its last range, so its best case is the cost
  of the whole files, which the chosen option reaches without it.

### Keep the ranges as runs of their own

The task runs each range with `--from` and `--to`, and the whole files with `--whole-file`.

* Good, because nothing changes.
* Bad, because a full record took an estimated 6.3 to 6.7 hours of analysis on 4 processors,
  about 70% of it for the ranges of Tears of Steel.

## More Information

Measured on `main` at `c42af22c`, the release build in the CI container, one run at a time with
`--threads 4` on 4 processors of a shared 24-processor machine. The times are of the `seizurecheck`
run alone. Repeated runs differed by up to a third with the load of the machine: DOD whole took
404.7 s at a load average of about 20 and 304.4 s at about 7.

| File | Whole file | Its ranges |
| --- | ---: | ---: |
| `DOD_100849516-720x406-800k.mp4` (5:59) | 404.7 s | 561.0 s, all 4 run |
| `Lightningstorm01.webm` (3:19) | 340.8 s | 552.3 s, all 3 run |
| `tears_of_steel_720p.mov` (12:14) | 1,793.8 s | 15,700 to 17,000 s for 19, estimated |

Three Tears of Steel ranges ran: 0:08 to 0:17 in 31.2 s, 5:28 to 5:40 in 821.6 s and 11:49 to
12:01 in 1,529.9 s. The lower estimate interpolates linearly between them by end time; the upper
one scales the whole film's time by 6,964 / 734. The 26 files without ranges took 1,654.8 s
together. A full record took an estimated 22,600 to 24,000 s: 3,310 s for those 26 files twice,
16,800 to 18,100 s for the ranges, of which 16 of Tears of Steel are estimated, and 2,539 s for
the three long files whole. The 29 whole files and the range 0:08 to 0:17 take 4,225 s.

All 156 pinned range verdicts (26 ranges times 6 rule sets) equalled the verdict the whole-file
reports give each range under the rule above, at the same analysis versions. No failure or warning of
those reports ends exactly where a range starts or starts exactly where one ends, so an earlier
reading that left out a failure ending at the start of a range gave the same 156. In the 10 ranges
that ran, every failure and warning of the range report equalled a failure or warning of the
whole file that reaches into the range, field by field, and none was missing. The measurement,
with each run's time, is posted on
[issue 275](https://github.com/martinfrancois/seizurecheck/issues/275).
