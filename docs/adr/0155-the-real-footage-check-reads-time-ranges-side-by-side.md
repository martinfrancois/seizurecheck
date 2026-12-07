---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he asked on 2026-11-14 to check long clips in the part that flashes, a little before and after"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The real-footage check reads time ranges, side by side

Narrowed by [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md):
with the wider margin before a range, a range reports the flash failures the whole file has on
the range's frames, and that record lists what can still differ, such as a failure cut at an edge
of the range or a pattern near its end.

Narrowed by [ADR 0324](0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md):
every run checks every file whole, and a range takes its verdicts from the whole file's report
unless it is marked `own_run`, which keeps a run of its own.

## Context and Problem Statement

`cargo xtask real-footage`
([ADR 0130](0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md)) ran its
29 files one at a time and whole. On `main` at 613346f the run took 34 minutes on a shared
24-core machine: 723 s for `tears_of_steel_720p.mov`, 229 s and 140 s for the two clips at 4K,
and 120 to 166 s for each of the three other long files that flash. Every change to the analysis
records the results again, so the run sits in every package's feedback loop
([issue 40](https://github.com/martinfrancois/seizurecheck/issues/40)). martinfrancois asked to check a long
clip in the part that triggers the flash, "a little bit before and after". How does the check use
time ranges ([ADR 0154](0154-the-command-checks-a-time-range-given-with-from-and-to.md)) and run
files side by side without losing a span it checks today and without running out of memory?

## Decision Drivers

* Every span that fails today, and every span the page discusses, stays checked.
* A check of every file whole stays one option away, for releases.
* Memory stays under about 6 GB on a machine shared with other work. An analysis of 1080p frames
  peaks at about 0.9 GB and one of 2160p frames at about 3.7 GB, each measured alone, so four
  1080p files side by side come to about 3.6 GB. The peak of four at once was not measured.
* The output and the results do not depend on how many files run at once.

## Considered Options

* Time ranges per file in the list, results per range, files side by side with large ones alone
* Cut the long files into short files
* Whole files, side by side

## Decision Outcome

Chosen option: "Time ranges per file in the list, results per range, files side by side with large
ones alone", because it checks the original files by their digests, keeps the whole-file check for
releases, and took the run from 34 minutes to 12, measured before the pattern check.

* An entry of `[[flashing]]` in `docs/reference-set/real-footage.toml` may list `time_ranges`, each
  with `from`, `to` and `what`, the times written as `seizurecheck --from` takes them. It states the
  frame size as `width` and `height`. The harmless clips take their frame size from the media
  repository's manifest.
* A run checks each range with `seizurecheck --from FROM --to TO --json -` and pins the result under
  `<file> from FROM to TO`. A file without ranges is checked whole under its name.
* `--whole-file` checks every file whole and compares with, or records, the results under the
  files' names. Both kinds of result stay pinned, so a run of either kind checks against its own.
* The ranges hold every span where a rule set fails on the whole file and every span
  `docs/reference-set/real-footage.md` discusses, each with at least 3 s before and after, and
  spans less than 5 s apart joined. That gives 23 ranges of 7 to 77 s, 360 s of the 1,292 s the
  three long files that flash run for.
* Files shorter than about 20 s stay whole: all 24 harmless clips (at most 10 s) and
  `Lightningblackout1.webm` (15 s).
* `--jobs N` runs up to N files side by side, 4 by default. A file with frames larger than 1080p,
  or of a size the lists don't give, runs alone. The results are printed and recorded in the order
  of the lists.

### Consequences

* Good, because the run took 11 min 40 s instead of 34 min 0 s, measured the same way but with
  the machine less loaded for the second run. Both runs came before the pattern check. With it,
  the run in ranges took 24 min 22 s, and the run of whole files was not measured again.
* Good, because the files and their digests stay as published: nothing is cut or encoded.
* Bad, because a change that makes a long file fail outside its ranges goes unseen until a
  whole-file run. `docs/releasing.md` runs one before each release.
* Bad, because the whole-file results of the long files can carry an older analysis version than
  the range results until the next whole-file run records them again.
* Bad, because a range can give another result than the whole file in the same span
  ([ADR 0153](0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md)). Both are pinned,
  and `docs/reference-set/real-footage.md` lists where they differ. The pins show which clips
  change when the analysis changes, and a range shows that as well as a whole file. A range is
  not widened to make it agree with the whole file.

### Confirmation

The unit tests in `xtask/src/footage.rs`:
`a_clip_with_time_ranges_is_checked_in_them_unless_the_run_asks_for_whole_files`,
`a_file_larger_than_1080p_or_of_unknown_size_is_checked_alone`,
`recording_ranges_keeps_the_result_of_the_whole_file_and_the_other_way_round` and
`side_by_side_gives_the_results_in_the_order_of_the_tasks_whatever_the_jobs`. The pull request
that added the ranges compared each range's failures with the whole file's, see More Information.

## Pros and Cons of the Options

### Time ranges per file in the list, results per range, files side by side with large ones alone

The list names the ranges, the task passes them to the command, and a small scheduler runs files
side by side within a memory budget.

* Good, because the command's own option does the work, with the same margins a user gets.
* Good, because each range has its own pinned result, so a change shows where it happened.
* Bad, because the list must be kept up to date when a failure appears outside the ranges.

### Cut the long files into short files

FFmpeg cuts each failing span into a file of its own, as the media repository does for its clips.

* Good, because each run reads only the short file.
* Bad, because it needs an encoder or a stream cutter in the toolchain, and derived files with
  digests of their own beside the originals.
* Bad, because a stream copy starts at a keyframe, so a cut does not start where it says.

### Whole files, side by side

Every file whole, several at a time.

* Good, because nothing outside a range can be missed.
* Bad, because Tears of Steel alone takes 12 minutes, so the run can't get shorter than that.

## More Information

Both runs used `ci/run` with `SEIZURECHECK_FOOTAGE` set and `cargo xtask real-footage --offline`, the
command built beforehand, on a 24-core machine that other work shared. Before: `main` at 613346f,
one whole file at a time, 34 min 0 s, at a load average of 15 to 22. After: this branch, its
ranges with four files side by side, 11 min 40 s, at a load average of 8 to 10, so part of the
gain may be the lighter load. The 2160p clip took 143 s alone, Arm-Stroboscope 149 s whole, and the
longest range of Tears of Steel, 7:11 to 8:28, 94 s.

The pattern check merged after these runs. On it, the run in ranges, four files side by side,
recorded every result again in 24 min 22 s at a load average of 6 to 9. Only the analysis versions
changed. Every range's report kept its failures and warnings, and none holds a pattern failure or
warning; nor do the reports of DOD and Lightningstorm whole. Tears of Steel was not analysed whole
again.

Each range was compared with the whole file, failure by failure, before its result was pinned. 7
of the 23 ranges gave the whole file's failures exactly. The other 16 found more: a larger area,
a failure that starts one frame earlier, or, once, a failure the whole file doesn't have there.
None found less. `docs/reference-set/real-footage.md` lists them, and
[issue 66](https://github.com/martinfrancois/seizurecheck/issues/66) asks about the cause.

The broadcasts check of `docs/reference-set/broadcasts.toml` still analyses its files whole. A
note in `docs/reference-set/README.md` says how time ranges could serve it.
