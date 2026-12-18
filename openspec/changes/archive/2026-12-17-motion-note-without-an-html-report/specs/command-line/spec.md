## ADDED Requirements

### Requirement: The motion note without an HTML report

Where no HTML report was written, as with `--no-html`, the summary's note on balanced transitions
SHALL end with how to get the stills instead of pointing at the report's stills. Refer to ADR 0289.

#### Scenario: Lights that are lit in turn, without an HTML report

- **WHEN** the video of the scenario "Lights that are lit in turn" is checked with
  `--standard itu-r-bt1702-3 --no-html`
- **THEN** the failure's row holds "100% of the transitions of this failure are balanced: it
  may be a false alarm if motion alone made them, real if an area flashes; they count as flashing
  either way; run again with --html PATH to write the report whose stills show which"
- **AND** the summary does not say "the report's stills show which"
