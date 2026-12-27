---
status: accepted
date: 2026-12-25
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The release check sees the shared pattern scan run

Narrowed by
[ADR 0700](0700-a-search-reads-every-line-at-once-where-the-frame-before-needed-them.md):
`big-buck-bunny-fade-to-black-1080p30.mp4` takes the place of `tears-of-steel-credits-crawl.mov`,
which no longer reaches the scan, and takes the third step too.

## Context and Problem Statement

One pattern scan can answer for two rule sets at once, ITU-R BT.1702-3 and NHK/JBA. Where it can, it
reads part of the lines first and leaves out those that have not changed since an earlier frame. The
program uses it only when it checks all six rule sets, on at least four threads, with memory to
spare, and the video is 8-bit SDR, progressive, not grey and has at most about 25 frames a second, or about
30 where its width is a multiple of 64.

The real footage check of a release runs four files side by side on a runner with four processors, so
each file gets one thread. The two files above 1920x1080 run alone on all processors, but one has 60
frames a second and the other 10 bits. No clip reached this scan
([issue 983](https://github.com/martinfrancois/seizurecheck/issues/983)). A fault of the scan had been
found on pictures made for it, not on footage
([issue 976](https://github.com/martinfrancois/seizurecheck/issues/976)). The results of a clip are
the same with and without the scan, so a comparison of results can't tell whether it ran. How does a
release check it on real footage and notice when it no longer does?

## Decision Drivers

* The check compares the report with the pinned one, as every other footage run does.
* It fails when the scan did not run. A change of the conditions must not turn it into a check of
  something else.
* The thread count changes no report, so no report may say what the scan did.
* The release checks the program that people get.

## Considered Options

* A hidden option of the program that counts the scans on standard error
* A test that holds the choice of the scan for the two clips
* The counts in the JSON report
* An environment variable
* Pin the counts of each clip

## Decision Outcome

Chosen option: "A hidden option of the program that counts the scans on standard error", because it
is the only one that shows, for the run whose report is compared, how far the scan got on real
frames.

The program counts four steps of the scan, each among the scans of the step before:

1. It read part of the lines first.
2. It knew of lines that had not changed since an earlier frame.
3. It left such lines out, although they could hold a pattern.
4. It then compared the lines of the two rule sets, to give both one result.

`cargo xtask real-footage --shared-pattern-scan` checks the clips that `[shared_pattern_scan]` in
`docs/reference-set/real-footage.toml` names, one after the other. It gives each run four threads
and `--count-shared-pattern-scans`, compares the results as always, and fails unless the run took
the first two steps. A missing clip is an error too, as a run that skips every clip would prove
nothing.

No clip of the list takes the last two steps in a way a check can demand: the lines that stay the
same could hold no pattern in the first place, so the scan reads nothing either way. The fault of
issue 976 was in the last step. So
`a_generated_clip_takes_the_shared_pattern_scan_through_all_its_steps` in
`crates/seizurecheck-cli/tests/cli.rs` demands all four of a generated clip with a regular pattern.
Every CI run that tests a platform runs it there, so a release that never reaches the last step
fails before the footage run. The last count says that the comparison ran, not how it ended.
`a_shared_scan_counts_a_bright_edge_between_the_sampled_lines` in
`crates/seizurecheck-core/src/pattern/detector/bounds.rs` covers the fault of issue 976 itself.

Four threads are the fewest that reach the scan. The number is fixed, so that a machine with
more processors checks the same path as the runner.

Neither demand depends on how fast the machine is. A scan knows of unchanged lines when the result
of an earlier frame has been taken. In the full parallel pass on four threads at most 48 scans may
wait for that, so a video with more frames has to take earlier results before it goes on. The
generated clip has 120 frames and the two real ones 193 or more. Free memory does matter: with too
little, the program doesn't start this scan. So the test of the generated clip states `--memory 1GB`,
and the footage step runs alone on a runner with 16 GB.

The list names two harmless clips, `sintel-credits-slow-fade.mkv` and
`tears-of-steel-credits-crawl.mov`. Both have light letters on black, where the two rule sets can
differ, and picture parts that stand still. One passes every rule set and one fails five.

### Consequences

* Good, because the release check fails when the scan is lost to a change of its conditions, of the
  memory estimate or of the runner.
* Good, because the pins stay as they are.
* Bad, because the program has an option that its help doesn't show. It is no promise to users, and
  can change in any release.
* Bad, because the check depends on the memory. The full parallel pass starts on
  `sintel-credits-slow-fade.mkv` from about 4.3 GB and on `big-buck-bunny-fade-to-black-1080p30.mp4` from
  about 12.0 GB. The small parallel pass of
  [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) uses the scan
  too and starts from about 1.5 and 4.1 GB. With 4.5 GB stated, both clips take the steps the check
  demands. With 3.5 GB the larger one doesn't. A runner of macOS has 7 GB for everything, so it doesn't
  run this check. On ARM64 only the tests cover the scan.
* Bad, because no real clip takes the last step. A generated one says nothing about how often
  real footage does.

### Confirmation

`reversing_bars` in `crates/seizurecheck-testgen/src/workload.rs` draws the frames that reach every
step of the scan. `the_shared_pattern_scan_counts_the_lines_it_leaves_out` in
`crates/seizurecheck-core/src/analysis/batch_all6.rs` proves the counts on frames made for it.
`the_counts_for_the_checks_of_the_project_go_to_standard_error_alone` in
`crates/seizurecheck-cli/tests/cli.rs` proves that the report stays the same.
`only_a_run_that_knew_of_unchanged_lines_reached_the_shared_pattern_scan` in `xtask/src/footage.rs`
and `a_manual_ci_run_can_check_the_real_footage_whole_on_every_platform` in `xtask/src/main.rs` hold
the failure and the steps of the workflow.

## Pros and Cons of the Options

### A hidden option of the program that counts the scans on standard error

The analysis always counts, which costs four additions per frame. The option prints the counts.

* Good, because an older program refuses the option in place of saying nothing.
* Bad, because it is one more thing to keep in the command.

### A test that holds the choice of the scan for the two clips

A test calculates, from the size of the clips, four threads and the memory of the runner, that the
program chooses the threaded analysis.

* Good, because the program needs no option.
* Bad, because the choice of threads and memory is only the first condition. Colour, the rate of the
  frames and the picture itself decide the rest while the video is read.
* Bad, because nothing ties the test to what the runner did.

### The counts in the JSON report

The report holds the counts beside the verdicts, for every run.

* Good, because the check reads the report anyway.
* Bad, because the counts depend on the threads and the timing, and the report must not.

### An environment variable

The program prints the counts when a variable is set.

* Good, because the options stay as they are.
* Bad, because a program that doesn't know the variable ignores it, and one that inherits it from
  its surroundings prints a line nobody asked for.

### Pin the counts of each clip

The results file holds how many scans left lines out, as it holds the verdicts.

* Good, because a loss of half the scans would show.
* Bad, because a scan leaves lines out only when the result of an earlier frame has arrived, which
  depends on timing. Two runs can differ.

## More Information

Counts on four threads, on a machine with 24 processors. The slowest case held each scan back by 100
ms in a changed build, on one, two and four processors:

| Clip | Part of the lines first | Unchanged lines known, at least | Left out | Compared |
| --- | ---: | ---: | ---: | ---: |
| The generated clip | 106 | 70 | 70 | 70 |
| `tears-of-steel-credits-crawl.mov` | 172 | 134 | 0 | 0 |
| `sintel-credits-slow-fade.mkv` | 94 | 76 | 0 | 0 |

Issue 983 gave 160 and 88 scans that "left out" unchanged lines for the two real clips. Those
numbers counted the scans that knew of unchanged lines. Version 0.6.0 left out none there either.

Look at this again when a macOS runner has the memory, when the scan gets a second set of
conditions, or when a public clip takes the last step.
