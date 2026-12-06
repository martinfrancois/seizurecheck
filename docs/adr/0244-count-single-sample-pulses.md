---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Count single-sample pulses with agreeing neighbours

## Context and Problem Statement

[Issue 241](https://github.com/martinfrancois/seizurecheck/issues/241) gives one-pixel light lines
that pulse from code value 255 to 195 and back while covering 30.6% of the frame. Their spacings
are 4, 6, 8, 12 and 20 pixels. All four pattern rule sets pass them at `71fcb9ed`.
A separate reproduction repeats `[127,255,127,0]` to `[97,195,97,0]` over 31.25% of a smaller
frame. It passes too. How should the pulse check read these lines without mistaking a slowly
drifting soft edge for a pulse?

## Decision Drivers

* A line that dims and brightens in place must contribute pulse evidence.
* Preserve the critical-difference gate on two-sample stripes from ADR 0239.
* Preserve the twelve slow drifts, the one-pixel-soft-edge drift, fades, cuts and single steps.
* A line's narrowness must not prevent its repeated pattern from reaching the changing limit.

## Considered Options

* Admit a single sample with agreeing neighbours and weight its pulse by half a period
* Admit a single sample with agreeing neighbours and count only that sample
* Admit every single sample

## Decision Outcome

Chosen option: "Admit a single sample with agreeing neighbours and weight its pulse by half a period",
because it detects all five hard-line spacings and the softened reproduction while retaining the
existing two-sample gate.

A stripe one sample wide takes its sample as its level only when the samples immediately before
and after it along the primary scan line differ by less than the rule set's critical difference.
Both neighbours must lie inside the frame. Otherwise the stripe has no level and resets its track.
The existing stripe matching and critical step-and-return rule still apply. A pair of critically
different samples at width two still has no level; wider stripes still average their interior.

A pulse of a single-sample stripe contributes half its detected period in scan samples, rounded
down and at least one, to the tile's pulse evidence. It represents the light or dark half of the
repeated pair rather than only the bright line's width. Without this weight, spacing 20 still
passes because too little of the tile pulses. The weight changes the evidence for classifying a
tile, not the measured pattern area. Pixels still read the turn at their stripe ends as in ADR 0226.
This is an interpretation of pattern motion, not a new standard threshold.

### Consequences

* Good, because the check reads both measured stationary pulse cases without removing the
  protection against critically different edge samples.
* Good, because it uses the existing frame map and tracks, with no additional frame plane.
* Bad, because asymmetric neighbours can suppress a genuine single-sample pulse. The rule does
  not establish coverage of arbitrary narrow waveforms or motion speeds.
* Bad, because weighting a single sample assumes that its pulse represents half the detected
  pair. No source supplies a numerical pulse-evidence rule for a tile.

### Confirmation

The `issue_241_` tests in `crates/seizurecheck-core/tests/pattern/pulse.rs` cover the five hard-line
spacings, their still and one-step controls, and the softened stationary reproduction separately.
Run the entire `pulse::` module for the prior pulse, fade, cut and drift controls. Compare the
72 drawn and 250 encoded stills of ADR 0167 with the unchanged baseline.

## Pros and Cons of the Options

### Admit a single sample with agreeing neighbours and weight its pulse by half a period

Use neighbour agreement to reject a sample on an asymmetric slope and weight the admitted pulse
by the repeating pair it represents.

* Good, because a sparse bright line contributes evidence for its pattern instead of only itself.
* Bad, because the weighting is an implementation interpretation requiring still-image controls.

### Admit a single sample with agreeing neighbours and count only that sample

Apply the same level gate but keep one pulse unit per single sample.

* Good, because it preserves the existing pulse counter without a special weight.
* Bad, because the hard lines every 20 pixels still pass with no changing area in the regression.

### Admit every single sample

Use the stripe sample without testing either neighbour.

* Good, because no single-sample stripe loses its level.
* Bad, because the earlier experiment in issue 241 made two period-four slow drifts fail.

## More Information

A temporary frame-map trace at `71fcb9ed` covered frames 1 through 11 of each 10-frame triangle.
In the hard period-four case, column 120 stayed a one-sample light stripe. In the softened case,
column 121 stayed a one-sample light stripe and columns 122 through 124 formed the dark stripe.
The bright sample received `NO_LEVEL` on every frame after the initial frame, which had no
previous map. The dark stripe's interior stayed constant. These observations establish the same
missing-level mechanism for these two fixtures; they do not establish it for other softened patterns.

On Linux x86-64, all eleven pulse tests passed, including the twelve narrow slow drifts and the
P1 one-pixel-soft-edge drift. The hard-line and softened regressions also passed explicit checks
that their changing area exceeds a quarter of the frame. Against a freshly built `71fcb9ed`
baseline, all 72 drawn stills retained their stationary/changing failure classifications under
ITU-R BT.1702-3. All 250 encoded stills retained their verdicts and failure kinds under that rule
set, 233 passes and 17 failures. Both encoded runs used the same input hashes and pinned
FFmpeg `v9.0.2-1`. These controls do not establish coverage of every asymmetric single-sample pulse.

The seven focused digest checks passed, including the actual Trace recorder. The 792 recorded
Trace outcomes and all six digest hashes were unchanged. Only the four pattern analysis versions
changed in the smoke report: ITU-R, Ofcom and provisional ISO 25 to 26, NHK/JBA 24 to 25.
The measured smoke digest is `cce76f2eb47b8f1b5adcfdb90ced38a0b29207664e874497dd6e154d73b17cde`.
