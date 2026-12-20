## MODIFIED Requirements

### Requirement: A size shown at keeps the default pattern distances

Under a size shown at, the pattern band SHALL take its fine end from 3,240 CSS pixels at the
smaller of the two scales and its coarse end from 9,720 CSS pixels at the larger. An angle for
fine patterns SHALL take the smaller scale. This is an interpretation, recorded in ADR 0370.

#### Scenario: A stretched file

- **WHEN** a 1920 by 1080 video is checked shown at 960 by 1080, or at 1920 by 540
- **THEN** the fine end of the band is that of a 1920 by 1080 frame by default and the coarse end
  that of a 3840 by 2160 frame by default
