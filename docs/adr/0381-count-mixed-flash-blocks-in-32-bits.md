---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Count mixed flash blocks in 32 bits

## Context and Problem Statement

On the first 45 seconds of Sintel, the flash-area scan accounted for 8.11% of
user-mode cycles. The generated code widened comparisons to 64 bits to count
matching pixels in blocks of up to 64. Which count should the scan use?
[Issue 584 tracks analysis speed on real footage.](https://github.com/martinfrancois/seizurecheck/issues/584)

## Decision Drivers

* Each pixel whose run starts at or after the first frame of the window counts.
* The pixel count, bounds and alternative readings must agree at the full frame size.

## Considered Options

* Sum matching pixels in 32 bits
* Use the pointer-sized iterator count
* Skip bands whose newest run has expired

## Decision Outcome

Chosen option: "Sum matching pixels in 32 bits", because it reduced retired
instructions and user-mode cycles in every measured pair.

### Consequences

* Good, because the release build on x86-64 counts four pixels per 128-bit vector.
* The block sum needs an explicit conversion to the type used for column indices.
  The final flash area still accumulates in 64 bits.

### Confirmation

`every_population_of_a_mixed_block_counts_at_the_window_boundary` checks every
occupancy from zero through 64 with a qualifying pixel in the next block.
`identical_rings_split_when_one_pixel_changes_direction` compares counts,
bounds and alternative readings with a scalar scan across row and band edges.
The pinned generated-content tests check whole-analysis and flash-only digests.

## Pros and Cons of the Options

### Sum matching pixels in 32 bits

Each comparison contributes zero or one. A block contains at most 64 pixels
and ends at the row boundary if that comes first.

* Good, because the compiler accumulates results in 32-bit vector lanes.

### Use the pointer-sized iterator count

`filter(...).count()` accumulates in `usize`.

* Good, because the result has the type of a column index.
* Bad, because Rust 1.99.1 on x86-64 widened the comparisons to 64-bit lanes.

### Skip bands whose newest run has expired

Recording already finds the newest run at each ring place in each 16-row band.
An experiment retained those maxima and skipped expired bands when measuring area.

* It saved 0.45% of retired instructions on the first 15 seconds of Sintel.
  One elapsed-time pair favored each build. The median difference was 0.33%.

## More Information

The control was `21a696d5`. Both executables used the CI container's release
profile with Rust 1.99.1. Each ran on CPUs 0–7 of an Intel Core Ultra 9 285,
using all six rule sets and eight threads on the Blender Foundation’s
[Sintel (1920 × 818, 24 fps)](https://download.blender.org/durian/movies/Sintel.2010.1080p.mkv).
The paired command was `taskset -c 0-7 perf stat -e cpu_core/cycles/u,cpu_core/instructions/u -- seizurecheck --threads 8 --no-html --json report.json`
with the range below and `Sintel.2010.1080p.mkv`. Each range ran in control,
candidate, candidate, control order. Counters cover all threads.

| Range | Control seconds (runs 1, 2) | Candidate seconds (runs 1, 2) | Median user cycles (billions), control → candidate | Median instructions (billions), control → candidate |
| --- | --- | --- | --- | --- |
| `--to 15` | 20.071, 21.749 | 21.141, 21.399 | 531.87 → 507.79 (−4.53%) | 1,603.84 → 1,568.68 (−2.19%) |
| `--from 45 --to 75` | 131.457, 115.088 | 120.032, 113.930 | 3,034.02 → 2,984.42 (−1.63%) | 9,515.55 → 9,350.60 (−1.73%) |

The 15-second opening took longer in one pair and less time in the other. On
the longer workload the candidate took 8.69% and 1.01% less time. For that
range the CLI read from 0:00 and reported on 0:45–1:15. The one-minute system
load average ranged from 3.3 to 5.5 for the opening and from 5.1 to 12.1 for
the longer workload.

All four complete JSON files for each range were byte-identical. Their SHA-256
digests were `6d7034c9435e9722388d52c1510e8974c8b38f4c06eb67c3af3f6018813e36fa`
for the opening and `1158bbc26e6688ef4e6af0c6dd3a4babcd4fa1265e050946f47b2fca908665bb`
for the longer workload.
