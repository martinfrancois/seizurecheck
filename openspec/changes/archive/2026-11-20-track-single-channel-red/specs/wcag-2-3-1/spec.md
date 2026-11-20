## ADDED Requirements

### Requirement: Synchronized coarse areas undergoing single-channel red excursions

Under ADR 0280, WCAG 2.2 SC 2.3.1 MUST also count monotone excursions on one linear-light
RGB axis. The endpoints MUST have defined chromaticity, opposite red classes and UCS distance
above 0.2. A hold preserves the leg.

#### Scenario: An oscillation missed by short comparisons

- **WHEN** the full field repeatedly moves from sRGB (255,0,0) to (255,0,255) and back in 16-frame
  monotone legs at 120 fps, with each short comparison below the distance limit
- **THEN** WCAG reports red flashing

#### Scenario: Adjacent blue codes at the distance limit

- **WHEN** such a triangle rises linearly in blue code to 216 or 217 at fixed red 255 and green 0
- **THEN** the former passes and the latter fails for red flashing

### Requirement: The WCAG single-channel count measures a common area

The supplemental count MUST require coarse support and the same pixels with shared origins and crossing dates.
A completed measurement MUST survive unrelated events until its first leg leaves the counting second. Both counts and areas MUST remain independent of
the sampled reading.

#### Scenario: Concurrent area in opposite phases

- **WHEN** two coarse 144-pixel patches in an 850-pixel viewing window undergo seven synchronous
  qualifying excursions within a second in either relative phase
- **THEN** their 288 pixels qualify together

#### Scenario: Separate bursts

- **WHEN** those patches undergo successive slow bursts and each stops before the other begins
- **THEN** their areas do not combine in the supplemental count

## MODIFIED Requirements

### Requirement: Results disclose the retained red trajectory restrictions

Under ADRs 0252 and 0280, every WCAG result MUST explain the borrowed 66 ms limit on sampled
red comparisons and the separate synchronized single-channel reading. It MUST disclose the
requirement for exactly one saturated-red endpoint, direction by entering or leaving red and
the unevaluated general colour-path reading.

#### Scenario: A passing video

- **WHEN** WCAG analysis passes a video
- **THEN** the existing red interpretation explains all retained trajectory restrictions and
  the unevaluated alternative

#### Scenario: A red flash failure

- **WHEN** WCAG analysis fails a video for red flashing
- **THEN** the same disclosure accompanies the failure without claiming an alternative verdict

#### Scenario: Another standard is selected

- **WHEN** analysis selects a rule set other than WCAG
- **THEN** this WCAG-specific disclosure is absent and its existing interpretation remains
