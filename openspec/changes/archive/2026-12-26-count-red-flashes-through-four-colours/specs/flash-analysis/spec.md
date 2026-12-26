## MODIFIED Requirements

### Requirement: The broadcast rule sets count red transitions as WCAG does

ITU-R BT.1702-3, Ofcom Annex 1, ISO 9241-391 and the NHK/JBA guideline SHALL count red
transitions by sampled comparisons within 66 ms, by synchronized excursions along one
linear-light RGB component and by synchronized excursions between turning points of the red
share, each counted apart. The two gradual counts SHALL read every pixel with a transition, as
these rule sets count the flash area per pixel (ADR 0325).

#### Scenario: A gradual red flash

- **WHEN** the full frame makes a gradual red flash that WCAG fails, along one component or on a
  curved path
- **THEN** the four rule sets fail it for red flashes too

#### Scenario: A slow red change after a colour that came back

- **WHEN** a video at 25 frames per second shows a weak red, a brown close to it, an orange, the
  brown again for ten frames, then turns slowly into a full red and changes six times quickly
  between the two
- **AND** the last change comes 24 frames after the last frame of the brown that was held
- **THEN** WCAG 2.3.1 and the four rule sets fail it for red flashes
- **AND** they pass it when the last change comes one frame later

#### Scenario: A red flash through four colours

- **WHEN** the full frame goes through the cycle of four colours that WCAG fails, in either
  direction
- **THEN** the four rule sets fail it for red flashes too
