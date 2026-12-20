## MODIFIED Requirements

### Requirement: Flashing the verdict has judged draws no warning of a moving flash

A frame where the pixels that turned more often than the transition limit within the counting window
are over the area themselves SHALL NOT start or extend a warning of a possible flash on a moving
object. A warning that begins at most one second before a failure of the rule set for luminance
flashes, or before its warning of flashes that stay within the relaxed tier, and ends at most one
second after it SHALL be dropped. A failure for scene changes SHALL NOT drop one.

#### Scenario: The object stands still

- **WHEN** a patch over 30% of the frame flashes 7.5 times a second and does not move
- **THEN** all six rule sets fail, and none warns of a possible flash on a moving object

#### Scenario: The object stands still and then moves

- **WHEN** the same patch flashes for one second where it is, and then goes on flashing for more than
  two seconds and jumps past its own width before each flash
- **THEN** all six rule sets fail, and each warns of a possible flash on a moving object that ends
  more than a second after its last failure

#### Scenario: A small light fails during the whole passage

- **WHEN** a light over 3.2% of the frame flashes in one place, and a patch flashes and jumps
  during that time
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal fail without the warning, and the other four
  rule sets pass with it

#### Scenario: Flashes in the relaxed tier

- **WHEN** an area over a quarter of the frame flashes 3.5 times in a second within every limit of
  the relaxed tier of the NHK/JBA guideline, and one of its pixels changed once more before that
- **THEN** the NHK/JBA guideline passes and warns of the relaxed tier alone

#### Scenario: Flashes that merge

- **WHEN** a whole frame changes between black and white on every frame at 144 frames per second
- **THEN** ISO 9241-391 fails at the onset and does not warn of a possible flash on a moving object
