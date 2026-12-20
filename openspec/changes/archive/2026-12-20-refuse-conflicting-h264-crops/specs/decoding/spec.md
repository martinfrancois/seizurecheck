## ADDED Requirements

### Requirement: H.264 slices with conflicting visible rectangles get no verdict

When a slice selects a picture parameter set, the decoder SHALL compare the visible
rectangle bound to it with the current rectangle for the same sequence parameter set
number, where both are known. If any edge differs in luma samples, decoding SHALL stop
before that packet supplies a picture and the command SHALL give no verdict. This
comparison SHALL preserve the bound description for frame numbers.

#### Scenario: A replacement reveals an area hidden by the bound crop

- **WHEN** a slice selects the old picture set after its sequence set removes the right crop
- **THEN** decoding stops with a crop conflict and the command exits 2 without a verdict

#### Scenario: A crop moves without changing size

- **WHEN** the bound and current rectangles have equal dimensions but different origins
- **AND** a slice selects that picture set
- **THEN** the decoder refuses the packet

#### Scenario: No slice selects conflicting rectangles

- **WHEN** a repeated sequence set gives the same rectangle or a replacement is unused
- **THEN** the crop comparison does not refuse the stream
