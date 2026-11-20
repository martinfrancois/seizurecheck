## MODIFIED Requirements

### Requirement: The flash area is a pixel count on the whole frame

At every frame, the flash area SHALL be the pixels that each exceed the transition limit, counted
on the whole frame with no border trimmed. Pixels need not flash in step to add up, and the
transitions of different pixels never add up to one count. WCAG SHALL also apply its bound on
successive small bursts. These interpretations are recorded in ADRs 0036, 0045 and 0282.

#### Scenario: Two areas out of step

- **WHEN** two areas that each cover less than a rule set's area limit flash on alternating frames during
  overlapping bursts, each pixel with seven runs within one second, and together they cover more
  than the limit
- **THEN** the rule set fails

#### Scenario: Different pixels do not share a count

- **WHEN** two areas each have four runs within one second at different times
- **THEN** no pixel exceeds a limit of six and the rule set passes
