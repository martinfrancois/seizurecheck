## ADDED Requirements

### Requirement: The count chart legend explains each line

The HTML report SHALL explain each line in the count chart legend. For a kind of flash with a
relaxed tier, the report SHALL NOT say that crossing the line where the tier starts is enough
to fail.

#### Scenario: A pass above the start of the relaxed tier

- **WHEN** the NHK/JBA result is a pass with a warning at 8 luminance transitions in one second
- **THEN** the legend says the relaxed tier applies above 6 luminance transitions
- **AND** the chart does not say the rule set fails above that line for luminance flashes
