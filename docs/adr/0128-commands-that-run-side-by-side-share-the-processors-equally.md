---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Commands that run side by side share the processors equally

## Context and Problem Statement

Since [ADR 0125](0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md) the
command analyses on one thread per processor unless `--threads` says otherwise, because only the
caller knows what else it runs. Two callers in this repository run several commands at once and
passed no `--threads`: `cargo xtask real-footage` runs four files side by side, and each test file
of the command runs its tests side by side, one per processor. On a 24-processor machine that made
four commands of 24 threads each, or up to 24 commands of 24 threads each. The machine, shared
with other work, ran at a load average of 46 to 53 after ADR 0125 was merged. How many
threads does a caller give each command it runs beside others?

## Decision Drivers

* The commands of one caller together start no more threads than there are processors.
* A command that runs alone still uses every processor.
* The thread count changes no result, so the choice may only change how long a run takes.
* One rule per caller, in one place, not a number at each call.

## Considered Options

* An equal share, fixed when the command starts
* A share of what is free when the command starts
* One thread for each command
* No `--threads`, as before

## Decision Outcome

Chosen option: "An equal share, fixed when the command starts", because it keeps the commands of a
caller within the processors whatever order they start and end in, and needs no count of what
runs at the moment.

* `cargo xtask real-footage` gives each command beside others the processors divided by the jobs,
  at least 1: 6 threads each for four files on 24 processors. A file that runs alone, with frames
  larger than 1080p, gets every processor.
* Its default of four jobs drops to one per processor on fewer than four processors, so that each
  command has a processor. This changes the default of
  [ADR 0155](0155-the-real-footage-check-reads-time-ranges-side-by-side.md) on such machines only.
* `support::seizurecheck` in the command's tests gives each command the processors divided by the
  tests that run at once, `RUST_TEST_THREADS` or one per processor, at least 1.
  `support::seizurecheck_as_given` passes the arguments as they are, for a test that needs its exact
  arguments or a command that runs alone, such as the Trace sample test, the only test of its
  file.

### Consequences

* Good, because the commands of one caller no longer start several times as many threads as there
  are processors.
* Bad, because a command keeps its share when the others end, so the last commands of a run, or a
  test file with fewer tests than processors, leave processors idle.
* Bad, because the share counts only this caller's commands; other work on the machine still
  shares the processors with them.
* Neutral, because the test binaries of the core need nothing: `Analyzer::new` analyses on the
  calling thread, and their tests analyse on one thread, except the thread tests and a few tests
  that start a handful of threads of their own.

### Confirmation

`the_commands_side_by_side_start_no_more_threads_than_there_are_processors` in
`xtask/src/footage.rs` checks the default jobs and the threads per command.
`the_number_of_threads_changes_no_result` in `crates/seizurecheck-cli/tests/cli.rs` checks that the
thread count changes no report.

## Pros and Cons of the Options

### An equal share, fixed when the command starts

Each command gets the processors divided by the number of commands the caller runs at once at
most, at least 1, and keeps it to its end.

* Good, because the total stays within the processors at every moment.
* Good, because it is one division, known before the first command starts.
* Bad, because a command does not grow when others end.

### A share of what is free when the command starts

The caller counts the threads its running commands hold and gives a new command the processors
left over.

* Good, because the first command of a run gets every processor.
* Bad, because a command keeps what it got, so the first takes every processor and the ones after
  it get one each, and the run is as unbalanced as its start.
* Bad, because the caller needs a count shared between its threads.

### One thread for each command

Every command the caller runs beside others gets `--threads 1`.

* Good, because the total is the number of commands, never more.
* Bad, because four files side by side would use 4 of 24 processors.

### No `--threads`, as before

The caller passes nothing and the system shares the processors between all threads.

* Good, because nothing changes in the callers.
* Bad, because each command starts one thread per processor, so four files side by side start
  four times as many threads as there are processors.

## More Information

`cargo xtask real-footage --offline`, every file the cache holds in the default four jobs, 49
parts, on the shared 24-processor machine of [docs/performance.md](../performance.md), `main` at
a791e58 and then this change on top of it, before its review changed the arguments of one test of
the command and the type of a helper's result: 1,034 s, at a one-minute load average of 10.0 at
the start and 6.1 at the end, and 1,002 s, at 6.1 and 10.6. Every verdict is the same, and the
times of the parts add up to 1,936 s and 1,929 s. The files that run alone keep every processor.
The others went from 24 threads each to 6 and took about the same time, as ADR 0125 found that
more than 8 threads gain little or nothing.

The full `ci/run`, in turn, took 1,381 s and 1,379 s, at a one-minute load average of 5.4 to 19.2
and 6.3 to 13.8, sampled each minute. The command's tests analyse small files and take a few
seconds either way, and the Trace sample test took 85 s and 88 s. So the change takes back threads
and costs no time measured here.
