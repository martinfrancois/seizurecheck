## MODIFIED Requirements

### Requirement: The photometric model of a verdict

Each rule set's entry SHALL name the photometric model its verdict measured the video with: the
curve from code values to light and the white or peak of that curve in cd/m2. The HTML report
SHALL show it with the verdict.

#### Scenario: SDR video under ITU-R BT.1702-3

- **WHEN** an SDR video is analysed under ITU-R BT.1702-3
- **THEN** the entry names the BT.1886 curve with white at 200 cd/m2

#### Scenario: A stated display gamma of 2.2

- **WHEN** a file that states a display gamma of 2.2 is analysed
- **THEN** the entries of ITU-R, WCAG, the Trace proposal and NHK/JBA name the curve `gamma22`
  with white at 200 cd/m2, which the HTML report shows as a display with a gamma of 2.2
- **AND** the entries of Ofcom and ISO 9241-391 name Ofcom's voltage table with white at
  200 cd/m2

#### Scenario: PQ content

- **WHEN** PQ content is analysed under any rule set
- **THEN** the entry names the PQ curve with its peak at 10,000 cd/m2
