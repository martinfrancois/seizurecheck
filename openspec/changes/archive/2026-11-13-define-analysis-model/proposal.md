# Proposal

## Why

The six texts say what must not be shown and leave open how to measure it: how fast a change must
be to count as a transition, how transitions are counted in a second, which pixels add up to a
flash area, how stored colour values become cd/m2. The analysis code in `seizurecheck-core` can't be
written or reviewed until each of those gaps has one answer with its source. Settling them inside
the first implementation changes would hide the reasons in code.

## What Changes

- Add `docs/architecture/analysis-model.md`: the measurement model for flashes, red flashes and
  NHK/JBA scene changes, with the limits of each rule set and their clauses, the algorithms in
  prose and pseudocode, worked numbers, and the source that decided each interpretation.
- Add `docs/research/trace-test-media.md`: what Trace's 346 test definitions contain, how they
  state expected results, where they contradict themselves, and how far a prototype of the model
  agrees with them.
- Add 14 decision records, `docs/adr/0042` to `docs/adr/0055`, one per interpretation or choice
  of structure.
- Add the terms critical difference, run, flash area, scene change, extended flashing and
  photometric model to `CONTEXT.md`, and sharpen transition.
- Point the open rows of the standards digests at the records that now settle them.
- No code changes and no change in what the tool does.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. The change adds no requirement, so its `.openspec.yaml` sets `skip_specs: true`. The changes
that implement each rule set write the requirements, and cite this design.

## Impact

- `docs/`, `CONTEXT.md`, `README.md` and this change. No crate changes.
- Every later change to `seizurecheck-core`, the test generator and the reference set builds on the
  model and on the list of tests seizurecheck must generate.
- No analysis version changes: no rule set has one yet.
