---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The memory limit of the test analyses can be raised from the environment

Narrowed by
[ADR 0190](0190-the-trace-tests-start-workers-in-proportion-to-the-test-memory-limit.md):
the Trace tests of the flash program start four threads per 1.8 GB of the limit, no longer four at
any limit.

Narrowed by
[ADR 0305](0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md):
when the variable is unset, the complete check takes its limit from the processors and the free
memory of the machine, and a test command started on its own keeps 1.8 GB.

## Context and Problem Statement

The flash and pattern test programs of the core decide the time of the full check. Both run their
analyses within a memory limit of 1.8 GB
([ADR 0118](0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md)),
so two analyses of 1920 by 1080 frames run at once, and each takes its memory's share of the
processors
([ADR 0129](0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md)): 11 or 12
threads on 24 processors. An analysis gains little beyond 4 to 8 threads. One clip on `main`
took 33.8 s on 4 threads, 26.0 s on 8, 22.8 s on 16 and 22.5 s on 24. So on a machine with more
memory than a hosted runner, most of the processors wait while the two analyses run. The limit
of 1.8 GB stays right for a hosted runner. How can a machine with more memory run more analyses
at once, without a change for anyone else?

## Decision Drivers

* Hosted CI and anyone who sets nothing see no change in the limits or the thread counts.
* No test changes what it checks, and no pinned result moves.
* One mechanism, one name and one place that reads it, for both test programs.
* A value the tests cannot read fails, so that nobody measures under a limit they did not mean.
* The threads of an analysis stay its memory's share of the processors (ADR 0129).

## Considered Options

* An environment variable in megabytes, read by both limiters
* A factor on the present limits
* A limit derived from the machine's memory
* No change

## Decision Outcome

Chosen option: "An environment variable in megabytes, read by both limiters", because it changes
nothing unless set, and a person who knows how much memory a machine can spare states it in the
unit they think in.

* `crates/seizurecheck-core/tests/memory_limit/mod.rs` reads `SEIZURECHECK_TEST_MEMORY_MB`, a whole
  number of megabytes of 1,000,000 bytes, once per test program. Unset, the limit is 1.8 GB. A
  smaller value lowers it, for a machine with less memory. Any
  other value, such as `5.4`, `5400MB`, `0` or an empty string, panics with the value it read,
  so every test that analyses through the limit fails.
* `tests/flash/support.rs` uses that limit in bytes, as before. `tests/pattern/support.rs` counts
  pixels times rule sets and scales its count of two 1920 by 1080 frames under four rule sets by
  the limit over 1.8 GB, so at 1.8 GB its count is exactly the old one.
* `ci/run` passes the variable into the container, as it does `CARGO_BUILD_JOBS`.
* For a machine with 24 processors and 30 GB that runs up to five checks side by side, with
  about 9 GB in use by other work, 5,400 MB is the value to set. At its peak of 3.71 GB, five runs
  hold 18.6 GB, and with the 9 GB that leaves 2.4 GB of 30 GB. The peak counts the test program
  only, not a compiler of another check that runs at the same moment, and five programs rarely
  reach their peaks together. 7,200 MB took another 20 s off the pattern program, but at 4.35 GB
  five runs would hold 21.8 GB, and with the 9 GB that is more than the machine has. 3,600 MB
  leaves 7 GB free and gains little.

### Consequences

* Good, because at 5,400 MB the pattern program took 260 to 276 s, against 356 to 471 s on `main`,
  with every test passing. In each round of measurements every limit of 5,400 MB or more beat
  `main` on the pattern program.
* Good, because a machine that leaves the variable unset, such as a hosted runner, keeps the
  limits and thread counts of `main` exactly.
* Bad, because the flash program gains less: 308 to 315 s at 5,400 MB, against 324 to 447 s on
  `main`, inside the noise of a shared machine. Its longest test, the Trace tests of
  `tests/flash/trace.rs`, shares its videos among four threads, so at most four analyses of
  Trace's videos run at once, and a larger limit gives each of them fewer threads.
* Bad, because the peak memory grows with the limit: from 1.7 GB in the pattern program and 1.8
  to 2.1 GB in the flash program on `main` to 3.3 and 3.7 GB at 5,400 MB. A machine that sets it
  must have that memory free.
* Neutral, because the CPU time stays between 2,400 and 2,900 s per program at every limit; it
  varies with the load of the machine more than with the limit.
* Neutral, because each analysis then runs on fewer threads, which the thread tests already show
  gives the same result.

### Confirmation

The tests in `crates/seizurecheck-core/tests/memory_limit/mod.rs` check that an unset variable keeps
1.8 GB and which values fail. `SEIZURECHECK_TEST_MEMORY_MB=5.4 ci/run cargo test -p seizurecheck-core
--test pattern rule_sets` fails with the message that names the value. The digest tests and
`every_number_of_threads_gives_the_same_analysis` in `tests/flash/generated_digest.rs` and
`every_number_of_threads_gives_the_same_analysis_of_patterns` in `tests/pattern/synthetic.rs` pin
the results at any limit.

