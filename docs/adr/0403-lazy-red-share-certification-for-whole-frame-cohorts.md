---
status: accepted
date: 2026-12-17
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Lazy red-share certification for whole-frame cohorts

Narrowed by [ADR 0650](0650-the-red-check-looks-back-a-limited-way.md): a frame close behind one
that Level 2 has to do goes to Level 2 too, and the walk back through the kept frames has a limit.

Narrowed by [ADR 0609](0609-the-red-check-leaves-out-a-proof-that-can-spare-little.md): the quick
proof of Level 1 is left out where it reads at least a quarter as many frames as Level 2 would.

## Context and Problem Statement

[ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md) and
[ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md)
track red-share turning points (`R / (R + G + B)`) per pixel across frames. Under all six rule sets,
broadcast cohorts using `OfcomTable` photometry (Ofcom and ISO) evaluate red flash area against a
25% whole-frame threshold (`Admitter::All`), whereas WCAG 2.3.1 evaluates BT.1886 red flashes
inside a 341x256 viewing window (`1.05%` of a 1080p frame). Running eager per-pixel `RedShare8`
state updates for every whole-frame cohort on every frame spends substantial CPU even when the
frame holds far fewer than 25% saturated-red pixels. How can whole-frame red-share tracking defer
exact work on frames that cannot fail while keeping windowed WCAG exact and avoiding costly disk
replays?

## Decision Drivers

* Eliminate eager `RedShare8` per-pixel updates for whole-frame cohorts on frames that provably
  cannot reach the 25% area limit or warning threshold.
* Guarantee bit-for-bit identical red-flash transition counts, warnings, failures and peak areas
  compared to eager execution.
* Avoid late-film uncertified frames that would trigger full-file disk replay.
* Keep windowed WCAG (`1.05%` area threshold) fast and predictable on feature films.

## Considered Options

* Defer whole-frame `RedShare8` cohorts through `LazyRedShare` while keeping windowed WCAG eager
* Defer both whole-frame cohorts and windowed WCAG through `LazyRedShare`
* Keep all `RedShare8` cohorts eager on every frame

## Decision Outcome

Chosen option: "Defer whole-frame `RedShare8` cohorts through `LazyRedShare` while keeping windowed
WCAG eager", because whole-frame `OfcomTable` cohorts stay clean on ~97% of feature-film frames
with zero external replays (`13x` cheaper than eager), whereas windowed WCAG's `1.05%` threshold
triggers continuous candidate frames through the end of real feature films and forces expensive
disk replay when deferred.

`crates/seizurecheck-core/src/analysis/lazy_red_share.rs` tracks whole-frame `OfcomTable`
`RedShare8` cohorts (`Ofcom` and `ISO`) lazily. During Pass 1, each frame records cheap per-band
red-pixel and luminance summaries (Level 1) to prove whether a frame can possibly accumulate enough
saturated-red pixels to affect a whole-frame verdict or warning. Candidate stretches are certified
asynchronously using bounded in-memory Level-2 verification over the retained `ReplayWindow`,
falling back to external replay only if an uncertified stretch is evicted before settling.
`BT.1886` cohorts (including windowed `WCAG`) remain eager in Pass 1 so they never stall on
uncertified late-film windows. Since
[ADR 0500](0500-red-transitions-are-counted-a-second-time-without-starting-again.md) the exact steps
follow the red share under two readings, and the bounds of the other steps hold for both.

### Consequences

* Good, because `OfcomTable` whole-frame `RedShare8` work drops by an order of magnitude on typical
  feature films while remaining 100% bit-exact.
* Good, because bounded in-memory Level-2 verification settles short red stretches without reading
  the input file a second time, and automatic external fallback guarantees exactness even under
  eviction.
* Good, because keeping windowed WCAG eager avoids the measured `~3,000 core-s` certification
  overhead and `310 s` full-film disk replay observed when deferring WCAG.
* Neutral, because `LazyRedShare` adds a cohort-eligibility gate (`OfcomTable` + `WholeFrame`
  only) alongside eager `RedShare8`.

### Confirmation

Run `cargo test --locked -p seizurecheck-core --lib -- analysis::lazy_red_share` and
`cargo test --locked -p seizurecheck-core --lib -- analysis::batch::tests::async_window_replay_under_eviction_preserves_captures_and_exactness`,
plus the `result_digest` and `generated_digest` integration suites.

## Pros and Cons of the Options

### Defer whole-frame `RedShare8` cohorts through `LazyRedShare` while keeping windowed WCAG eager

Apply lazy Level-1/Level-2 certification exclusively to whole-frame `OfcomTable` cohorts (`Ofcom`
and `ISO`) and run `BT.1886` cohorts (including windowed `WCAG`) eagerly in Pass 1.

* Good, because whole-frame cohorts have a 25% area threshold where ~97% of frames certify trivially
  with zero external replay.
* Good, because WCAG never triggers uncertified late-film disk replays.
* Bad, because both eager and lazy `RedShare8` execution paths must stay aligned on red-share
  semantics.

### Defer both whole-frame cohorts and windowed WCAG through `LazyRedShare`

Extend Level-1/Level-2 lazy certification (with or without a `4x4` lattice tracker) to windowed
WCAG `BT.1886` `RedShare8`.

* Good, because all `RedShare8` cohorts would share one deferred path.
* Bad, because WCAG's `1.05%` window threshold generated 65,480 candidate frames (36% of the
  179,995-frame *Dominion* film) and left 82 to 89 frames uncertified past frame 170,800, adding
  hundreds of seconds of certification CPU and a 310 s full-film disk replay.

### Keep all `RedShare8` cohorts eager on every frame

Update every pixel's `RedShare8` state for every cohort on every frame during Pass 1.

* Good, because no lazy certification or Level-2 replay code is required.
* Bad, because whole-frame `OfcomTable` `RedShare8` spends ~1,500+ core-seconds on a two-hour 1080p
  film even when almost no frame can approach 25% saturated red.
