---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, for running steps in parallel and adding steps, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The order in which seizurecheck is built

## Context and Problem Statement

Version 1 covers six rule sets, flashes and patterns, SDR and HDR, a test generator, a reference set
and a report. Some parts depend on others: the analysis needs frames, and the frames need the FFmpeg
build, which [ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md) said comes first. Others can be built
alongside. In what order is seizurecheck built?

## Decision Drivers

* The riskiest part, the three-platform FFmpeg build, comes first.
* Each step should be testable against published material where possible.
* Work should not wait idle on another repository's release.

## Considered Options

* The order martinfrancois approved, with core analysis work in parallel with decoding
* The order martinfrancois approved, strictly one step after another

## Decision Outcome

Chosen option: "The order martinfrancois approved, with core analysis work in parallel with
decoding", because decoding waits on the FFmpeg helper's first release, and the analysis can be
built and tested from generated frames meanwhile ([ADR
0006](0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md) keeps it free of
FFmpeg).

The approved order (19:19:45 UTC):

1. Create the private repository with licence, `AGENTS.md`, glossary, OpenSpec setup, and decision
   records for the choices made.
2. Create the public FFmpeg helper repository and get all three platforms building.
3. Build decoding with exact timestamps and colour information.
4. Build the test video generator from Trace's definitions.
5. Implement brightness flashes for ITU-R, Ofcom and ISO against Trace's broadcast tests.
6. Add WCAG and the Trace proposal, then red, NHK/JBA, HDR, patterns, the report and the reference
   set.

Each step goes through an OpenSpec change and a reviewed pull request.

Origin: the order is the agent's proposal at 19:19:45 UTC, approved by martinfrancois
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 19:24:21 UTC, first words
of a longer message): "Go ahead". Two things are agent choices under martinfrancois's autonomy rule
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)) and easy to change: running core
analysis work (photometry, the generator, flash analysis) in parallel with decoding, and the extra
steps not in the approved list (photometry as its own step, extended flashing, motion handling, a
benchmark, the analysis-version check and a release pipeline).

### Consequences

* Good, because analysis work does not wait for the helper's first release.
* Bad, because analysis built from generated frames may meet surprises when real decoded frames
  arrive, such as range or colour metadata the generator does not produce.

### Confirmation

Each step's OpenSpec change names its place in this order. The analysis crate's tests run without
FFmpeg.

## Pros and Cons of the Options

### The order martinfrancois approved, with core analysis work in parallel with decoding

The six approved steps, with photometry, the test generator and flash analysis started while
decoding waits for the FFmpeg helper.

* Good, because no step waits idle.
* Bad, because two streams of work must be merged carefully.

### The order martinfrancois approved, strictly one step after another

The six approved steps, each started only when the one before it is merged.

* Good, because each step builds on finished work.
* Bad, because everything after step 2 waits on another repository's release.

## More Information

Interview trace: [design interview](../design-interview-2026-11-13.md), Q22.
