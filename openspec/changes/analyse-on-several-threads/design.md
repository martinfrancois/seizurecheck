# Design

## Context

See proposal.md for why. ADR 0053 makes every comparison an integer one, so a result can only
depend on the number of threads through the order in which partial results are combined.

## Goals / Non-Goals

**Goals:**

- The stages before counting on all threads, with results that can't depend on the threads.
- Decoding and analysis at the same time in the command.

**Non-Goals:**

- Counting, the admission rules and the area stage on several threads. Their structure waits for
  the motion design of issue 37.
- More decoder threads, or a change to how the decoder works.

## Decisions

- Bands of 16 whole rows, the same for every number of threads, from rayon's ordered parallel
  iterators. Each band writes its own pixels, and what each band found comes back in band order.
  ADR 0124 weighs one part per thread and tiles.
- One thread in the core unless asked, one per processor in the command. ADR 0125 weighs a
  default in the core and a fixed number.
- The decoder runs on a scoped thread and hands frames over a channel that holds two. The
  `VideoFile` comes back from the thread when it ends, so the notes and the end time are read as
  before.

## Risks / Trade-offs

- [A later stage combines band results in another order] → `bands.rs` returns results in band
  order and is the only place that splits a frame, and
  `every_number_of_threads_gives_the_same_analysis` compares the whole analysis on 1, 2, 3 and
  16 threads.
- [Decoder threads and analysis threads together ask for twice the processors] → The system
  shares them, and `--threads` holds the analysis to fewer.
