---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Check motion history before shortening pattern replay

## Context and Problem Statement

A striped picture can keep part of the map occupied for minutes. In the
384-frame excerpt in [the persistent stripes study](https://github.com/martinfrancois/seizurecheck/issues/681),
the earliest contributing pixel dates to the first frame. How much work can
we avoid when [ADR 0391](0391-replay-patterns-from-an-empty-map.md) gives
no recent restart?

## Decision Drivers

* Preserve onset times, motion classes and short exposures.
* Keep the detailed check available whenever history matters.
* Bound the memory spent trying to avoid a long replay.

## Considered Options

* Prove a bound on motion or verify that earlier history has expired
* Always start the detailed check a fixed distance back
* Always replay from the last empty map

## Decision Outcome

Chosen option: "Prove a bound on motion or verify that earlier history has
expired". These checks answer different questions.

First, the detector can rule out a failure without assigning every tile a
motion class. It counts all mature pixels against the stationary limit.
For the other limits, it counts every mature pixel outside tiles proved
stationary. The proof needs the full turn memory and two motion windows.
Unknown earlier pulses, directions and pending stripe movements count
against the tile. For a pixel absent on the first retained picture, assume
it was present immediately before. This overcounts possible returns.
A tile qualifies only if every permitted history and stillness reading
leaves it stationary. A mature edge contributes to the short exposure
calculation only with support from a mature pattern tile.

Second, a detailed check can start later if it proves that the missing
history has expired before the first requested measurement. It tracks gaps
per tile, checks the flat stripes and waits for earlier tracks to disappear.
It carries the stillness reference forward because gaps on individual tiles
do not reset that reference. Two turn memories leave time to replace the
reference and expire the readings made with the old one. A repeat at the
cut or a missed deadline sends the check back to the earlier restart.

### Consequences

The motion check starts retaining up to 32 luminance planes after 48
pictures without a fresh restart (224 until
[pull request 732](https://github.com/martinfrancois/seizurecheck/pull/732)).
A plane has at most 2,100,000 pixels.
At 1080p the 32 planes occupy at most 254 MiB per distinct luminance
history. Once the same stretch already needs replay, the check saves no
work and stops. Only the detailed detector supplies reported onsets.

### Confirmation

Run the core tests `motion_bound_only_credits_tiles_shown_stationary`,
`the_bounds_credit_only_tiles_an_uninterrupted_pass_reads_as_stationary`,
`shorter_replay_retries_if_a_panel_survives_the_cut` and
`phase_checkpoint_outlives_the_256_picture_window`. Compare both reports
and exit codes on the 384-frame excerpt with an uninterrupted detailed check.

## Pros and Cons of the Options

### Prove a bound on motion or verify that earlier history has expired

Both checks keep the earlier restart available. They save work when the
history permits it and add state and extra scans when they fail.

### Always start the detailed check a fixed distance back

This limits the number of pictures read. A stripe that survives the cut
loses its true onset and earlier motion.

### Always replay from the last empty map

This reuses the proven restart alone. A single unresolved frame near the
end of a long stretch can force the detector to revisit the whole stretch.
