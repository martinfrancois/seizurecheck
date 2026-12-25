---
status: accepted
date: 2026-12-25
decision-makers: ["implementing coding agent, under martinfrancois's instruction to implement the issues of the milestones up to 1.0.0"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The pinned baseline is measured with programs written for it

## Context and Problem Statement

[ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md) compares the head with
a pinned commit, 6643b6bf. To let both analyse the same pictures, the comparison copied the head's
speed examples and its picture generator into the checkout of the baseline.

[Issue 467](https://github.com/martinfrancois/seizurecheck/issues/467) changed how a program sets an
analysis up, and the examples with it. They no longer compile against the baseline, so no comparison
has run since ([issue 987](https://github.com/martinfrancois/seizurecheck/issues/987)). The baseline
moves only after full runs of a two-hour film, and the library's interface may change at any time
before 1.0.0, so this happens again with the next such change.

With which programs is the baseline measured?

## Decision Drivers

* A change to the library's interface must not stop the comparison.
* Both sides do the same work, or the comparison ends with an error.
* The pinned commit and the limits stay as they are.
* A comparison on a contributor's machine does the same as the hosted one.

## Considered Options

* Programs from a commit whose examples were written for the baseline, named beside it
* Copies of these programs kept in the repository
* The head's programs, with the calls that changed kept apart for each side
* A newer baseline

## Decision Outcome

Chosen option: "Programs from a commit whose examples were written for the baseline, named beside
it", because neither side then has to compile code written for the other, and it adds no second copy
of 1,300 lines.

`programs` in `docs/performance-baseline.toml` names a01530df. That commit added the comparison ten
hours after the baseline, and no other changed the examples before issue 467. It has all three
examples for the baseline's interface, with the digest of the pictures each analyses. The baseline
itself has no `film_speed`, and its two other examples print no digest.

The baseline keeps its own picture generator. The head's is no longer copied.

The digests now carry more weight. Before, both sides ran one source. Now each side has its own,
and the comparison ends with an error when a digest differs or is missing. The digest covers the
pictures, not the settings of the analysis, such as the length of a queue.

Any other commit given with `--base`, or as the input `base` of the workflow, is measured with its
own examples. `--base` knows the pinned commit by any name. The workflow knows it by its full hash,
because it chooses the programs before it checks out the baseline.

### Consequences

* Good, because no change to the head can stop the baseline from compiling.
* Good, because a change to a picture of the head, on purpose or not, ends the comparison with an error.
* Bad, because the pictures can't change while this baseline is pinned, unless somebody also writes
  programs for the baseline that draw the new ones, in a commit that stays reachable from `main`.
* Bad, because a commit from before a01530df can't be compared with `--base`: it lacks `film_speed`.
* Bad, because a change to the settings in the head's examples isn't noticed. Such a change needs the
  same look in review as a change to a limit.
* Bad, because the programs of a01530df print no peak memory. The head's memory is held by the ceilings of
  [ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
  alone, not by a share of the baseline's. The comparison ends with an error when the head doesn't print
  its peak on Linux, so a ceiling can't fall away unseen.
* Neutral, because a new baseline that has the three examples names itself in `programs`.

### Confirmation

`the_baseline_gets_the_programs_of_the_commit_named_for_it_and_none_of_the_head` and
`compare_suite_fails_when_input_digests_differ_or_are_missing_or_malformed` in
`xtask/src/benchmark.rs`, the test of the workflow in `xtask/src/main.rs`, and any run of
`.github/workflows/benchmark.yml`.

## Pros and Cons of the Options

### Programs from a commit whose examples were written for the baseline, named beside it

The comparison takes `crates/seizurecheck-core/examples` from the commit `programs` names and puts it
into the checkout of the baseline.

* Good, because the programs are fixed by their commit, as the baseline is.
* Bad, because a reader has to look in the history for what the baseline runs.

### Copies of these programs kept in the repository

A folder holds the three examples as the baseline needs them.

* Good, because the pictures can change on both sides in one pull request.
* Bad, because 1,300 lines that nothing in the repository compiles would sit beside almost the same
  lines. This stays the way out when the pictures have to change before the baseline moves.

### The head's programs, with the calls that changed kept apart for each side

The examples stay shared, and a small file for each side holds the calls that set an analysis up.

* Good, because the pictures can't differ.
* Bad, because the next change can touch a call that is not in that file, such as how a frame is
  made or handed over.

### A newer baseline

The pin moves to a commit with the new interface.

* Good, because nothing else changes.
* Bad, because the pin may move only after full runs of the film within 15 minutes, and a slowdown
  since the old one would become the new measure.

## More Information

This record narrows ADR 0405: its Layer 2 no longer stages the head's sources into the base.