## Pros and Cons of the Options

### An environment variable in megabytes, read by both limiters

`SEIZURECHECK_TEST_MEMORY_MB` sets the limit of both test programs; unset, it is 1.8 GB.

* Good, because the default stays as it is, on hosted CI and everywhere else.
* Good, because a whole number of megabytes needs no decimal parsing and no unit suffix.
* Bad, because the pattern program has to scale its count of pixels by the limit, since its
  estimate counts pixels and not bytes.

### A factor on the present limits

A variable such as `SEIZURECHECK_TEST_MEMORY_FACTOR=3` multiplies both limits.

* Good, because both limiters scale by the same factor without a unit.
* Bad, because the person setting it has to know the default to know what memory a factor means.

### A limit derived from the machine's memory

The tests read the machine's free memory and take a share of it.

* Good, because nobody has to set anything.
* Bad, because the free memory differs from run to run and from platform to platform, so the
  same commit would schedule its analyses differently, and a hosted runner would no longer see
  1.8 GB.
* Bad, because reading the free memory needs code per operating system or a new dependency.

### No change

Both limits stay fixed at 1.8 GB.

* Good, because nothing changes.
* Bad, because the two programs keep most of a large machine idle for minutes of every full
  check.

## More Information

Measured on 15 November 2026 in the CI container on an x86-64 Linux machine with 24 processors and
30 GB, shared with other work. Each run is `cargo test -q --locked -p seizurecheck-core --test
pattern` or `--test flash` after a build, so no run includes a build. Wall time is the run's;
CPU time is user plus system time of cargo and the test program; peak memory is the highest
`VmHWM` of the test program, sampled every half second. The load is the one-minute load average
at the start and the end of the run. `main` is af3665b. Every run passed all its tests. Each
configuration but 9,000 MB ran twice, in two rounds that each went through `main` and the
limits in turn. Peak memory is in decimal gigabytes.

The pattern program, `cargo test -p seizurecheck-core --test pattern`:

| Limit (MB) | Round | Wall (s) | CPU (s) | Peak (GB) | Load at start, end |
| --- | --- | --- | --- | --- | --- |
| 1,800 (`main`) | 1 | 471 | 2,773 | 1.68 | 25.05, 33.18 |
| 1,800 (`main`) | 2 | 356 | 2,419 | 1.68 | 13.33, 13.77 |
| 3,600 | 1 | 433 | 2,868 | 2.44 | 31.27, 32.57 |
| 3,600 | 2 | 382 | 2,870 | 2.35 | 18.79, 26.95 |
| 5,400 | 1 | 276 | 2,844 | 3.23 | 34.84, 38.36 |
| 5,400 | 2 | 260 | 2,847 | 3.26 | 14.89, 30.39 |
| 7,200 | 1 | 243 | 2,793 | 4.00 | 18.33, 25.10 |
| 7,200 | 2 | 240 | 2,804 | 4.00 | 28.74, 25.70 |
| 9,000 | 1 | 257 | 2,830 | 4.89 | 14.65, 19.93 |

The flash program, `cargo test -p seizurecheck-core --test flash`:

| Limit (MB) | Round | Wall (s) | CPU (s) | Peak (GB) | Load at start, end |
| --- | --- | --- | --- | --- | --- |
| 1,800 (`main`) | 1 | 447 | 2,769 | 2.06 | 33.18, 31.21 |
| 1,800 (`main`) | 2 | 324 | 2,500 | 1.83 | 13.77, 14.89 |
| 3,600 | 1 | 347 | 2,814 | 2.77 | 32.57, 34.84 |
| 3,600 | 2 | 361 | 2,886 | 2.78 | 26.95, 28.74 |
| 5,400 | 1 | 308 | 2,652 | 3.71 | 38.36, 18.33 |
| 5,400 | 2 | 315 | 2,743 | 3.69 | 30.39, 18.79 |
| 7,200 | 1 | 331 | 2,717 | 4.35 | 25.10, 14.65 |
| 7,200 | 2 | 311 | 2,589 | 4.27 | 25.70, 14.70 |
| 9,000 | 1 | 324 | 2,674 | 5.21 | 19.93, 14.37 |

The load of the shared machine swung between 13 and 38 during the runs, and it moved the times
more than some of the limits did: `main` took 471 s at a load of 25 to 33 and 356 s at 13 to 14.
Read a row against the row of `main` in the same round. Both programs have seven tests more with
this change, the tests of `tests/memory_limit/mod.rs`, which take no measurable time. They run in
`tests/documented_cases.rs` too, which takes in the flash tests' support.
