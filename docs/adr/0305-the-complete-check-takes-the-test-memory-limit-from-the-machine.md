---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The complete check takes the test memory limit from the machine

## Context and Problem Statement

The flash and pattern tests of the core run their analyses within a memory limit of 1.8 GB unless
`SEIZURECHECK_TEST_MEMORY_MB` names another
([ADR 0187](0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md)).
The two programs are 95% of the complete check
([issue 323 about the wait between a finished change and its verified merge](https://github.com/martinfrancois/seizurecheck/issues/323)).
Under 1.8 GB two analyses of 1920 by 1080 frames run at once, whatever the machine has. On eight
processors the flash program then kept 4.4 of them busy and took 744 s, where 7,200 MB kept 7.0
busy and took 505 s. Whoever ran the complete check had to know that and set the variable by
hand, and a run without it paid the difference every time. The issue asks for a limit that uses
the memory the machine has. Which limit should the complete check use when nobody names one?

## Decision Drivers

* A complete check with nothing set uses the processors the machine gives it.
* It must not take memory the machine lacks. The development machine has 31 GB and no swap, and
  several checks run on it side by side, each on processors of its own. A hosted runner has
  16 GB or less. A container may have a memory limit of its own.
* A limit somebody names still wins.
* A test started on its own, with `cargo test`, keeps 1.8 GB: ADR 0187's rule for everyone who
  sets nothing stays true outside the complete check.
* No test changes what it checks.

## Considered Options

* The complete check works the limit out from the processors and the free memory
* The test programs work it out themselves
* A fixed larger limit in `ci/check.sh`
* Leave it to whoever runs the check

## Decision Outcome

Chosen option: "The complete check works the limit out from the processors and the free memory",
because it uses what the machine has and plans with no more than half of what is free.

* `cargo xtask test-memory` prints the limit in megabytes: 900 MB for each processor the process
  may run on, at most half of the memory it can still get, at most its share of that memory by
  processors, at most 7,200 MB, and never less than the 1.8 GB every test gets today, also
  where that is more than the other bounds allow. It writes the processors and the memory it
  found to standard error, so the log of a check says why it ran under its limit.
* `ci/check.sh` calls it before the tests when `SEIZURECHECK_TEST_MEMORY_MB` is unset, and exports
  the result. A value the caller set stays as it is, an empty one too, which the tests refuse.
* The limit reaches every test program of the core that analyses through the limiter of the
  flash tests or of the pattern tests: `flash`, `pattern` and `documented_cases`.
* 900 MB per processor lets each processor run one analysis of one of Trace's broadcast videos:
  the flash tests estimate such an analysis, 1920 by 1080 under four rule sets, at 896 MB, and
  each analysis runs on at least one thread
  ([ADR 0129](0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md)). A larger
  limit would start more analyses than there are processors.
* 7,200 MB is the largest limit that was faster in ADR 0187's measurements on 24 processors:
  9,000 MB was no faster and held 0.9 GB more.
* Half of the memory the process can still get leaves room for a second check that starts at
  the same moment and reads the same number. Under a limit of 3,600 MB or more the two programs
  held up to 91% of it: 3,285 MB under 3,600 MB and 6,115 MB under 7,200 MB. Under 1.8 GB the
  pattern program held 2,803 MB, because an analysis larger than the limit runs alone.
* The share by processors is the memory the process can still get, times the processors it may
  run on, divided by the processors the machine has. Checks that each run on processors of their
  own, as the checks on the development machine do, then plan together with no more than is
  free, however many start at the same moment: with 21,600 MB free, one check on eight of 24
  processors and four checks on four each plan with 7,200 MB and four times 3,600 MB. That
  holds while every share is 1.8 GB or more. With 9,000 MB free the same five checks plan with
  3,000 MB and four times 1.8 GB, 10,200 MB together, because no check gets less than every
  test got before this decision. A check that may use every processor is bound by the half.
* The memory the process can still get is the `MemAvailable` line of `/proc/meminfo`, or what is
  left of a memory limit of its control group or of a group above it when that is less.
  `/proc/self/cgroup` names the group, `/proc/self/mountinfo` says where the tree of groups is
  mounted and at which group it starts, and each group states its limit and what it holds in
  `memory.max` and `memory.current`, or in the two files of version 1 of the control groups. The machine's processors are the `processor` lines of `/proc/cpuinfo`.
  Where `/proc/meminfo` is missing, as on macOS and Windows, the limit stays 1.8 GB.

This narrows ADR 0187. Its driver "hosted CI and anyone who sets nothing see no change" now
holds for a test program started on its own, not for the complete check on Linux. ADR 0187
rejected a limit derived from the machine for three reasons. The schedule of the analyses differs
from run to run: it does, and it changes no result, as that record's own thread tests show. A
hosted runner no longer sees 1.8 GB: a Linux runner with four processors and 16 GB gets 3,600 MB,
under which the two programs held 3.0 and 3.3 GB on four processors. Reading the free memory
needs code per operating system: only Linux reads it, from files the kernel writes.

### Consequences

* Good, because the flash program took 505 and 512 s under 7,200 MB on eight processors, against
  744 s under 1.8 GB, and the pattern program 1,376 and 1,346 s against 1,823 s. Every
  run passed all its tests.
* Good, because on four processors the flash program took 1,083 s under 3,600 MB, against
  1,353 s under 1.8 GB.
* Good, because whoever runs `ci/run` no longer has to know the value for the machine.
* Bad, because the check holds more memory: up to 6.1 GB under 7,200 MB, against 2.8 GB under
  1.8 GB.
* Bad, because checks that share their processors and start at the same moment each count the
  same free memory. Three such checks on eight shared processors of 24 could each plan with
  7,200 MB where 21,600 MB is free. Whoever starts several checks on the same processors sets
  `SEIZURECHECK_TEST_MEMORY_MB` for them. A limit of a control group that the process cannot see,
  as one above a container's own, is not counted either, and neither is one in a tree of
  groups whose path or mounted directory is not UTF-8 text.
* Bad, because on a busy machine the limit is below one analysis for each processor: with
  19,000 MB free, eight of 24 processors get 6,333 MB and four get 3,166 MB.
* Bad, because the Linux job of hosted CI no longer runs under the limit a contributor gets from
  a single `cargo test`.
* Neutral, because macOS and Windows keep 1.8 GB.

### Confirmation

The tests in `xtask/src/test_memory.rs` pin the limit for eight processors with room, for many
processors with room, for little free memory, for a part of the machine's processors, for few
processors and for a machine that does not report its memory, and they check that checks on
processors of their own plan together with no more than is free while their shares are above
1.8 GB, and with how much below that. They read `MemAvailable` from a sample of
`/proc/meminfo`, the processors from a sample of `/proc/cpuinfo`, the groups of a process from
samples of `/proc/self/cgroup` and `/proc/self/mountinfo`, among them a tree mounted from a
group below the top and the trees of version 1, and what a group leaves from samples of its two
files. The complete check prints the limit it took, with
the processors and the memory it came from, in its log.

## Pros and Cons of the Options

### The complete check works the limit out from the processors and the free memory

`ci/check.sh` asks `cargo xtask test-memory` for the limit when the environment names none.

* Good, because nobody has to know the right value for a machine.
* Good, because a single test command keeps the limit of ADR 0187.
* Bad, because two complete checks of one commit can run under different limits. No result
  depends on the limit.

### The test programs work it out themselves

`crates/seizurecheck-core/tests/memory_limit/mod.rs` reads the processors and the free memory.

* Good, because every way of starting the tests gets the larger limit.
* Bad, because a plain `cargo test` on a developer's machine would take several gigabytes
  without being asked.
* Bad, because the two test programs would each read the free memory at their own start.

### A fixed larger limit in `ci/check.sh`

`ci/check.sh` exports one value, such as 7,200 MB, on every machine.

* Good, because it is one line.
* Bad, because no fixed value fits both a hosted runner with four processors and 16 GB and a
  machine with 24 processors: 7,200 MB would start eight analyses on four processors.

### Leave it to whoever runs the check

The complete check keeps 1.8 GB unless the person who starts it sets the variable.

* Good, because nothing changes.
* Bad, because a check without the variable took 744 s for the flash program where 505 s was
  possible, and the person waiting has no way to know.

## More Information

Measured on 30 November 2026 in the CI container on an x86-64 Linux machine with 24 processors
and 31 GB, shared with other work at a load of 12 to 25. Times are the ones the test harness
prints. Peak memory is the highest resident size of the test program and CPU time its user and
system time, both sampled from `/proc` every two seconds. Every run passed all its tests.

Eight processors (16 to 23), the test programs `cargo test --workspace` builds, the same two
program files in every row:

| Limit (MB) | Flash (s) | Flash CPU (s) | Flash peak (MB) | Pattern (s) | Pattern CPU (s) | Pattern peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| 1,800 | 744.10 | 3,273 | 1,813 | 1,823.10 | 9,659 | 2,803 |
| 7,200 | 504.69 | 3,552 | 6,115 | 1,376.23 | 10,186 | 5,833 |
| 7,200 | 512.20 | 3,585 | 5,770 | 1,345.97 | 9,920 | 5,893 |

The rows at 7,200 MB are from the complete check of
[pull request 319 about the state of issues](https://github.com/martinfrancois/seizurecheck/pull/319)
and from the one complete check of
[pull request 326 about GIF and APNG files without their end mark](https://github.com/martinfrancois/seizurecheck/pull/326)
and
[pull request 325 about one complete check for several pull requests](https://github.com/martinfrancois/seizurecheck/pull/325).
The flash time at 1,800 MB is from a complete check of
[pull request 322 about the closed mark of an MPEG group](https://github.com/martinfrancois/seizurecheck/pull/322),
which changed the decoder only, and the pattern time at 1,800 MB from a run of that program
alone.

Four processors (12 to 15), the flash program `cargo test -p seizurecheck-core --test flash` builds:

| Limit (MB) | Flash (s) | Flash CPU (s) | Flash peak (MB) |
| --- | --- | --- | --- |
| 1,800 | 1,353.38 | 3,311 | 1,693 |
| 3,600 | 1,083.05 | 3,697 | 2,979 |

The pattern program took 2,995.70 s under 3,600 MB on those four processors and held 3,285 MB,
while builds and tests of other work ran on the same processors, so the time shows nothing; no
run under 1.8 GB stands beside it.

Twelve and 24 processors, which the issue names, were not measured again, because the machine
had no twelve processors without other work. Both get 7,200 MB when the memory allows it.
[ADR 0187](0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md)
measured that limit on 24 processors on 15 November 2026: the flash program took 471 and 356 s
under 1.8 GB and 243 and 240 s under 7,200 MB, the pattern program 447 and 324 s under 1.8 GB
and 331 and 311 s under 7,200 MB.
