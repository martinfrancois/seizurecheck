---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers]
---

# Order footage ranges by estimated prefix work

## Context and Problem Statement

The real-footage task launches a separate CLI analysis for each requested range. It selects all
six rule sets. Their combined margins read from the start because WCAG luminance needs turning
points of unlimited age. A late, short range therefore reads its prefix too. In revision
08a6608, `Part::pixels_to_analyse` returns no estimate for every range, so all ranges tie and
start in list order. [Issue 275](https://github.com/martinfrancois/seizurecheck/issues/275) tracks reducing iteration time.

[ADR 0229](0229-the-real-footage-check-starts-the-longest-runs-first.md) orders known whole files
by pixels times frames and leaves unknown work first. How should ranges within that previously
unknown group be ordered without pretending that frame counts and seconds are interchangeable?

## Decision Drivers

- Avoid starting an estimated long prefix last solely because it appears late in the list.
- Preserve alone-first execution, worker limits, stable ties and original output order.
- Keep scheduling separate from CLI input validation and detector behavior.
- Use existing manifest fields without a timing database or new dependency.

## Considered Options

- Order estimated ranges by pixels times absolute end time in their own category
- Keep every range tied in original list order
- Order ranges by requested duration

## Decision Outcome

Chosen option: "Order estimated ranges by pixels times absolute end time in their own category", because the
combined rule selection reads each range from the start and the category keeps time estimates
separate from whole-file frame counts.

Use three categories within the scheduler's existing alone-first partition:

1. Unknown work, including unknown whole files and ranges without a usable estimate.
2. Estimated ranges, descending by frame pixels times absolute end time in nanoseconds.
3. Known whole files, descending by frame pixels times frame count, as before.

The category precedes the cost, so seconds and frame counts are never compared. Equal keys keep
list order. Results still appear in original list order. This narrows ADR 0229's treatment of
ranges as uniformly unknown; its whole-file, concurrency and output policies remain in force.

The hint parser recognizes decimal seconds, minutes:seconds and hours:minutes:seconds with up
to nine fractional digits, using checked integer arithmetic. An unreadable time, missing or
zero pixel count, or overflowing cost yields the existing unknown-work fallback. The manifest
reader and CLI invocation are unchanged. The CLI still decides whether the actual range is
valid. Parsing a hint neither accepts nor rejects a CLI input.

### Consequences

The estimate reflects prefix work rather than requested duration. It omits frame rate, codec,
content-dependent detector cost and the trailing margin, so it is a heuristic, not a predicted
runtime. Distinct categories preserve unknown-whole priority without inventing a conversion
between time and frame counts. A future change to the selected rules or their read-from-start
requirement needs this assumption reviewed.

The three-range measurement below found shorter elapsed times with identical reports. It does
not predict the full workload's runtime, and ADR 0229's historical measurements do not measure
this ordering change. Repeated prefix analysis remains; this does not implement batched detection or close
[issue 275](https://github.com/martinfrancois/seizurecheck/issues/275).

### Confirmation

A test exercises real `Part` values through `side_by_side`: a later prefix starts before an
earlier but longer requested range, equal-cost decimal/clock forms retain list order, and output
retains original order. It asserts that the combined selection of all six rule sets requires `from_start` because
WCAG is included. Run `cargo test -p xtask footage::tests` and `cargo xtask check-adr`. Further
controls cover pixel weighting, checked parsing and fallback, while existing scheduler tests
cover whole-file ordering, alone-first execution and worker limits.

## Pros and Cons of the Options

### Order estimated ranges by pixels times absolute end time in their own category

Estimate each range's read prefix from its end time and frame size, and sort estimates within
a separate category between unknown work and known whole files.

- Good, because a short late range no longer appears cheap solely from its requested duration.
- Good, because frame counts and time values are not compared, and unknown work keeps priority.
- Bad, because frame rate, codec and content-dependent processing still affect actual runtime.

### Keep every range tied in original list order

Continue treating every range as unknown work, preserving its original start position among
other unknown parts.

- Good, because it needs no parsing or additional scheduling assumptions.
- Bad, because a late prefix starts last when it is last in the list, despite reading more history.

### Order ranges by requested duration

Estimate range cost from frame size times the difference between its requested end and start.

- Good, because it estimates the requested portion when analysis needs no preceding history.
- Bad, because WCAG requires the prefix, so a short late range is underestimated here.

## More Information

A disposable probe compared both ordering keys through the same `footage::side_by_side`
implementation. Each run used the same release CLI built from
`08a6608b02488b83f347f0af4d90b83e81b7452a` and all six rule sets. The input was the
manifest-digest-checked `tears_of_steel_720p.mov`, with ranges 0..2, 2..4 and 6..8 seconds in
that list order. Both policies used two jobs, two CLI threads per job and CPUs 20 through 23.
Three pairs alternated original/prefix, prefix/original, original/prefix, without a warmup.
Times measure the complete scheduler run, excluding container startup.

| Pair | Original | Prefix ordering | Elapsed reduction | Host one-minute load before/after |
| --- | ---: | ---: | ---: | --- |
| 1 | 19.848 s | 16.200 s | 18.38% | 19.45 / 18.09 |
| 2 | 18.373 s | 16.073 s | 12.52% | 18.09 / 16.72 |
| 3 | 18.547 s | 15.594 s | 15.92% | 16.72 / 16.66 |

All 18 CLI invocations exited 0. Each range's JSON report was byte-identical across policies
and rounds, with six rule-set results. The original ordering started the eight-second prefix
after the two-second prefix finished; the new ordering put the eight-second and four-second
prefixes in the first pair of jobs.

The host was shared. Other validation used CPUs 0 through 19. CPUs 20 through 23 were reserved
for the probe, but memory and caches remained shared. These results cover three short ranges
from one file, not the full 28-part workload or a general speedup guarantee.

The frozen CLI's SHA256 was
`6f9418c851f7b128d6289d6c8f8bf62cc514e0334e416bc9019530d057af7f64`.
The measured `xtask/src/footage.rs` SHA256 was
`756f48ac4bcd233fb3cc5f605480dbcc8ed8ed1592dce86ee8a4306d9d991807`.
The media SHA3-256 was
`3f205b2b9fcf73e1b41f8b78d3b9b0fe59432b8568b2c553be49448f1f43c3a5`.
