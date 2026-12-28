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

#### Scenario: The first change counts for one rule set only

- **WHEN** the first change of a video is the first frame with a colour, a dark red that is a
  transition under ITU-R BT.1702-3 and none under Ofcom, and flashes follow
- **THEN** the Ofcom result equals the result of analysing the video against Ofcom alone, in
  batches and one frame at a time

#### Scenario: A second holds fewer than nine frames

- **WHEN** half of the picture of a video with 7 frames per second changes between grey and red
  at seven frames in a row, and all six rule sets analyse it
- **THEN** the Ofcom and the ISO 9241-391 results are a fail for red, as when the video is analysed
  against each of them alone

#### Scenario: A failure counts its balanced transitions at any width

- **WHEN** all six rule sets analyse a video that is 200 pixels wide in batches, and only one of
  two rule sets counts some of the transitions
- **THEN** the balanced transitions of each failure are the same as when the video is analysed
  against that rule set alone

#### Scenario: A video with a grey start

- **WHEN** a video at 24 frames per second changes at five frames in a row between two greys, holds
  still, gets its first colour at frame 50, 56 or 62 and then makes six slow changes
- **THEN** each result is the same in batches as one frame at a time, and ITU-R BT.1702-3 passes it

#### Scenario: Bright changes in a grey start

- **WHEN** a video changes in grey from black to 200 cd/m² and between states above 160 cd/m², gets its
  first colour in one corner while the rest of the picture holds still, and then changes again, and
  all six rule sets analyse it together in batches
- **THEN** NHK/JBA and the Trace Center 2024 proposal fail it, as each does alone, and the four others
  pass it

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

#### Scenario: Three-pixel stripes at 720p and the default viewing condition

- **WHEN** a 1280 by 720 video has such stripes over columns 0 through 1277, which swap from frame 3
  on, and is analysed at the default viewing condition
- **THEN** WCAG 2.3.1 reports a luminance flash failure with one thread, with four and when it is
  analysed alone
- **AND** the first count starts at frame 3 in all three analyses
