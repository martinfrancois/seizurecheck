## MODIFIED Requirements

### Requirement: HDR content uses the HDR critical difference of each rule set

Each rule set SHALL hold one critical difference for SDR content and one for PQ and HLG content.
The analysis core SHALL detect the luminance transitions of PQ and HLG content with the second
one, and of sRGB content, SDR video and content that states a display gamma of 2.2 or 2.8 with the
first.

#### Scenario: The same luminances as SDR and as HDR content

- **WHEN** two states of 160 and 180 cd/m2 flash in PQ content and in sRGB content
- **THEN** ITU-R BT.1702-3 counts no transition in either, WCAG 2.3.1 counts one in the PQ
  content only, and the Trace Center 2024 proposal counts one in both
