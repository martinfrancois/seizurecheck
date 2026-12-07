## Context

A rule set holds two critical differences, one in its numbers for SDR content and one in its
numbers for HDR content. Ofcom and ISO used the same constant for both: 20 cd/m2 or more with the
darker state below 160 cd/m2 and no rule above. ITU-R's numbers for HDR content add a contrast
for a darker state of 160 cd/m2 or more. The pattern check takes the critical difference of the
flash rule (ADR 0094), and detection stages are shared between rule sets with the same critical
difference and reading.

## Goals / Non-Goals

**Goals:** the flash of issue 415 fails Ofcom and ISO in PQ and in HLG; a contrast of exactly
1/17 or less between bright states stays a pass; no SDR result moves; the verdict names where the
limit comes from.

**Non-Goals:** evaluating the lenient reading, which needs a second transition detection; a
change to the luminance PQ and HLG content is measured at; any change to the red flash rule.

## Decisions

- The two rule sets' critical difference in the numbers for HDR content takes the constant of the
  ITU-R rule set, `HDR_BRIGHT_STATE_CONTRAST`, so the three cannot drift apart, and the three
  share their detection stages on HDR content.
- The pattern rule follows without a line of its own, because stripes count by the flash critical
  difference.
- The interpretation applies to luminance flash failures and pattern failures. A red flash does
  not use the critical difference.

## Risks / Trade-offs

HDR material with a change of more than 1/17 between two bright states now fails Ofcom and ISO
where it passed. It failed ITU-R before, and ADR 0333 gives the sources for the limit.
