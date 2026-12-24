# Design

## Context

The core knows which kinds of flashing it does not check. The decoder knows which parts of the video it did not
give to the analysis. The report crate depends on neither.

## Goals / Non-Goals

One list a program can read with one rule. The known cases that no file shows stay on their page, and
`pattern_rule` stays with each rule set.

## Decisions

- The report crate owns the ids, as `NotCoveredId`. The core gives a kind of flashing as an enum, and the command
  maps each to its id without a wildcard arm.
- `Video::not_covered` gives the entries its own fields ask for, in the words of the HTML report. `Report::new`
  checks the list against the video, and `Report::of_time_range` adds the entry for the rest of the file.
- An entry keeps its reason apart from what it names, so the summary and the HTML report can say what they said.

ADR 0630 records the options and the reasons.

## Risks / Trade-offs

A service that holds back every id it does not know has more passes to look at after an update that adds one.
