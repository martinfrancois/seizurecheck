## MODIFIED Requirements

### Requirement: The warning of extended flashing covers the frames near the limit

The warning SHALL run from the first frame near the limit of the first span that warns to the
last frame near the limit of the last one, spans whose frames near the limit overlap or touch
SHALL make one warning, and its area SHALL be the largest flash area of those frames. The
warnings of luminance and of red flashes whose frames overlap or touch SHALL be one warning.

#### Scenario: One warning for one stretch of flashing

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  of an 8 s video
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 28 to frame 183 with 17
  of 64 pixels

#### Scenario: The largest area

- **WHEN** 3 more pixels change with those 17 from frame 70 to frame 140
- **THEN** the one warning runs from frame 28 to frame 183 with 20 of 64 pixels

#### Scenario: Luminance and red flashing at once

- **WHEN** 17 of 64 pixels change between black and white and 17 others between grey 127 and the
  red primary, both every 7 frames at 30 frames per second from frame 7 to frame 175 of an 8 s
  video
- **THEN** ITU-R BT.1702-3 has one warning of extended flashing from frame 28 to frame 183 with 17
  of 64 pixels

#### Scenario: Two stretches more than five seconds apart

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 175
  and from frame 400 to frame 568 of a 20 s video
- **THEN** ITU-R BT.1702-3 has two warnings of extended flashing, from frame 28 to frame 183 and
  from frame 421 to frame 576

#### Scenario: Frames near the limit that no five seconds hold together

- **WHEN** 17 of 64 pixels change every 7 frames at 30 frames per second from frame 7 to frame 84
  and from frame 200 to frame 277 of a 10 s video, 4.33 s near the limit in all
- **THEN** no rule set warns of extended flashing

#### Scenario: A part of the picture that is near the limit at some frames only

- **WHEN** the upper half of a 128 by 64 video changes at every third frame at 15 frames per second
  for 10 s, and its lowest quarter four times within 15 frames and then not for two seconds, again
  and again
- **THEN** the warning of extended flashing of ITU-R BT.1702-3 gives the same area and place in
  batches as one frame at a time, with the lowest quarter in it
