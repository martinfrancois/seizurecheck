---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Real footage is downloaded by digest, and its verdicts are pinned

Narrowed by [ADR 0290](0290-pin-the-report-digest-of-each-whole-footage-file.md): each whole file
also pins the digest of its report.
Narrowed by [ADR 0419](0419-require-four-flashing-files-in-the-complete-check.md) to require the
harmless clips and four flashing files when the complete check names a footage cache.

## Context and Problem Statement

[ADR 0031](0031-reference-set-storage.md) puts the harmless real footage in a public media
repository and says that seizurecheck downloads clips by checksum. Step 2 of the four-step procedure
([ADR 0015](0015-four-step-procedure-for-interpretations.md)) needs that footage run through the
command, and [ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) asks that a
change to the analysis shows which reference videos changed verdict. Openly licensed footage that
flashes also exists, but at its original sources only, some of it hundreds of megabytes. How does
the repository name the clips, fetch them, run them and keep what seizurecheck said about them, without
storing any video and without a large download on every check?

## Decision Drivers

* No video enters this repository or any other repository of the project that is not already
  there.
* A clip's digest lives in one place: the media repository's manifest already holds them.
* The run works offline once the clips are there, and says what it skipped.
* A full run is slow (about 10 frames per second at 1920 by 1080 today) and needs up to 3.7 GiB at
  4K, so it can't be part of every check unasked.
* What a clip is expected to get comes from a source or written reasoning, never from seizurecheck's
  own output, and a difference between the two stays visible.

## Considered Options

* A list and a pinned results file in `docs/reference-set/`, run by an xtask
* Rust tests in `seizurecheck-cli` that download the clips
* A copy of the clip list with its digests in this repository

## Decision Outcome

Chosen option: "A list and a pinned results file in `docs/reference-set/`, run by an xtask",
because the repository's tasks that download files by digest already live in `xtask`, and a
results file can be compared, recorded again and reviewed like any other text.

* `docs/reference-set/real-footage.toml` pins the media repository at one commit and holds the
  digest of that commit's `manifest.json`. The harmless clips and their digests come from that
  manifest alone, so moving to a new commit changes two values.
* The same file lists the footage that flashes by recipe: the address of the whole source file,
  its size and digest, the licence with the page that states it and the day it was read, and the
  ranges that flash. The whole file is analysed; the command has no option for a range.
* Every harmless clip is expected to pass every rule set, and every clip is expected to get a
  verdict. A difference is written down as a `[[finding]]`. A run fails on a difference without a
  finding and on a finding that no longer matches, so the findings stay true. Footage that flashes
  has no outside verdict; its results are observations.
* `cargo xtask real-footage` keeps the files in the directory that `SEIZURECHECK_FOOTAGE` names,
  outside the checkout. It downloads a missing file with `curl`, refuses a file whose SHA3-256
  digest differs, builds the command in the release profile and runs `seizurecheck --json -` on one
  clip at a time. `--offline` skips a missing file and says so; `--record` writes the results.
* `docs/reference-set/real-footage-results.toml` pins the verdict and the analysis version of
  every rule set per clip, or the reason for no verdict. A run that gets anything else fails and
  lists each change. The reason is pinned word for word, FFmpeg's message included: the FFmpeg
  libraries are pinned by digest, so the text changes only with a deliberate FFmpeg update, and
  that is when a changed refusal should show.
* `ci/run` mounts the directory when `SEIZURECHECK_FOOTAGE` is set, and `ci/check.sh` then runs the
  harmless clips with `--offline`. Without the variable, the check does nothing. The footage that
  flashes runs on demand only.
* The mount is writable, unlike the read-only mount of `SEIZURECHECK_BROADCASTS`, so that the same
  `ci/run cargo xtask real-footage` fills the directory. A read-only mount would protect the files
  from change, and the task already checks each file's digest before every use and refuses one
  that changed.

### Consequences

* Good, because a change to the analysis that moves a verdict on real footage fails the check of
  anyone who has the clips, and the results file shows the change in review.
* Good, because a clip that can't be downloaded or that changed is named, never passed over in
  silence.
* Bad, because the check covers real footage only where someone set `SEIZURECHECK_FOOTAGE` and
  filled the directory once (about 75 MB for the harmless clips, 600 MB for the footage that
  flashes).
* Bad, because the harmless clips take about 8 minutes per check today, most of it in the two
  clips at 4K.
* Neutral, because the analysis versions in the results file repeat what the rule sets say;
  that is the point, as ADR 0032 wants a verdict change and its version change seen together.

### Confirmation

The unit tests in `xtask/src/footage.rs` cover the list, the manifest, the offline skip, a
download with the wrong digest, the comparison with pinned results and the findings. The pull
request that added the task ran every clip through it and recorded the results file from that
run.

## Pros and Cons of the Options

### A list and a pinned results file in `docs/reference-set/`, run by an xtask

As described above.

* Good, because `xtask` already downloads and checks files by digest with `curl` for the FFmpeg
  libraries, so the code and the habits are shared.
* Good, because the task runs the built command, which is what a user runs.
* Bad, because a run outside the container needs a C toolchain to build the command, like every
  other build.

### Rust tests in `seizurecheck-cli` that download the clips

Integration tests that fetch each clip and assert its verdict.

* Good, because `cargo test` would run them with everything else.
* Bad, because a test must not depend on the network ([testing rules](../agents/testing.md)), and
  skipping by default hides them from every run.
* Bad, because recording new results would mean editing test code.

### A copy of the clip list with its digests in this repository

A file in this repository with every clip's name and digest, kept in step with the manifest.

* Good, because it works without the manifest.
* Bad, because each digest would live in two repositories that can drift apart.

## More Information

- The method, the results and the findings: [real footage](../reference-set/real-footage.md).
- The licences of the footage that flashes were read at their sources on 2026-11-14. Netflix's
  Sparks was left out because its licence could not be confirmed: the open content page states
  CC BY 4.0 for all its content, the README of the encodes says each title's licence is in its
  directory, and the Sparks licence file it names no longer exists, while Netflix's licence file
  for Meridian in the same bucket says CC BY-NC-ND 4.0. Cosmos Laundromat was left out too: the
  Blender Studio licence page for it returns 404, and the research behind this list measured
  cuts in it, not flashes.
