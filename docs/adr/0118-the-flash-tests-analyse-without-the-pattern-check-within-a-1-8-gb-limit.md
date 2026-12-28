---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The flash tests analyse without the pattern check within a 1.8 GB limit

Narrowed by
[ADR 0187](0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md):
1.8 GB is the limit when the environment sets none, and `SEIZURECHECK_TEST_MEMORY_MB` sets another for
the flash and the pattern tests alike.

Narrowed by [ADR 0126](0126-the-pattern-scan-hands-out-16-lines-of-a-direction-at-a-time.md)
and [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md):
the estimate takes 55 bytes per pixel for each pattern detector, for the staging plane of the
pattern scan, and 63 for each rule set, for the frame of each pixel's last transition, where this
record says 50 and 60, so an analysis of one of Trace's broadcast videos comes to 896 MB, not
850 MB, and two still fit under 1.8 GB.

Narrowed by [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md):
the estimate grew with the count between turning points. An analysis of one of Trace's broadcast
videos now comes to 1,875 MB, so it runs alone.

## Context and Problem Statement

[ADR 0089](0089-the-flash-tests-analyse-within-a-memory-limit.md) let the analyses of the flash
tests hold an estimated 1.3 GB at once and named glibc's mmap threshold, so that the binary's
memory no longer grows with the number of cores. Its estimate is 70 bytes per pixel, plus 60 per
rule set and 50 per pattern detector.

