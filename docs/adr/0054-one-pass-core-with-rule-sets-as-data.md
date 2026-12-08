---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated technical choices of the analysis on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# One analysis pass with rule sets as data and shared detectors

## Context and Problem Statement

seizurecheck checks six standards on every run unless the user selects fewer. Their limits overlap:
for sRGB content, ITU-R, Ofcom, ISO and WCAG use the same critical difference. Standards get new
editions, martinfrancois wants an analysis version per standard, regular patterns will join the
flash checks, and several measurement questions are still open until real footage has been measured.
How is the analysis core structured so that all of this fits without rework?

## Decision Drivers

* One decode and one pass over the frames for all selected standards.
* A new edition of a standard should be data and tests.
* An analysis version per standard that rises exactly when a verdict could change.
* `seizurecheck-core` stays free of FFmpeg and can compile to WebAssembly.
* Open points must have a place to land.

## Considered Options

* One analyser per standard, each with its own code and state
* One generic analyser configured by a rule set, run once per standard
* One pass: shared stages, detectors shared by equal parameters, rule sets as data

## Decision Outcome

Chosen option: "One pass: shared stages, detectors shared by equal parameters, rule sets as data",
because it does each piece of per-pixel work once, keeps every number of a standard in one
constant with its clause, and lets the open points change one stage each.

The types and stages are in [Analysis model](../architecture/analysis-model.md#shape-of-the-core). A
frame carries planes, an exact timestamp and a colour description. A rule set is a constant:
photometric model per content type, critical differences, lookback, limit, merge interval, admission
rule, area test, region, boundaries, scene-change rule, relaxed tier, warning rule, and the
interpretations it relies on. A detector is created for each distinct combination of photometric
model, critical difference, lookback, merge interval and admission rule among the selected rule
sets. Detectors that differ only in merge interval or admission rule share the detection of
transitions. The area stage and the events are per rule set. The result holds, per rule set, the
verdict, the analysis version, failures with clause, time, count and area, warnings, and the
interpretations relied on.

### Consequences

* Good, because ITU-R and Ofcom share one detector on sRGB content, ISO and WCAG share its
  transitions and keep their own counts, and every rule set shares the photometry.
* Good, because the stages before photometry, which are de-interlacing, spatial pre-filtering and
  motion compensation, exist as places and do nothing until measured.
* Good, because the pattern check can read the luminance planes that photometry already produces.
* Bad, because a change to a shared stage raises the analysis version of every rule set that uses
  it.
* Bad, because the sharing rule is one more thing to test: two rule sets must share a detector
  exactly when their parameters are equal.

### Confirmation

A test that selects all six rule sets and one that selects each alone must give the same result
per rule set. A test that counts detectors for sRGB content at 30 frames per second.

## Pros and Cons of the Options

### One analyser per standard, each with its own code and state

Six modules, each reading frames and producing a verdict.

* Good, because each standard can be read on its own.
* Bad, because the same detection code exists six times, and a fix must be made six times.
* Bad, because a new edition is new code.

### One generic analyser configured by a rule set, run once per standard

One implementation, instantiated six times with different data.

* Good, because editions become data.
* Bad, because photometry, detection and counting run up to six times per pixel for results that
  are the same.

### One pass: shared stages, detectors shared by equal parameters, rule sets as data

One implementation and one pass, with work shared wherever parameters are equal.

* Good, because it meets all drivers.
* Neutral, because the admission rules and area tests are closed sets in code: all transitions,
  WCAG's fine-pattern test and the synchrony gate; flash area against a limit, any pixel above the
  count, and scene-change events. A standard that needs another needs code.

## More Information

The analysis version of a rule set rises with a change to its data, to a detector or photometric
model it uses, or to a stage before photometry. The reference-set fingerprint martinfrancois asked
for enforces this: a changed result without a raised version fails the build. Sharing detectors is a
design choice for clarity of work done once; any further packing of state for speed needs a
measurement before it is kept.
