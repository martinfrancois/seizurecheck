---
status: accepted
date: 2026-12-19
decision-makers: [martinfrancois, implementing coding agent]
consulted: []
informed: [Future maintainers]
---

# Require four flashing files in the complete check

## Context and Problem Statement

[Issue 449](https://github.com/martinfrancois/seizurecheck/issues/449) asks the complete check
to catch a lost flash failure. [ADR 0130](0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md)
left the flashing files to runs by hand. The complete check selected only the harmless clips.
With just the manifest in the cache it skipped all 24 and succeeded, as
[issue 450](https://github.com/martinfrancois/seizurecheck/issues/450) describes.

## Decision Drivers

* Every check that names a footage cache needs to detect a missing input.
* The flashing files include known failures that the harmless clips do not exercise.
* Tears of Steel took 30 of the 42 minutes for the three long files on four processors
  ([ADR 0324](0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md)).

## Considered Options

* Require the harmless clips and four flashing files
* Require the entire release selection

## Decision Outcome

Chosen option: "Require the harmless clips and four flashing files", because it exercises
the pinned flash failures on every configured check while keeping the longest file for release
verification. With `SEIZURECHECK_FOOTAGE` set, `ci/run` requires the manifest, the 24 harmless
clips, Lightningblackout1, Arm-Stroboscope, DOD and Lightningstorm01. Without that variable it
still runs without real footage. A manual offline run still skips missing files unless the
caller passes `--require-all`.

### Consequences

* Good, because an empty cache now fails before analysis and names the missing file.
* Bad, because a cache filled with only the harmless clips needs four more downloads.

### Confirmation

Run `ci/run cargo xtask real-footage check` with a footage directory set. The complete check
then compares all 28 files and their selected ranges. Repeat the offline command
`ci/run cargo xtask real-footage --offline --require-all check` with an empty directory.
It must fail and name the missing manifest.

## Pros and Cons of the Options

### Require the harmless clips and four flashing files

Use the same selection to fill the cache and to check it offline.

* Good, because the comparison includes real failures without running the longest film.
* Bad, because a regression specific to the separate Tears of Steel range waits for a run
  that includes the film.

### Require the entire release selection

Check all 29 files and run the short Tears of Steel range separately each time.

* Good, because this also checks the time range option on real footage.
* Bad, because every configured run pays the cost of checking the film.