Since the pattern check, every analysis of the flash tests ran the pattern detectors of the
broadcast rule sets, though most of these tests assert flash results alone, which the pattern check
never changes. And the Trace tests analyse Trace's broadcast videos at 1920 by 1080 against ITU-R
BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA, which on sRGB run two pattern detectors: 410 bytes per
pixel, or 850 MB by the estimate. Two of them no longer fit under 1.3 GB, so the four threads of the
Trace tests analysed these videos one at a time. The result digest of Trace's media waits for all of
them: in one run of `main` at e7929cb, at a load of 7 to 14, it took 1,275 s of the binary's 1,283 s
([issue 59](https://github.com/martinfrancois/seizurecheck/issues/59)). How do the flash tests get their
time back without losing what they test or their memory limit?

## Decision Drivers

* No assertion is dropped, and the digests of the results keep their values.
* The flash check and the pattern check are still tested together, at 1920 by 1080 too.
* The binary's memory stays within what ADR 0089 measured, 2.2 GB, on any number of cores.
* `cargo test` behaves the same inside and outside `ci/run`.

## Considered Options

* Flash-only analyses where the tests assert flash results, and a limit of 1.8 GB
* Flash-only analyses alone, with the limit of 1.3 GB
* More threads for the Trace tests
* A limit of 4 GB

## Decision Outcome

Chosen option: "Flash-only analyses where the tests assert flash results, and a limit of 1.8 GB",
because it is the only one measured that shortens the binary and keeps its peak within what ADR
0089 measured.

* `analyse_frames` in `crates/seizurecheck-core/tests/flash/support.rs` takes the pattern rules out of
  the rule sets it is given. The tests whose digests pin whole results go through
  `analyse_frames_with_patterns`, which keeps them: Trace's videos, which the result digest and
  the Trace tests share, NHK/JBA's set of scene changes, and the generated videos. One test that
  compares a result's rule set with the one it selected keeps them too.
* Both helpers wait until their analysis fits next to the running ones, by the estimate of ADR
  0089, and let 1.8 GB run at once, so two analyses of Trace's broadcast videos at 850 MB run
  together. An analysis above 1.8 GB runs alone. Every test that analyses a large frame goes
  through one of the helpers. The tests that build an `Analyzer` themselves analyse frames of 4
  by 4 pixels or fewer.
* `.cargo/config.toml` keeps `MALLOC_MMAP_THRESHOLD_` at 131072, as ADR 0089 decided.

### Consequences

* Good, because the flash test binary ran for 860 s in place of 1,456 s on `main`, one after the
  other at a load of 13 to 15, with all 347 tests passing and every pinned digest unchanged.
* Good, because its peak stays at 1,620 MiB, against 1,598 MiB on `main` in the same pair of
  runs and 2.2 GB when ADR 0089 was measured.
* Good, because the tests that only assert flash results took 564 s together in place of 1,027 s,
  at a higher load than `main`.
* Bad, because the estimate of ADR 0089 now lies further above what analyses hold since the
  memory work of [ADR 0123](0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md),
  and the larger limit leans on that: three broadcast rule sets on sRGB held 151 bytes per pixel
  in the speed example, where the estimate gives 300.
* Bad, because a flash test that should also see a pattern result has to ask for
  `analyse_frames_with_patterns`.

### Confirmation

The comments at `mod memory_limit` in `crates/seizurecheck-core/tests/flash/support.rs` and at
`MALLOC_MMAP_THRESHOLD_` in `.cargo/config.toml` name this record. The result digest and the
generated digest pin the whole results and, apart, their flash parts, so a test that lost the
pattern check where it pins it fails. To measure again, run the flash test binary and sample its
resident memory, as ADR 0089 describes.

## Pros and Cons of the Options

### Flash-only analyses where the tests assert flash results, and a limit of 1.8 GB

The helpers leave the pattern check out except where a digest pins whole results, and let 1.8 GB
of estimated analyses run at once.

* Good, because it shortens the binary by two fifths and the flash-only tests by almost half.
* Good, because it keeps two analyses of the Trace videos at once, as before the pattern check.
* Bad, because the limit rests on an estimate that the memory work made less exact.

### Flash-only analyses alone, with the limit of 1.3 GB

The helpers leave the pattern check out where they can, and the limit of ADR 0089 stays.

* Good, because the limit of ADR 0089 stays.
* Bad, because the binary took 1,301 s against 1,283 s on `main`, run one after the other, `main`
  first at a load of 7 to 14 and this option at 14 to 16: the result digest needs the Trace videos
  with the pattern check, so they still ran one at a time.

### More threads for the Trace tests

The Trace tests share their videos among more than four threads.

* Bad, because four threads already share the Trace videos, and the limit, not the threads,
  kept them to one at a time.
* Bad, because more threads would raise the memory with the number of cores again.

### A limit of 4 GB

The pattern check stays everywhere, and 4 GB of estimated analyses run at once. Measured on the
Trace tests alone.

* Good, because the Trace videos took 331 s in place of 965 s.
* Bad, because that one test then held 1,792 MiB on its own, more than the whole binary held on
  `main`, 1,598 MiB.

## More Information

Measured on 14 November 2026 in the project's container on an x86-64 Linux machine with 24
cores, shared with other work, by sampling the resident memory of the test process once a second.
The Trace tests alone, at a load of 4 to 11: 965 s and 627 MiB on `main`, 331 s and 1,792 MiB
with a limit of 4 GB, and 213 s and 806 MiB with the Trace videos analysed without the pattern
check, which the result digest can't use since it pins the whole results.

The peak memory of the speed example, `analysis_speed` with 60 frames of 1920 by 1080, over its
five pictures, next to the estimate of ADR 0089, in bytes per pixel:

| Content | Rule sets | Measured | Estimate |
| --- | --- | --- | --- |
| sRGB | ITU-R BT.1702-3 | 81 to 145 | 180 |
| sRGB | NHK/JBA | 85 to 177 | 180 |
| sRGB | ITU-R, Ofcom and ISO | 81 to 151 | 300 |
| SDR video | ITU-R, Ofcom and ISO | 135 to 255 | 350 |
| PQ 10 bit | ITU-R, Ofcom and ISO | 124 to 214 | 350 |
| sRGB | all six | 132 to 370 | 530 |
| SDR video 10 bit | all six | 212 to 502 | 580 |
