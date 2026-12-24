---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An analysis is set up in one call

## Context and Problem Statement

An analysis was built from the rule sets, the viewing condition and the format, and then changed by
further calls: one for the threads, one for the time range, and on the analysis of the command three
more for its queue, its pattern workers and the recent frames it keeps. Each had to come before the
first frame. A late time range was an error at run time, and a late queue size was ignored without a
word. The time range also undid work the constructor had done: the first pass over the patterns was
set up and then thrown away
([issue 467](https://github.com/martinfrancois/seizurecheck/issues/467)).

How does a caller say what an analysis reads and what it may use?

## Decision Drivers

* No call depends on being made before the first frame.
* A setting that comes too late is not ignored in silence.
* The short form stays short: most callers, above all the tests, want the whole video on one thread.
* The core and the decoder are set up the same way.

## Considered Options

* A struct of options that the constructor takes
* A builder
* More arguments of the one constructor

## Decision Outcome

Chosen option: "A struct of options that the constructor takes", because it makes a late setting
impossible to write, and `seizurecheck-decode` already opens a file this way, with `Options` and
`open_with`.

* `Analyzer::new` takes the rule sets, the viewing condition and the format, and analyses the whole
  video on the calling thread. `Analyzer::with_options` also takes `AnalyzerOptions`: the time range,
  the margins read around it, the threads and `flash_maps`, whether to keep the maps of
  [ADR 0591](0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md).
* Without stated margins, a range is read with those its rule sets need. A caller used to compute them
  and could pass too little by mistake.
* `ParallelAnalyzer::with_options` is the only way to set up the analysis the command uses. Its
  `ParallelOptions` hold the time range, the threads, the queue, the pattern workers, the memory
  for pictures and recent frames, and `flash_maps`. It has no margins, because it always reads those the rule sets need.
* The first pass that only holds patterns against bounds needs how long each picture is shown, and a
  range can cut the last one short. With a range, patterns are therefore measured in detail from the
  start, instead of a second analysis after the first gave up.
* The fields are public and the structs implement `Default`, so a caller names what differs and takes
  the rest from `..Default::default()`.

### Consequences

* Good, because the compiler refuses a setting after the first frame, and the error for it is gone.
* Good, because a range no longer starts work that it then throws away.
* Bad, because a new option breaks a caller that names every field. Before 1.0.0 that is allowed
  ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)), and the crates are not published
  ([ADR 0406](0406-the-library-crates-are-not-published-before-1-0-0.md)).
* Neutral, because no verdict, message or option of the command changes.

### Confirmation

`crates/seizurecheck-core/tests/flash/time_range.rs` tests a range with stated margins and without.
The tests of `crates/seizurecheck-core/src/analysis/parallel.rs` hold the default options against
`Analyzer::new`, and check that a range turns the pass over the bounds off.

## Pros and Cons of the Options

### A struct of options that the constructor takes

`Analyzer::with_options(rule_sets, viewing_condition, format, AnalyzerOptions { threads, ..Default::default() })`.

* Good, because the settings can be built, compared and passed on as one value.
* Good, because it adds no type that exists only until the analysis starts.
* Bad, because the call is longer than a chain of two setters.

### A builder

`AnalyzerBuilder` collects the settings and its `build` gives the analysis.

* Good, because a new setting is one more method and breaks no caller.
* Bad, because every setting needs a field and a method, and the decoder, whose options came first,
  would still work the other way.

### More arguments of the one constructor

`Analyzer::new` takes the range, the margins and the threads after the format.

* Good, because there is one way to set up an analysis.
* Bad, because each of the many tests would pass three values it does not care about, and two of them
  as a bare `None`.
