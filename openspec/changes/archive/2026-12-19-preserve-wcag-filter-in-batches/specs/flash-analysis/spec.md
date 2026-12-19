## MODIFIED Requirements

### Requirement: A rule set gets the same result alone and together with others

A rule set SHALL get the same result when it is selected alone as when it is selected together
with other rule sets that share work with it. The result SHALL also be the same across
thread counts.

#### Scenario: Three rule sets in one pass

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom and ISO 9241-391 together
- **THEN** each of the three results equals the result of analysing the video against that rule
  set alone

#### Scenario: Five rule sets in one pass

- **WHEN** a video is analysed against ITU-R BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391 and the
  Trace Center 2024 proposal together
- **THEN** each of the five results equals the result of analysing the video against that rule
  set alone

#### Scenario: The NHK/JBA guideline with the five others

- **WHEN** a video is analysed against all six rule sets together
- **THEN** each of the six results equals the result of analysing the video against that rule
  set alone

#### Scenario: WCAG counts a transition on a 720p video

- **WHEN** all six rule sets analyse `bird-720p.webm` with four threads and the default
  viewing condition
- **THEN** the first WCAG luminance count starts at 3003/30000 s and ends at 9009/30000 s
- **AND** the WCAG result equals the one obtained with one thread or with WCAG alone

#### Scenario: Three-pixel stripes swap luminance and change the WCAG verdict

- **WHEN** a 256 by 176 video shown at 384 by 264 CSS pixels has three-pixel vertical
  stripes that swap light and dark on successive frames from frame 3 to frame 15 at 25 fps
- **AND** the stripes cover columns 0 through 251 of a limited-range BT.709 video with
  luma codes 45 and 225, Cb 126 and Cr 130, and the other columns keep luma 45
- **THEN** WCAG 2.3.1 reports a luminance flash failure with one thread and with four
- **AND** the first count starts at frame 3 in both analyses
