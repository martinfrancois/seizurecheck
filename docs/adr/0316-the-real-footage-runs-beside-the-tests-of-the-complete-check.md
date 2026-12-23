---
status: accepted
date: 2026-12-01
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The real footage runs beside the tests of the complete check

Narrowed by
[ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md),
which raises the memory counted for the footage from 6,000 MB to 8,600 MB, the command's own
estimate for its largest clip, because the command now refuses a file whose estimate the memory
does not hold, and by
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md), which raises
it to 9,600 MB with that estimate, and by
[ADR 0534](0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md), which raises it
to 10,400 MB.

## Context and Problem Statement

Where `SEIZURECHECK_FOOTAGE` names the directory of the real footage, the complete check runs
`cargo xtask real-footage --offline harmless` after every other platform check. On the eight
processors the development machine gives one complete check, two such checks on 1 December 2026
took 2,614 s and 2,800 s, and the footage step 712 s and 795 s of that. In the second, sampled
every 2 s, the eight processors were busy for these shares of each step:

| Step | Duration | Busy, of 8 | Idle, as seconds of all 8 |
| --- | --- | --- | --- |
| Footage | 792 s | 5.15 | 282 s |
| `pattern` test program | 1,320 s | 7.45 | 91 s, 86 s of it in its last 240 s |
| `flash` test program, its last 477 s | 477 s | 6.98 | 61 s |

