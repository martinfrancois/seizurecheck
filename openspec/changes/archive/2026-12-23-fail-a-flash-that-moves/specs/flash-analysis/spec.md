# flash-analysis

## ADDED Requirements

### Requirement: A flash that moves is counted over the whole frame

Besides the count of each pixel, every rule set SHALL count the changes of the whole frame. A change SHALL go on from
an earlier one in the other direction within one second when more than half of the pixels of each lie in the cells of the other. A
row of more such changes within one second than the transition limit SHALL be a failure with the smallest area of the
row. Under a relaxed tier the limit SHALL be the tier's flash limit. This is an interpretation, recorded in ADR 0465.

#### Scenario: A flashing patch that moves

- **WHEN** a white patch over 300 of 1,000 columns flashes against black, changes at every second frame at 30 frames per
  second and moves 30 columns a frame, for 23 frames
- **THEN** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail with an area of 30% of the frame

#### Scenario: The same frames from a sheet under steady light

- **WHEN** a sheet with white and black bands slides past so that it gives the frames of that patch
- **THEN** it gets the same result

#### Scenario: A quarter of the frame

- **WHEN** the patch covers 250 of the 1,000 columns
- **THEN** the four rule sets pass, and with 251 columns they fail

#### Scenario: Seven changes in one second

- **WHEN** the last of seven changes of a patch that moves comes less than a second after the first
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 fail, and when it comes a second after the first they pass

#### Scenario: Lights in turn

- **WHEN** lights over 30% of the frame come on one after the other and each shares less than half of its area with the
  last
- **THEN** the count over the whole frame finds nothing

#### Scenario: An object under steady light

- **WHEN** the patch moves and stays white
- **THEN** the four rule sets pass

### Requirement: An object that moves between two changes

A change SHALL also go on from an earlier one that shares more than half with it where the object would be if it went
on as it moved while it was last shown. This is an interpretation, recorded in ADR 0465.

#### Scenario: A patch that moves on while it is hidden

- **WHEN** a white patch over 26% of the frame changes at every second frame at 30 frames per second and moves so that it
  comes back sharing 48% with the place it was last seen in
- **THEN** ITU-R BT.1702-3, Ofcom and ISO 9241-391 fail

#### Scenario: A patch that jumps while it is hidden

- **WHEN** the patch stands still while it is seen and comes back sharing 48% with that place
- **THEN** the three rule sets pass

### Requirement: An edge on the move is no flash

A change SHALL NOT count when it lies beside the last one in its direction, shares at most half with it in place but
more than half once the last one is moved by the way between their centres, and nothing has changed the other way in the
place of the last one since. This is an interpretation, recorded in ADR 0465.

#### Scenario: A pan over wide bars

- **WHEN** white bars of 226 columns, 246 apart, slide 38 columns a frame across a frame of 480 by 270, so that each place
  flashes 2.4 times a second
- **THEN** all six rule sets pass

#### Scenario: A small flash over a fast pan

- **WHEN** a patch over 9.9% of the frame flashes and moves over grey bars that slide the other way, 32 columns a frame
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal fail
- **AND** the same patch under steady light passes under all six rule sets

#### Scenario: An object under steady light that comes round again

- **WHEN** a white patch over 30% of a 480 by 270 frame crosses it again and again at 62 columns a frame, so that it
  passes each place just under three times a second
- **THEN** all six rule sets pass

### Requirement: The changes of a frame

All luminance transitions of a frame in one direction SHALL form a change, and so SHALL each part of them that is
connected on cells of 8 by 8 pixels, smaller on a small frame. A change SHALL count only when it is over the rule set's
area limit on its own, on the whole frame or within one window, and when at most half as many pixels change the other
way in the same frame, for a part in the rectangle around it. This is an interpretation, recorded in ADR 0465.

#### Scenario: A picture that slides

- **WHEN** stripes slide across the picture, so that as many pixels brighten as darken in each frame
- **THEN** no change of the frame counts

#### Scenario: An object behind bars

- **WHEN** a patch that flashes and moves behind bars shows over 30% of the frame, in pieces that are each under the
  area limit
- **THEN** the pieces form one change, and ITU-R BT.1702-3 fails

### Requirement: A flash that both counts find is reported once

A failure of the count over the whole frame SHALL be left out of the result where a failure of the rule set for
luminance flashes of single pixels lasts from its start to its end.

#### Scenario: A patch that stands still

