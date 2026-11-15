# Decision review

## Does this change make a lasting decision?

Yes. It changes an interpretation of every rule set, how long a pixel's last direction decides
whether a transition starts a run, and with it the margin a time range reads.

## Decision records of this change

- Added docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md: a transition
  continues a run only while the pixel's last transition is inside the counting window, decided
  by step 2 of the four-step procedure, and the margin before a time range holds two counting
  windows.
- Superseded docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md by
  docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md
- Superseded docs/adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md by
  docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md: step 2 decides the limit.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: a change that can alter a
  verdict raises the analysis version.
- docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md: a frame is counted
  once the frames after it are known.
- docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md: a run that starts within
  the merge interval refreshes an earlier one.
- docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md: scene changes
  are counted like the transitions of a pixel.
- docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md: a run is a frame
  number and a direction in 32 bits.
- docs/adr/0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md: the
  flash tests limit their memory by an estimate per pixel.
- docs/adr/0124-work-on-a-frame-runs-in-bands-of-16-rows.md: the run rings are written in bands
  of rows, and every result is the same on any number of threads.
- docs/adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md: the pinned
  results of the real footage.
- docs/adr/0149-extended-flashing-is-timed-on-whole-frames.md: the span of the extended-flashing
  warning, which the margin before a range covers. This change gives that margin the second
  counting window and leaves the rest of the record as it is.
- docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md: the wording of the
  outputs for a time range, which stays.
- docs/adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md: the time ranges of the
  real-footage check.
