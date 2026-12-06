# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md: which lenient
  readings seizurecheck evaluates and how, the class of every interpretation, what the report says
  per failure and per rule set, and why `motion-counts-as-flashing` is outside the mechanism.
- Narrowed docs/adr/0110-the-report-says-where-the-cores-result-is-incomplete.md: a failure is
  now marked as resting on an interpretation where an evaluated reading alone removes it.

## Records in force that this change relies on

- docs/adr/0007-definite-verdict-per-standard-and-version.md
- docs/adr/0014-fill-gaps-with-named-interpretations.md
- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md
- docs/adr/0140-motion-stays-in-the-flash-count.md
- docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md
- docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md