- **WHEN** the patch flashes in one place
- **THEN** the rule set has one failure, for the flash limit

#### Scenario: A patch that stands still and then moves

- **WHEN** a patch over 30% of the frame flashes 3.75 times a second in one place for a second and goes on flashing
  while it moves away
- **THEN** every rule set but NHK/JBA has a failure for flashes that move that lasts until the patch has left, and draws
  no warning of a possible flash on a moving object
- **AND** NHK/JBA, whose count of flashes that move allows ten transitions, has no such failure and draws the warning

### Requirement: A failure for a flash that moves rests on that reading

A failure of the count over the whole frame SHALL rest on the interpretation `a-flash-that-moves-counts`, whose lenient
reading is the count of each pixel alone. A result SHALL list the interpretation only when it holds such a
failure. The other lenient readings SHALL be named as not evaluated for it.

#### Scenario: Only the count over the whole frame fails

- **WHEN** the patch that moves is the only flash of a video
- **THEN** the failure rests on `a-flash-that-moves-counts`, and the verdict under the lenient readings is a pass

## MODIFIED Requirements

### Requirement: The flash area is a pixel count on the whole frame

At every frame, the flash area SHALL be the pixels that each exceed the transition limit, counted
on the whole frame with no border trimmed. Pixels need not flash in step to add up, and the
transitions of different pixels never add up to one count here. The count over the whole frame that finds
flashes that move is apart from it. WCAG SHALL also apply its bound on
successive small bursts. These interpretations are recorded in ADRs 0036, 0045 and 0282.

#### Scenario: Two areas out of step

- **WHEN** two areas that each cover less than a rule set's area limit flash on alternating frames during
  overlapping bursts, each pixel with seven runs within one second, and together they cover more
  than the limit
- **THEN** the rule set fails

#### Scenario: Different pixels do not share a count

- **WHEN** two areas each have four runs within one second at different times
- **THEN** no pixel exceeds a limit of six and the rule set passes

### Requirement: A failure names the limit it breaks

A failure SHALL name the limit of its clause that the video breaks: the flash limit, the flashes,
strength or duration of a relaxed tier, the limit on scene changes, or the limit of flashes that
move. One for the duration SHALL also hold the position and timestamp of the two transitions the
duration runs between. A rule set without a relaxed tier and without a rule for scene changes SHALL
have failures for the flash limit and for flashes that move only. See ADR 0087.

#### Scenario: A rule set without a relaxed tier

- **WHEN** a frame has seven transitions within one second between black and white under ITU-R
  BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391 or the Trace Center 2024 proposal
- **THEN** the failure names the flash limit

#### Scenario: A failure for the duration

- **WHEN** flashing under the NHK/JBA guideline lasts from a transition at frame 3 to one at
  frame 64 of a video at 30 frames per second
- **THEN** the failure names the duration of the relaxed tier and the frames 3 and 64 with their
  timestamps

### Requirement: Some failures have no balanced transitions

Under every rule set, a failure whose flash area has fewer transitions over its frames than one
box has pixels, a failure for red flashes, a failure for scene changes and one for a flash that moves SHALL have no balanced
transitions.

#### Scenario: As many transitions as one box has pixels

- **WHEN** under the Trace Center 2024 proposal on a frame of 1920 by 1080 a failure's flash area
  has 16,384 transitions over its frames, the pixels of one box of 128 by 128
- **THEN** the failure has 16,384 transitions, none of them balanced

#### Scenario: One transition fewer

- **WHEN** such a failure's flash area has 16,383 transitions
- **THEN** the failure has no balanced transitions and names no interpretation

#### Scenario: A red flash and a scene change

- **WHEN** a video fails for red flashes alone, or for scene changes alone
- **THEN** the failure has no balanced transitions

### Requirement: A possible flash on a moving object draws a warning

Under every rule set the analysis SHALL warn of a possible flash on a moving object when the lit
area of the frame has more swings within the counting window than the rule set's transition limit.
The warning SHALL NOT change the verdict. It is left for the flashes that the count over the whole frame does
not find. See ADRs 0463 and 0465.

#### Scenario: A flashing object crosses the picture

- **WHEN** a patch over 30% of a 480 by 270 frame changes between white and black every two frames at 30 frames per
  second and jumps 156 columns, more than its own width, before each flash
- **THEN** all six rule sets pass, each with a warning of a possible flash on a moving object

#### Scenario: A flashing object that moves slower

