## MODIFIED Requirements

### Requirement: The schema says what the largest flash areas leave out

The JSON Schema SHALL say that `largest_flash_areas` is null where the rule set does not measure the
area. It SHALL say that the list leaves out a kind that fails, and all luminance flashes once one used
the relaxed tier, and name the list that gives the area of the flash. It SHALL say too that this is so
where that flash broke a limit of the tier only in the margin of a time range, and that the list leaves
out red flashes that build up over several frames.

#### Scenario: A pass with an empty list

- **WHEN** a program reads an empty list of a rule set that passes without a warning, for a file
  checked without a time range
- **THEN** the schema tells it that no pixel had more transitions than the flash limit allows, and
  that red flashes that build up over several frames are not included
