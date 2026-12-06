# Spec Delta

## ADDED Requirements

### Requirement: The summary gives the share of balanced transitions

Where a failure for luminance flashes names an interpretation, the summary SHALL end the line of
the failure with the share of its transitions that are balanced, in the words of the HTML report,
and SHALL add that seizurecheck counts these transitions as flashing whatever makes them.

#### Scenario: Lights that are lit in turn

- **WHEN** a video of lights in two groups that are lit in turn, 4 changes per second over half
  of the frame, is checked with `--standard itu-r-bt1702-3`
- **THEN** the line of the failure ends with "100% of the transitions of this failure are
  balanced, and seizurecheck counts them as flashing whatever makes them"
- **AND** the interpretations after the rule sets hold the words of `motion-counts-as-flashing`
  with its decision record

#### Scenario: A flash of the whole frame

- **WHEN** a video whose whole frame flashes 4 times per second is checked
- **THEN** the summary does not hold the word "balanced"
