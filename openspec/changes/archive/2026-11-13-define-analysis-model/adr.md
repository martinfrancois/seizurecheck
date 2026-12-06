# Decision review

## Does this change make a lasting decision?

Yes. The change is nothing but decisions: it fixes how seizurecheck measures a flash under each rule
set, before any analysis code exists. None of them could be read off the code later, because the
code would show one reading and not the readings that lost.

## Decision records of this change

- Added docs/adr/0042-photometric-model-per-standard-and-content-type.md: which transfer function
  and peak luminance each rule set applies to sRGB content, SDR video, PQ and HLG.
- Added docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md: a transition
  is a new extreme of a pixel that differs by the critical difference from a sample at most 66 ms
  old.
- Added docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md: runs count once, at
  their first member, in a half-open second on exact timestamps.
- Added docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md: flash area is
  counted per pixel, not per frame-wide event.
- Added docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md: the Trace 2024
  rule set counts a transition only when enough of a window makes it within 20 ms.
- Added docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md: flashes faster than
  the rule set's bound merge into two transitions.
- Added docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md: the red
  share uses linear values in the content's primaries, and red and luminance transitions have
  separate counts.
- Added docs/adr/0049-flash-area-windows-scale-with-the-frame.md: windows scale with the frame,
  round down and are tested at every position; the Trace 2024 rule set uses its 416 x 416 window.
- Added docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md: the
  NHK/JBA percentages are 20 and 40 cd/m2, the relaxed tier has three limits, and a scene change
  involves 80% of the frame.
- Added docs/adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md:
  the level and span of the warning that ADR 0035 left open.
- Added docs/adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md: "more than
  1/17" for PQ and HLG content, and no transition between bright images for SDR content.
- Added docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md: integer
  luminance from pinned lookup tables, integer comparisons, exact time.
- Added docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: one pass, shared detectors, rule
  sets as data.
- Added docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md: WCAG's
  exemption for fine balanced patterns as a block test for the size plus a balance test.

No record is superseded. docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md and
docs/adr/0035-extended-flashing-is-a-warning.md each gain a link to the record that settles the
point they left open; their decisions are unchanged.

## Records in force that this change relies on

- docs/adr/0008-standards-text-decides-over-harding.md: a standard's text goes before any tool's
  behaviour.
- docs/adr/0014-fill-gaps-with-named-interpretations.md and
  docs/adr/0015-four-step-procedure-for-interpretations.md: how a gap is filled and in which
  order sources decide.
- docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md: the red flash definition for
  ITU-R, Ofcom and NHK/JBA.
- docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md: each rule set keeps the boundaries and
  the window of its own text.
- docs/adr/0021-viewing-condition-default-with-override.md: the WCAG window on a 1920 x 1080
  display, and the stated viewing condition.
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md: an analysis version per
  standard.
- docs/adr/0035-extended-flashing-is-a-warning.md: extended flashing never changes a verdict.
- docs/adr/0036-analyse-the-whole-frame.md: no overscan border is trimmed.
- docs/adr/0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md: the analysis
  lives in `seizurecheck-core`.
