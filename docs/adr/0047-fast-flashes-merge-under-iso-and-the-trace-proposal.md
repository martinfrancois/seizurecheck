---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Fast flashes merge under ISO 9241-391 and the Trace proposal only

Narrowed by [ADR 0456](0456-iso-counts-short-bursts-and-merges-fast-flashes.md), which also counts each run in short bursts under ISO.

## Context and Problem Statement

ISO 9241-391 5.2.1 limits flashes to more than 3 and fewer than 65 in any second. The Trace 2024
proposal says that flashes whose same-direction transitions are 15 ms or less apart merge into two
transitions. ITU-R BT.1702-3, Ofcom, WCAG and NHK/JBA have no upper limit. Video at 144 or 240
frames per second can hold such flashes. How does seizurecheck treat flashing above 65 per second
under each rule set?

## Decision Drivers

* Each standard's text decides for that standard.
* A fast burst must not hide slower flashes next to it.
* One counting mechanism for all rule sets.

## Considered Options

* Count flashes per second literally and pass at 65 or more
* Merge fast flashes into two transitions, with the interval set per rule set

## Decision Outcome

Chosen option: "Merge fast flashes into two transitions, with the interval set per rule set",
because it gives ISO's upper limit the same form as the only published procedure for it, the Trace
proposal's, and closes the gap a literal count leaves.

A run that starts within the merge interval after the previous run of the same direction adds no
run and refreshes that earlier one. The interval is 1/65 s for ISO, 15 ms for the Trace proposal,
and unset for ITU-R, Ofcom, WCAG and NHK/JBA.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1a. The Trace proposal's rule for fast flashes gives the form, and ISO 5.2.1 gives its own bound of
65 per second. No media test it.

### Consequences

* Good, because three slow flashes followed by a fast burst count 8 under ISO and fail. A literal
  count would see more than 65 flashes in that second and pass.
* Good, because the mechanism is one comparison in the counting stage.
* Bad, because ITU-R, Ofcom, WCAG and NHK/JBA fail a 70 Hz flash that ISO passes. Their texts set
  no upper limit, and the text decides.
* Neutral, because nothing changes at 120 frames per second or below, where same-direction
  transitions are at least 16.7 ms apart.

### Confirmation

Tests at 144 and 240 frames per second: one bright and one dark frame alternating for 1.5 s counts
2 under ISO and the Trace proposal and fails under the other four rule sets; the same flashing at
120 frames per second fails under all six.

## Pros and Cons of the Options

### Count flashes per second literally and pass at 65 or more

A second with 65 or more flashes passes under ISO, whatever else it contains.

* Good, because it is the literal reading of 5.2.1.
* Bad, because of the mixed-rate gap that Jordan and Vanderheiden describe in their 2024 gap
  analysis: fast flashing added to a hazardous slow flash lifts the count over 65 and the sequence
  passes.

### Merge fast flashes into two transitions, with the interval set per rule set

Fast flashes shrink to the two transitions that start them, and slower flashes around them keep
counting.

* Good, because a pure fast flash passes under ISO as 5.2.1 intends.
* Good, because it follows another standard's published number for the same thing.
* Bad, because the Trace proposal analyses a merged flash at its start and at its end, while
  seizurecheck keeps it counted throughout. Windows that lie wholly inside a long burst count 2 here
  and 0 there. That can't change a verdict, since 2 is below the limit.

## More Information

The Trace proposal notes that 65 Hz or faster is associated with much lower risk. Its 15 ms and
ISO's 1/65 s (15.38 ms) differ only for frame rates between 130 and 133.4 per second.