- **WHEN** the same patch moves 15 columns a frame instead
- **THEN** all six rule sets fail, and none warns of a possible flash on a moving object

#### Scenario: The object never disappears

- **WHEN** the patch that jumps changes between white and a mid grey on black
- **THEN** all six rule sets pass, each with the warning

#### Scenario: A steady object

- **WHEN** the patch moves 15 columns a frame and stays white
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Three flashes a second

- **WHEN** the patch changes every five frames
- **THEN** no rule set warns of a possible flash on a moving object

#### Scenario: Movement without a flash

- **WHEN** a random texture or stripes of 30, 120 or 240 pixels move across the frame
- **THEN** no rule set warns of a possible flash on a moving object

### Requirement: The lit area and its swings

A pixel SHALL turn up or down when its luminance reaches the rule set's critical difference from its
last turning point. The lit area SHALL be the pixels that turned up less those that turned down,
since the first frame. A swing SHALL be a change of the lit area over the area of the warning, up and
down in turn.

#### Scenario: The background moves too

- **WHEN** a patch that flashes and jumps lies over a random texture that moves
- **THEN** all six rule sets warn of a possible flash on a moving object

### Requirement: The area of a possible flash on a moving object

A swing SHALL exceed the area limit of a rule set that measures the whole frame, and a tenth of the
frame under one that measures a window, whose own limit it SHALL exceed too. The area is measured
on a sample of the pixels, one in each cell of a grid.

#### Scenario: Between a tenth and a quarter of the frame

- **WHEN** a patch that covers 11% or 24% of the frame flashes 7.5 times a second, in three places in turn
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal warn, and the other four rule sets do not

#### Scenario: A window whose own limit is larger

- **WHEN** the video is shown at 480 by 270 CSS pixels, where the limit of WCAG 2.3.1 is 17% of the
  frame, and the patch covers 14% or 20% of the frame
- **THEN** WCAG 2.3.1 warns for 20% and does not for 14%

#### Scenario: Under a tenth of the frame

- **WHEN** the patch covers 9% of the frame
- **THEN** no rule set warns of a possible flash on a moving object

### Requirement: Flashing the verdict has judged draws no warning of a moving flash

A frame where the pixels that turned more often than the transition limit within the counting window
are over the area themselves SHALL NOT start or extend a warning of a possible flash on a moving
object. A warning that begins at most one second before a failure of the rule set for luminance
flashes, or before its warning of flashes that stay within the relaxed tier, and ends at most one
second after it SHALL be dropped. A failure for scene changes SHALL NOT drop one.

#### Scenario: The object stands still

- **WHEN** a patch over 30% of the frame flashes 7.5 times a second and does not move
- **THEN** all six rule sets fail, and none warns of a possible flash on a moving object

#### Scenario: The object stands still and then moves

- **WHEN** the same patch flashes for one second where it is, and then goes on flashing for more than
  two seconds and jumps past its own width before each flash
- **THEN** all six rule sets fail, and each warns of a possible flash on a moving object that ends
  more than a second after its last failure

#### Scenario: A small light fails during the whole passage

- **WHEN** a light over 3.2% of the frame flashes in one place, and a patch flashes and jumps
  during that time
- **THEN** WCAG 2.3.1 and the Trace Center 2024 proposal fail without the warning, and the other four
  rule sets pass with it

#### Scenario: Flashes in the relaxed tier

- **WHEN** an area over a quarter of the frame flashes 3.5 times in a second within every limit of
  the relaxed tier of the NHK/JBA guideline, and one of its pixels changed once more before that
- **THEN** the NHK/JBA guideline passes and warns of the relaxed tier alone

#### Scenario: Flashes that merge

- **WHEN** a whole frame changes between black and white on every frame at 144 frames per second
- **THEN** ISO 9241-391 passes and does not warn of a possible flash on a moving object

### Requirement: The warning of a possible moving flash gives its time, area and place

The warning SHALL start at the first swing it counts and end at the last frame whose counting
window holds more swings than the transition limit. It SHALL give the largest swing as its area,
and the rectangle around the pixels that turned in the frame that took each swing over the area. A
time range SHALL cut the warning to the part that lies in it, before a failure in the range can drop
it.

#### Scenario: A range inside the flashing

- **WHEN** a patch flashes and jumps from 2 s to 4 s, and the time range is 3 s to 3.5 s
- **THEN** the warning starts and ends with the range
