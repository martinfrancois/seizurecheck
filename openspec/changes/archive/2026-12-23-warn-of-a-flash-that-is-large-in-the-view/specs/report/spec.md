## ADDED Requirements

### Requirement: A large flash within the area limit says how much of the view it covers

The JSON report SHALL give the warning kind `large_in_view` with a `solid_angle` that holds
`steradians` and `limit_steradians`, and null in `solid_angle` for any other kind. The HTML report
SHALL give the solid angle, the share of the frame and the area limit, SHALL say that it takes the
screen and the nearest distance the report assumes, and SHALL say that the verdict does not change.

#### Scenario: A box over a tenth of the frame

- **WHEN** 240 of the 2,304 pixels of a 64 by 36 video flash and no screen is stated
- **THEN** the JSON report gives 0.020577 sr against 0.006 sr
- **AND** the HTML report says "it covers 0.021 sr of the view"
