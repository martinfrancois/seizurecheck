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

### Requirement: A transition reaches the critical difference within 66 ms

Under the Trace Center 2024 proposal, for NHK/JBA scene changes and for one of the two luminance
counts of ITU-R, Ofcom, ISO and NHK/JBA, a pixel SHALL have a transition on a sampled comparison
when it changes to a new high or low at least the critical difference from an earlier sample,
with no intervening sample beyond that extreme. Earlier samples SHALL cover the last 66 ms and
the preceding frame, so timing starts at the first changed frame (ADRs 0194 and 0325).

#### Scenario: A rise over two frames at 30 frames per second

- **WHEN** a pixel rises by the critical difference over two frames at 24, 25 or 30 frames per
  second, and by less in each of them
- **THEN** the second of those frames has a rising transition, 33.3 to 41.7 ms after the first

#### Scenario: A rise over three frames at 30 frames per second

- **WHEN** a pixel rises by the critical difference over three frames at 24, 25 or 30 frames per
  second, and no part of the rise reaches it within two
- **THEN** no frame has a transition under the Trace Center 2024 proposal, because the third frame comes 66.7 to 83.3 ms after the
  first

#### Scenario: A rise that starts slowly

- **WHEN** a pixel at 30 frames per second rises over three frames by 2.91, 6.52 and 14.50 cd/m2
  and the critical difference is 20 cd/m2
- **THEN** the third frame has a rising transition, because the last two frames gain 21.02 cd/m2
  from the level before them

#### Scenario: The same pictures at twice the frame rate

- **WHEN** the frames of a video at 30 frames per second are each shown twice in a video at 60
  frames per second
- **THEN** every rule set gives the two videos the same verdict for flashes

#### Scenario: A rise within 66 ms at 60 frames per second

- **WHEN** a pixel rises by the critical difference over four frames at 50 or 60 frames per
  second, and by less over any three of them
- **THEN** the fourth of those frames has a rising transition, 60 or 50 ms after the first

#### Scenario: A rise that takes longer than 66 ms at 60 frames per second

- **WHEN** a pixel rises by the critical difference over five frames at 50 or 60 frames per
  second, and no part of the rise reaches it within four
- **THEN** no frame has a transition under the Trace Center 2024 proposal, because the fifth frame comes 80 or 66.7 ms after the first

#### Scenario: Seven frames at 120 frames per second

- **WHEN** a pixel rises by the critical difference over seven frames at 120 frames per second
- **THEN** the seventh of those frames has a rising transition
- **AND** a rise that needs eight frames has one at the eighth, 58.3 ms after the first
- **AND** a rise that needs nine frames, the ninth 66.7 ms after the first, has none under the
  Trace Center 2024 proposal

#### Scenario: A rise that takes exactly 66 ms

- **WHEN** a pixel rises by the critical difference over two frames, the second 66 ms after the
  first, and by less in each of them
- **THEN** the second of those frames has a rising transition
- **AND** with the second frame 67 ms after the first, it has none under the Trace Center 2024
  proposal
- **AND** how long the level before the rise was on screen changes neither

#### Scenario: A flicker with one blended frame on each side

- **WHEN** the whole frame of a video at 30 frames per second shows the 8-bit sRGB greys 0, 77,
  110 and 77 in turn, which are 0, 14.84, 31.19 and 14.84 cd/m2
- **THEN** every rule set fails for luminance flashes

#### Scenario: A slow triangle

- **WHEN** the whole frame of a video at 30 frames per second shows the 8-bit sRGB greys 0, 56,
  79, 96, 110, 96, 79 and 56 in turn, 3.75 flashes a second between black and 31.19 cd/m2 whose
  rises and falls take four frames each
- **THEN** the Trace Center 2024 proposal passes, because its 66 ms exclude the rises, and the
  other five rule sets fail

#### Scenario: Fades and dissolves

- **WHEN** a video fades between black and white over a fifth of a second or more, or dissolves
  between greys over half a second each without a hold
- **THEN** every rule set without a relaxed tier passes

#### Scenario: Black and white frames at 10 frames per second

- **WHEN** a video at 10 frames per second changes between black and white seven times within
  one second
- **THEN** every change is a transition, and every rule set without a relaxed tier fails

#### Scenario: A rise over two frames at 10 frames per second

- **WHEN** a pixel at 10 frames per second rises by the critical difference over two frames, the
  second 100 ms after the first, and by less in each of them
- **THEN** no frame has a transition under the Trace Center 2024 proposal

#### Scenario: A change after a still picture of two seconds

- **WHEN** a video shows one picture for two seconds and then changes between black and white
  seven times, 100 ms apart
- **THEN** the change that ends the still picture is the first of seven transitions within one
  second, and every rule set without a relaxed tier fails

#### Scenario: A small dip inside a rise

- **WHEN** a pixel rises, dips by less than the critical difference and rises further
- **THEN** the dip does not hide the rise, and the pixel has one run

