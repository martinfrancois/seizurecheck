---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Bound pattern area before classifying motion

Narrowed by [ADR 0387](0387-report-short-pattern-warnings-from-the-presence-map.md), which uses the exact young area for short-pattern warnings.

Narrowed by [ADR 0402](0402-quantized-row-major-pattern-bounding-and-compaction.md), which bounds pattern area through quantized `i16` row-major tiles, hitting-set sampling, Boyer-Moore probing and single-pass compaction.

## Context and Problem Statement

Checking all six rule sets on the complete 17,620-frame *Tears of Steel* reference
file took 13m44.797s on a 24-core workstation. Most of its pictures contain
some candidate stripe chains. Each detailed detector followed their motion even
when their combined area was too small for any selected rule to report.

## Decision Drivers

* Cover every pixel in every frame, including cuts, repeated pictures and the last frame.
* Preserve the area, timestamps, onset, warnings, alternative readings and pictures in both reports.
* Bound memory and retain the detailed detector when a spatial test is inconclusive.

## Considered Options

* Use the area bounds and independent groups of rule sets
* Run independent groups with the full motion history
* Measure the whole selection in the existing analyzer

## Decision Outcome

Chosen option: "Use the area bounds and independent groups of rule sets", because
the limits apply to the number of eligible pixels.

On full progressive SDR inputs, the CLI groups compatible rules when the machine
has enough threads and memory. Flash and scene-change workers keep their own
histories. Each pattern worker scans all four directions under its photometric
model. It adds the lengths of eligible chains separately in each direction.
A crossing contributes more than once to this sum. If the sum is below every
applicable area limit, the kept and dropped pixel counts also lie below them.

When the sum reaches a limit, the detector builds the same tile map as the
detailed check and tracks its dropped area. If the kept area reaches a limit,
the detector follows each mapped pixel backwards through its previous maps.
The timestamps and gap rule are the same as in the detailed presence check.
The mature count bounds every motion class, every component and their sum.
The remaining mapped pixels bound the short-pattern count.

Two observations can affect the report independently of these upper bounds.
The detector checks repeated luminance planes for held stripes or dots. It
also checks the raw horizontal and vertical runs for a possible bounded stripe
turn. A positive observation, an area still over its limit, or an insufficient
history asks the CLI to read the source again with the detailed detector.

The report retains a bounded selection of decoded pictures at candidate flash
onsets. A timestamp match allows the HTML report to use the exact picture that
was analyzed. The existing still reader supplies missing pictures. File identity
is checked before the reports are written.

### Consequences

* Many-core machines can check the flash and pattern rules concurrently. Small
  memory budgets and small thread counts use the existing analyzer.
* The recent luminance planes and pictures raise peak memory. An inconclusive
  bound adds a partial pass before detailed analysis.

### Confirmation

The exact line-coverage test compares the bound with materialized chain samples.
The concurrent analyzer tests compare complete results and retained pictures,
and check that a held stripe panel asks for detailed history. The complete
film and the pinned reference reports exercise the normal CLI.

## Pros and Cons of the Options

### Use the area bounds and independent groups of rule sets

Compute an upper bound and consult motion history only while a result still depends on it.

* The bound can settle a frame without reconstructing motion that will make
  no difference to the report.
* **Cost.** Replay and optional pictures need memory beyond the ordinary analyzer.

### Run independent groups with the full motion history

Partition the existing detector by rule set.

* Independent groups use the same existing detector.
* The full-film measurement still took 11m16.542s.

### Measure the whole selection in the existing analyzer

Keep all existing stages on one thread pool.

* This needs fewer buffers and avoids restarting on high-pattern footage.
* It took 13m44.797s on the complete reference file.

## More Information

The report obtains any missing stills by the second reading described in
[ADR 0108](0108-still-frames-come-from-a-second-pass-over-the-file.md). The
threads for all rule groups share the processor budget described in
[ADR 0125](0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md).
[Film benchmark](https://github.com/martinfrancois/seizurecheck/issues/653)
