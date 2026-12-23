## ADDED Requirements

### Requirement: The summary names a large flash within the area limit

The summary SHALL give a warning of a large flash within the area limit with its area and its solid
angle, each with its limit. It SHALL NOT repeat the same area as the largest flash area of the pass.

#### Scenario: A box over a tenth of the frame

- **WHEN** 10.42% of the frame flash and no screen is stated
- **THEN** the row of ITU-R BT.1702-3 says "warning: large flash within the area limit, on 10.4% of
  the frame (limit 25%), 0.021 sr of the view (over 0.006); changes no verdict"
