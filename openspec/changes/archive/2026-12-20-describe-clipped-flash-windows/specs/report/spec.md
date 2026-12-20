## MODIFIED Requirements

### Requirement: A window past the edge of the frame

A window that reaches past the edge of the frame SHALL give its position inside the frame and keep
the pixels of the whole window as the region the share is taken of. The summary and HTML SHALL
identify the whole window and its pixel count as the basis of the percentage. The HTML details
SHALL label the size and position of the portion inside the frame separately.

#### Scenario: A window larger than the frame

- **WHEN** a window of 2,000 by 2,000 pixels is measured on a 1920 by 1080 frame
- **THEN** the failure gives the part of the window inside the frame as its position and size
- **AND** the share is taken of the 4,000,000 pixels of the whole window
- **AND** the summary and HTML describe the share as a percentage of those 4,000,000 pixels
- **AND** the HTML identifies 1920 by 1080 as the portion inside the frame
