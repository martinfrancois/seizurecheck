## ADDED Requirements

### Requirement: Run dating discloses the uncomputed stricter reading

The JSON and HTML reports SHALL explain the prior-transition consequence of first-member run
dating in `runs-in-a-half-open-second`, as decided in ADR 0263. They SHALL distinguish the
uncomputed stricter window-local reading from the evaluated direction-never-expires lenient
reading, without claiming case-specific dependence of a pass on the earlier transition.

#### Scenario: A prior rise dates the first run outside the burst's second

- **WHEN** the issue 186 sequence passes with a prior same-direction rise
- **THEN** JSON and HTML explain that a burst's first change adds no run inside the counting second
  when it continues a run dated before that second
- **AND** they state that counting each second from its own transitions is not evaluated
- **AND** the evaluated lenient reading still means that a direction never expires

#### Scenario: The same burst without the prior rise fails

- **WHEN** the issue 186 burst is analysed without the prior rise
- **THEN** the five applicable regression rule sets still fail
- **AND** the same interpretation disclosure appears as an explanation of the applied rule,
  without asserting that this input contains the prior-transition case