The footage step checks its 2160p and 4K files one at a time first, and their decoding does not
keep every processor busy. The last tests of the `pattern` program run on fewer threads than
there are processors
([issue 323](https://github.com/martinfrancois/seizurecheck/issues/323)). How can the complete
check use those processors without leaving out any test?

## Decision Drivers

* Every test, and every harmless clip the footage directory holds, still runs in every complete
  check, and a failure of either still fails the check.
* The check stays within the memory the machine has: 31 GB and no swap on the development
  machine, with other checks beside it.
* An established tool comes before our own scheduling code
  ([Dependencies](../agents/dependencies.md#established-solutions-before-own-ones)).
* The log stays readable: the output of one step is not mixed with another's.

## Considered Options

* The footage runs beside the tests where the memory holds both
* The longest tests of a program start first, with cargo-nextest
* The longest tests of a program start first, in a second process of the program
* The flash and pattern programs run side by side
* The smoke test and the fuzz build run beside the tests
* Keep the order

## Decision Outcome

Chosen option: "The footage runs beside the tests where the memory holds both", because the
footage's idle share is the largest of the three, beside the tests each can use the other's
idle processors, and no test changes how it runs.

* After it has the test memory limit, `ci/check.sh` asks `cargo xtask footage-beside`. The task
  prints `beside` when the memory the process can still get, read as
  [ADR 0305](0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md) reads it,
  holds the tests and 6,000 MB for the footage, and `after` otherwise: on memory it cannot read,
  as on macOS and Windows, and under a limit the tests refuse. The tests count with their limit,
  and with 3,000 MB under a smaller one, because under 1.8 GB the pattern program held 2,803 MB
  at its peak (ADR 0305). An unset limit is the tests' own 1.8 GB. The constant `MOST_MEGABYTES`
  in `xtask/src/footage.rs` holds the 6,000 MB, next to the four files side by side it comes
  from. A task that fails fails the check.
* With `beside`, the script starts the footage step before `cargo test --locked --workspace`,
  with its output in a temporary file. After the smoke test it waits for the step, prints its
  output under `==> output of cargo xtask real-footage --offline harmless`, and fails with the
  step's exit code when it failed. With `after`, the step runs after the smoke test as before.
* The step runs in a process group of its own. When the script ends before the step, through a
  failing step or an interrupt, it stops the group, waits for it and removes the temporary file,
  so no footage process outlives the check.
* Only machines that set `SEIZURECHECK_FOOTAGE` change. In hosted CI the footage is a step of its own
  after `ci/check.sh`, and stays so.

### Consequences

* Good, because in the sampled parts of the check of the table, 434 s of the eight processors
  were idle: 282 s in the footage and 152 s in the tests. Beside each other, each can use the
  other's idle processors.
* Good, because the tests run as before: the same programs, the same order, the same memory
  limit.
* Bad, because the tests and the footage hold their memory at once. The free memory is read once,
  before either starts, and a check that starts at the same moment can find the same memory
  free, where ADR 0305 plans the test limit with half of it.
* Bad, because the footage's output appears after the smoke test, not where it ran, and a
  failing test leaves the footage's output unprinted. The failing test is the result that
  counts then.
* Neutral, because the tests slow while the footage runs beside them; the check as a whole is
  meant to end sooner.

### Confirmation

The unit tests of `room_beside` in `xtask/src/test_memory.rs` check when the footage fits beside
the tests. A complete check with `SEIZURECHECK_FOOTAGE` set prints which way the footage runs and the
memory it compared, `==> cargo xtask real-footage --offline harmless` where the step starts, and
ends with `All checks passed.` only when the footage passed. The times of the first complete
checks on the lane with this decision go to issue 323 beside the two above.

## Pros and Cons of the Options

### The footage runs beside the tests where the memory holds both

The script starts the footage step in the background before the tests and waits for it after the
smoke test, where the free memory holds both.

* Good, because the footage's idle processors and the tests' idle processors are both filled.
* Good, because it is a few lines of shell and a comparison of two numbers, and changes no test.
* Bad, because the memory of both is held at once.

### The longest tests of a program start first, with cargo-nextest

cargo-nextest (3,425 stars, release 0.9.152 on 13 November 2026) runs each test in a process of
its own and starts tests by a priority its configuration gives them. On four processors the 30
longest `pattern` tests got the highest priorities, and each of four test processes a quarter of
a 3,600 MB limit.

* Good, because it is the established runner and its order needs no code of ours.
* Bad, because it was slower: 2,368 s against 2,233 s under `cargo test` with one shared limit of
  3,600 MB. The memory limiter of the tests shares one limit among the analyses of one process
  ([ADR 0129](0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md)), so with a
  quarter each the analyses of one test waited for each other: the test
  `synthetic::every_test_of_the_set_gives_its_expected_verdicts_and_warnings` took 1,467 s
  against 722 s. Under `cargo test` the four processors were 97% busy already.
* Bad, because the flash tests share the Trace analyses of 334 videos within one process, which a
  process per test would compute again in each of the 16 tests that read them.
* Bad, because its test groups and `threads-required` count threads, not memory, so they cannot
  take the place of the test memory limit.

### The longest tests of a program start first, in a second process of the program

`cargo test` starts the tests of a program in the order of their names. A second process of the
same program could run the longest tests by name, with `--exact`, while the first skips them.

* Good, because the union of the two is every test, whatever the list of names says.
* Bad, because two processes share the limit only by halving it, which slowed the tests under
  nextest, and the gain is at most the `pattern` program's idle end, about 90 s on eight
  processors.
* Bad, because the list of names falls behind the tests unless something keeps it.

### The flash and pattern programs run side by side

Both programs start at once, each under half of the test memory limit.

* Good, because the flash program's idle share and the pattern program's idle end are filled.
* Bad, because each runs fewer analyses at once under half the limit, as above, and the idle
  time it could fill was 152 s in the check of the table, where the first part of the `flash`
  program was not sampled.

### The smoke test and the fuzz build run beside the tests

The two steps after the tests start with them.

* Good, because their time leaves the end of the check.
* Bad, because they took 2 s and 21 s to 26 s in the checks above, so they could save at most
  that, and the fuzz build would compile while the tests compile.

### Keep the order

The footage step runs after the smoke test, as before.

* Good, because nothing new can go wrong.
* Bad, because the idle processors stay idle: 434 s of the lane's eight in the check of the
  table.

## More Information

The table comes from the complete check of 1 December 2026 logged as `check-997b376b79e1`, run
with `SEIZURECHECK_TEST_MEMORY_MB=7200 CARGO_BUILD_JOBS=8 ci/run taskset -c 16-23 ci/check.sh` and
the footage directory set, with the busy share of processors 16 to 23 read from `/proc/stat`
every 2 s. The `flash` program had run for its first part before the sampling started.

The profiles of the two test programs on processors 12 to 15 at 3,600 MB used libtest's
`--report-time` output: `flash` took 917 s for 546 tests, `pattern` 2,233 s for 162 tests with
its four processors 97% busy, and its longest test, which starts by name order at 999 s, took
1,233 s. The nextest run used cargo-nextest 0.9.152 on the same processors.

If a complete check with the footage beside the tests does not end sooner than the two checks
above, at a comparable load, this decision is to be undone.