#### Scenario: A level that holds after a step

- **WHEN** an area steps from black to white at one frame of a video at 60 frames per second and
  stays white, and a second area steps two frames later, 33.3 ms
- **THEN** the first area has no transition in the frame in which the second one steps, and the
  two are not in step under the Trace Center 2024 proposal

### Requirement: Input the analysis refuses

The analysis core SHALL refuse a format of 2^32 pixels or more for a rule set that measures
windows. It SHALL refuse a frame whose format differs from the analysis's, whose time base
differs from the first frame's, or whose timestamp is not after the one before. A refused frame
SHALL change nothing, and its message SHALL count the frames from 1. A video without frames SHALL
get no verdict. It SHALL refuse content in cinema-white P3 primaries with HLG (ADR 0278).

#### Scenario: PQ content

- **WHEN** an analysis is set up for content with the PQ transfer function, or with HLG in primaries
  other than cinema-white P3
- **THEN** it is set up, and every selected rule set gets a verdict

#### Scenario: HLG content in cinema-white P3 primaries

- **WHEN** an analysis is set up for content in cinema-white P3 primaries with the HLG transfer
  function
- **THEN** it is refused with an error that names the two, because no display model exists for them

#### Scenario: A timestamp that does not rise

- **WHEN** a frame has the timestamp of the frame before
- **THEN** the frame is refused, and the analysis goes on with the next valid frame

#### Scenario: The number of a refused frame

- **WHEN** the second frame of a video is refused because its timestamp does not rise
- **THEN** the message names frame 2

#### Scenario: No frames

- **WHEN** an analysis ends before any frame was given
- **THEN** it returns an error and no verdict

#### Scenario: A frame of 65,536 by 65,536 pixels

- **WHEN** an analysis against WCAG 2.3.1 or the Trace Center 2024 proposal is set up for frames
  of 65,536 by 65,536 pixels
- **THEN** it is refused as too large

### Requirement: Red flashes are counted apart from luminance flashes

Red transitions and luminance transitions SHALL each form their own runs and be counted on their
own, against the same transition limit, in the same half-open second, with the same merge
interval, the same admission rule, and the same area limit in the same window. The transitions
of the two kinds SHALL never add up to one count or to one area. This is an interpretation,
recorded in ADR 0048.

#### Scenario: A red flash without a luminance change

- **WHEN** a frame flashes seven times within one second between grey 127, 42.45 cd/m2, and the
  red primary, 42.52 cd/m2
- **THEN** every rule set fails with red flash failures only

#### Scenario: A luminance flash without red

- **WHEN** a frame flashes seven times within one second between black and white
- **THEN** every rule set fails with luminance flash failures only

#### Scenario: Both at once

- **WHEN** a frame flashes seven times within one second between black and the red primary, or
  between white and the red primary
- **THEN** every rule set fails with a luminance flash failure and a red flash failure

#### Scenario: Three flashes of each kind within one second

- **WHEN** a grey frame has three flashes to white and three flashes to the red primary within
  one second
- **THEN** every rule set passes, with six transitions of each kind
- **AND** a fourth flash to red fails for red alone, and a fourth flash to white for luminance
  alone

#### Scenario: Transitions in one direction only

- **WHEN** the frames of a video at 30 frames per second repeat (25, 134, 134), the red primary and two
  frames of (204, 78, 78), so that (25, 134, 134) comes back 66.7 ms after the first frame that shows
  a change from the red
- **THEN** only the changes into red are transitions under the Trace Center 2024 proposal, they form
  one run, and the proposal passes
- **AND** ITU-R BT.1702-3, Ofcom, ISO 9241-391, NHK/JBA and WCAG 2.3.1 also count the changes out of
  red, between turning points of the red share, and fail

#### Scenario: A luminance area and a red area in step

- **WHEN** 21,632 pixels of a 1920 by 1080 frame change between black and white and 21,632
  pixels next to them between grey 127 and the red primary, in the same frames, seven times
  within one second
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal pass, because neither kind fills a
  quarter of a window
- **AND** with both areas changing between black and the red primary, both fail with a luminance
  flash failure and a red flash failure

### Requirement: HDR content uses the HDR critical difference of each rule set

Each rule set SHALL hold one critical difference for SDR content and one for PQ and HLG content.
The analysis core SHALL detect the luminance transitions of PQ and HLG content with the second
one, and of sRGB content, SDR video, content that states a display gamma of 2.2 or 2.8 and a PNG
that states a gamma with the first.

#### Scenario: The same luminances as SDR and as HDR content

- **WHEN** two states of 160 and 180 cd/m2 flash in PQ content and in sRGB content
- **THEN** ITU-R BT.1702-3 counts no transition in either, WCAG 2.3.1 counts one in the PQ
  content only, and the Trace Center 2024 proposal counts one in both
