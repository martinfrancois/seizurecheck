## ADDED Requirements

### Requirement: A file whose container states a crop gets no verdict

When the container of the checked file states a crop, the command SHALL give no verdict, exit
with code 2 and name the four edges of the crop in its message, because players differ on whether
they apply it. Why: `docs/adr/0204-a-file-whose-container-states-a-crop-gets-no-verdict.md`.

#### Scenario: A crop over a flashing border

- **WHEN** a user checks a Matroska file whose `PixelCrop` elements crop 16 columns at each side,
  where the stored picture flashes
- **THEN** the command exits with 2, names the crop, and says there is no verdict

#### Scenario: The same file without the crop

- **WHEN** a user checks the same packets in a Matroska file without `PixelCrop` elements
- **THEN** the command exits with 1
