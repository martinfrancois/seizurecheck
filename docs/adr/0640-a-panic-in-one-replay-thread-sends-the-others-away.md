---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A panic in one replay thread sends the others away

## Context and Problem Statement

The threads that replay the stretches of a video wait for each other up to three times: when each has
opened its reader, when each has probed its gaps, and when one of them has built the plans. They used
`std::sync::Barrier`, which goes on only when every thread has arrived. A thread that panics never
arrives. The others then waited for ever, and so did the command, which should have exited with 3
([issue 940](https://github.com/martinfrancois/seizurecheck/issues/940)).

How do the threads learn that one of them is not coming?

## Decision Drivers

* An internal error ends the check and reaches the caller with its own words.
* The replay does not get slower and its results stay the same.
* The core has no `unsafe` code.

## Considered Options

* A meeting point of our own that a panic marks
* Each thread catches its panic and still arrives at every barrier
* A crate with a barrier that can be cancelled

## Decision Outcome

Chosen option: "A meeting point of our own that a panic marks", because a thread cannot forget it: the
guard a worker holds from its first line marks the meeting point while the thread unwinds, wherever
the panic comes from.

* `Rendezvous` in `crates/seizurecheck-core/src/analysis/rendezvous.rs` counts arrivals under a mutex
  and waits on a condition variable, as `std::sync::Barrier` does. A replay waits at most three times
  per thread, not per frame.
* `wait` gives `None` when a thread panicked before all had met, and the caller returns.
* The thread that starts the workers holds a guard too. When the system starts no further thread, the
  workers that did start would otherwise wait for it.
* The caller joins the workers in the order it started them and passes on the first panic it finds. A
  `thread::scope` that finds a panic by itself replaces its words with "a scoped thread panicked".
* The command's reader of the replay reports its start to `progress` with `Once::call_once_force`.
  After a panic, `call_once` would panic in the next worker with words of its own.

### Consequences

* Good, because `progress` of `check_with` may panic on any thread and the check still ends.
* Bad, because a few lines repeat what the standard library's barrier does.
* Neutral, because workers that no longer wait for anyone finish the stretches that are left before
  the panic goes on.

### Confirmation

`a_panic_during_a_probe_ends_the_replay` and
`a_panic_while_one_worker_opens_its_reader_ends_the_replay` in
`crates/seizurecheck-core/src/analysis/replay.rs` run into their time limit with
`std::sync::Barrier`. `a_panic_before_any_meeting_sends_the_others_away` in `rendezvous.rs` covers
each of the three meetings. `a_panic_of_the_progress_in_the_replay_reaches_the_caller` in
`crates/seizurecheck-cli/tests/library.rs` checks a file whose replay runs on several threads.

## Pros and Cons of the Options

### Each thread catches its panic and still arrives at every barrier

A worker runs each part between two barriers under `catch_unwind`, waits as usual, and lets the panic
go on at its end.

* Good, because the barrier of the standard library stays.
* Bad, because every part between two barriers needs its own `catch_unwind`, and one that is
  forgotten brings the wait back.
* Bad, because the others go on with plans that the panic left incomplete.

### A crate with a barrier that can be cancelled

A dependency supplies the meeting point, and a guard of ours cancels it when a worker panics.

* Good, because the waiting itself is code that others use too.
* Bad, because a dependency has to be reviewed and updated for about 50 lines.

## More Information

Reconsider when the standard library has a barrier that reports a panic.
