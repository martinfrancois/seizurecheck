---
status: accepted
date: 2026-12-09
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The hosted jobs run the checks in parts side by side

Narrowed by
[ADR 0411](0411-the-unit-tests-of-the-core-run-in-a-part-of-their-own-on-every-platform.md), under
which every platform runs the unit tests of the core alone in the part `remainder` and the other
remaining core tests in part 0. Narrowed by
[ADR 0464](0464-a-change-of-markdown-alone-is-checked-on-linux-only.md): for a change of Markdown
alone, the macOS and Windows checks pass without a part.

## Context and Problem Statement

Since the repository is public, the ruleset on `main` holds every merge until `Check on
ubuntu-24.04`, `Check on macos-15` and `Check on windows-2025` pass on a branch that is up to date
with `main`
([ADR 0295](0295-the-public-repository-requires-the-three-platform-jobs-before-a-merge.md)). Each
was one job that ran `ci/check.sh`, so the slowest of the three was the wait before every merge.

The jobs could not finish within their limits of 30 minutes for a pull request and 120 minutes for
a run with the harmless footage. On `main`, the macOS job of run
[48251730491](https://github.com/martinfrancois/seizurecheck/actions/runs/48251730491) was stopped
at 120 minutes inside the `pattern` test program: the `flash` program had taken 1,499 s and the
`pattern` program had run for 86 minutes.
[Pull request 629](https://github.com/martinfrancois/seizurecheck/pull/629) raises the limits to
180 and 240 minutes. The hosted runners have 4 processors
(Linux and Windows) and 3 (macOS), and the complete check needs about 100 minutes of a 4-processor
runner, almost all of it in the `flash` and `pattern` test programs of the core. How do the three
required checks pass in about 20 minutes without leaving out a check?

## Decision Drivers

* Every check of `ci/check.sh` still runs on every pull request on each platform it ran on
  before: the checks that compile and run the code on all three, the ones that read text on
  Linux. A failure of any still fails the required check of that platform.
* A test that is added later runs without anyone changing the workflow.
* The required checks keep their names, which the ruleset lists.
* No test changes what it checks. The memory limit of the analyses and the shared Trace analyses
  of the `flash` program stay as they are
  ([ADR 0129](0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md),
  [ADR 0190](0190-the-trace-tests-start-workers-in-proportion-to-the-test-memory-limit.md)).
* An established tool comes before our own code
  ([Dependencies](../agents/dependencies.md#established-solutions-before-own-ones)).
* The runners cost nothing on a public repository. The account runs at most 5 macOS jobs at a time.

## Considered Options

* Parts chosen by test names, one runner each, and a job per platform that checks every part
* Parts by cargo-nextest's partitions
* One job per test program
* One job per platform with a longer time limit
* Larger runners
* Fewer tests on macOS and Windows

## Decision Outcome

Chosen option: "Parts chosen by test names, one runner each, and a job per platform that checks
every part", because it is the only option that keeps every check where it ran, needs no change
to how a test runs, and brings Linux and Windows from about two hours to 33 to 47 minutes.
The longest macOS job took 32 minutes in the five-part trial.

`ci/check.sh` keeps three groups of filters on test names. Part `n` from 1 to 3 runs
`cargo test --locked -p seizurecheck-core` with the filters of group `n` and a `--skip` for every filter of
an earlier group. Linux and macOS run the remaining core tests in part 0, with a `--skip` for every filter.
Windows runs those tests in the `remainder` job. Part 0 runs all tests in
every other workspace crate without filters, plus the remaining checks. So each test runs in exactly one part, whatever its name, and
a filter that matches nothing only moves time between parts. The groups follow the test modules
that the hosted runs measured as slowest; the Trace tests of the `flash` program stay in one
group, because they share one computation of the Trace analyses.

The job `part` of `ci.yml` runs each part of each platform on a runner of its own. The job
`Check on <os>` waits for all of them, also when one fails, and passes only when the latest
attempt of each part that `ci/check.sh parts` names passed on its platform. A part missing from
the workflow's matrix therefore fails the required check.

The test of the synthetic pattern set ran for 25 to 31 minutes alone, longer than any part
should, and the same four processors gain nothing from running pieces of it side by side. It is
four tests now, each over every fourth test of the set, in three different parts, and a fifth
test checks that the shares hold every test of the set once.

A group that holds no filter would run every test of the later parts again, so `ci/check.sh`
stops with an error for it, and it refuses a part number it does not have.

`ci/check.sh` and `ci/check.sh platform` without a part still run everything in one go, as
`ci/run` does locally.

### Consequences

* Good, because a platform takes as long as its longest part instead of the sum of all.
* Good, because a failing part names its platform and its group in the job's name.
* Bad, because the five-part trial compiled the workspace in every part: about 1.5 minutes on Linux and 2 to 4.5
  minutes on Windows, about 2 minutes less on Windows with the cache of
  [ADR 0374](0374-the-macos-and-windows-jobs-restore-the-compiled-dependencies-from-a-cache.md).
* Bad, because one run needs four macOS slots. Two overlapping runs still queue on macOS.
* Bad, because the Trace group is one computation. It took 18 to 24 minutes on a 4-processor
  runner in the five-part trial.
* Bad, because a renamed test module moves its tests into part 0, which then takes longer, until
  someone changes the filters.
* Neutral, because the required checks report only once every part of every platform ended,
  which is when the merge could happen anyway.
* Neutral, because a part gets 90 minutes before GitHub stops it instead of the 180 the one job
  had. The slowest part of any trial took 47 minutes, and a stuck part gives its runner, which
  may be one of the five for macOS, back after 90 minutes instead of 180.

### Confirmation

`ci/check.sh parts` prints the parts. The job `Check on <os>` of a hosted run lists each part with
its conclusion. The xtask test `the_part_jobs_run_every_part_the_check_script_names` fails when
the matrix of the job `part` differs from what `ci/check.sh parts` prints.
`synthetic::the_shares_hold_every_test_of_the_set_once` fails when the shares leave out a test of
the set or hold one twice. The xtask test
`a_manual_ci_run_can_check_the_real_footage_whole_on_every_platform` reads the footage steps from
the job `part` and fails when they can run outside part 0.

## Pros and Cons of the Options

### Parts chosen by test names, one runner each, and a job per platform that checks every part

The filters are libtest's own: a name filter and `--skip`, which `cargo test` passes to every test
program.

* Good, because the parts are complete and disjoint by how the filters are built.
* Good, because each test program still runs its tests in one process, so the memory limit and
  the shared analyses work as before.
* Bad, because the groups are ours to keep balanced.

### Parts by cargo-nextest's partitions

cargo-nextest (3,443 stars) splits the tests with `--partition hash:<n>/<count>` and runs each in
a process of its own.

* Good, because it is the established tool, and the partitions need no filters of ours.
* Bad, because the 16 tests that read the Trace analyses would each compute all 334 of them again,
  which takes 18 minutes or more on a runner.
* Bad, because the memory limit is shared by the analyses of one process. Run per process, the
  `pattern` program took 2,368 s against 2,233 s under `cargo test`
  ([ADR 0316](0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md)).

### One job per test program

A matrix entry for each `--test` target of the workspace.

* Good, because it needs no name filters.
* Bad, because the `pattern` program alone ran for more than 86 minutes on macOS.
* Bad, because a new test program needs a new matrix entry, or it runs nowhere.

### One job per platform with a longer time limit

What pull request 629 does: one job per platform, with a limit of 180 minutes.

* Good, because the workflow stays as it is.
* Bad, because every merge waits two hours or more.

### Larger runners

GitHub's larger runners with 8 or more processors.

* Good, because each test program gets more processors.
* Bad, because they are billed on public repositories too, which is a cost decision for
  martinfrancois.
* Neutral, because the parts can still run on them.

### Fewer tests on macOS and Windows

Run the decoder and command tests on macOS and Windows and the analysis tests only on Linux.

* Good, because it is the cheapest.
* Bad, because identical verdicts on every platform are shown by running the same tests there
  ([Testing](../agents/testing.md#tests-give-the-same-result-everywhere)).

## More Information

Before, one job per platform
([run 48265705648](https://github.com/martinfrancois/seizurecheck/actions/runs/48265705648),
[pull request #629](https://github.com/martinfrancois/seizurecheck/pull/629)) took 114 minutes
on Linux, 123 on macOS and 124 on Windows. The `pattern` program of the core took 4,418, 5,049
and 4,998 seconds of that, the `flash` program 1,732, 1,735 and 1,597.

Minutes of each part in the five-part Linux and Windows trial
([48338300537](https://github.com/martinfrancois/seizurecheck/actions/runs/48338300537)), with
the cache of ADR 0374 on Windows:

| Platform | Part 0 | Part 1 | Part 2 | Part 3 | Part 4 |
| --- | --- | --- | --- | --- | --- |
| Linux | 23.2 | 36.2 | 21.9 | 26.4 | 22.7 |
| Windows | 32.6 | 32.4 | 26.3 | 31.6 | 26.6 |
| macOS | 28.8 | 32.1 | 22.9 | 30.0 | 23.5 |

The macOS row comes from [run 48405283471](https://github.com/martinfrancois/seizurecheck/actions/runs/48405283471).
Four macOS jobs started together. Part 4 waited 23 minutes for a runner, so the required checks
reported at 46 minutes 49 seconds. Linux and macOS use four parts. In the [first optimized trial](https://github.com/martinfrancois/seizurecheck/actions/runs/48437339954),
Windows part 0 spent 6m12s on the remaining flash tests and 4m43s on the remaining pattern
tests after over ten minutes of setup and compilation. A fifth Windows runner handles those core
tests alongside the tests of the remaining workspace packages.

In the [first pull-request run](https://github.com/martinfrancois/seizurecheck/actions/runs/48442909402),
all 13 parts started within four seconds. Both native platforms missed the dependency cache.
Part 0 took 15m16s on macOS and 14m33s on Linux. Part 3 finished in 7m52s and 7m35s respectively.
The generated digest and motion tests moved to part 3. Windows part 1 took 13m44s, so its share
of the synthetic test set moved to part 2, which finished in 9m52s.

The slowest part of three earlier runs, whose groups differed a little, took 33.0, 33.6 and 39.8
minutes on Linux and 41.0, 40.7 and 46.6 on Windows
([48303829173](https://github.com/martinfrancois/seizurecheck/actions/runs/48303829173),
[48317644674](https://github.com/martinfrancois/seizurecheck/actions/runs/48317644674),
[48327558738](https://github.com/martinfrancois/seizurecheck/actions/runs/48327558738)). Part 1
took 28.2 minutes on Linux in the second of them and 39.8 in the third, with the same tests: the
speed of a hosted runner varies by that much. macOS was left out of these runs, because the
release of 0.1.0 needed the account's five macOS runners.

The groups follow the time the tests that ran over a minute held a test thread, summed per part
from the logs. In run 48317644674 parts 1 to 4 held 6,652, 7,576, 2,761 and 4,067 thread-seconds
on Windows, so the `default_viewing` and `motion` tests moved from group 2 to group 3; in run
48327558738 that gave 8,211, 5,871, 5,971 and 4,134, and one share of the synthetic set moved from
group 1 to group 3.

Splitting the `oscillation` tests by name was tried and dropped: the tests whose names start with
`st` or `mo` went to the group of `pulse::`, the rest stayed with a share of the synthetic set.
In two runs side by side
([48348203879](https://github.com/martinfrancois/seizurecheck/actions/runs/48348203879),
[48348220394](https://github.com/martinfrancois/seizurecheck/actions/runs/48348220394)) the
slowest part took 37.1 and 36.4 minutes on Linux and 45.0 and 40.3 on Windows, against 33 to 40
and 33 to 47 with whole modules, so it gained nothing beyond the spread between runners.

A larger memory limit for the tests was tried and dropped
([run 48276827269](https://github.com/martinfrancois/seizurecheck/actions/runs/48276827269)):
3,600 MB on Windows and 2,700 MB on macOS instead of 1,800 MB. The test seconds of a part went
from 1,538 to 1,302, 1,543 to 1,701, 1,507 to 989 and 1,301 to 1,447 on Windows, and 1,534 to
1,784 and 1,218 to 1,248 on macOS. On Linux, with the same settings in both runs, two parts went
from 1,004 to 1,199 and 1,829 to 1,297, so the change is inside the spread between runners.

### Linux and Windows use their remainder jobs for different tests

All 14 native jobs started within five seconds on the cold pull-request run. Windows
part 0 took 9m56s and its remainder took 4m27s. Two test programs in
`seizurecheck-testgen` took 40s of part 0.
The remainder already builds that crate for the core tests. It takes the complete package,
including its documentation tests. Part 0 still builds every Clippy target and caches the
compiled dependencies. [Pull-request run](https://github.com/martinfrancois/seizurecheck/actions/runs/48543679408)

On the warm run of the same revision, Linux part 2 took 10m02s and its remainder took
3m59s. Both build the pattern test program, so the remainder takes its 12 frame-rate cases
and six motion cases. The other platforms keep these cases in part 2.
[Branch run](https://github.com/martinfrancois/seizurecheck/actions/runs/48540273131)
