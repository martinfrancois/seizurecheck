---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Long functions are split where each part can be checked alone, and Clippy's cognitive complexity lint stays off

## Context and Problem Statement

`Analyzer::count_runs` decided the counts, the failures and the relaxed tier of every rule set
in one function of 211 lines.
`rust-code-analysis-cli` 0.0.25 gave it a cognitive complexity of 93, where 99 of 100 functions
outside tests were at 22 or below, and it put eleven more functions above 25
([issue 324](https://github.com/martinfrancois/seizurecheck/issues/324)). The issue asks to split
`count_runs` and `analysis.rs`, to decide for each of the eleven whether a split makes it easier
to check, and to consider Clippy's `cognitive_complexity` lint so that the number cannot grow
back unnoticed.

Which functions does the project split, which stay whole, and what watches the number afterwards?

## Decision Drivers

* A split changes no result: every pinned digest of the tests and of the real footage stays.
* A split does not make the analysis slower. Instruction counts before and after decide that, as
  [Performance](../performance.md) measures them.
* A split serves the reader, who holds each part against the rule it implements. A lower number
  alone is no reason.
* A check that runs with every change must report the functions that are hard to read, and no
  others.

## Considered Options

* Split where each part can be checked alone, and measure by hand
* Turn on `clippy::cognitive_complexity` above what remains
* Split every function above 25

## Decision Outcome

Chosen option: "Split where each part can be checked alone, and measure by hand", because
Clippy's lint does not find the functions that were split, and four others are clearer whole.

What happened to each function, with the cognitive complexity `rust-code-analysis-cli` 0.0.25
gives it, closures counted into the function that holds them:

| Function | Before | After | What was done |
| --- | --- | --- | --- |
| `analysis.rs` `count_runs` | 93 | 6 | the steps a rule set takes for a counted frame, as methods of `RuleState` and `TierState`, and `CountedFrame` for the values they share |
| `pattern/detector/held/dots.rs` `areas` | 36 | 0 | the tile roles, the areas of the found patterns and the count against the native frame, at most 20 each |
| `pattern/motion.rs` `mark_edges` | 35 | 10 | the pulse, the turn over the window, the turn at a frame and forgetting, at most 7 each |
| `flash/admission.rs` `admit` | 32 | 5 | the balance test (9) and the block test (14) |
| `seizurecheck-decode` `hevc.rs` `unit` | 32 | 18 | the picture parameter set (1) and the slice (8) |
| `pattern/motion.rs` `advance_support` | 31 | 11 | the directions whose support is read (19) |
| `pattern/detector/plateau.rs` `observe` | 30 | 7 | the claim between two moved edges (13) |
| `pattern/motion.rs` `count_band` | 39 | 39 | stays, see below |
| `seizurecheck-decode` `hevc.rs` `description` | 32 | 32 | stays, see below |
| `seizurecheck-decode` `ffi/mod.rs` `hold_next` | 27 | 27 | waits, see below |
| `pattern/scan.rs` `write_chains` | 26 | 26 | stays, see below |
| `seizurecheck-decode` `h264.rs` `sequence_fields` | 26 | 26 | stays, see below |

The functions that stay whole:

* `count_band` is the loop over the pixels of a band in the motion window. Each rule it applies
  is a function of its own already: `comparable`, `carried_from`, `follow`, `see`, `stripe_move`,
  `flip` and `pulse_weight`. What is left is the order in which one pixel passes through them,
  with a dozen values of the pixel that the steps share. A part of that loop would take those
  values as arguments and could not be checked without the rest. Eight of its 39 come from its
  closures.
* `description` in `hevc.rs` and `sequence_fields` in `h264.rs` read the fields of a sequence
  parameter set in the order the standard prints them. A reader checks them against the syntax
  table from top to bottom, and a split would cut that table in pieces.
* `write_chains` is a function of 47 lines around one loop over the edges of a line. Its three
  conditions have names (`joins`, `cut_first`, `cut_last`), and the loop carries the start of the
  chain and one flag from edge to edge. A helper would have to take them in and give them back.

`hold_next` would be easier to check with its `match` over the packet rules as a function of its
own. The pull request that [issue 327](https://github.com/martinfrancois/seizurecheck/issues/327)
records analyses a recording that stops inside a packet. It was open when this was decided and
changes that function. A move of its code would conflict with that change, so the split waits for
it.

`analysis.rs` is laid out by the same rule. A stage of the analysis has a module that holds what
the stage keeps, how the analysis sets it up and how the analysis runs it for a frame:
`analysis/stages.rs` for photometry and detection, `analysis/counting.rs` for admission and
counting. `analysis/rule_state.rs` and `analysis/tier.rs` hold what a rule set does with a counted
frame, `analysis/spans.rs` how a frame's finding becomes part of a result, `analysis/result.rs`
the result types, `analysis/setup.rs` and `analysis/finish.rs` the start and the end. `analysis.rs`
keeps the order of the steps for one frame.

### Consequences

* Good, because the step that decides a count, a tier or a failure can be read and changed
  without the others, and a change to one stage means reading one module.
* Good, because the highest cognitive complexity outside tests went from 93 to 39.
* Bad, because nothing fails when a function grows past 25 again. A maintainer has to run the
  measurement to see it.
* Neutral, because five functions above 25 remain, each with its reason above.

### Confirmation

Run the measurement in the checkout, with an output directory outside it, and read
`metrics.cognitive.sum` of each function in the JSON files it writes:

```sh
rust-code-analysis-cli -m -p crates -I '*.rs' -O json -o <output directory>
```

A function outside tests above 25 that the table does not name is new. Split it, or add it to a
record with the reason it stays.

## Pros and Cons of the Options

### Split where each part can be checked alone, and measure by hand

Someone reads each function above 25 and splits it when each of its parts implements one thing a
reader can name. `rust-code-analysis-cli` measures the number when a maintainer runs it.

* Good, because every split has a reason a reader can check, and no function is cut to reach a
  number.
* Bad, because the measurement is not part of `ci/check.sh`.

### Turn on `clippy::cognitive_complexity` above what remains

The workspace would set the lint to warn, with a threshold just above the highest function left,
so `ci/check.sh` fails when a function passes it.

* Good, because the check would run with every change.
* Bad, because the lint's number does not follow the functions that are hard to read. Clippy of
  Rust 1.99.1 gave `count_runs` 19 before it was split, `areas` 14, `mark_edges` 12, `count_band`
  11, `advance_support` 11, `observe` 9, `write_chains` 9 and `admit` 7. At its default threshold
  of 25 it reported three functions in the whole workspace: `description` in `hevc.rs` with 37,
  `sequence_header` in `av1.rs` with 26 and one test. So it would have passed `count_runs` at 93
  and would warn about two header parsers that stay as they are.
* Bad, because it is one of Clippy's `nursery` lints, which may change what they report from one
  release to the next.

### Split every function above 25

A maintainer would cut every function of the table until none is above 25.

* Good, because the list of exceptions would be empty.
* Bad, because the loop over the pixels of a band and the two header parsers would be harder to
  check in pieces than whole, for the reasons above.

## More Information

The table's numbers come from the commit before each split and the commit after it. Three pull
requests hold the instruction counts before and after:
[pull request 340](https://github.com/martinfrancois/seizurecheck/pull/340) for `count_runs`,
[pull request 345](https://github.com/martinfrancois/seizurecheck/pull/345) for the module split of
`analysis.rs`, with the proof that it moved every item whole, and the pull request of this record
for the six other functions.

Look at this again when `hold_next` can be split, and when Clippy's lint leaves the `nursery`
group.
