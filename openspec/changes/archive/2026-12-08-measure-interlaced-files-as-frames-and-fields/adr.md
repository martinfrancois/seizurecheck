# Decision review

## Does this change make a lasting decision?

Yes. It decides that the command measures an interlaced file the field model admits as frames and
as fields and fails a rule set when either fails, after measurements showed that neither
measurement alone finds every failure.

## Decision records of this change

- Added docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md: an interlaced
  file the field model admits is measured as frames and as fields, each failure names the
  measurement that found it, and `--presentation` goes. It narrows
  [ADR 0264](../../../../docs/adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md)
  and [ADR 0159](../../../../docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md).

## Records in force that this change relies on

- docs/adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md: the model and
  its domain.
- docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md: the
  not-checked note for a file whose fields were not measured to the end.
- docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md: the
  memory estimate, run again for the fields.
- docs/adr/0329-the-version-numbers-restart-at-the-first-release.md: the analysis versions and
  the schema version stay as they are before the first release.
- docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md: the option goes with no alias.
