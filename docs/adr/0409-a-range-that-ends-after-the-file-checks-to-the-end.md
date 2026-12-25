---
status: accepted
date: 2026-12-12
decision-makers: ["implementing coding agent of the contributor, as [issue 582](https://github.com/martinfrancois/seizurecheck/issues/582), which martinfrancois requested, proposed"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A range that ends after the file checks to the end

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): a
range that starts at or after the end of the file ends the run with code 3.

## Context and Problem Statement

[ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md) ends a run with code 2
when the time range ends after the end of the file. It gives no reason why such a range counts as
one the file does not have, when every frame the user asked for that exists can be checked. A
script that checks a film in ten-minute parts has to learn the length first, with another tool, to
write the last `--to`, and a user who types a round end such as `--to 10:00` on a shorter clip gets
no verdict after the whole file was decoded and analysed
([issue 582](https://github.com/martinfrancois/seizurecheck/issues/582)). FFmpeg reads to the end
for `-to` past the end and succeeds. Should a range that ends past the file end give a verdict for
the frames it asked for that exist?

## Decision Drivers

* Check exactly the frames the user asked for that exist, and no others.
* No output may let a verdict for a range pass for a verdict for the file.
* The report names the real end, so a verdict never covers a part of the file that is not there.
* A range that starts at or after the end has nothing to check.

## Considered Options

* Keep the refusal, and say it before decoding, from the length the container states
* Check to the end of the file and state the end
* Clamp `--to` to the file's length before decoding
* Add `--duration`, as FFmpeg's `-t`

## Decision Outcome

Chosen option: "Check to the end of the file and state the end", because every frame the user
asked for that exists is checked, the report names the real end, and no other option avoids
decoding the file to know where it ends.

* A `--to` after the end of the file checks from `--from`, or the first frame, to the end of the
  file, and the run gives the verdict of that range, exit code 0 or 1.
* The JSON report's `time_range.to` is the end of the file, as it already is for a range without
  `--to`, and the summary and the HTML report say that the range ends where the file ends.
* A `--from` at or after the end of the file still gives no verdict, exit code 2, because no frame
  starts in the range.

This narrows [ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md) under its
driver "A range the file does not have gives no verdict": a range that runs past the end is
treated as the part of it the file has. Its driver "No output may let a verdict for a range pass
for a verdict for the file" still holds, because the summary keeps its first line about the range.
Breaking changes are allowed before 1.0.0
([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)).

### Consequences

* Good, because a script can check a film in parts without learning its length first.
* Good, because a round `--to` on a shorter clip gives the verdict of the whole clip.
* Bad, because the file is still decoded to its end before the run can say where it ends, so a
  long file takes as long as a check of the whole file.
* Neutral, because the margin after the range is still reported as stated even though no frames
  follow the end, as it already is for a range without `--to`.

### Confirmation

`crates/seizurecheck-cli/tests/time_range.rs` runs the built command:
`a_time_range_that_ends_after_the_file_checks_to_the_end` checks that the verdict and failures
match a range from the same start without `--to`, that `time_range.to` is the video's duration,
and that the summary says where the file ends, and
`a_time_range_the_file_does_not_have_gets_no_verdict` checks that a `--from` at or after the end
still gives no verdict. The unit test
`a_range_to_the_end_or_after_it_is_stated_as_ending_where_the_file_does` in
`crates/seizurecheck-cli/src/time_range.rs` covers the stated range.

## Pros and Cons of the Options

### Keep the refusal, and say it before decoding, from the length the container states

The run ends with code 2 as today, but reads the length from the container before decoding.

* Good, because a wrong range fails fast.
* Bad, because many formats state no length or a wrong one, so the refusal cannot always come
  early.
* Bad, because the user's script still needs the length to write the last `--to`.

### Check to the end of the file and state the end

The range is checked up to the end of the file, and every output names that end.

* Good, because the frames the user asked for that exist get a verdict.
* Good, because the summary and the report say the range ends where the file ends.
* Bad, because the file is decoded to its end.

### Clamp `--to` to the file's length before decoding

The command reads the length from the container and replaces a larger `--to` with it.

* Good, because the range is then an ordinary range.
* Bad, because the length from the container can be missing or wrong, and the clamp would hide
  that.
* Bad, because it still needs the file's length, which the check itself measures.

### Add `--duration`, as FFmpeg's `-t`

A second option gives a length instead of an end.

* Good, because FFmpeg users know the pair.
* Bad, because [ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md) already
  weighed a start and a length and picked two ends, and the user still has to compute the length
  of the last part.

## More Information

FFmpeg documents `-to` as "Stop writing the output or reading the input at position", and
`ffmpeg -i intro.mp4 -to 600 -f null -` exits 0 on a clip shorter than ten minutes.
