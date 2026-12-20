## ADDED Requirements

### Requirement: Record the colours of a sampled red transition

For a sampled red flash failure, the analysis SHALL give both endpoint luminances
under its photometric model when all sampled transitions on the first failing frame
share a pair of colours. It SHALL withhold the pair if the range cuts the start,
the WCAG exemption for two small bursts just ended or a pixel returned below the
ISO upper bound through expiry. The evidence SHALL leave the
red test and count unchanged, as ADR 0457 records.

#### Scenario: A comparison skips an intervening colour

- **WHEN** the sampled change is from red through nearly red to cyan
- **THEN** the luminances belong to red and cyan

#### Scenario: A held patch and an unrelated change

- **WHEN** a held red patch drops from 130 changes to 129 at frame 145 and a separate pixel changes
- **THEN** the new ISO failure gives no pair for that separate pixel

#### Scenario: A very dark red against black

- **WHEN** the 10-bit narrow-range BT.709 red of issue 426 alternates with black
  every two frames at 25 frames per second for two seconds
- **THEN** the four rule sets that measure it on BT.1886 fail for red flashes and
  report the red's luminance and zero for black
- **AND** Ofcom and ISO pass

#### Scenario: The other colour is brighter

- **WHEN** the same red alternates with reference white
- **THEN** the BT.1886 red flash failures identify the dimmer endpoint as the saturated red
