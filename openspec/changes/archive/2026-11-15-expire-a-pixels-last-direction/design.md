# Design

## Context

A counting stage keeps, per pixel, a ring of its newest runs and the direction of its last
transition. `Counter::record` in `crates/seizurecheck-core/src/flash/counting.rs` skips a transition
in that direction, band of rows by band of rows on the threads of the analysis. Every frame
arrives with the oldest frame inside its counting window, which the clock works out on exact
timestamps, and that frame travels with the counted frame through the synchrony gate.

## Goals / Non-Goals

**Goals:**

- Whether a transition starts a run depends on the second before it and on nothing older.
- A time range reports the flash failures the whole file has on its frames, and the records say
  what can still differ.
- The limit is the rule sets' counting window, at one point of change.

**Non-Goals:**

- Counting a window from its own transitions alone. A run stays dated by its first member, which
  Trace's lists need.
- Any change to a threshold, a merge or the synchrony gate.
- Any change to the report beyond wording that is no longer true.

## Decisions

- **The direction expires with the pixel's last transition, not with the date of its run.**
  Recorded in `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`, with
  the measurements and the two other options.
- **The last transition is stored as a run of that transition alone.** The counter packs the frame
  and the direction into 32 bits, the type its ring places already use, so the test is one
  comparison with the oldest frame of the window. That costs 4 bytes per pixel where the
  direction took 1. The plane of last transitions is split into bands of rows like the ring
  places, so the result is the same on any number of threads (ADR 0124).
- **The window is the counted frame's own.** `record` takes the oldest frame inside the counting
  window of the frame it counts. Under the synchrony gate that frame is counted after later
  frames arrived, and the limit must not move with them.
- **The margin before a range gets one more counting window.** `Margins::for_rule_sets` sums what
  a counted frame looks back over once, with `COUNTING_WINDOW` twice, and adds the relaxed tier and
  the span of the extended-flashing warning to that sum, so both get the second window and the
  margin follows the rule sets' data as before.
- **The flash tests' memory estimate goes from 60 to 63 bytes per pixel and rule set.** The
  estimate stays above every figure measured. The largest is the 59 bytes per pixel that NHK/JBA
  adds to the five others (ADR 0086), and its own counting stage now holds 3 more. Two analyses of
  Trace's broadcast videos, 896 MB each by the estimate, still fit together under the limit of
  1.8 GB of ADR 0118. With 66, two counting stages per rule set, they would be 921 MB each and
  run one at a time.

## Risks / Trade-offs

- Results change though no text asked for it. Areas on real footage grow and some failures start
  a frame earlier. The analysis versions say so, and ADR 0157 lists what moved.
- A range reads one second more before it.
- The claim about ranges is shown on generated videos at seven frame rates and on 23 ranges of
  real footage. Warnings and pattern results at an edge of a range can still differ, and the
  outputs keep saying that a check of the whole file can give another result.
