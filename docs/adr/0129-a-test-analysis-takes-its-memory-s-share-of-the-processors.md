---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's standing instruction to have the pull requests reviewed and merged"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A test analysis takes its memory's share of the processors

Narrowed by
[ADR 0187](0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md):
the share is of the limit the environment sets, so a larger limit runs more analyses at once on
fewer threads each.

Narrowed by [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md):
the estimate takes 63 bytes per pixel and rule set, so an analysis of a Trace video comes to
896 MB, not 871 MB, and it still takes 11 threads on 24 processors. Later rules added more terms:
`crates/seizurecheck-core/tests/flash/support.rs` holds the estimate of today.

## Context and Problem Statement

The flash and pattern test binaries of the core run their analyses within a memory limit:
[ADR 0118](0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md) lets
the flash tests hold 1.8 GB at once, and the pattern tests hold two frames of 1920 by 1080 under
four rule sets. So only two analyses of Trace's videos or of the synthetic pattern set run at once,
and each ran on the calling thread alone, as
[ADR 0125](0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md) has the
core do unless asked. These two binaries decide the time of the full check: on a quiet 24-processor
machine they took 530 s and 428 s, while most processors stayed idle.
[ADR 0128](0128-commands-that-run-side-by-side-share-the-processors-equally.md) asks that what
runs side by side start no more threads than there are processors. How many threads does an
analysis in these tests take?

## Decision Drivers

* The thread count changes no result, and the thread tests still compare against one thread.
* The analyses that run at once start no more threads than there are processors.
* The memory limits stay as they are.
* One rule in each test support, not a number at each test.

## Considered Options

* The share of the processors that the analysis holds of the memory limit
* One thread per processor for each analysis
* One thread, as before

## Decision Outcome

Chosen option: "The share of the processors that the analysis holds of the memory limit", because
the memory limit already decides which analyses run at once, so their shares of it add up to at
most all the processors.

* An analysis without a thread count of its own, through `analyse_frames_with_patterns` or
  `analyse_frames` in `tests/flash/support.rs` and `analyse_frames` in `tests/pattern/support.rs`,
  takes the processors times its share of the limit, rounded down, at least one thread. An
  analysis of a Trace video, 871 MB by the estimate in `tests/flash/support.rs`, takes 11 threads
  on 24 processors; a small test video takes one.
* `analyse_frames_on_threads` still takes the number its caller gives, for the thread tests.

### Consequences

* Good, because the flash test binary took 254 s instead of 530 s and the pattern test binary 191 s
  instead of 428 s on a quiet machine.
* Bad, because the tests that run beside these analyses without holding memory, on one thread
  each, still come on top, and so do the thread tests, which ask for 2, 3 and 16 threads; the one
  of the pattern tests runs four tests at once. So a binary can for a while start more threads
  than there are processors.
* Neutral, because the large test analyses now run the bands of
  [ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md) on several threads, so more tests
  than the thread tests go through them.

### Confirmation

`every_number_of_threads_gives_the_same_analysis` in `tests/flash/generated_digest.rs` and
`every_number_of_threads_gives_the_same_analysis_of_patterns` in `tests/pattern/synthetic.rs`
compare 2, 3 and 16 threads against one. The digest tests pin the results.

## Pros and Cons of the Options

### The share of the processors that the analysis holds of the memory limit

The thread count of an analysis is the processors times its estimated bytes, or pixels, over the
limit of its binary, rounded down, and at least one.

* Good, because the analyses that hold memory at once together take at most all the processors.
* Good, because the rule sits next to the memory limit it divides.
* Bad, because a test that holds no memory share runs on top of it.

### One thread per processor for each analysis

Every analysis without a thread count of its own takes one thread per processor.

* Good, because it is one call to `available_parallelism`.
* Bad, because two analyses at once start twice as many threads as there are processors, beside
  the other tests, which ADR 0128 rules out for commands side by side.

### One thread, as before

Every analysis works on the calling thread, as `Analyzer::new` does.

* Good, because nothing changes.
* Bad, because two analyses at once leave 22 of 24 processors idle while the binaries decide the
  time of the full check.

## More Information

Both binaries, `cargo test -p seizurecheck-core --test flash` and `--test pattern` in the CI
container, one run of each build in turn on the shared 24-processor machine of
[docs/performance.md](../performance.md), with the pattern check on bands of ADR 0126 in both
builds. Without this change the flash binary took 530 s, at a one-minute load average of 1.2 at
its start, and the pattern binary 428 s, at 3.3. With it, 254 s at 3.1 and 191 s at 7.1. Sampled
each minute, the one-minute load average stayed at 1.2 to 6.3 for the build without the change and
5.3 to 7.5 with it.
