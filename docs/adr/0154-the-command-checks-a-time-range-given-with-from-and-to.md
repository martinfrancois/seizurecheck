---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The command checks a time range given with --from and --to

Narrowed by [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the summary gives the range in one value labelled "Checked".

Narrowed by [ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md):
the summary gives the time range right after its first line, which counts the verdicts, one
sentence per line, and says "seizurecheck read from" in place of "as if the file began at".

Narrowed by [ADR 0409](0409-a-range-that-ends-after-the-file-checks-to-the-end.md): a range that
ends after the end of the file checks to the end instead of ending the run with code 2, and the
report states the end of the file as the end of the range.

Narrowed by [ADR 0437](0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md):
`--from` and `--to` also take a timecode or a frame number, which only the file can turn into a
time, and a position the file can't place gets no verdict.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): a
refused option and a range the file does not have end the run with code 3. A damaged file keeps code
2.

## Context and Problem Statement

[ADR 0153](0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md) lets the core analyse
a time range of a file. [Issue 40](https://github.com/martinfrancois/seizurecheck/issues/40) asks for
it in the command, so that the real-footage check and a user with a long file can check the part
that matters. A verdict for a range says nothing about the rest of the file
([ADR 0007](0007-definite-verdict-per-standard-and-version.md) gives one definite verdict per rule
set), and a script reads only the exit code
([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)). How
does the user give a range, and how do the summary, the reports and the exit code say what was
checked?

## Decision Drivers

* The options follow [ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md):
  long options parsed by clap, refused values end the run with code 2.
* Times are the ones a user reads off a player or off seizurecheck's own reports, and are kept exact.
* No output may let a verdict for a range pass for a verdict for the file.
* A range the file does not have gives no verdict.

## Considered Options

* `--from` and `--to`, each a time in seconds or in minutes and seconds
* One `--range FROM-TO` option
* A start and a length, as FFmpeg's `-ss` and `-t`

## Decision Outcome

Chosen option: "`--from` and `--to`, each a time in seconds or in minutes and seconds", because
either end can be left out, the words read as the range they give, and a time can be copied from
a report.

* `--from TIME` and `--to TIME` limit the check to the frames whose time, counted from the first
  frame, is at least `--from` and at most `--to`. Without `--from` the range starts at the first
  frame, without `--to` it runs to the end of the file. Without either the whole file is checked,
  as before.
* TIME is seconds, such as `90` or `90.5`, minutes and seconds, such as `1:30.5`, or hours,
  minutes and seconds, such as `1:01:30`. Minutes and seconds after a colon take two digits below
  60, and a fraction takes at most nine digits. The text is read into an exact fraction, so
  `--to 1.1` holds a frame shown at 1.1 s. Signs, units, spaces and commas are refused. The parser
  is the function `time` in `crates/seizurecheck-cli/src/time_range.rs`: the duration crates looked at,
  `humantime` and `duration-str`, read units such as `1m30s` and give no `m:ss` form.
* Each of these ends the run with code 2 and no report, as ADR 0107 says for every run without a
  verdict: a TIME that can't be read, a range that ends where it starts or before, a range that
  starts at or after the end of the file, a range that ends after the end of the file, and a range
  in which no frame starts.
* Every frame up to the end of the margin after the range is decoded, those before the range
  included, and a decoder error there ends the run with code 2. Decoding stops after the margin
  and the few frames the decoder reads ahead, so damage later in the file is not seen, and the
  length of the file is not known.
* The summary starts with "Only part of the file was checked: from 0:02.00 to 0:05.00, as if the
  file began at 0:00.85. Each verdict covers this time range only. It says nothing about the rest
  of the file, and a check of the whole file can give another result in this time range." The
  second time is when the first frame read starts, and the last clause is there because a range is
  analysed as a video of its own
  ([ADR 0153](0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md)). The HTML report
  shows the same sentences near its top, a fact "Time range checked" with the margins, and draws
  its timelines over the range only. The help of `--from` says the same in short.
* The JSON report gains `time_range`, with `from`, `to`, `margin_before` and `margin_after`, or
  null for the whole file, and `video.duration` is null when decoding stopped before the end. The
  second is a change of a field's type, which
  [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) counts as
  breaking, and a verdict now covers a range when `time_range` is set, so the schema version steps
  to 2.0.
* Exit codes 0 and 1 keep their meaning for the rule sets checked, over the range checked, and
  the help and `docs/reading-the-output.md` say that they speak of the range, not of the file.

### Consequences

* Good, because the real-footage check and a user can check seconds of a long file in seconds.
* Good, because each output says first that its verdicts cover a range only.
* Bad, because a reader of schema 1.x must be updated to read 2.0, also for whole-file reports,
  which differ only by `"time_range": null`.
* Bad, because a run with `--to` before the end of a damaged file gives a verdict where a run of
  the whole file gives none. The verdict says it covers the range only.

### Confirmation

`crates/seizurecheck-cli/tests/time_range.rs` runs the built command: a range around a failure reports
the failures of the whole file, a failure that starts before the range is reported from `--from`,
the summary's first line, the HTML sentence, code 2 with no report for each refused range, and a
verdict for a range that ends 4 s before a damaged last frame.
The unit tests in `crates/seizurecheck-cli/src/time_range.rs` cover the spelling of TIME.
`crates/seizurecheck-report/tests/json.rs` and `html.rs` cover the report fields and wording.

## Pros and Cons of the Options

### `--from` and `--to`, each a time in seconds or in minutes and seconds

Two options, either of which can be left out, each taking one time.

* Good, because `--from 5:08` alone checks to the end without the user knowing the length.
* Good, because the names say which end each sets.
* Neutral, because a range takes two options instead of one.

### One `--range FROM-TO` option

A single option holding both ends, such as `--range 5:00-5:20`.

* Good, because the range is one argument.
* Bad, because an open end needs a special form, such as `5:00-`.
* Bad, because a reader must know which separator splits the two times.

### A start and a length, as FFmpeg's `-ss` and `-t`

`--start` and `--duration`, as FFmpeg spells cutting.

* Good, because FFmpeg users know the pair.
* Bad, because the end is not a time the user can read off a player or a report: they add it up.
* Bad, because ADR 0106 uses long options only, so the short FFmpeg names would not fit anyway.

## More Information

[ADR 0155](0155-the-real-footage-check-reads-time-ranges-side-by-side.md) uses the options for the
real-footage check.
