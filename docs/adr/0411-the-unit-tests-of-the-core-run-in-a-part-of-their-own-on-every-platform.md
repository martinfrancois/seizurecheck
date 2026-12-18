---
status: accepted
date: 2026-12-18
decision-makers: [implementing coding agent, on martinfrancois's request of 2026-12-18 for the shortest hosted CI time that costs nothing and keeps every check]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The unit tests of the core run in a part of their own on every platform

## Context and Problem Statement

[Pull request 732](https://github.com/martinfrancois/seizurecheck/pull/732) added about 175,000
lines to `seizurecheck-core`, most of them unit tests. Since then the test program of the core's
unit tests, built at optimisation level 3, takes longer to compile than anything else in CI: 8 to
9 minutes on a macOS part, 13 to 14 minutes on a Windows remainder and 6 to 7 minutes on a Linux
remainder, against 1.5, 3.7 and 1.7 minutes before. macOS built it in part 0, after Clippy
and the tests of the other crates, and Windows and Linux built it in the remainder with the
remaining tests of the core. The longest macOS part took 17 to 24 minutes and the longest Windows
part 13.5 to 22 minutes in ten pull request runs, while the other parts took 7 to 13. How are the
parts cut so that no platform waits for one long part?

## Decision Drivers

* Every test runs in exactly one part on each platform, as
  [ADR 0373](0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md) requires.
* The account runs at most five macOS jobs at a time.
* A test program compiled in one part is compiled again in any other part that runs tests from
  it, so tests of the same program belong together.
* Fewer special cases per platform in `ci/check.sh`.

## Considered Options

* A remainder with only the unit tests of the core, on every platform
* Keep four macOS parts and move the unit tests to the shortest of them
* Build the unit tests at a lower optimisation level
* Turn off ThinLTO inside the crate, or change its number of codegen units

## Decision Outcome

Chosen option: "A remainder with only the unit tests of the core, on every platform", because it
is the only option that takes the slowest compile off the path of every other part, and it
keeps the macOS minutes of a run where they were: the same tests on one more runner.

`ci/check.sh parts` prints 0 to 3 and `remainder` for every platform, and the matrix of `ci.yml`
lists the same five. The remainder runs `cargo test -p seizurecheck-core --lib`. Part 0 runs the
documentation tests and the other integration test programs of the core, and the tests of
`flash` and `pattern` no group names, beside the other crates, whose tests already compile the
core's library there. On Linux part 1 runs them instead: Linux part 0 also runs the checks that
read text and builds the fuzz target, and with them it took 15.7 minutes in a trial run, against
6.9 for part 1. The frame-rate and motion pattern tests, which Linux ran in its remainder and the
other platforms in part 2, run in part 3 on every platform, which only ran `flash` tests before. Windows runs the tests of `seizurecheck-testgen` in part 1, its shortest part, instead of
the remainder. This narrows
[ADR 0373](0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md), whose parts and groups
otherwise stay.

### Consequences

* Good, because the compile of the unit tests overlaps the other parts instead of following
  Clippy and the other crates on macOS.
* Good, because the three platforms have the same parts and the same groups.
* Bad, because a run needs five macOS runners instead of four, all the account has, so a second
  run that starts at the same time waits for the first one's runners. Its macOS minutes stay about
  the same.
* Bad, because part 3 now compiles the `pattern` test program too, about 20 to 30 seconds.

### Confirmation

`ci/tests/check.bats` checks that the remainder of each platform runs only the unit tests of the
core, that part 0 runs the rest of the core, part 1 on Linux, that the frame-rate and motion tests run in part 3
and nowhere else, and that every platform has the same parts. The xtask test
`the_part_jobs_run_every_part_the_check_script_names` fails when the matrix of `ci.yml` differs
from what `ci/check.sh parts` prints for any platform. The table below gives the minutes of each
part to compare a later run with.

## Pros and Cons of the Options

### A remainder with only the unit tests of the core, on every platform

The part `remainder` runs on Linux, macOS and Windows, and runs nothing but the unit tests of the
core.

* Good, because the longest compile has a runner of its own.
* Good, because the tests of a test program stay in one part each, except `flash` and `pattern`,
  whose groups already split them.
* Bad, because macOS needs a fifth runner per run.

### Keep four macOS parts and move the unit tests to the shortest of them

macOS keeps parts 0 to 3, and the unit tests move from part 0 to part 3, which took 8 to 9
minutes.

* Good, because a run still needs four macOS runners.
* Bad, because part 3 would then compile the core twice over, the library for `flash` and the
  unit tests, and take about 18 minutes, as long as part 0 took before.

### Build the unit tests at a lower optimisation level

A profile of their own with optimisation level 1 or 2 for the core, used only for the unit tests.

* Good, because the build is shorter: in the CI container with four jobs, the library and the
  unit tests took 143 seconds at level 3, 130 at level 2 and 111 at level 1, and the unit tests
  ran 39, 39 and 43 seconds.
* Bad, because a second profile builds the dependencies of the core a second time, and the saving
  of about a fifth on one program is smaller than the spread between two hosted runners.

### Turn off ThinLTO inside the crate, or change its number of codegen units

The settings `lto = "off"` and `codegen-units` of the development profile.

* Good, because ThinLTO took 82 of the 143 seconds of the build in the measurement above.
* Bad, because without it the core's test programs built in 158 instead of 192 seconds and the
  unit tests ran 70 instead of 39 seconds. Four codegen units built in 180 seconds, eight in 196
  and 256 in 254.

## More Information

The local measurements ran in the image of `ci/run` with `CARGO_BUILD_JOBS=4` and
`CARGO_INCREMENTAL=0` on a 24-core x86-64 machine on 18 December 2026, at commit
[cbe554d3](https://github.com/martinfrancois/seizurecheck/commit/cbe554d320e69a155919db855123c28cf0343a98),
building `cargo test -p seizurecheck-core --lib --test flash --test pattern --no-run` after
`cargo clean -p seizurecheck-core`.

Minutes each part ran on the hosted runners, from its start to its end, without the wait for a
runner. Before: pull request run
[50181592848](https://github.com/martinfrancois/seizurecheck/actions/runs/50181592848), four
macOS parts. After: the run by hand
[50218116148](https://github.com/martinfrancois/seizurecheck/actions/runs/50218116148), with
the dependency cache restored, before part 1 took the rest of the core on Linux.

| Platform | Run | Part 0 | Part 1 | Part 2 | Part 3 | Remainder |
| --- | --- | --- | --- | --- | --- | --- |
| macOS | Before | 21.1 | 10.6 | 12.4 | 8.5 | none |
| macOS | After | 11.6 | 12.5 | 11.1 | 10.3 | 11.2 |
| Windows | Before | 10.0 | 6.9 | 13.6 | 9.6 | 21.4 |
| Windows | After | 13.7 | 12.9 | 9.3 | 9.2 | 13.2 |
| Linux | Before | 9.1 | 7.6 | 9.4 | 7.8 | 12.2 |
| Linux | After | 15.7 | 6.9 | 6.8 | 7.3 | 8.2 |

In ten pull request runs before the change, the longest macOS part took 17.0 to 24.4 minutes and
the longest Windows part 13.5 to 22.2. The same job varies by a third between two hosted runners:
in run [50199135627](https://github.com/martinfrancois/seizurecheck/actions/runs/50199135627)
four Windows remainders of the same revision took 13.1 to 21.7 minutes.

Two settings were measured on the hosted runners in that run and dropped. Turning off the
real-time scanning of Windows Defender changes nothing, because it is already off on the
`windows-2025` image. Building without incremental compilation on Linux compiled the unit tests in
6.8 and 6.2 minutes against 6.4 and 7.3 with it, inside the spread between runners.
