---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The command analyses on one thread per processor, and the core on one

Narrowed by [ADR 0200](0200-the-decoder-runs-on-one-thread.md): the decoder has no frame threads
of its own and runs on the command's decoding thread alone, so decoding and analysis together take
one thread more than the analysis.

Narrowed by [ADR 0385](0385-bound-pattern-area-before-classifying-motion.md). Independent groups of rule sets can share the processor budget, with a bounded queue of input pictures for each group.

Narrowed by [ADR 0580](0580-an-analysis-is-set-up-in-one-call.md): the number of threads is an
option of the call that sets up the analysis.

Narrowed by [ADR 0573](0573-the-frames-decoded-ahead-are-limited-in-bytes.md): up to
eight decoded frames wait for the analysis, fewer above 4096 by 2160 pixels, unless the parallel
schedule grants the longer queue.

Narrowed by [ADR 0684](0684-the-queues-of-the-first-pass-hold-one-batch.md): there is no
longer queue of decoded frames any more.

Narrowed by [ADR 0395](0395-frame-threaded-decoding-with-single-thread-fallback.md) and
[ADR 0603](0603-prores-decodes-on-several-threads-when-their-pictures-fit.md): a check that has at
least 4 threads and no time range decodes H.264, HEVC, VP9, AV1 and ProRes on several threads of the
decoder's own, ProRes only when the memory holds the pictures of those threads.

## Context and Problem Statement

The work on a frame now splits over threads, with the same result on any number of them
([ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)). Someone has to choose how many.
`seizurecheck-core` is a library: a program that embeds it may run several analyses at once, or have
threads of its own. The `seizurecheck` command checks one file and runs no other work of its own. Its
decoder already takes one thread per processor for frame threads
([ADR 0083](0083-decoders-run-bit-exact-with-frame-threads.md)), and decoding and analysis ran one
after the other on the main thread. How many threads does each use when nobody says?

## Decision Drivers

* A verdict is the same on every machine and for every number of threads.
* A library starts no thread its caller did not ask for.
* The command is as fast as the machine allows without options.
* A user can hold the analysis to fewer threads, for example on a shared machine.

## Considered Options

* One thread in the core, one per processor in the command, `--threads` to choose
* One thread per processor in the core too
* A fixed number of threads, such as 8
* One thread per processor in the command, but at most 8

## Decision Outcome

Chosen option: "One thread in the core, one per processor in the command, `--threads` to choose",
because only the caller knows what else it runs, and the command is the one caller that knows it
runs nothing else. What other programs run on the machine, neither knows.

* `Analyzer::new` works on the calling thread. `Analyzer::with_threads(n)` starts `n` threads that
  the analysis keeps until it is finished; one thread is the calling thread, with no thread
  started.
* The command takes `--threads N`, a whole number above 0, and without it uses
  `std::thread::available_parallelism`, which counts the processors the system lets the process
  use.
* The command decodes on a thread of its own, with at most two decoded frames waiting for the
  analysis and a third in the decoder, so that decoding and analysis overlap.
* The decoder's own frame threads stay as ADR 0083 set them.

### Consequences

* Good, because a library user gets one thread unless they ask, and the command needs no option to
  use the machine.
* Good, because `--threads 1` keeps the analysis on one thread, as in earlier versions, for
  whoever needs the machine for other work. Decoding still runs on a thread of its own, and the
  decoder keeps its frame threads.
* Bad, because the decoder's threads and the analysis threads add up to twice the processors while
  both are busy. The system shares the processors between them.
* Bad, because on a machine busy with other work, one thread per processor can take longer than
  fewer; I did not trace why. On the shared 24-core machine of `docs/performance.md`, 24 threads
  took 80 to 123% of the time of 8 before the pattern check, and 92 to 127% with it.

### Confirmation

`crates/seizurecheck-cli/tests/cli.rs` runs the command with `--threads 1` and `--threads 3` on the
same file and compares the reports, and refuses `--threads 0`.
`crates/seizurecheck-core/tests/flash/generated_digest.rs` has
`every_number_of_threads_gives_the_same_analysis`.

## Pros and Cons of the Options

### One thread in the core, one per processor in the command, `--threads` to choose

`Analyzer::new` stays on the calling thread, and the command passes the number of processors, or
the number `--threads` gives, to `Analyzer::with_threads`.

* Good, because each default follows from who calls.
* Bad, because a library user who wants the speed has to ask for it.

### One thread per processor in the core too

`Analyzer::new` itself starts one thread per processor, and `--threads` only lowers it.

* Good, because every caller is fast without asking.
* Bad, because a program that runs several analyses at once starts one set of threads per analysis
  without knowing.

### A fixed number of threads, such as 8

The core and the command take the same number of threads on every machine, unless asked for
another.

* Good, because a run takes the same threads on every machine.
* Bad, because the results are the same on any number of threads anyway, so a fixed number buys
  nothing and leaves larger machines idle or crowds smaller ones.

### One thread per processor in the command, but at most 8

The command takes one thread per processor up to 8, and `--threads` sets any number.

* Good, because on the shared 24-core machine 24 threads were slower than 8 on some pictures, up to
  127% of the time of 8 on red flashes of sRGB with the pattern check.
* Bad, because those measurements ran on a machine shared with other work, at a load of 4 to 18,
  and 24 threads were also faster than 8 on others, down to 80% of its time before the pattern
  check and 92% with it. A cap would fix a number that fits one busy machine, and leave a quiet
  machine with more processors idle. Whoever shares their machine passes `--threads`.

## More Information

[docs/performance.md](../performance.md) holds the measurements of the command and of the core on
1, 8 and 24 threads.
